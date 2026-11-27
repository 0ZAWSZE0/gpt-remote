use service_supervisor::control::ControlStatus;
use service_supervisor::supervisor_recovery::{
    ControlPortError, ControlPortErrorKind, RecoveryAction, RecoveryCoordinator, RecoveryErrorKind,
    RecoveryOutcome, SupervisorControlPort,
};
use service_supervisor::task_scheduler::{TaskSchedulerPort, TaskSnapshot};
use std::future::Future;
use std::path::{Path, PathBuf};
use std::pin::Pin;
use std::sync::{
    Arc, Mutex,
    atomic::{AtomicUsize, Ordering},
};
use std::time::Duration;
use tempfile::TempDir;

type ControlFuture<'a> =
    Pin<Box<dyn Future<Output = Result<ControlStatus, ControlPortError>> + Send + 'a>>;
const OLD_INSTANCE: &str = "11111111-2222-4333-8444-555555555555";
const CURRENT_INSTANCE: &str = "22222222-2222-4333-8444-555555555555";
const REPLACEMENT_INSTANCE: &str = "33333333-2222-4333-8444-555555555555";

#[derive(Default)]
struct FakeControlState {
    status: Option<Result<ControlStatus, ControlPortError>>,
    restart_requests: Vec<String>,
    shutdown_on_restart: bool,
}

#[derive(Clone, Default)]
struct FakeControl {
    state: Arc<Mutex<FakeControlState>>,
}

impl FakeControl {
    fn running(instance_id: &str) -> Self {
        Self {
            state: Arc::new(Mutex::new(FakeControlState {
                status: Some(Ok(ControlStatus {
                    ok: true,
                    instance_id: instance_id.to_string(),
                    code: "status".to_string(),
                })),
                restart_requests: Vec::new(),
                shutdown_on_restart: false,
            })),
        }
    }

    fn running_then_shutdown(instance_id: &str) -> Self {
        let control = Self::running(instance_id);
        control.state.lock().unwrap().shutdown_on_restart = true;
        control
    }

    fn timed_out() -> Self {
        Self {
            state: Arc::new(Mutex::new(FakeControlState {
                status: Some(Err(ControlPortError::new(
                    ControlPortErrorKind::Timeout,
                    "control pipe did not answer",
                ))),
                restart_requests: Vec::new(),
                shutdown_on_restart: false,
            })),
        }
    }

    fn unavailable() -> Self {
        Self {
            state: Arc::new(Mutex::new(FakeControlState {
                status: Some(Err(ControlPortError::new(
                    ControlPortErrorKind::Unavailable,
                    "control pipe is absent",
                ))),
                restart_requests: Vec::new(),
                shutdown_on_restart: false,
            })),
        }
    }

    fn restart_requests(&self) -> Vec<String> {
        self.state.lock().unwrap().restart_requests.clone()
    }

    fn mark_running(&self, instance_id: &str) {
        self.state.lock().unwrap().status = Some(Ok(ControlStatus {
            ok: true,
            instance_id: instance_id.to_string(),
            code: "status".to_string(),
        }));
    }
}

impl SupervisorControlPort for FakeControl {
    fn status(&self) -> ControlFuture<'_> {
        let status = self.state.lock().unwrap().status.clone();
        Box::pin(async move {
            status.unwrap_or_else(|| {
                Err(ControlPortError::new(
                    ControlPortErrorKind::Unavailable,
                    "control pipe is absent",
                ))
            })
        })
    }

    fn restart(&self, instance_id: &str) -> ControlFuture<'_> {
        let instance_id = instance_id.to_string();
        let mut state = self.state.lock().unwrap();
        state.restart_requests.push(instance_id.clone());
        if state.shutdown_on_restart {
            state.status = Some(Err(ControlPortError::new(
                ControlPortErrorKind::Unavailable,
                "control pipe closed",
            )));
        }
        drop(state);
        Box::pin(async move {
            Ok(ControlStatus {
                ok: true,
                instance_id,
                code: "accepted".to_string(),
            })
        })
    }

    fn shutdown(&self, instance_id: &str) -> ControlFuture<'_> {
        let _ = instance_id;
        Box::pin(async { unreachable!("restart tests do not shut down") })
    }
}

#[derive(Clone, Default)]
struct FakeSchedulerState {
    task: Option<TaskSnapshot>,
    run_error: Option<String>,
    runs: usize,
}

#[derive(Clone, Default)]
struct FakeScheduler {
    state: Arc<Mutex<FakeSchedulerState>>,
    run_action: Option<Arc<dyn Fn() + Send + Sync>>,
}

