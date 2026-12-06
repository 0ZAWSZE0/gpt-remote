use anyhow::{Context, Result, bail};
use serde::Deserialize;
use std::env;
use std::fs;
use std::path::{Component, Path, PathBuf};

pub const TASK_NAME: &str = "Service Supervisor";
pub const OPERATIONS_APP_TASK_NAME: &str = "Operations App";
pub const TASK_FOLDER_ROOT: &str = "GPT Remote Operations";
pub const TASK_TRIGGER_DELAY: &str = "PT10S";
pub const TASK_EXECUTION_TIME_LIMIT: &str = "PT0S";
pub const TASK_RESTART_INTERVAL: &str = "PT1M";
pub const TASK_RESTART_COUNT: i32 = 3;
const ACTIVE_VERSION_FILE: &str = "active-version.json";
const MAX_ACTIVE_VERSION_BYTES: u64 = 16 * 1024;

#[derive(Debug, Deserialize)]
struct ActiveVersionManifest {
    path: String,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct TaskSpec {
    pub task_name: String,
    pub supervisor_path: PathBuf,
    pub working_directory: PathBuf,
    pub logon_trigger_enabled: bool,
}

impl TaskSpec {
    pub fn new(
        task_name: impl Into<String>,
        supervisor_path: PathBuf,
        working_directory: PathBuf,
    ) -> Self {
        Self {
            task_name: task_name.into(),
            supervisor_path,
            working_directory,
            logon_trigger_enabled: true,
        }
    }

    pub fn production() -> Result<Self> {
        let install_root = install_root()?;
        Ok(Self::new(
            TASK_NAME,
            install_root.join("gpt-remote-service-supervisor.exe"),
            install_root,
        ))
    }

    pub fn operations_app_production() -> Result<Self> {
        let install_root = install_root()?;
        let app_path = env::var_os("GPT_REMOTE_OPERATIONS_APP_PATH")
            .filter(|value| !value.is_empty())
            .map(PathBuf::from)
            .unwrap_or_else(|| install_root.join("gpt_remote_operations.exe"));
        Ok(Self::new(OPERATIONS_APP_TASK_NAME, app_path, install_root)
            .with_logon_trigger_enabled(false))
    }

    pub fn with_logon_trigger_enabled(mut self, enabled: bool) -> Self {
        self.logon_trigger_enabled = enabled;
        self
    }

