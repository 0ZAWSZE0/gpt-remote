#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

use anyhow::{Context, Result, bail};
use chrono::{SecondsFormat, Utc};
use serde::Serialize;
use service_supervisor::control::ControlStatus;
use service_supervisor::security::{secure_directory, secure_file};
use service_supervisor::supervisor_recovery::{
    NamedPipeSupervisorControl, RecoveryAction, RecoveryCoordinator, RecoveryOutcome,
};
use service_supervisor::task_scheduler::{TaskSchedulerPort, TaskSpec, WindowsTaskScheduler};
use std::env;
use std::path::PathBuf;
use std::time::Duration;

const USAGE: &str = "usage: gpt-remote-operations-recovery <register|remove|start|restart|status|gptremote-recovery://verb>";

#[derive(Debug)]
enum Command {
    Register,
    Remove,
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
    match argument
        .strip_prefix("gptremote-recovery://")
        .unwrap_or(&argument)
        .trim_end_matches('/')
    {
        "register" => "register",
        "remove" => "remove",
        "start" => "start",
        "restart" => "restart",
        "status" => "status",
        _ => "recovery",
    }
}

fn run() -> Result<()> {
    let command = parse_command()?;
    let spec = TaskSpec::production()?;
    let scheduler = WindowsTaskScheduler::new(spec.clone());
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
        Command::Status => {
            let task = scheduler.query()?;
            let control = control_status();
            let instance_id = control
                .as_ref()
                .and_then(|value| value.ok.then(|| value.instance_id.clone()));
            let message = format!(
                "Task registered: {}; Supervisor control: {}.",
                task.is_some(),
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
            let control = NamedPipeSupervisorControl::current_user()?;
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

fn parse_command() -> Result<Command> {
    let Some(argument) = env::args().nth(1) else {
        bail!("{USAGE}");
    };
    let verb = argument
        .strip_prefix("gptremote-recovery://")
        .unwrap_or(&argument)
        .trim_end_matches('/');
    match verb {
        "register" => Ok(Command::Register),
        "remove" => Ok(Command::Remove),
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
    let client = service_supervisor::control::ControlClient::current_user().ok()?;
    block_on(client.status()).ok()
}

fn descriptor_path() -> Result<PathBuf> {
    Ok(data_root()?.join("run").join("supervisor-session.json"))
}

fn status_path() -> Result<PathBuf> {
    Ok(data_root()?
        .join("run")
        .join("supervisor-recovery-status.json"))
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