impl FakeScheduler {
    fn enabled() -> Self {
        Self {
            state: Arc::new(Mutex::new(FakeSchedulerState {
                task: Some(enabled_task()),
                run_error: None,
                runs: 0,
            })),
            run_action: None,
        }
    }

    fn missing() -> Self {
        Self::default()
    }

    fn disabled() -> Self {
        let mut task = enabled_task();
        task.enabled = false;
        Self {
            state: Arc::new(Mutex::new(FakeSchedulerState {
                task: Some(task),
                run_error: None,
                runs: 0,
            })),
            run_action: None,
        }
    }

    fn run_fails(message: &str) -> Self {
        let scheduler = Self::enabled();
        scheduler.state.lock().unwrap().run_error = Some(message.to_string());
        scheduler
    }

    fn with_run_action(mut self, action: impl Fn() + Send + Sync + 'static) -> Self {
        self.run_action = Some(Arc::new(action));
        self
    }

    fn runs(&self) -> usize {
        self.state.lock().unwrap().runs
    }
}

impl TaskSchedulerPort for FakeScheduler {
    fn register_or_update(&self) -> anyhow::Result<TaskSnapshot> {
        self.state
            .lock()
            .unwrap()
            .task
            .clone()
            .ok_or_else(|| anyhow::anyhow!("task is missing"))
    }

    fn remove(&self) -> anyhow::Result<()> {
        self.state.lock().unwrap().task = None;
        Ok(())
    }

    fn run(&self) -> anyhow::Result<()> {
        let mut state = self.state.lock().unwrap();
        state.runs += 1;
        if let Some(message) = &state.run_error {
            anyhow::bail!("{message}");
        }
        drop(state);
        if let Some(action) = &self.run_action {
            action();
        }
        Ok(())
    }

    fn query(&self) -> anyhow::Result<Option<TaskSnapshot>> {
        Ok(self.state.lock().unwrap().task.clone())
    }

    fn set_logon_trigger_enabled(&self, enabled: bool) -> anyhow::Result<TaskSnapshot> {
        let mut state = self.state.lock().unwrap();
        let task = state
            .task
            .as_mut()
            .ok_or_else(|| anyhow::anyhow!("task is missing"))?;
        task.trigger_enabled = enabled;
        Ok(task.clone())
    }
}

fn enabled_task() -> TaskSnapshot {
    TaskSnapshot {
        task_path: "\\GPT Remote Operations\\S-1-5-21-test\\Service Supervisor".to_string(),
        user_id: "Owner".to_string(),
        logon_type: 3,
        run_level: 0,
        enabled: true,
        hidden: true,
        start_when_available: true,
        multiple_instances: 2,
        disallow_start_if_on_batteries: false,
        stop_if_going_on_batteries: false,
        execution_time_limit: "PT0S".to_string(),
        restart_count: 3,
        restart_interval: "PT1M".to_string(),
        trigger_type: 9,
        trigger_delay: "PT10S".to_string(),
        trigger_enabled: true,
        action_path: "C:\\Program Files\\GPT Remote Operations\\supervisor.exe".to_string(),
        action_arguments: String::new(),
        action_working_directory: "C:\\Program Files\\GPT Remote Operations".to_string(),
    }
}

fn write_descriptor(path: &Path, instance_id: &str, token: &str) {
    let token = if token.len() >= 32 {
        token.to_string()
    } else {
        format!("{token:0<32}")
    };
    std::fs::write(
        path,
        serde_json::to_vec(&serde_json::json!({
            "protocolVersion": "1.0.0",
            "protocolMajor": 1,
            "instanceId": instance_id,
            "pid": 4242,
            "port": 43123,
            "token": token,
            "startedAt": "2026-11-27T10:20:30.000Z"
        }))
        .unwrap(),
    )
    .unwrap();
}

fn temp_descriptor() -> (TempDir, PathBuf) {
    let root = tempfile::tempdir().unwrap();
    let path = root.path().join("supervisor-session.json");
    (root, path)
}

#[tokio::test]
async fn task_start_failure_is_actionable_without_signaling_the_supervisor() {
    let (_root, descriptor) = temp_descriptor();
    let control = FakeControl::unavailable();
    let scheduler = FakeScheduler::run_fails("Task Scheduler is disabled by policy");
    let error = RecoveryCoordinator::new(&scheduler, &control, &descriptor)
        .with_poll_interval(Duration::from_millis(5))
        .run(RecoveryAction::Start)
        .await
        .expect_err("task failure must be returned");
    assert_eq!(error.kind(), RecoveryErrorKind::TaskStartFailed);
    assert!(control.restart_requests().is_empty());
    assert_eq!(scheduler.runs(), 1);
}

