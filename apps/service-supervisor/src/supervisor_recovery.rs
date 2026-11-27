use crate::control::{ControlClient, ControlStatus, control_pipe_name_for_runtime};
use crate::operations_contract::SessionDescriptor;
use crate::task_scheduler::TaskSchedulerPort;
use std::fmt;
use std::future::Future;
use std::path::{Path, PathBuf};
use std::pin::Pin;
use std::time::Duration;
use uuid::Uuid;

const MAX_DESCRIPTOR_BYTES: u64 = 16 * 1024;
const DEFAULT_RECOVERY_TIMEOUT: Duration = Duration::from_secs(30);
const DEFAULT_SHUTDOWN_TIMEOUT: Duration = Duration::from_secs(15);
const DEFAULT_POLL_INTERVAL: Duration = Duration::from_millis(25);

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum RecoveryAction {
    Start,
    Restart,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum RecoveryOutcome {
    AlreadyRunning {
        instance_id: String,
    },
    Started {
        instance_id: String,
    },
    Restarted {
        previous_instance_id: String,
        instance_id: String,
    },
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum RecoveryErrorKind {
    TaskMissing,
    TaskDisabled,
    TaskQueryFailed,
    TaskStartFailed,
    ControlTimeout,
    ControlRejected,
    StaleSession,
    ShutdownTimeout,
    SessionNotStarted,
    InvalidDescriptor,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct RecoveryError {
    kind: RecoveryErrorKind,
    message: String,
}

impl RecoveryError {
    pub fn new(kind: RecoveryErrorKind, message: impl Into<String>) -> Self {
        Self {
            kind,
            message: message.into(),
        }
    }

    pub fn kind(&self) -> RecoveryErrorKind {
        self.kind
    }

    pub fn message(&self) -> &str {
        &self.message
    }
}

impl fmt::Display for RecoveryError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.message)
    }
}

impl std::error::Error for RecoveryError {}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ControlPortErrorKind {
    Unavailable,
    Timeout,
    Protocol,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ControlPortError {
    kind: ControlPortErrorKind,
    message: String,
}

impl ControlPortError {
    pub fn new(kind: ControlPortErrorKind, message: impl Into<String>) -> Self {
        Self {
            kind,
            message: message.into(),
        }
    }

    pub fn kind(&self) -> ControlPortErrorKind {
        self.kind
    }
}

impl fmt::Display for ControlPortError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.message)
    }
}

impl std::error::Error for ControlPortError {}

pub type ControlFuture<'a> =
    Pin<Box<dyn Future<Output = Result<ControlStatus, ControlPortError>> + Send + 'a>>;

pub trait SupervisorControlPort: Send + Sync {
    fn status(&self) -> ControlFuture<'_>;
    fn restart(&self, instance_id: &str) -> ControlFuture<'_>;
    fn shutdown(&self, instance_id: &str) -> ControlFuture<'_>;
}

pub struct NamedPipeSupervisorControl {
    client: ControlClient,
}

impl NamedPipeSupervisorControl {
    pub fn current_user() -> anyhow::Result<Self> {
        Ok(Self {
            client: ControlClient::current_user()?,
        })
    }

    pub fn for_runtime(runtime_dir: &Path) -> anyhow::Result<Self> {
        Ok(Self {
            client: ControlClient::new(control_pipe_name_for_runtime(runtime_dir)?)?,
        })
    }
}

impl SupervisorControlPort for NamedPipeSupervisorControl {
    fn status(&self) -> ControlFuture<'_> {
        Box::pin(async move { self.client.status().await.map_err(map_control_error) })
    }

    fn restart(&self, instance_id: &str) -> ControlFuture<'_> {
        let instance_id = instance_id.to_string();
        Box::pin(async move {
            self.client
                .restart(&instance_id)
                .await
                .map_err(map_control_error)
        })
    }

    fn shutdown(&self, instance_id: &str) -> ControlFuture<'_> {
        let instance_id = instance_id.to_string();
        Box::pin(async move {
            self.client
                .shutdown(&instance_id)
                .await
                .map_err(map_control_error)
        })
    }
}

fn map_control_error(error: anyhow::Error) -> ControlPortError {
    let lower = format!("{error:#}").to_ascii_lowercase();
    let kind = if lower.contains("timed out") || lower.contains("timeout") {
        ControlPortErrorKind::Timeout
    } else if lower.contains("decode") || lower.contains("oversized") {
        ControlPortErrorKind::Protocol
    } else {
        ControlPortErrorKind::Unavailable
    };
    ControlPortError::new(kind, format!("{error:#}"))
}

pub struct RecoveryCoordinator<'a> {
    scheduler: &'a dyn TaskSchedulerPort,
    control: &'a dyn SupervisorControlPort,
    descriptor_path: PathBuf,
    recovery_timeout: Duration,
    shutdown_timeout: Duration,
    poll_interval: Duration,
}

