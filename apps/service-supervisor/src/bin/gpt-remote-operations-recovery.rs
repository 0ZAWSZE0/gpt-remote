#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

use anyhow::{Context, Result, bail};
use chrono::{SecondsFormat, Utc};
use serde::Serialize;
use service_supervisor::control::{ControlClient, ControlStatus};
use service_supervisor::security::{secure_directory, secure_file};
use service_supervisor::supervisor_recovery::{
    NamedPipeSupervisorControl, RecoveryAction, RecoveryCoordinator, RecoveryOutcome,
};
use service_supervisor::task_scheduler::{TaskSchedulerPort, TaskSpec, WindowsTaskScheduler};
use std::env;
use std::path::PathBuf;
use std::time::Duration;

const USAGE: &str = "usage: gpt-remote-operations-recovery <register|register-app|remove|remove-app|shutdown|start|restart|status|gptremote-recovery://verb>";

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
        _ => "recovery",
    }
}

fn run() -> Result<()> {
    let command = parse_command()?;
    let spec = TaskSpec::production()?;
    let scheduler = WindowsTaskScheduler::new(spec);
    match command {
        Command::Register => {
            scheduler.register_or_update()?;
            write_status(
                "register",
                "succeeded",
                "task_registered",
                "The current-user Service Supervisor login task is registered.",
                None,
                None,
            )
        }
        Command::RegisterApp => {
            let app_spec = TaskSpec::operations_app_production()?;
            let app_scheduler = WindowsTaskScheduler::new(app_spec);
            app_scheduler.register_or_update()?;
            write_status(
                "register_app",
                "succeeded",
                "app_task_registered",
                "The current-user Operations App task is registered.",
                None,
                None,
            )
        }
        Command::Remove => {
            scheduler.remove()?;
            write_status(
                "remove",
                "succeeded",
                "task_removed",
                "The current-user Service Supervisor login task was removed.",
                None,
                None,
            )
        }
        Command::RemoveApp => {
            let app_spec = TaskSpec::operations_app_production()?;
            WindowsTaskScheduler::new(app_spec).remove()?;
            write_status(
                "remove_app",
                "succeeded",
                "app_task_removed",
                "The current-user Operations App task was removed.",
                None,
                None,
            )
        }
        Command::Shutdown => {
            let (code, instance_id) = shutdown_supervisor()?;
            write_status(
                "shutdown",
                "succeeded",
                code,
                if code == "not_running" {
                    "No Service Supervisor was running."
                } else {
                    "The Service Supervisor shut down gracefully."
                },
                instance_id,
                None,
            )
        }
        Command::Status => {
            let task = scheduler.query()?;
            let app_task = TaskSpec::operations_app_production()
                .ok()
                .and_then(|app_spec| WindowsTaskScheduler::new(app_spec).query().ok())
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
        Command::Start | Command::Restart => {
            let action = if matches!(command, Command::Start) {
                RecoveryAction::Start
            } else {
                RecoveryAction::Restart
            };
            let control = NamedPipeSupervisorControl::for_runtime(&runtime_dir()?)?;
            let descriptor_path = descriptor_path()?;
            let coordinator = RecoveryCoordinator::new(&scheduler, &control, descriptor_path)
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
    }
}

fn shutdown_supervisor() -> Result<(&'static str, Option<String>)> {
    let runtime_dir = match runtime_dir() {
        Ok(runtime_dir) => runtime_dir,
        Err(_) => return Ok(("not_running", None)),
    };
    let client = match ControlClient::new(
        service_supervisor::control::control_pipe_name_for_runtime(&runtime_dir)?,
    ) {
        Ok(client) => client,
        Err(_) => return Ok(("not_running", None)),
    };
    let status = match block_on(client.status()) {
        Ok(status) => status,
        Err(_) => return Ok(("not_running", None)),
    };
    if !status.ok {
        return Ok(("not_running", Some(status.instance_id)));
    }
    block_on(async {
        client.shutdown(&status.instance_id).await?;
        for _ in 0..150 {
            tokio::time::sleep(Duration::from_millis(100)).await;
            if client.status().await.is_err() {
                break;
            }
        }
        Ok::<(), anyhow::Error>(())
    })?;
    Ok(("shutdown", Some(status.instance_id)))
}

fn parse_command() -> Result<Command> {
    let Some(argument) = env::args().nth(1) else {
        bail!("{USAGE}");
    };
    parse_command_value(&argument)
}

fn parse_command_value(argument: &str) -> Result<Command> {
    if let Some(uri_verb) = argument.strip_prefix("gptremote-recovery://") {
        return match uri_verb {
            "start" | "start/" => Ok(Command::Start),
            "restart" | "restart/" => Ok(Command::Restart),
            _ => bail!("{USAGE}"),
        };
    }
    match argument {
        "register" => Ok(Command::Register),
        "register-app" => Ok(Command::RegisterApp),
        "remove" => Ok(Command::Remove),
        "remove-app" => Ok(Command::RemoveApp),
        "shutdown" => Ok(Command::Shutdown),
        "start" => Ok(Command::Start),
        "restart" => Ok(Command::Restart),
        "status" => Ok(Command::Status),
        _ => bail!("{USAGE}"),
    }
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

fn runtime_dir() -> Result<PathBuf> {
    env::var_os("GPT_REMOTE_OPERATIONS_RUNTIME_DIR")
        .map(PathBuf::from)
        .map(Ok)
        .unwrap_or_else(|| Ok(data_root()?.join("run")))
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
    std::fs::create_dir_all(directory)?;
    secure_directory(directory)?;
    let status = RecoveryStatusFile {
        action: action.to_string(),
        state: state.to_string(),
        code: code.to_string(),
        message: message.to_string(),
        instance_id,
        previous_instance_id,
        updated_at: Utc::now().to_rfc3339_opts(SecondsFormat::Millis, true),
    };
    std::fs::write(&path, serde_json::to_vec_pretty(&status)?)?;
    secure_file(&path)?;
    Ok(())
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

fn block_on<F: std::future::Future>(future: F) -> F::Output {
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .expect("build recovery runtime")
        .block_on(future)
}
#[cfg(test)]
mod tests {
    use super::{Command, parse_command_value};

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
}
