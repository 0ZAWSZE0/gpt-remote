#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

use anyhow::{Context, Result, anyhow, bail};
use chrono::{SecondsFormat, Utc};
use serde::{Deserialize, Serialize};
use service_supervisor::control::{ControlClient, ControlStatus};
use service_supervisor::gateway_migration::{
    LegacyMigrationRequest, MigrationError, migrate_legacy_gateway_data,
    validate_legacy_gateway_data,
};
use service_supervisor::operations_contract::SessionDescriptor;
use service_supervisor::operations_package::{
    ActiveVersion, InstallManifest, MAX_METADATA_BYTES, PackageError, UpgradeBackupRequest,
    UpgradeRequest, activate_fresh_version, activate_installed_version, create_upgrade_backup,
    delete_operations_data, preflight_fresh_version, preflight_upgrade, read_active_version_state,
    restore_upgrade_backup, select_active_version, verify_desired_states_preserved,
    write_atomic_bytes,
};
use service_supervisor::security::{secure_directory, secure_file};
use service_supervisor::supervisor_recovery::{
    NamedPipeSupervisorControl, RecoveryAction, RecoveryCoordinator, RecoveryOutcome,
};
use service_supervisor::task_scheduler::{
    OPERATIONS_APP_TASK_NAME, TASK_NAME, TaskSchedulerPort, TaskSnapshot, TaskSpec,
    WindowsTaskScheduler,
};
use std::env;
use std::fmt;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;

const USAGE: &str = "usage: gpt-remote-operations-recovery <register|register-app|remove|remove-app|shutdown|start|restart|status|preflight-upgrade <request>|backup-upgrade <request>|activate-upgrade <request>|rollback-upgrade <request>|migrate-gateway-data <request>|delete-operations-data <request>|gptremote-recovery://verb>";
const UPGRADE_STATE_FILE: &str = "upgrade-state.json";
const RESULT_SCHEMA_VERSION: u32 = 1;