impl<'a> RecoveryCoordinator<'a> {
    pub fn new(
        scheduler: &'a dyn TaskSchedulerPort,
        control: &'a dyn SupervisorControlPort,
        descriptor_path: impl Into<PathBuf>,
    ) -> Self {
        Self {
            scheduler,
            control,
            descriptor_path: descriptor_path.into(),
            recovery_timeout: DEFAULT_RECOVERY_TIMEOUT,
            shutdown_timeout: DEFAULT_SHUTDOWN_TIMEOUT,
            poll_interval: DEFAULT_POLL_INTERVAL,
        }
    }

    pub fn with_timeouts(mut self, recovery_timeout: Duration, shutdown_timeout: Duration) -> Self {
        self.recovery_timeout = recovery_timeout;
        self.shutdown_timeout = shutdown_timeout;
        self
    }

    pub fn with_poll_interval(mut self, poll_interval: Duration) -> Self {
        self.poll_interval = poll_interval.max(Duration::from_millis(1));
        self
    }

    pub async fn run(&self, action: RecoveryAction) -> Result<RecoveryOutcome, RecoveryError> {
        match action {
            RecoveryAction::Start => self.start().await,
            RecoveryAction::Restart => self.restart().await,
        }
    }

    async fn start(&self) -> Result<RecoveryOutcome, RecoveryError> {
        match self.control.status().await {
            Ok(status) if status.ok => {
                return Ok(RecoveryOutcome::AlreadyRunning {
                    instance_id: status.instance_id,
                });
            }
            Ok(_) => {}
            Err(error) if error.kind() == ControlPortErrorKind::Timeout => {
                return Err(RecoveryError::new(
                    RecoveryErrorKind::ControlTimeout,
                    "The fixed Supervisor control pipe did not answer; no process was forced.",
                ));
            }
            Err(_) => {}
        }

        self.ensure_runnable_task()?;
        let previous = self.read_descriptor().ok().map(|value| value.instance_id);
        self.scheduler.run().map_err(|error| {
            RecoveryError::new(
                RecoveryErrorKind::TaskStartFailed,
                format!("Task Scheduler could not start the Service Supervisor: {error:#}"),
            )
        })?;
        let descriptor = self
            .wait_for_fresh_descriptor(previous.as_deref(), self.recovery_timeout)
            .await?;
        Ok(RecoveryOutcome::Started {
            instance_id: descriptor.instance_id,
        })
    }

    async fn restart(&self) -> Result<RecoveryOutcome, RecoveryError> {
        let initial = match self.control.status().await {
            Ok(status) if status.ok => Some(status),
            Ok(_) => None,
            Err(error) if error.kind() == ControlPortErrorKind::Timeout => {
                return Err(RecoveryError::new(
                    RecoveryErrorKind::ControlTimeout,
                    "The fixed Supervisor control pipe did not answer within the bounded timeout; no process was forced.",
                ));
            }
            Err(_) => None,
        };

        // Never stop a working Supervisor unless the fixed recovery task can start it again.
        self.ensure_runnable_task()?;

        let stale_descriptor_instance = self.read_descriptor().ok().map(|value| value.instance_id);
        let previous_instance_id = match initial {
            Some(status) => {
                let current = status.instance_id;
                let accepted = self.request_restart(&current).await?;
                if accepted.instance_id != current {
                    return Err(RecoveryError::new(
                        RecoveryErrorKind::StaleSession,
                        "The Supervisor control response did not match the requested session.",
                    ));
                }
                self.wait_for_shutdown(&current).await?;
                current
            }
            None => stale_descriptor_instance.unwrap_or_default(),
        };

        self.scheduler.run().map_err(|error| {
            RecoveryError::new(
                RecoveryErrorKind::TaskStartFailed,
                format!("Task Scheduler could not restart the Service Supervisor: {error:#}"),
            )
        })?;
        let descriptor = self
            .wait_for_fresh_descriptor(
                if previous_instance_id.is_empty() {
                    None
                } else {
                    Some(previous_instance_id.as_str())
                },
                self.recovery_timeout,
            )
            .await?;
        Ok(RecoveryOutcome::Restarted {
            previous_instance_id,
            instance_id: descriptor.instance_id,
        })
    }

    async fn request_restart(&self, expected: &str) -> Result<ControlStatus, RecoveryError> {
        let response = self.control.restart(expected).await.map_err(|error| {
            let kind = if error.kind() == ControlPortErrorKind::Timeout {
                RecoveryErrorKind::ControlTimeout
            } else {
                RecoveryErrorKind::ControlRejected
            };
            RecoveryError::new(kind, format!("Supervisor restart request failed: {error}"))
        })?;
        if response.ok {
            return Ok(response);
        }
        if response.code == "stale_instance" {
            let refreshed = self.control.status().await.map_err(|error| {
                RecoveryError::new(
                    RecoveryErrorKind::StaleSession,
                    format!("Supervisor session changed while recovering: {error}"),
                )
            })?;
            if refreshed.ok && refreshed.instance_id != expected {
                let retry =
                    self.control
                        .restart(&refreshed.instance_id)
                        .await
                        .map_err(|error| {
                            RecoveryError::new(
                                RecoveryErrorKind::ControlRejected,
                                format!("Supervisor restart request failed: {error}"),
                            )
                        })?;
                if retry.ok {
                    return Ok(retry);
                }
            }
            return Err(RecoveryError::new(
                RecoveryErrorKind::StaleSession,
                "The Supervisor session is stale; refresh and retry the confirmed restart.",
            ));
        }
        Err(RecoveryError::new(
            RecoveryErrorKind::ControlRejected,
            format!(
                "Supervisor rejected the restart request with code {}.",
                response.code
            ),
        ))
    }