#[tokio::test]
async fn missing_or_disabled_tasks_fail_before_any_control_request() {
    for scheduler in [FakeScheduler::missing(), FakeScheduler::disabled()] {
        let (_root, descriptor) = temp_descriptor();
        let control = FakeControl::running(CURRENT_INSTANCE);
        let error = RecoveryCoordinator::new(&scheduler, &control, &descriptor)
            .run(RecoveryAction::Restart)
            .await
            .expect_err("unusable task must fail");
        assert!(matches!(
            error.kind(),
            RecoveryErrorKind::TaskMissing | RecoveryErrorKind::TaskDisabled
        ));
        assert!(control.restart_requests().is_empty());
    }
}

#[tokio::test]
async fn control_timeout_never_forces_or_restarts_a_hung_supervisor() {
    let (_root, descriptor) = temp_descriptor();
    let control = FakeControl::timed_out();
    let scheduler = FakeScheduler::enabled();

    let error = RecoveryCoordinator::new(&scheduler, &control, &descriptor)
        .run(RecoveryAction::Restart)
        .await
        .expect_err("hung control pipe must time out");

    assert_eq!(error.kind(), RecoveryErrorKind::ControlTimeout);
    assert_eq!(scheduler.runs(), 0);
}

#[tokio::test]
async fn start_is_idempotent_when_a_current_supervisor_answers() {
    let (_root, descriptor) = temp_descriptor();
    let control = FakeControl::running(CURRENT_INSTANCE);
    let scheduler = FakeScheduler::enabled();

    let outcome = RecoveryCoordinator::new(&scheduler, &control, &descriptor)
        .run(RecoveryAction::Start)
        .await
        .expect("start must be idempotent");

    assert_eq!(
        outcome,
        RecoveryOutcome::AlreadyRunning {
            instance_id: CURRENT_INSTANCE.to_string()
        }
    );
    assert_eq!(scheduler.runs(), 0);
}

#[tokio::test]
async fn controlled_restart_uses_current_control_identity_and_waits_for_replacement() {
    let (_root, descriptor) = temp_descriptor();
    write_descriptor(&descriptor, OLD_INSTANCE, "stale-token");
    let control = FakeControl::running_then_shutdown(CURRENT_INSTANCE);
    let scheduler = FakeScheduler::enabled().with_run_action({
        let control = control.clone();
        let descriptor = descriptor.clone();
        move || {
            control.mark_running(REPLACEMENT_INSTANCE);
            write_descriptor(&descriptor, REPLACEMENT_INSTANCE, "fresh-token");
        }
    });

    let outcome = RecoveryCoordinator::new(&scheduler, &control, &descriptor)
        .with_poll_interval(Duration::from_millis(5))
        .run(RecoveryAction::Restart)
        .await
        .expect("controlled restart");

    assert_eq!(
        outcome,
        RecoveryOutcome::Restarted {
            previous_instance_id: CURRENT_INSTANCE.to_string(),
            instance_id: REPLACEMENT_INSTANCE.to_string()
        }
    );
    assert_eq!(
        control.restart_requests(),
        vec![CURRENT_INSTANCE.to_string()]
    );
    assert_eq!(scheduler.runs(), 1);
}

#[tokio::test]
async fn start_runs_the_task_and_waits_for_a_fresh_descriptor() {
    let (_root, descriptor) = temp_descriptor();
    write_descriptor(&descriptor, OLD_INSTANCE, "stale-token");
    let control = FakeControl::unavailable();
    let scheduler = FakeScheduler::enabled();
    let runs = Arc::new(AtomicUsize::new(0));
    let scheduler = scheduler.with_run_action({
        let descriptor = descriptor.clone();
        let runs = runs.clone();
        move || {
            runs.fetch_add(1, Ordering::SeqCst);
            write_descriptor(&descriptor, REPLACEMENT_INSTANCE, "fresh-token");
        }
    });
    let outcome = RecoveryCoordinator::new(&scheduler, &control, &descriptor)
        .with_poll_interval(Duration::from_millis(5))
        .run(RecoveryAction::Start)
        .await
        .expect("start recovery");

    assert_eq!(
        outcome,
        RecoveryOutcome::Started {
            instance_id: REPLACEMENT_INSTANCE.to_string()
        }
    );
    assert_eq!(runs.load(Ordering::SeqCst), 1);
}