    fn validate(&self) -> Result<()> {
        if self.task_name.is_empty()
            || self.task_name.len() > 128
            || self.task_name == "."
            || self.task_name == ".."
            || !self.task_name.bytes().all(|byte| {
                byte.is_ascii_alphanumeric() || matches!(byte, b' ' | b'.' | b'_' | b'-')
            })
        {
            bail!("Task Scheduler task name must be a bounded ASCII name without path components");
        }
        if !self.supervisor_path.is_absolute() || !self.working_directory.is_absolute() {
            bail!("Task Scheduler action and working directory must be absolute paths");
        }
        Ok(())
    }
}

fn install_root() -> Result<PathBuf> {
    let base = env::var_os("GPT_REMOTE_OPERATIONS_INSTALL_ROOT")
        .map(PathBuf::from)
        .or_else(|| {
            std::env::current_exe()
                .ok()
                .and_then(|path| path.parent().map(PathBuf::from))
        })
        .context("could not determine the installed Operations root")?;
    resolve_active_version_root(&base)
}

fn resolve_active_version_root(base: &Path) -> Result<PathBuf> {
    let manifest_path = base.join(ACTIVE_VERSION_FILE);
    if !manifest_path.exists() {
        return Ok(base.to_path_buf());
    }

    let metadata = fs::metadata(&manifest_path)
        .with_context(|| format!("read active version metadata {}", manifest_path.display()))?;
    if !metadata.is_file() || metadata.len() == 0 || metadata.len() > MAX_ACTIVE_VERSION_BYTES {
        bail!("active-version.json must be a bounded regular file");
    }
    let bytes = fs::read(&manifest_path)
        .with_context(|| format!("read active version metadata {}", manifest_path.display()))?;
    let manifest: ActiveVersionManifest =
        serde_json::from_slice(&bytes).context("parse active-version.json")?;
    let relative = Path::new(manifest.path.trim());
    if relative.as_os_str().is_empty()
        || relative.is_absolute()
        || relative.components().any(|component| {
            matches!(
                component,
                Component::Prefix(_) | Component::RootDir | Component::ParentDir
            )
        })
    {
        bail!("active-version.json path must be a relative child of the install root");
    }

    let canonical_base = fs::canonicalize(base)
        .with_context(|| format!("resolve install root {}", base.display()))?;
    let candidate =
        fs::canonicalize(base.join(relative)).context("resolve active suite payload directory")?;
    if !candidate.starts_with(&canonical_base) {
        bail!("active suite payload must remain inside the install root");
    }
    if !candidate.is_dir() {
        bail!("active suite payload is not a directory");
    }
    Ok(candidate)
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct TaskSnapshot {
    pub task_path: String,
    pub user_id: String,
    pub logon_type: i32,
    pub run_level: i32,
    pub enabled: bool,
    pub hidden: bool,
    pub start_when_available: bool,
    pub multiple_instances: i32,
    pub disallow_start_if_on_batteries: bool,
    pub stop_if_going_on_batteries: bool,
    pub execution_time_limit: String,
    pub restart_count: i32,
    pub restart_interval: String,
    pub trigger_type: i32,
    pub trigger_delay: String,
    pub trigger_enabled: bool,
    pub action_path: String,
    pub action_arguments: String,
    pub action_working_directory: String,
}

pub trait TaskSchedulerPort: Send + Sync {
    fn register_or_update(&self) -> Result<TaskSnapshot>;
    fn remove(&self) -> Result<()>;
    fn run(&self) -> Result<()>;
    fn query(&self) -> Result<Option<TaskSnapshot>>;
    fn set_logon_trigger_enabled(&self, enabled: bool) -> Result<TaskSnapshot>;
}

/// Removes any pre-existing Windows Task Scheduler logon task for Service
/// Supervisor from prior versions so it no longer auto-starts independently
/// of the Operations App. Returns `true` if a task existed and was removed.
pub fn cleanup_retired_supervisor_task(task: &dyn TaskSchedulerPort) -> Result<bool> {
    if task.query()?.is_some() {
        task.remove()?;
        return Ok(true);
    }
    Ok(false)
}

pub fn current_user_sid() -> Result<String> {
    platform::current_user_sid()
}

#[cfg(windows)]
pub use platform::WindowsTaskScheduler;

#[cfg(not(windows))]
pub struct WindowsTaskScheduler {
    _spec: TaskSpec,
}

#[cfg(not(windows))]
impl WindowsTaskScheduler {
    pub fn new(spec: TaskSpec) -> Self {
        Self { _spec: spec }
    }
}

#[cfg(not(windows))]
impl TaskSchedulerPort for WindowsTaskScheduler {
    fn register_or_update(&self) -> Result<TaskSnapshot> {
        bail!("Task Scheduler registration is only available on Windows")
    }

    fn remove(&self) -> Result<()> {
        bail!("Task Scheduler registration is only available on Windows")
    }

    fn run(&self) -> Result<()> {
        bail!("Task Scheduler registration is only available on Windows")
    }

    fn query(&self) -> Result<Option<TaskSnapshot>> {
        bail!("Task Scheduler registration is only available on Windows")
    }

    fn set_logon_trigger_enabled(&self, _enabled: bool) -> Result<TaskSnapshot> {
        bail!("Task Scheduler registration is only available on Windows")
    }
}

#[cfg(not(windows))]
mod platform {
    use anyhow::{Result, bail};

    pub fn current_user_sid() -> Result<String> {
        bail!("Windows SIDs are only available on Windows")
    }
}

#[cfg(windows)]
mod platform {
    use super::{
        TASK_EXECUTION_TIME_LIMIT, TASK_FOLDER_ROOT, TASK_RESTART_COUNT, TASK_RESTART_INTERVAL,
        TASK_TRIGGER_DELAY, TaskSchedulerPort, TaskSnapshot, TaskSpec,
    };
    use anyhow::{Context, Result};
    use windows::Win32::Foundation::VARIANT_BOOL;
    use windows::Win32::System::Com::{
        CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx,
        CoUninitialize,
    };
    use windows::Win32::System::TaskScheduler::{
        IExecAction, ILogonTrigger, ITaskDefinition, ITaskFolder, ITaskService, ITrigger,
        TASK_ACTION_EXEC, TASK_CREATE_OR_UPDATE, TASK_INSTANCES_IGNORE_NEW, TASK_INSTANCES_POLICY,
        TASK_LOGON_INTERACTIVE_TOKEN, TASK_LOGON_TYPE, TASK_RUNLEVEL_LUA, TASK_RUNLEVEL_TYPE,
        TASK_TRIGGER_LOGON, TASK_TRIGGER_TYPE2, TaskScheduler as TASK_SCHEDULER_CLSID,
    };
    use windows::Win32::System::Variant::VARIANT;
    use windows::core::{BSTR, Interface};
    use windows_permissions::utilities::current_process_sid;

    pub fn current_user_sid() -> Result<String> {
        Ok(current_process_sid()
            .context("read current Owner SID")?
            .to_string())
    }

    pub struct WindowsTaskScheduler {
        spec: TaskSpec,
    }

    impl WindowsTaskScheduler {
        pub fn new(spec: TaskSpec) -> Self {
            Self { spec }
        }

        fn task_path(&self) -> Result<String> {
            self.spec.validate()?;
            Ok(format!(
                "\\{}\\{}\\{}",
                TASK_FOLDER_ROOT,
                current_user_sid()?,
                self.spec.task_name
            ))
        }

        fn com_context(&self) -> Result<ComContext> {
            ComContext::new()
        }

        fn ensure_task_folder(&self, root: &ITaskFolder) -> Result<ITaskFolder> {
            let product = get_or_create_folder(root, TASK_FOLDER_ROOT)?;
            get_or_create_folder(&product, &current_user_sid()?)
        }

        fn register_with_root(
            &self,
            service: &ITaskService,
            root: &ITaskFolder,
        ) -> Result<windows::Win32::System::TaskScheduler::IRegisteredTask> {
            self.spec.validate()?;
            let folder = self.ensure_task_folder(root)?;
            let _ = folder;
            let definition: ITaskDefinition = unsafe {
                service
                    .NewTask(0)
                    .context("create Task Scheduler definition")?
            };

            let principal = unsafe {
                definition
                    .Principal()
                    .context("open Task Scheduler principal")?
            };
            let user = BSTR::from(current_user_sid()?);
            unsafe {
                principal
                    .SetUserId(&user)
                    .context("set Task Scheduler principal user")?;
                principal
                    .SetLogonType(TASK_LOGON_INTERACTIVE_TOKEN)
                    .context("set Task Scheduler InteractiveToken logon")?;
                principal
                    .SetRunLevel(TASK_RUNLEVEL_LUA)
                    .context("set Task Scheduler least-privilege run level")?;
            }

            let settings = unsafe {
                definition
                    .Settings()
                    .context("open Task Scheduler settings")?
            };
            unsafe {
                settings
                    .SetMultipleInstances(TASK_INSTANCES_IGNORE_NEW)
                    .context("set Task Scheduler IgnoreNew policy")?;
                settings
                    .SetDisallowStartIfOnBatteries(VARIANT_BOOL::from(false))
                    .context("enable Task Scheduler battery starts")?;
                settings
                    .SetStopIfGoingOnBatteries(VARIANT_BOOL::from(false))
                    .context("disable Task Scheduler battery stop")?;
                settings
                    .SetExecutionTimeLimit(&BSTR::from(TASK_EXECUTION_TIME_LIMIT))
                    .context("set Task Scheduler unlimited runtime")?;
                settings
                    .SetStartWhenAvailable(VARIANT_BOOL::from(true))
                    .context("enable Task Scheduler StartWhenAvailable")?;
                settings
                    .SetRestartCount(TASK_RESTART_COUNT)
                    .context("set Task Scheduler restart count")?;
                settings
                    .SetRestartInterval(&BSTR::from(TASK_RESTART_INTERVAL))
                    .context("set Task Scheduler restart interval")?;
                settings
                    .SetHidden(VARIANT_BOOL::from(true))
                    .context("hide Task Scheduler task")?;
                settings
                    .SetEnabled(VARIANT_BOOL::from(true))
                    .context("enable Task Scheduler task")?;
            }

            let triggers = unsafe {
                definition
                    .Triggers()
                    .context("open Task Scheduler triggers")?
            };
            let trigger = unsafe {
                triggers
                    .Create(TASK_TRIGGER_LOGON)
                    .context("create Task Scheduler AtLogOn trigger")?
            };
            let trigger: ILogonTrigger = trigger
                .cast()
                .context("cast Task Scheduler logon trigger")?;
            unsafe {
                trigger
                    .SetUserId(&user)
                    .context("scope Task Scheduler trigger to current Owner")?;
                trigger
                    .SetDelay(&BSTR::from(TASK_TRIGGER_DELAY))
                    .context("set Task Scheduler logon delay")?;
                trigger
                    .SetEnabled(VARIANT_BOOL::from(self.spec.logon_trigger_enabled))
                    .context("set Task Scheduler logon trigger state")?;
            }

            let actions = unsafe {
                definition
                    .Actions()
                    .context("open Task Scheduler actions")?
            };
            let action = unsafe {
                actions
                    .Create(TASK_ACTION_EXEC)
                    .context("create Task Scheduler Exec action")?
            };
            let action: IExecAction = action.cast().context("cast Task Scheduler Exec action")?;
            unsafe {
                action
                    .SetPath(&BSTR::from(
                        self.spec.supervisor_path.to_string_lossy().as_ref(),
                    ))
                    .context("set Task Scheduler Supervisor action")?;
                action
                    .SetArguments(&BSTR::from(""))
                    .context("clear Task Scheduler Supervisor arguments")?;
                action
                    .SetWorkingDirectory(&BSTR::from(
                        self.spec.working_directory.to_string_lossy().as_ref(),
                    ))
                    .context("set Task Scheduler working directory")?;
            }

            let task_path = BSTR::from(self.task_path()?);
            let empty = VARIANT::default();
            unsafe {
                root.RegisterTaskDefinition(
                    &task_path,
                    &definition,
                    TASK_CREATE_OR_UPDATE.0,
                    &empty,
                    &empty,
                    TASK_LOGON_INTERACTIVE_TOKEN,
                    &empty,
                )
                .context("register current-user Task Scheduler task")
            }
        }
    }

    impl TaskSchedulerPort for WindowsTaskScheduler {
        fn register_or_update(&self) -> Result<TaskSnapshot> {
            let context = self.com_context()?;
            self.register_with_root(context.service(), context.root())?;
            drop(context);
            self.query()?.context("registered task disappeared")
        }

        fn remove(&self) -> Result<()> {
            let context = self.com_context()?;
            let task_path = BSTR::from(self.task_path()?);
            match unsafe { context.root().DeleteTask(&task_path, 0) } {
                Ok(()) => Ok(()),
                Err(error) if is_not_found(&error) => Ok(()),
                Err(error) => Err(error).context("remove current-user Task Scheduler task"),
            }
        }

        fn run(&self) -> Result<()> {
            let context = self.com_context()?;
            let task_path = BSTR::from(self.task_path()?);
            let task = unsafe {
                context
                    .root()
                    .GetTask(&task_path)
                    .context("open current-user Task Scheduler task")?
            };
            let empty = VARIANT::default();
            unsafe {
                task.Run(&empty)
                    .context("run current-user Task Scheduler task")?;
            }
            Ok(())
        }

        fn set_logon_trigger_enabled(&self, enabled: bool) -> Result<TaskSnapshot> {
            let context = self.com_context()?;
            let task_path = BSTR::from(self.task_path()?);
            let task = unsafe {
                context
                    .root()
                    .GetTask(&task_path)
                    .context("open current-user Task Scheduler task")?
            };
            let definition = unsafe {
                task.Definition()
                    .context("open Task Scheduler definition for trigger update")?
            };
            let triggers = unsafe {
                definition
                    .Triggers()
                    .context("open Task Scheduler triggers for update")?
            };
            let trigger = unsafe {
                triggers
                    .get_Item(1)
                    .context("open Task Scheduler logon trigger for update")?
            };
            unsafe {
                trigger
                    .SetEnabled(VARIANT_BOOL::from(enabled))
                    .context("update Task Scheduler logon trigger state")?;
            }
            let empty = VARIANT::default();
            unsafe {
                context
                    .root()
                    .RegisterTaskDefinition(
                        &task_path,
                        &definition,
                        TASK_CREATE_OR_UPDATE.0,
                        &empty,
                        &empty,
                        TASK_LOGON_INTERACTIVE_TOKEN,
                        &empty,
                    )
                    .context("persist Task Scheduler logon trigger state")?;
            }
            drop(trigger);
            drop(triggers);
            drop(definition);
            drop(task);
            drop(context);
            let snapshot = self.query()?.context("updated task disappeared")?;
            Ok(snapshot)
        }

        fn query(&self) -> Result<Option<TaskSnapshot>> {
            let context = self.com_context()?;
            let task_path = self.task_path()?;
            let task = match unsafe { context.root().GetTask(&BSTR::from(task_path.as_str())) } {
                Ok(task) => task,
                Err(error) if is_not_found(&error) => return Ok(None),
                Err(error) => return Err(error).context("query current-user Task Scheduler task"),
            };
            let definition = unsafe {
                task.Definition()
                    .context("read Task Scheduler definition")?
            };
            let principal = unsafe {
                definition
                    .Principal()
                    .context("read Task Scheduler principal")?
            };
            let mut user_id = BSTR::new();
            unsafe { principal.UserId(&mut user_id) }.context("read task principal user")?;
            let mut logon_type = TASK_LOGON_TYPE(0);
            unsafe { principal.LogonType(&mut logon_type) }.context("read task logon type")?;
            let mut run_level = TASK_RUNLEVEL_TYPE(0);
            unsafe { principal.RunLevel(&mut run_level) }.context("read task run level")?;

            let settings = unsafe {
                definition
                    .Settings()
                    .context("read Task Scheduler settings")?
            };
            let mut hidden = VARIANT_BOOL::from(false);
            let mut start_when_available = VARIANT_BOOL::from(false);
            let mut multiple_instances = TASK_INSTANCES_POLICY(0);
            let mut disallow_start_if_on_batteries = VARIANT_BOOL::from(false);
            let mut stop_if_going_on_batteries = VARIANT_BOOL::from(false);
            let mut execution_time_limit = BSTR::new();
            let mut restart_count = 0;
            let mut restart_interval = BSTR::new();
            unsafe {
                settings.Hidden(&mut hidden)?;
                settings.StartWhenAvailable(&mut start_when_available)?;
                settings.MultipleInstances(&mut multiple_instances)?;
                settings.DisallowStartIfOnBatteries(&mut disallow_start_if_on_batteries)?;
                settings.StopIfGoingOnBatteries(&mut stop_if_going_on_batteries)?;
                settings.ExecutionTimeLimit(&mut execution_time_limit)?;
                settings.RestartCount(&mut restart_count)?;
                settings.RestartInterval(&mut restart_interval)?;
            }

            let triggers = unsafe {
                definition
                    .Triggers()
                    .context("read Task Scheduler triggers")?
            };
            let trigger = unsafe {
                triggers
                    .get_Item(1)
                    .context("read Task Scheduler AtLogOn trigger")?
            };
            let mut trigger_type = TASK_TRIGGER_TYPE2(0);
            unsafe { trigger.Type(&mut trigger_type) }.context("read task trigger type")?;
            let logon_trigger: ILogonTrigger = trigger
                .cast()
                .context("cast Task Scheduler logon trigger for query")?;
            let mut trigger_delay = BSTR::new();
            unsafe { logon_trigger.Delay(&mut trigger_delay) }
                .context("read task logon trigger delay")?;
            let trigger_base: ITrigger = trigger
                .cast()
                .context("cast Task Scheduler trigger state for query")?;
            let mut trigger_enabled_value = VARIANT_BOOL::from(false);
            unsafe { trigger_base.Enabled(&mut trigger_enabled_value) }
                .context("read task logon trigger state")?;

            let actions = unsafe {
                definition
                    .Actions()
                    .context("read Task Scheduler actions")?
            };
            let action = unsafe {
                actions
                    .get_Item(1)
                    .context("read Task Scheduler Exec action")?
            };
            let exec_action: IExecAction = action
                .cast()
                .context("cast Task Scheduler Exec action for query")?;
            let mut action_path = BSTR::new();
            let mut action_arguments = BSTR::new();
            let mut action_working_directory = BSTR::new();
            unsafe {
                exec_action.Path(&mut action_path)?;
                exec_action.Arguments(&mut action_arguments)?;
                exec_action.WorkingDirectory(&mut action_working_directory)?;
            }

            let enabled = unsafe { task.Enabled() }.context("read task enabled state")? != false;
            let snapshot = TaskSnapshot {
                task_path,
                user_id: user_id.to_string(),
                logon_type: logon_type.0,
                run_level: run_level.0,
                enabled,
                hidden: hidden != false,
                start_when_available: start_when_available != false,
                multiple_instances: multiple_instances.0,
                disallow_start_if_on_batteries: disallow_start_if_on_batteries != false,
                stop_if_going_on_batteries: stop_if_going_on_batteries != false,
                execution_time_limit: execution_time_limit.to_string(),
                restart_count,
                restart_interval: restart_interval.to_string(),
                trigger_type: trigger_type.0,
                trigger_delay: trigger_delay.to_string(),
                trigger_enabled: trigger_enabled_value != false,
                action_path: action_path.to_string(),
                action_arguments: action_arguments.to_string(),
                action_working_directory: action_working_directory.to_string(),
            };
            drop(exec_action);
            drop(action);
            drop(actions);
            drop(trigger_base);
            drop(logon_trigger);
            drop(trigger);
            drop(triggers);
            drop(settings);
            drop(principal);
            drop(definition);
            drop(task);
            Ok(Some(snapshot))
        }
    }

    fn get_or_create_folder(parent: &ITaskFolder, name: &str) -> Result<ITaskFolder> {
        match unsafe { parent.GetFolder(&BSTR::from(name)) } {
            Ok(folder) => Ok(folder),
            Err(_) => unsafe {
                parent
                    .CreateFolder(&BSTR::from(name), &VARIANT::default())
                    .with_context(|| format!("create Task Scheduler folder {name}"))
            },
        }
    }

    fn is_not_found(error: &windows::core::Error) -> bool {
        error.code().0 as u32 == 0x8007_0002
    }

    struct ComContext {
        service: Option<ITaskService>,
        root: Option<ITaskFolder>,
    }

    impl ComContext {
        fn new() -> Result<Self> {
            unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }
                .ok()
                .context("initialize a COM apartment for Task Scheduler")?;
            let service: ITaskService = unsafe {
                CoCreateInstance(&TASK_SCHEDULER_CLSID, None, CLSCTX_INPROC_SERVER)
                    .context("create Task Scheduler COM service")?
            };
            let empty = VARIANT::default();
            unsafe {
                service
                    .Connect(&empty, &empty, &empty, &empty)
                    .context("connect Task Scheduler COM service")?;
            }
            let root = unsafe {
                service
                    .GetFolder(&BSTR::from("\\"))
                    .context("open Task Scheduler root folder")?
            };
            Ok(Self {
                service: Some(service),
                root: Some(root),
            })
        }

        fn service(&self) -> &ITaskService {
            self.service.as_ref().expect("COM service is initialized")
        }

        fn root(&self) -> &ITaskFolder {
            self.root.as_ref().expect("COM root folder is initialized")
        }
    }

    impl Drop for ComContext {
        fn drop(&mut self) {
            self.root.take();
            self.service.take();
            unsafe { CoUninitialize() };
        }
    }
}