#[derive(Debug)]
enum Command {
    Register,
    RegisterApp,
    Remove,
    RemoveApp,
    Shutdown,
    Start,
    Restart,
    Status,
    PreflightUpgrade(PathBuf),
    BackupUpgrade(PathBuf),
    ActivateUpgrade(PathBuf),
    RollbackUpgrade(PathBuf),
    MigrateGatewayData(PathBuf),
    DeleteOperationsData(PathBuf),
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct RecoveryStatusFile {
    action: String,
    state: String,
    code: String,
    message: String,
    instance_id: Option<String>,
    previous_instance_id: Option<String>,
    updated_at: String,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct InstallerRequest {
    install_root: PathBuf,
    data_root: PathBuf,
    new_version_root: PathBuf,
    new_manifest_path: PathBuf,
    backup_root: PathBuf,
    result_path: PathBuf,
    #[serde(default)]
    migration_source: Option<PathBuf>,
    #[serde(default)]
    migration_confirmed: bool,
}

impl InstallerRequest {
    fn package_request(&self) -> UpgradeRequest {
        UpgradeRequest {
            install_root: self.install_root.clone(),
            data_root: self.data_root.clone(),
            new_version_root: self.new_version_root.clone(),
            new_manifest_path: self.new_manifest_path.clone(),
        }
    }

    fn backup_request(&self, logon_trigger_enabled: bool) -> UpgradeBackupRequest {
        UpgradeBackupRequest {
            install_root: self.install_root.clone(),
            data_root: self.data_root.clone(),
            backup_root: self.backup_root.clone(),
            new_version: self
                .new_version_root
                .file_name()
                .and_then(|value| value.to_str())
                .unwrap_or_default()
                .to_string(),
            logon_trigger_enabled,
        }
    }

    fn runtime_dir(&self) -> Result<PathBuf> {
        Ok(env::var_os("GPT_REMOTE_OPERATIONS_RUNTIME_DIR")
            .map(PathBuf::from)
            .unwrap_or_else(|| self.data_root.join("run")))
    }

    fn upgrade_state_path(&self) -> PathBuf {
        self.data_root.join(UPGRADE_STATE_FILE)
    }
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct MigrationCommandRequest {
    source_dir: PathBuf,
    data_root: PathBuf,
    confirmed: bool,
    expected_migration_hashes: Vec<String>,
    #[serde(default)]
    manifest_path: Option<PathBuf>,
    result_path: PathBuf,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct DeleteDataCommandRequest {
    data_root: PathBuf,
    install_root: PathBuf,
    confirmed: bool,
    result_path: PathBuf,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct UpgradeState {
    schema_version: u32,
    previous_active: ActiveVersion,
    new_version: String,
    new_version_root: String,
    new_manifest_path: String,
    backup_path: String,
    logon_trigger_enabled: bool,
    phase: String,
    updated_at: String,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct CommandResultFile {
    schema_version: u32,
    action: String,
    state: String,
    code: String,
    message: String,
    remediation: String,
    previous_version: Option<String>,
    new_version: Option<String>,
    instance_id: Option<String>,
    backup_path: Option<String>,
    updated_at: String,
}

#[derive(Clone, Debug, Eq, PartialEq)]
struct HelperError {
    code: String,
    message: String,
    remediation: String,
}

impl HelperError {
    fn new(
        code: impl Into<String>,
        message: impl Into<String>,
        remediation: impl Into<String>,
    ) -> Self {
        Self {
            code: code.into(),
            message: message.into(),
            remediation: remediation.into(),
        }
    }

    fn package(error: PackageError) -> Self {
        Self::new(error.code.as_str(), error.message, error.remediation)
    }

    fn migration(error: MigrationError) -> Self {
        Self::new(error.code.as_str(), error.message, error.remediation)
    }

    fn task(error: impl fmt::Display) -> Self {
        Self::new(
            "task_not_runnable",
            format!("The current-user Service Supervisor task could not be used: {error:#}"),
            "Repair or re-register the current-user task, then rerun the installer; no process was force-stopped.",
        )
    }

    fn startup(error: impl fmt::Display) -> Self {
        Self::new(
            "startup_failed",
            format!("The upgraded Service Supervisor did not become available: {error:#}"),
            "The installer will attempt the documented rollback. If rollback is unavailable, use the recovery status remediation.",
        )
    }
}

impl fmt::Display for HelperError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            formatter,
            "{}: {}. {}",
            self.code, self.message, self.remediation
        )
    }
}

impl std::error::Error for HelperError {}

fn main() -> std::process::ExitCode {
    let action = requested_action();
    match run() {
        Ok(()) => std::process::ExitCode::SUCCESS,
        Err(error) => {
            let _ = write_status(
                action,
                "failed",
                "recovery_failed",
                &format!("{error:#}"),
                None,
                None,
            );
            eprintln!("{error:#}");
            std::process::ExitCode::FAILURE
        }
    }
}

fn requested_action() -> &'static str {
    let Some(argument) = env::args().nth(1) else {
        return "recovery";
    };
    if let Some(uri_verb) = argument.strip_prefix("gptremote-recovery://") {
        return match uri_verb {
            "start" | "start/" => "start",
            "restart" | "restart/" => "restart",
            _ => "recovery",
        };
    }
    match argument.as_str() {
        "register" => "register",
        "register-app" => "register_app",
        "remove" => "remove",
        "remove-app" => "remove_app",
        "shutdown" => "shutdown",
        "start" => "start",
        "restart" => "restart",
        "status" => "status",
        "preflight-upgrade" => "preflight_upgrade",
        "backup-upgrade" => "backup_upgrade",
        "activate-upgrade" => "activate_upgrade",
        "rollback-upgrade" => "rollback_upgrade",
        "migrate-gateway-data" => "migrate_gateway_data",
        "delete-operations-data" => "delete_operations_data",
        _ => "recovery",
    }
}

fn run() -> Result<()> {
    let command = parse_command()?;
    match command {
        Command::Register => register_supervisor(),
        Command::RegisterApp => register_operations_app(),
        Command::Remove => remove_supervisor(),
        Command::RemoveApp => remove_operations_app(),
        Command::Shutdown => shutdown_command(),
        Command::Status => status_command(),
        command @ (Command::Start | Command::Restart) => recovery_command(command),
        Command::PreflightUpgrade(request) => preflight_upgrade_command(&request),
        Command::BackupUpgrade(request) => backup_upgrade_command(&request),
        Command::ActivateUpgrade(request) => activate_upgrade_command(&request),
        Command::RollbackUpgrade(request) => rollback_upgrade_command(&request),
        Command::MigrateGatewayData(request) => migrate_gateway_data_command(&request),
        Command::DeleteOperationsData(request) => delete_operations_data_command(&request),
    }
}

fn register_supervisor() -> Result<()> {
    WindowsTaskScheduler::new(production_supervisor_spec()?).register_or_update()?;
    write_status(
        "register",
        "succeeded",
        "task_registered",
        "The current-user Service Supervisor login task is registered.",
        None,
        None,
    )
}

fn register_operations_app() -> Result<()> {
    WindowsTaskScheduler::new(production_operations_app_spec()?).register_or_update()?;
    write_status(
        "register_app",
        "succeeded",
        "app_task_registered",
        "The current-user Operations App task is registered.",
        None,
        None,
    )
}

fn remove_supervisor() -> Result<()> {
    WindowsTaskScheduler::new(production_supervisor_spec()?).remove()?;
    write_status(
        "remove",
        "succeeded",
        "task_removed",
        "The current-user Service Supervisor login task was removed.",
        None,
        None,
    )
}

fn remove_operations_app() -> Result<()> {
    WindowsTaskScheduler::new(production_operations_app_spec()?).remove()?;
    write_status(
        "remove_app",
        "succeeded",
        "app_task_removed",
        "The current-user Operations App task is registered.",
        None,
        None,
    )
}

fn shutdown_command() -> Result<()> {
    let runtime_dir = runtime_dir()?;
    let timeout = env_duration(
        "GPT_REMOTE_RECOVERY_SHUTDOWN_TIMEOUT_MS",
        Duration::from_secs(15),
    )?;
    let (code, instance_id) =
        shutdown_supervisor_at(&runtime_dir, timeout, Duration::from_millis(100))?;
    write_status(
        "shutdown",
        "succeeded",
        code,
        if code == "not_running" {
            "No Service Supervisor was running."
        } else {
            "The Service Supervisor and its managed process tree shut down gracefully."
        },
        instance_id,
        None,
    )
}

fn status_command() -> Result<()> {
    let task = WindowsTaskScheduler::new(production_supervisor_spec()?).query()?;
    let app_task = production_operations_app_spec()
        .ok()
        .and_then(|spec| WindowsTaskScheduler::new(spec).query().ok())
        .flatten();
    let control = control_status();
    let instance_id = control
        .as_ref()
        .and_then(|value| value.ok.then(|| value.instance_id.clone()));
    let message = format!(
        "Supervisor task registered: {}; Operations App task registered: {}; Supervisor control: {}.",
        task.is_some(),
        app_task.is_some(),
        control
            .as_ref()
            .map(|value| value.code.as_str())
            .unwrap_or("unavailable")
    );
    write_status("status", "succeeded", "status", &message, instance_id, None)
}

fn recovery_command(command: Command) -> Result<()> {
    let action = if matches!(command, Command::Start) {
        RecoveryAction::Start
    } else {
        RecoveryAction::Restart
    };
    let scheduler = WindowsTaskScheduler::new(production_supervisor_spec()?);
    let control = NamedPipeSupervisorControl::for_runtime(&runtime_dir()?)?;
    let coordinator = RecoveryCoordinator::new(&scheduler, &control, descriptor_path()?)
        .with_timeouts(
            env_duration("GPT_REMOTE_RECOVERY_TIMEOUT_MS", Duration::from_secs(30))?,
            env_duration(
                "GPT_REMOTE_RECOVERY_SHUTDOWN_TIMEOUT_MS",
                Duration::from_secs(15),
            )?,
        );
    let outcome = block_on(coordinator.run(action))?;
    let (code, instance_id, previous_instance_id) = outcome_fields(&outcome);
    write_status(
        match action {
            RecoveryAction::Start => "start",
            RecoveryAction::Restart => "restart",
        },
        "succeeded",
        code,
        "The Service Supervisor recovery action completed.",
        instance_id,
        previous_instance_id,
    )
}

fn preflight_upgrade_command(request_path: &Path) -> Result<()> {
    let request = read_request::<InstallerRequest>(request_path)?;
    let action = "preflight_upgrade";
    let result = (|| -> Result<CommandResultFile, HelperError> {
        let active = optional_active_version(&request.install_root)?;
        let manifest = read_manifest(&request.new_manifest_path)?;
        if let Some(active) = &active {
            let report =
                preflight_upgrade(&request.package_request()).map_err(HelperError::package)?;
            let old_root = request.install_root.join(&active.path);
            let old_task = query_task(&old_root, supervisor_task_name())?.ok_or_else(|| {
                HelperError::new(
                    "task_missing",
                    "The current-user Service Supervisor login task is not registered.",
                    "Repair or reinstall the active suite so its login task exists, then retry the upgrade.",
                )
            })?;
            if !old_task.enabled {
                return Err(HelperError::new(
                    "task_not_runnable",
                    "The current-user Service Supervisor login task is disabled.",
                    "Enable the task in Task Scheduler or reinstall the active suite, then retry.",
                ));
            }
            if !paths_equal(
                &old_task.action_path,
                &old_root.join("gpt-remote-service-supervisor.exe"),
            ) {
                return Err(HelperError::new(
                    "task_not_runnable",
                    "The login task does not point to the active immutable suite version.",
                    "Run the fixed recovery helper status command and repair the task before upgrading.",
                ));
            }
            if let Some(source) = &request.migration_source {
                if !request.migration_confirmed {
                    return Err(HelperError::new(
                        "migration_confirmation_required",
                        "Legacy Gateway data migration was selected without explicit confirmation.",
                        "Confirm that the source will be copied read-only, or choose to start with new data.",
                    ));
                }
                validate_legacy_gateway_data(&LegacyMigrationRequest {
                    source_dir: source.clone(),
                    data_root: request.data_root.clone(),
                    confirmed: true,
                    expected_migration_hashes: manifest
                        .gateway_migrations
                        .iter()
                        .map(|migration| migration.sha256.clone())
                        .collect(),
                })
                .map_err(HelperError::migration)?;
            }
            Ok(command_success(
                action,
                "validated",
                "preflight_passed",
                "Upgrade compatibility and recovery prerequisites passed.",
                Some(active.version.clone()),
                Some(report.new_version),
                None,
                None,
                "",
            ))
        } else {
            let manifest = preflight_fresh_version(&request.package_request())
                .map_err(HelperError::package)?;
            Ok(command_success(
                action,
                "validated",
                "preflight_passed",
                "Fresh-install package and migration prerequisites passed.",
                None,
                Some(manifest.version),
                None,
                None,
                "",
            ))
        }
    })();
    write_installer_result(&request, action, result)
}

fn backup_upgrade_command(request_path: &Path) -> Result<()> {
    let request = read_request::<InstallerRequest>(request_path)?;
    let action = "backup_upgrade";
    let result = (|| -> Result<CommandResultFile, HelperError> {
        let previous =
            read_active_version_state(&request.install_root).map_err(HelperError::package)?;
        let old_root = request.install_root.join(&previous.path);
        let old_task = query_task(&old_root, supervisor_task_name())?.ok_or_else(|| {
            HelperError::new(
                "task_missing",
                "The current-user Service Supervisor login task disappeared before backup.",
                "Do not replace files. Repair the task and restart the installer.",
            )
        })?;
        if !old_task.enabled {
            return Err(HelperError::new(
                "task_not_runnable",
                "The current-user Service Supervisor login task is disabled.",
                "Enable the task, restart the older suite, and rerun the installer.",
            ));
        }
        let backup = create_upgrade_backup(&request.backup_request(old_task.trigger_enabled))
            .map_err(HelperError::package)?;
        let backup_path = backup.path.to_string_lossy().into_owned();
        let new_version = request
            .new_version_root
            .file_name()
            .and_then(|value| value.to_str())
            .unwrap_or_default()
            .to_string();
        write_upgrade_state(
            &request,
            UpgradeState {
                schema_version: 1,
                previous_active: previous.clone(),
                new_version: new_version.clone(),
                new_version_root: request.new_version_root.to_string_lossy().into_owned(),
                new_manifest_path: request.new_manifest_path.to_string_lossy().into_owned(),
                backup_path: backup_path.clone(),
                logon_trigger_enabled: old_task.trigger_enabled,
                phase: "backup_complete".to_string(),
                updated_at: now(),
            },
        )
        .map_err(|error| {
            HelperError::new(
                "backup_failed",
                format!("The upgrade transaction state could not be written: {error:#}"),
                "Do not replace files. Verify data-directory permissions and retry the installer.",
            )
        })?;
        Ok(command_success(
            action,
            "succeeded",
            "backup_complete",
            "The pre-upgrade database and identity backup completed; the old suite remains active and stopped.",
            Some(previous.version),
            Some(new_version),
            None,
            Some(backup_path),
            "",
        ))
    })();
    write_installer_result(&request, action, result)
}

fn activate_upgrade_command(request_path: &Path) -> Result<()> {
    let request = read_request::<InstallerRequest>(request_path)?;
    let action = "activate_upgrade";
    let active_before = optional_active_version(&request.install_root).map_err(|error| {
        HelperError::new(
            "activation_failed",
            format!("The active version pointer could not be read: {error:#}"),
            "Run the fixed recovery helper status command and repair the active suite.",
        )
    })?;
    let upgrade_state = if active_before.is_some() {
        Some(read_upgrade_state(&request).map_err(|error| {
            HelperError::new(
                "backup_failed",
                format!("The upgrade backup state is missing or invalid: {error:#}"),
                "Do not activate the new suite. Rerun the installer from preflight; the old version directory is still intact.",
            )
        })?)
    } else {
        None
    };
    let result = (|| -> Result<CommandResultFile, HelperError> {
        validate_installer_transaction_state(&request, upgrade_state.as_ref())?;
        let activation = if upgrade_state.is_some() {
            activate_installed_version(&request.package_request()).map_err(HelperError::package)
        } else {
            activate_fresh_version(&request.package_request()).map_err(HelperError::package)
        };
        let active = match activation {
            Ok(active) => active,
            Err(error) => {
                if let Some(state) = &upgrade_state {
                    return recovered_failure(
                        &request,
                        state,
                        action,
                        "activation_failed",
                        &format!("{error:#}"),
                    );
                }
                return Err(error);
            }
        };
        let trigger_enabled = upgrade_state
            .as_ref()
            .map(|state| state.logon_trigger_enabled)
            .unwrap_or(true);
        if let Err(error) = register_version_tasks(&request.new_version_root, trigger_enabled) {
            if let Some(state) = &upgrade_state {
                return recovered_failure(
                    &request,
                    state,
                    action,
                    "activation_failed",
                    &format!(
                        "Task registration failed after the active pointer changed: {error:#}"
                    ),
                );
            }
            return Err(error);
        }
        let instance_id = if let Some(state) = &upgrade_state {
            match start_registered_supervisor(&request.new_version_root, &request) {
                Ok(instance_id) => Some(instance_id),
                Err(error) => {
                    return recovered_failure(
                        &request,
                        state,
                        action,
                        "startup_failed",
                        &format!("{error:#}"),
                    );
                }
            }
        } else {
            None
        };
        if let Some(state) = &upgrade_state {
            if let Err(error) =
                verify_desired_states_preserved(Path::new(&state.backup_path), &request.data_root)
            {
                return recovered_failure(
                    &request,
                    state,
                    action,
                    "startup_failed",
                    &format!("Desired State verification failed: {error:#}"),
                );
            }
            update_upgrade_phase(&request, state, "activated").map_err(HelperError::package)?;
        }
        let message = if upgrade_state.is_some() {
            "The new suite is active, the fixed task points to it, and Desired State was restored."
        } else {
            "The fresh suite is active and its login tasks are registered for the next login."
        };
        Ok(command_success(
            action,
            "succeeded",
            "activation_complete",
            message,
            upgrade_state
                .as_ref()
                .map(|state| state.previous_active.version.clone()),
            Some(active.version),
            instance_id,
            upgrade_state
                .as_ref()
                .map(|state| state.backup_path.clone()),
            "",
        ))
    })();
    write_installer_result(&request, action, result)
}

fn rollback_upgrade_command(request_path: &Path) -> Result<()> {
    let request = read_request::<InstallerRequest>(request_path)?;
    let action = "rollback_upgrade";
    let result = (|| -> Result<CommandResultFile, HelperError> {
        let state = read_upgrade_state(&request).map_err(|error| {
            HelperError::new(
                "rollback_failed",
                format!("The upgrade backup state is missing or invalid: {error:#}"),
                "Do not force-kill any process. Locate backup-manifest.json manually and keep both version directories.",
            )
        })?;
        rollback_to_previous(&request, &state).map_err(|error| {
            HelperError::new(
                "rollback_failed",
                format!("The previous suite could not be restored: {error}"),
                "Do not force-kill any process. Keep both versions and the backup, inspect supervisor-recovery-status.json and upgrade-state.json, then follow the documented manual recovery steps.",
            )
        })?;
        Ok(command_success(
            action,
            "succeeded",
            "rollback_complete",
            "The previous suite version is active again with the pre-upgrade data and Desired State.",
            Some(state.previous_active.version.clone()),
            Some(state.new_version.clone()),
            None,
            Some(state.backup_path.clone()),
            "",
        ))
    })();
    write_installer_result(&request, action, result)
}

fn migrated_result(action: &str, destination: &str, already_migrated: bool) -> CommandResultFile {
    command_success(
        action,
        "succeeded",
        if already_migrated {
            "migration_already_complete"
        } else {
            "migration_complete"
        },
        "Legacy Gateway data was migrated with SQLite backup; the source files remain unchanged.",
        None,
        None,
        None,
        Some(destination.to_string()),
        "",
    )
}

fn migrate_gateway_data_command(request_path: &Path) -> Result<()> {
    let request = read_request::<MigrationCommandRequest>(request_path)?;
    let action = "migrate_gateway_data";
    let expected_migration_hashes = if request.expected_migration_hashes.is_empty() {
        let manifest_path = request.manifest_path.as_ref().ok_or_else(|| {
            anyhow!("Gateway migration request has no packaged manifest for compatibility hashes")
        })?;
        read_manifest(manifest_path)?
            .gateway_migrations
            .into_iter()
            .map(|migration| migration.sha256)
            .collect()
    } else {
        request.expected_migration_hashes.clone()
    };
    let result = match migrate_legacy_gateway_data(&LegacyMigrationRequest {
        source_dir: request.source_dir.clone(),
        data_root: request.data_root.clone(),
        confirmed: request.confirmed,
        expected_migration_hashes,
    }) {
        Ok(report) => Ok(migrated_result(
            action,
            &report.destination.to_string_lossy(),
            report.already_migrated,
        )),
        Err(error) => Err(HelperError::migration(error)),
    };
    write_result(&request.result_path, action, result, None, None, None)
}

fn delete_operations_data_command(request_path: &Path) -> Result<()> {
    let request = read_request::<DeleteDataCommandRequest>(request_path)?;
    let action = "delete_operations_data";
    let result = match data_root() {
        Ok(fixed_data_root)
            if paths_equal(&request.data_root.to_string_lossy(), &fixed_data_root) =>
        {
            match delete_operations_data(
                &request.data_root,
                &request.install_root,
                request.confirmed,
            ) {
                Ok(()) => Ok(command_success(
                    action,
                    "succeeded",
                    "operations_data_deleted",
                    "The explicitly confirmed GPT Remote Operations data root was deleted.",
                    None,
                    None,
                    None,
                    None,
                    "",
                )),
                Err(error) => Err(HelperError::package(error)),
            }
        }
        Ok(_) => Err(HelperError::new(
            "operations_data_target_invalid",
            "The explicit deletion target is not the fixed per-user Operations data root.",
            "No files were deleted. Use the uninstaller data-choice option without editing its request.",
        )),
        Err(error) => Err(HelperError::new(
            "operations_data_target_invalid",
            format!("The fixed per-user Operations data root could not be resolved: {error:#}"),
            "No files were deleted. Repair LOCALAPPDATA and retry the uninstaller.",
        )),
    };
    write_result(&request.result_path, action, result, None, None, None)
}

fn recovered_failure(
    request: &InstallerRequest,
    state: &UpgradeState,
    action: &str,
    original_code: &str,
    original_message: &str,
) -> Result<CommandResultFile, HelperError> {
    match rollback_to_previous(request, state) {
        Ok(()) => Ok(CommandResultFile {
            schema_version: RESULT_SCHEMA_VERSION,
            action: action.to_string(),
            state: "recovered".to_string(),
            code: format!("{original_code}_rolled_back"),
            message: format!("{original_message} The previous suite was gracefully restored with its pre-upgrade data."),
            remediation: "No process was force-stopped. Resolve the reported upgrade failure before retrying.".to_string(),
            previous_version: Some(state.previous_active.version.clone()),
            new_version: Some(state.new_version.clone()),
            instance_id: None,
            backup_path: Some(state.backup_path.clone()),
            updated_at: now(),
        }),
        Err(error) => Err(HelperError::new(
            "rollback_failed",
            format!("{original_message} Rollback also failed: {error}. The stack may be unavailable, but no process was force-stopped."),
            "Keep both version directories and the backup, inspect supervisor-recovery-status.json and upgrade-state.json, then follow the documented manual recovery steps.",
        )),
    }
}

fn rollback_to_previous(
    request: &InstallerRequest,
    state: &UpgradeState,
) -> Result<(), HelperError> {
    update_upgrade_phase(request, state, "rolling_back").map_err(HelperError::package)?;
    let runtime_dir = request.runtime_dir().map_err(|error| {
        HelperError::new(
            "rollback_failed",
            format!("The Supervisor runtime directory is unavailable: {error:#}"),
            "Do not force-kill any process. Repair LOCALAPPDATA and use the documented recovery status.",
        )
    })?;
    shutdown_supervisor_at(
        &runtime_dir,
        env_duration("GPT_REMOTE_RECOVERY_SHUTDOWN_TIMEOUT_MS", Duration::from_secs(15)).map_err(|error| {
            HelperError::new(
                "rollback_failed",
                format!("The rollback shutdown timeout is invalid: {error:#}"),
                "Do not force-kill any process. Repair the installer environment and retry.",
            )
        })?,
        Duration::from_millis(100),
    )
    .map_err(|error| {
        HelperError::new(
            "rollback_failed",
            format!("The new Supervisor could not be gracefully stopped: {error:#}"),
            "Do not force-kill any process. Keep both versions and the backup; inspect the fixed recovery status for manual remediation.",
        )
    })?;
    restore_upgrade_backup(Path::new(&state.backup_path), &request.data_root)
        .map_err(HelperError::package)?;
    select_active_version(&request.install_root, &state.previous_active)
        .map_err(HelperError::package)?;
    let old_root = request.install_root.join(&state.previous_active.path);
    register_version_tasks(&old_root, state.logon_trigger_enabled)?;
    start_registered_supervisor(&old_root, request)?;
    verify_desired_states_preserved(Path::new(&state.backup_path), &request.data_root)
        .map_err(HelperError::package)?;
    update_upgrade_phase(request, state, "rolled_back").map_err(HelperError::package)?;
    Ok(())
}

fn validate_installer_transaction_state(
    request: &InstallerRequest,
    state: Option<&UpgradeState>,
) -> Result<(), HelperError> {
    let Some(state) = state else {
        return Ok(());
    };
    if state.schema_version != 1
        || state.new_version_root != request.new_version_root.to_string_lossy()
        || state.new_manifest_path != request.new_manifest_path.to_string_lossy()
    {
        return Err(HelperError::new(
            "backup_failed",
            "The persisted upgrade transaction does not match this installer request.",
            "Rerun the installer from the beginning. No files were activated by this failed activation attempt.",
        ));
    }
    if !Path::new(&state.backup_path)
        .join("backup-manifest.json")
        .is_file()
    {
        return Err(HelperError::new(
            "backup_failed",
            "The pre-upgrade backup manifest is missing.",
            "Do not activate the new suite. Restore the documented backup or rerun preflight and backup.",
        ));
    }
    Ok(())
}

fn register_version_tasks(
    version_root: &Path,
    logon_trigger_enabled: bool,
) -> Result<(), HelperError> {
    let supervisor = TaskSpec::new(
        supervisor_task_name(),
        version_root.join("gpt-remote-service-supervisor.exe"),
        version_root.to_path_buf(),
    )
    .with_logon_trigger_enabled(logon_trigger_enabled);
    let snapshot = WindowsTaskScheduler::new(supervisor)
        .register_or_update()
        .map_err(HelperError::task)?;
    if !paths_equal(
        &snapshot.action_path,
        &version_root.join("gpt-remote-service-supervisor.exe"),
    ) {
        return Err(HelperError::new(
            "task_not_runnable",
            "Task Scheduler registered an unexpected Service Supervisor action path.",
            "Do not continue. Keep both versions and repair the fixed current-user task.",
        ));
    }
    let app = TaskSpec::new(
        operations_app_task_name(),
        version_root.join("gpt_remote_operations.exe"),
        version_root.to_path_buf(),
    )
    .with_logon_trigger_enabled(false);
    WindowsTaskScheduler::new(app)
        .register_or_update()
        .map_err(HelperError::task)?;
    Ok(())
}

fn start_registered_supervisor(
    version_root: &Path,
    request: &InstallerRequest,
) -> Result<String, HelperError> {
    let spec = TaskSpec::new(
        supervisor_task_name(),
        version_root.join("gpt-remote-service-supervisor.exe"),
        version_root.to_path_buf(),
    );
    let scheduler = WindowsTaskScheduler::new(spec);
    let runtime_dir = request.runtime_dir().map_err(|error| {
        HelperError::startup(format!("runtime directory unavailable: {error:#}"))
    })?;
    let descriptor_path = runtime_dir.join("supervisor-session.json");
    let control = NamedPipeSupervisorControl::for_runtime(&runtime_dir)
        .map_err(|error| HelperError::startup(format!("control pipe unavailable: {error:#}")))?;
    let coordinator = RecoveryCoordinator::new(&scheduler, &control, &descriptor_path)
        .with_timeouts(
            env_duration(
                "GPT_REMOTE_UPGRADE_START_TIMEOUT_MS",
                Duration::from_secs(60),
            )
            .map_err(HelperError::startup)?,
            env_duration(
                "GPT_REMOTE_RECOVERY_SHUTDOWN_TIMEOUT_MS",
                Duration::from_secs(15),
            )
            .map_err(HelperError::startup)?,
        );
    let outcome = block_on(coordinator.run(RecoveryAction::Start)).map_err(HelperError::startup)?;
    let instance_id = match outcome {
        RecoveryOutcome::AlreadyRunning { instance_id }
        | RecoveryOutcome::Started { instance_id }
        | RecoveryOutcome::Restarted { instance_id, .. } => instance_id,
    };
    wait_for_desired_state_observations(&descriptor_path).map_err(HelperError::startup)?;
    Ok(instance_id)
}

fn wait_for_desired_state_observations(descriptor_path: &Path) -> Result<(), HelperError> {
    let descriptor = read_descriptor(descriptor_path)?;
    let timeout = env_duration(
        "GPT_REMOTE_UPGRADE_HEALTH_TIMEOUT_MS",
        Duration::from_secs(75),
    )
    .map_err(HelperError::startup)?;
    block_on(async {
        let client = reqwest::Client::new();
        let deadline = tokio::time::Instant::now() + timeout;
        loop {
            let response = client
                .get(format!("http://127.0.0.1:{}/v1/services", descriptor.port))
                .bearer_auth(&descriptor.token)
                .header("x-operations-protocol-major", "1")
                .timeout(Duration::from_secs(2))
                .send()
                .await;
            if let Ok(response) = response
                && response.status().is_success()
                && let Ok(value) = response.json::<serde_json::Value>().await
                && observations_are_restored(&value)
            {
                return Ok(());
            }
            if tokio::time::Instant::now() >= deadline {
                return Err(HelperError::new(
                    "startup_failed",
                    "The Service Tree did not return observations for the restored Desired State within 75 seconds.",
                    "The installer will attempt rollback; no process is force-stopped.",
                ));
            }
            tokio::time::sleep(Duration::from_millis(250)).await;
        }
    })
}

fn observations_are_restored(value: &serde_json::Value) -> bool {
    let Some(services) = value["services"].as_array() else {
        return false;
    };
    let (mut found_gateway, mut found_host) = (false, false);
    for service in services {
        let restored = match service["desiredState"].as_str() {
            Some("running") => matches!(
                service["lifecycleState"].as_str(),
                Some("running" | "failed")
            ),
            Some("stopped") => service["lifecycleState"].as_str() == Some("stopped"),
            _ => false,
        };
        match service["serviceId"].as_str() {
            Some("gateway") => found_gateway = restored,
            Some("host-agent") => found_host = restored,
            _ => {}
        }
    }
    found_gateway && found_host
}

fn query_task(version_root: &Path, task_name: String) -> Result<Option<TaskSnapshot>, HelperError> {
    let spec = TaskSpec::new(
        task_name,
        version_root.join("gpt-remote-service-supervisor.exe"),
        version_root.to_path_buf(),
    );
    WindowsTaskScheduler::new(spec)
        .query()
        .map_err(HelperError::task)
}

fn optional_active_version(install_root: &Path) -> Result<Option<ActiveVersion>, HelperError> {
    if !install_root.join("active-version.json").is_file() {
        return Ok(None);
    }
    read_active_version_state(install_root)
        .map(Some)
        .map_err(HelperError::package)
}

fn read_manifest(path: &Path) -> Result<InstallManifest, HelperError> {
    let metadata = fs::metadata(path).map_err(|error| {
        HelperError::new(
            "package_manifest_invalid",
            format!("The installer manifest could not be read: {error}"),
            "Rebuild or download the installer again and verify its SHA-256.",
        )
    })?;
    if !metadata.is_file() || metadata.len() == 0 || metadata.len() > MAX_METADATA_BYTES {
        return Err(HelperError::new(
            "package_manifest_invalid",
            "The installer manifest must be a bounded regular file.",
            "Rebuild or download the installer again and verify its SHA-256.",
        ));
    }
    let bytes = fs::read(path).map_err(|error| {
        HelperError::new(
            "package_manifest_invalid",
            format!("The installer manifest could not be read: {error}"),
            "Rebuild or download the installer again and verify its SHA-256.",
        )
    })?;
    serde_json::from_slice(&bytes).map_err(|error| {
        HelperError::new(
            "package_manifest_invalid",
            format!("The installer manifest is invalid: {error}"),
            "Rebuild or download the installer again and verify its SHA-256.",
        )
    })
}

fn read_upgrade_state(request: &InstallerRequest) -> Result<UpgradeState> {
    let path = request.upgrade_state_path();
    let bytes = fs::read(&path).with_context(|| format!("read {}", path.display()))?;
    serde_json::from_slice(&bytes).with_context(|| format!("parse {}", path.display()))
}

fn write_upgrade_state(request: &InstallerRequest, state: UpgradeState) -> Result<()> {
    let path = request.upgrade_state_path();
    let parent = path.parent().context("upgrade state path has no parent")?;
    fs::create_dir_all(parent)?;
    secure_directory(parent)?;
    write_atomic_bytes(&path, &serde_json::to_vec_pretty(&state)?)?;
    secure_file(&path)?;
    Ok(())
}

fn update_upgrade_phase(
    request: &InstallerRequest,
    state: &UpgradeState,
    phase: &str,
) -> Result<(), PackageError> {
    let mut next = state.clone();
    next.phase = phase.to_string();
    next.updated_at = now();
    write_upgrade_state(request, next).map_err(|error| PackageError {
        code: service_supervisor::operations_package::PackageErrorCode::PackageManifestInvalid,
        message: format!("The upgrade transaction phase could not be persisted: {error:#}"),
        remediation: "Do not delete either version or the backup; repair data-directory permissions and retry recovery.".to_string(),
    })
}

fn write_installer_result(
    request: &InstallerRequest,
    action: &str,
    result: Result<CommandResultFile, HelperError>,
) -> Result<()> {
    write_result(&request.result_path, action, result, None, None, None)
}

fn write_result(
    result_path: &Path,
    action: &str,
    result: Result<CommandResultFile, HelperError>,
    previous_version: Option<String>,
    new_version: Option<String>,
    backup_path: Option<String>,
) -> Result<()> {
    let result = match result {
        Ok(value) => value,
        Err(error) => CommandResultFile {
            schema_version: RESULT_SCHEMA_VERSION,
            action: action.to_string(),
            state: "failed".to_string(),
            code: error.code,
            message: error.message,
            remediation: error.remediation,
            previous_version,
            new_version,
            instance_id: None,
            backup_path,
            updated_at: now(),
        },
    };
    let is_failure = result.state == "failed" || result.state == "recovered";
    let message = if is_failure {
        Some(format!(
            "{}: {}. {}",
            result.code, result.message, result.remediation
        ))
    } else {
        None
    };
    write_result_bundle(result_path, Ok(result))?;
    if let Some(message) = message {
        bail!("{message}");
    }
    Ok(())
}

fn write_result_bundle(
    result_path: &Path,
    result: Result<CommandResultFile, HelperError>,
) -> Result<()> {
    let result = match result {
        Ok(value) => value,
        Err(error) => CommandResultFile {
            schema_version: RESULT_SCHEMA_VERSION,
            action: "recovery".to_string(),
            state: "failed".to_string(),
            code: error.code,
            message: error.message,
            remediation: error.remediation,
            previous_version: None,
            new_version: None,
            instance_id: None,
            backup_path: None,
            updated_at: now(),
        },
    };
    let parent = result_path.parent().context("result path has no parent")?;
    fs::create_dir_all(parent)?;
    fs::write(result_path, serde_json::to_vec_pretty(&result)?)?;
    let text = format!(
        "code: {}\nstate: {}\nmessage: {}\nremediation: {}\n",
        result.code, result.state, result.message, result.remediation
    );
    fs::write(result_path.with_extension("txt"), text)?;
    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn command_success(
    action: &str,
    state: &str,
    code: &str,
    message: &str,
    previous_version: Option<String>,
    new_version: Option<String>,
    instance_id: Option<String>,
    backup_path: Option<String>,
    remediation: &str,
) -> CommandResultFile {
    CommandResultFile {
        schema_version: RESULT_SCHEMA_VERSION,
        action: action.to_string(),
        state: state.to_string(),
        code: code.to_string(),
        message: message.to_string(),
        remediation: remediation.to_string(),
        previous_version,
        new_version,
        instance_id,
        backup_path,
        updated_at: now(),
    }
}

fn shutdown_supervisor_at(
    runtime_dir: &Path,
    timeout: Duration,
    poll_interval: Duration,
) -> Result<(&'static str, Option<String>)> {
    let descriptor_path = runtime_dir.join("supervisor-session.json");
    let pipe_name = service_supervisor::control::control_pipe_name_for_runtime(runtime_dir)?;
    let client = match ControlClient::new(pipe_name) {
        Ok(client) => client,
        Err(_) if !descriptor_path.exists() => return Ok(("not_running", None)),
        Err(error) => bail!(
            "Supervisor descriptor exists but the fixed control pipe is unavailable: {error:#}. No Force Stop was attempted."
        ),
    };
    let descriptor = if descriptor_path.exists() {
        Some(
            read_descriptor(&descriptor_path)
                .map_err(|error| anyhow!("Supervisor descriptor is invalid: {error}"))?,
        )
    } else {
        None
    };
    let status = match block_on(client.status()) {
        Ok(status) => status,
        Err(_) if descriptor.is_none() => return Ok(("not_running", None)),
        Err(error) => bail!(
            "Supervisor descriptor exists but fixed control status is unavailable: {error:#}. No Force Stop was attempted."
        ),
    };
    if let Some(descriptor) = &descriptor
        && descriptor.instance_id != status.instance_id
    {
        bail!(
            "Supervisor control identity does not match the protected session descriptor. No Force Stop was attempted."
        );
    }
    if !status.ok {
        if descriptor.is_none() {
            return Ok(("not_running", Some(status.instance_id)));
        }
        bail!(
            "Supervisor control reported {} for a live protected session. No Force Stop was attempted.",
            status.code
        );
    }
    let process_id = descriptor.as_ref().map(|value| value.pid);
    block_on(async {
        client.shutdown(&status.instance_id).await?;
        let deadline = tokio::time::Instant::now() + timeout;
        loop {
            let control_unavailable = match client.status().await {
                Ok(current) => !current.ok || current.instance_id != status.instance_id,
                Err(_) => true,
            };
            let process_exited = process_id
                .map(wait_for_exact_process_exit)
                .transpose()?
                .unwrap_or(true);
            if control_unavailable && !descriptor_path.exists() && process_exited {
                break;
            }
            if tokio::time::Instant::now() >= deadline {
                bail!(
                    "The Service Supervisor did not remove its control endpoint/session descriptor and its exact process identity did not exit within {} ms. Managed process trees were not force-killed.",
                    timeout.as_millis()
                );
            }
            tokio::time::sleep(poll_interval).await;
        }
        Ok::<(), anyhow::Error>(())
    })?;
    Ok(("shutdown", Some(status.instance_id)))
}

#[cfg(windows)]
fn wait_for_exact_process_exit(process_id: u32) -> Result<bool> {
    use windows_sys::Win32::Foundation::{
        CloseHandle, ERROR_INVALID_PARAMETER, GetLastError, WAIT_OBJECT_0, WAIT_TIMEOUT,
    };
    use windows_sys::Win32::System::Threading::{OpenProcess, WaitForSingleObject};
    const SYNCHRONIZE_ACCESS: u32 = 0x0010_0000;
    let process = unsafe { OpenProcess(SYNCHRONIZE_ACCESS, 0, process_id) };
    if process.is_null() {
        let error = unsafe { GetLastError() };
        if error == ERROR_INVALID_PARAMETER {
            return Ok(true);
        }
        bail!("OpenProcess failed for the exact Supervisor identity with Windows error {error}");
    }
    let result = unsafe { WaitForSingleObject(process, 0) };
    unsafe { CloseHandle(process) };
    match result {
        WAIT_OBJECT_0 => Ok(true),
        WAIT_TIMEOUT => Ok(false),
        code => bail!("waiting for the exact Supervisor process failed with status {code}"),
    }
}

#[cfg(not(windows))]
fn wait_for_exact_process_exit(process_id: u32) -> Result<bool> {
    Ok(!Path::new(&format!("/proc/{process_id}")).exists())
}

fn parse_command() -> Result<Command> {
    let arguments = env::args().skip(1).collect::<Vec<_>>();
    parse_command_arguments(&arguments)
}

#[cfg(test)]
fn parse_command_value(argument: &str) -> Result<Command> {
    parse_command_arguments(&[argument.to_string()])
}

fn parse_command_arguments(arguments: &[String]) -> Result<Command> {
    if arguments.len() == 1 {
        let argument = arguments[0].as_str();
        if let Some(uri_verb) = argument.strip_prefix("gptremote-recovery://") {
            return match uri_verb {
                "start" | "start/" => Ok(Command::Start),
                "restart" | "restart/" => Ok(Command::Restart),
                _ => bail!("{USAGE}"),
            };
        }
        return match argument {
            "register" => Ok(Command::Register),
            "register-app" => Ok(Command::RegisterApp),
            "remove" => Ok(Command::Remove),
            "remove-app" => Ok(Command::RemoveApp),
            "shutdown" => Ok(Command::Shutdown),
            "start" => Ok(Command::Start),
            "restart" => Ok(Command::Restart),
            "status" => Ok(Command::Status),
            _ => bail!("{USAGE}"),
        };
    }
    if arguments.len() == 2 {
        let request = PathBuf::from(&arguments[1]);
        if !request.is_absolute() {
            bail!("installer helper request path must be absolute");
        }
        return match arguments[0].as_str() {
            "preflight-upgrade" => Ok(Command::PreflightUpgrade(request)),
            "backup-upgrade" => Ok(Command::BackupUpgrade(request)),
            "activate-upgrade" => Ok(Command::ActivateUpgrade(request)),
            "rollback-upgrade" => Ok(Command::RollbackUpgrade(request)),
            "migrate-gateway-data" => Ok(Command::MigrateGatewayData(request)),
            "delete-operations-data" => Ok(Command::DeleteOperationsData(request)),
            _ => bail!("{USAGE}"),
        };
    }
    bail!("{USAGE}")
}

fn outcome_fields(outcome: &RecoveryOutcome) -> (&'static str, Option<String>, Option<String>) {
    match outcome {
        RecoveryOutcome::AlreadyRunning { instance_id } => {
            ("already_running", Some(instance_id.clone()), None)
        }
        RecoveryOutcome::Started { instance_id } => ("started", Some(instance_id.clone()), None),
        RecoveryOutcome::Restarted {
            previous_instance_id,
            instance_id,
        } => (
            "restarted",
            Some(instance_id.clone()),
            Some(previous_instance_id.clone()),
        ),
    }
}

fn control_status() -> Option<ControlStatus> {
    let runtime_dir = runtime_dir().ok()?;
    let pipe_name =
        service_supervisor::control::control_pipe_name_for_runtime(&runtime_dir).ok()?;
    let client = ControlClient::new(pipe_name).ok()?;
    block_on(client.status()).ok()
}

fn production_supervisor_spec() -> Result<TaskSpec> {
    let root = production_install_root()?;
    Ok(TaskSpec::new(
        supervisor_task_name(),
        root.join("gpt-remote-service-supervisor.exe"),
        root,
    ))
}

fn production_operations_app_spec() -> Result<TaskSpec> {
    let root = production_install_root()?;
    Ok(TaskSpec::new(
        operations_app_task_name(),
        root.join("gpt_remote_operations.exe"),
        root,
    )
    .with_logon_trigger_enabled(false))
}

fn production_install_root() -> Result<PathBuf> {
    let root = env::var_os("GPT_REMOTE_OPERATIONS_INSTALL_ROOT")
        .map(PathBuf::from)
        .or_else(|| {
            env::current_exe()
                .ok()
                .and_then(|path| path.parent().map(PathBuf::from))
        })
        .context("could not determine the installed Operations root")?;
    if let Ok(active) = read_active_version_state(&root) {
        return Ok(root.join(active.path));
    }
    Ok(root)
}

fn supervisor_task_name() -> String {
    #[cfg(debug_assertions)]
    if let Ok(value) = env::var("GPT_REMOTE_OPERATIONS_TEST_SUPERVISOR_TASK")
        && !value.trim().is_empty()
    {}
    TASK_NAME.to_string()
}

fn operations_app_task_name() -> String {
    #[cfg(debug_assertions)]
    if let Ok(value) = env::var("GPT_REMOTE_OPERATIONS_TEST_APP_TASK")
        && !value.trim().is_empty()
    {}
    OPERATIONS_APP_TASK_NAME.to_string()
}

fn paths_equal(left: &str, right: &Path) -> bool {
    let left = Path::new(left);
    left == right
        || fs::canonicalize(left)
            .ok()
            .zip(fs::canonicalize(right).ok())
            .map(|(left, right)| left == right)
            .unwrap_or(false)
}

fn runtime_dir() -> Result<PathBuf> {
    env::var_os("GPT_REMOTE_OPERATIONS_RUNTIME_DIR")
        .map(PathBuf::from)
        .or_else(|| data_root().ok().map(|root| root.join("run")))
        .context("could not determine the Operations runtime directory")
}

fn descriptor_path() -> Result<PathBuf> {
    Ok(runtime_dir()?.join("supervisor-session.json"))
}

fn status_path() -> Result<PathBuf> {
    Ok(runtime_dir()?.join("supervisor-recovery-status.json"))
}

fn data_root() -> Result<PathBuf> {
    let local_app_data = env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .context("LOCALAPPDATA is unavailable for the current Owner")?;
    Ok(local_app_data.join("GPT Remote Operations"))
}

fn write_status(
    action: &str,
    state: &str,
    code: &str,
    message: &str,
    instance_id: Option<String>,
    previous_instance_id: Option<String>,
) -> Result<()> {
    let path = status_path()?;
    let directory = path
        .parent()
        .context("recovery status path has no parent")?;
    fs::create_dir_all(directory)?;
    secure_directory(directory)?;
    let status = RecoveryStatusFile {
        action: action.to_string(),
        state: state.to_string(),
        code: code.to_string(),
        message: message.to_string(),
        instance_id,
        previous_instance_id,
        updated_at: now(),
    };
    fs::write(&path, serde_json::to_vec_pretty(&status)?)?;
    secure_file(&path)?;
    Ok(())
}

fn read_request<T: for<'de> Deserialize<'de>>(path: &Path) -> Result<T> {
    let metadata =
        fs::metadata(path).with_context(|| format!("read metadata for {}", path.display()))?;
    if !metadata.is_file() || metadata.len() == 0 || metadata.len() > 1024 * 1024 {
        bail!("installer helper request must be a bounded regular JSON file");
    }
    let bytes = fs::read(path).with_context(|| format!("read {}", path.display()))?;
    serde_json::from_slice(&bytes).with_context(|| format!("parse {}", path.display()))
}

fn read_descriptor(path: &Path) -> Result<SessionDescriptor, HelperError> {
    let metadata = fs::metadata(path).map_err(|error| {
        HelperError::startup(format!(
            "the Supervisor session descriptor is missing: {error}"
        ))
    })?;
    if !metadata.is_file() || metadata.len() == 0 || metadata.len() > 16 * 1024 {
        return Err(HelperError::startup(
            "the Supervisor session descriptor has an invalid type or size",
        ));
    }
    let bytes = fs::read(path).map_err(|error| HelperError::startup(format!("{error}")))?;
    serde_json::from_slice(&bytes).map_err(|error| HelperError::startup(format!("{error}")))
}

fn env_duration(name: &str, fallback: Duration) -> Result<Duration> {
    let Some(value) = env::var_os(name) else {
        return Ok(fallback);
    };
    let milliseconds = value
        .to_string_lossy()
        .trim()
        .parse::<u64>()
        .with_context(|| format!("{name} must be a positive integer number of milliseconds"))?;
    if milliseconds == 0 {
        bail!("{name} must be greater than zero");
    }
    Ok(Duration::from_millis(milliseconds))
}

fn now() -> String {
    Utc::now().to_rfc3339_opts(SecondsFormat::Millis, true)
}

fn block_on<F: std::future::Future>(future: F) -> F::Output {
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .expect("build recovery runtime")
        .block_on(future)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn uri_handler_only_accepts_start_and_restart() {
        assert!(matches!(
            parse_command_value("gptremote-recovery://start"),
            Ok(Command::Start)
        ));
        assert!(matches!(
            parse_command_value("gptremote-recovery://start/"),
            Ok(Command::Start)
        ));
        assert!(matches!(
            parse_command_value("gptremote-recovery://restart"),
            Ok(Command::Restart)
        ));
        assert!(matches!(
            parse_command_value("gptremote-recovery://restart/"),
            Ok(Command::Restart)
        ));
        for value in [
            "gptremote-recovery://shutdown",
            "gptremote-recovery://remove",
            "gptremote-recovery://register",
            "gptremote-recovery://start/extra",
            "gptremote-recovery://start?instance=stale",
        ] {
            assert!(parse_command_value(value).is_err(), "accepted {value}");
        }
    }

    #[test]
    fn direct_helper_verbs_remain_available() {
        assert!(matches!(
            parse_command_value("register"),
            Ok(Command::Register)
        ));
        assert!(matches!(
            parse_command_value("register-app"),
            Ok(Command::RegisterApp)
        ));
        assert!(matches!(parse_command_value("remove"), Ok(Command::Remove)));
        assert!(matches!(
            parse_command_value("remove-app"),
            Ok(Command::RemoveApp)
        ));
        assert!(matches!(
            parse_command_value("shutdown"),
            Ok(Command::Shutdown)
        ));
        assert!(matches!(parse_command_value("start"), Ok(Command::Start)));
        assert!(matches!(
            parse_command_value("restart"),
            Ok(Command::Restart)
        ));
        assert!(matches!(parse_command_value("status"), Ok(Command::Status)));
    }

    #[test]
    fn installer_verbs_require_exactly_one_absolute_request_path() {
        assert!(parse_command_value("preflight-upgrade").is_err());
        assert!(parse_command_value("preflight-upgrade relative.json").is_err());
        let command = parse_command_arguments(&[
            "preflight-upgrade".to_string(),
            "C:\\temp\\request.json".to_string(),
        ])
        .expect("absolute request path");
        assert!(matches!(command, Command::PreflightUpgrade(_)));
    }

    fn installer_request(root: &Path) -> InstallerRequest {
        InstallerRequest {
            install_root: root.join("install"),
            data_root: root.join("data"),
            new_version_root: root.join("install/versions/0.2.0"),
            new_manifest_path: root.join("install/versions/0.2.0/install-manifest.json"),
            backup_root: root.join("data/backups"),
            result_path: root.join("result.json"),
            migration_source: None,
            migration_confirmed: false,
        }
    }

    fn upgrade_state() -> UpgradeState {
        UpgradeState {
            schema_version: 1,
            previous_active: ActiveVersion {
                version: "0.1.0".to_string(),
                path: "versions/0.1.0".to_string(),
                protocol_major: 1,
            },
            new_version: "0.2.0".to_string(),
            new_version_root: "install/versions/0.2.0".to_string(),
            new_manifest_path: "install/versions/0.2.0/install-manifest.json".to_string(),
            backup_path: "data/backups/upgrade".to_string(),
            logon_trigger_enabled: true,
            phase: "backup_complete".to_string(),
            updated_at: "2026-01-01T00:00:00.000Z".to_string(),
        }
    }

    #[test]
    fn upgrade_state_phase_can_replace_an_existing_file_atomically() {
        let root = tempfile::tempdir().unwrap();
        let request = installer_request(root.path());
        write_upgrade_state(&request, upgrade_state()).unwrap();
        let mut next = upgrade_state();
        next.phase = "rolling_back".to_string();

        write_upgrade_state(&request, next).unwrap();

        let persisted: UpgradeState =
            serde_json::from_slice(&fs::read(request.upgrade_state_path()).unwrap()).unwrap();
        assert_eq!(persisted.phase, "rolling_back");
    }

    #[test]
    fn helper_reads_a_large_but_bounded_install_manifest() {
        let root = tempfile::tempdir().unwrap();
        let manifest_path = root.path().join("install-manifest.json");
        let artifacts = (0..12_000)
            .map(|index| {
                serde_json::json!({
                    "path": format!("padding/{index:05}.bin"),
                    "size": 0,
                    "sha256": "0".repeat(64)
                })
            })
            .collect::<Vec<_>>();
        let manifest = serde_json::json!({
            "schemaVersion": 1,
            "productId": "GPTRemote.Operations",
            "productName": "GPT Remote Operations",
            "version": "0.2.0",
            "protocolMajor": 1,
            "nodeVersion": "22.23.5",
            "nodeArchiveSha256": "4a191082e9706866830379d577d2cc8a50c776fcd9436a8d061b063ed0d9a0e3",
            "supervisorSchemaVersion": 7,
            "gatewayMigrations": [{
                "tag": "0000_initial",
                "sha256": "1111111111111111111111111111111111111111111111111111111111111111"
            }],
            "artifacts": artifacts
        });
        let bytes = serde_json::to_vec_pretty(&manifest).unwrap();
        assert!(
            bytes.len() > 1024 * 1024,
            "manifest fixture must exceed 1 MiB"
        );
        fs::write(&manifest_path, bytes).unwrap();

        let parsed = read_manifest(&manifest_path).expect("large manifest should be readable");
        assert_eq!(parsed.version, "0.2.0");
        assert_eq!(parsed.artifacts.len(), 12_000);
    }
}