    async fn wait_for_shutdown(&self, instance_id: &str) -> Result<(), RecoveryError> {
        let deadline = tokio::time::Instant::now() + self.shutdown_timeout;
        loop {
            match self.control.status().await {
                Ok(status) if status.ok && status.instance_id == instance_id => {}
                Ok(_) => return Ok(()),
                Err(error) if error.kind() == ControlPortErrorKind::Unavailable => return Ok(()),
                Err(error) if error.kind() == ControlPortErrorKind::Timeout => {}
                Err(_) => return Ok(()),
            }
            if tokio::time::Instant::now() >= deadline {
                return Err(RecoveryError::new(
                    RecoveryErrorKind::ShutdownTimeout,
                    "The Service Supervisor did not exit gracefully within 15 seconds; no Force Stop was attempted.",
                ));
            }
            tokio::time::sleep(self.poll_interval).await;
        }
    }

    fn ensure_runnable_task(&self) -> Result<(), RecoveryError> {
        let task = self.scheduler.query().map_err(|error| {
            RecoveryError::new(
                RecoveryErrorKind::TaskQueryFailed,
                format!("Task Scheduler could not query the recovery task: {error:#}"),
            )
        })?;
        let Some(task) = task else {
            return Err(RecoveryError::new(
                RecoveryErrorKind::TaskMissing,
                "The current-user Service Supervisor login task is not registered.",
            ));
        };
        if !task.enabled {
            return Err(RecoveryError::new(
                RecoveryErrorKind::TaskDisabled,
                "The current-user Service Supervisor login task is disabled.",
            ));
        }
        Ok(())
    }

    async fn wait_for_fresh_descriptor(
        &self,
        previous_instance_id: Option<&str>,
        timeout: Duration,
    ) -> Result<SessionDescriptor, RecoveryError> {
        let deadline = tokio::time::Instant::now() + timeout;
        loop {
            match self.read_descriptor() {
                Ok(descriptor)
                    if previous_instance_id
                        .map(|previous| previous != descriptor.instance_id)
                        .unwrap_or(true) =>
                {
                    return Ok(descriptor);
                }
                Ok(_) | Err(_) => {}
            }
            if tokio::time::Instant::now() >= deadline {
                return Err(RecoveryError::new(
                    RecoveryErrorKind::SessionNotStarted,
                    "No fresh Service Supervisor session appeared within the bounded recovery timeout.",
                ));
            }
            tokio::time::sleep(self.poll_interval).await;
        }
    }

    fn read_descriptor(&self) -> Result<SessionDescriptor, RecoveryError> {
        read_descriptor(&self.descriptor_path)
    }
}

fn read_descriptor(path: &Path) -> Result<SessionDescriptor, RecoveryError> {
    let metadata = std::fs::metadata(path).map_err(|error| {
        RecoveryError::new(
            RecoveryErrorKind::InvalidDescriptor,
            format!("read Supervisor session descriptor metadata: {error}"),
        )
    })?;
    if !metadata.is_file() || metadata.len() == 0 || metadata.len() > MAX_DESCRIPTOR_BYTES {
        return Err(RecoveryError::new(
            RecoveryErrorKind::InvalidDescriptor,
            "Supervisor session descriptor has an invalid file type or size.",
        ));
    }
    let bytes = std::fs::read(path).map_err(|error| {
        RecoveryError::new(
            RecoveryErrorKind::InvalidDescriptor,
            format!("read Supervisor session descriptor: {error}"),
        )
    })?;
    let descriptor: SessionDescriptor = serde_json::from_slice(&bytes).map_err(|error| {
        RecoveryError::new(
            RecoveryErrorKind::InvalidDescriptor,
            format!("decode Supervisor session descriptor: {error}"),
        )
    })?;
    Uuid::parse_str(&descriptor.instance_id).map_err(|error| {
        RecoveryError::new(
            RecoveryErrorKind::InvalidDescriptor,
            format!("Supervisor session instanceId is invalid: {error}"),
        )
    })?;
    if descriptor.pid == 0
        || descriptor.port == 0
        || descriptor.token.len() < 32
        || chrono::DateTime::parse_from_rfc3339(&descriptor.started_at).is_err()
    {
        return Err(RecoveryError::new(
            RecoveryErrorKind::InvalidDescriptor,
            "Supervisor session descriptor has invalid identity fields.",
        ));
    }
    Ok(descriptor)
}
