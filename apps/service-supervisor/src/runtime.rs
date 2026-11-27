use crate::config::SupervisorConfig;
use crate::definition::ServiceDefinition;
use crate::health::{probe_gateway, probe_host_agent, probe_unmanaged_gateway};
use crate::observation::ObservationStore;
use crate::operations_contract::{
    AuditOutcome, DesiredState, FailureCategory, GatewayConnectivity, HealthProbeResult,
    HealthState, InstanceKind, LifecycleState, OperationAction, OperationStatus, ServiceId,
};
use crate::persistence::{RetentionLimits, StateStore};
use crate::process::ManagedInstance;
use crate::recovery::{RecoveryDecision, RecoveryPolicy};
use reqwest::Client;
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use tokio::sync::{Mutex, OwnedMutexGuard};
use tokio::task::JoinHandle;
use tracing::error;

const OPERATION_POLL_INTERVAL: Duration = Duration::from_millis(25);
const PROCESS_MONITOR_INTERVAL: Duration = Duration::from_millis(50);
const RETENTION_SWEEP_INTERVAL: Duration = Duration::from_secs(60 * 60);

pub struct RuntimeTasks {
    handles: Vec<JoinHandle<()>>,
}

#[derive(Clone)]
pub struct RootServiceRuntime {
    inner: Arc<RootServiceRuntimeInner>,
}

pub type GatewayRuntime = RootServiceRuntime;

#[derive(Debug, Clone)]
pub enum StackStartOutcome {
    AlreadySatisfied,
    Started,
    Failed {
        reason_code: &'static str,
        message: String,
        failure_category: Option<FailureCategory>,
    },
}

#[derive(Debug, Clone)]
pub enum StackStopOutcome {
    AlreadyStopped,
    Stopped,
    TimedOut {
        reason_code: &'static str,
        message: String,
    },
    Failed {
        reason_code: &'static str,
        message: String,
        failure_category: Option<FailureCategory>,
    },
}

struct RootServiceRuntimeInner {
    definition: ServiceDefinition,
    observations: ObservationStore,
    state_store: StateStore,
    process: Arc<Mutex<RootProcess>>,
    operation_gate: Arc<Mutex<()>>,
    start_timeout: Duration,
    stop_timeout: Duration,
    recovery_policy: RecoveryPolicy,
    healthy_reset: Duration,
    recovery_scheduled: AtomicBool,
}

#[derive(Default)]
struct RootProcess {
    instance: Option<ManagedInstance>,
    generation: u64,
    health_task: Option<JoinHandle<()>>,
    stale_task: Option<JoinHandle<()>>,
}

#[derive(Debug, Clone)]
pub struct OperationRejection {
    pub code: &'static str,
    pub message: String,
    pub remediation: &'static str,
}

impl RootServiceRuntime {
    pub fn start(
        config: &SupervisorConfig,
        observations: ObservationStore,
        state_store: StateStore,
    ) -> Self {
        Self::new(
            ServiceDefinition::gateway(config),
            observations,
            state_store,
            config,
        )
    }

    pub fn new(
        definition: ServiceDefinition,
        observations: ObservationStore,
        state_store: StateStore,
        config: &SupervisorConfig,
    ) -> Self {
        let recovery_policy = RecoveryPolicy::new(
            config.recovery.delays,
            config.recovery.window,
            config.recovery.healthy_reset,
        );
        let (start_timeout, stop_timeout) = match definition.service_id {
            ServiceId::Gateway => (config.gateway.start_timeout, config.gateway.stop_timeout),
            ServiceId::HostAgent => (
                config.host_agent.start_timeout,
                config.host_agent.stop_timeout,
            ),
            ServiceId::CodexAppServer => {
                (config.gateway.start_timeout, config.gateway.stop_timeout)
            }
        };
        let runtime = Self {
            inner: Arc::new(RootServiceRuntimeInner {
                definition: definition.clone(),
                observations,
                state_store,
                process: Arc::new(Mutex::new(RootProcess::default())),
                operation_gate: Arc::new(Mutex::new(())),
                start_timeout,
                stop_timeout,
                recovery_policy,
                healthy_reset: config.recovery.healthy_reset,
                recovery_scheduled: AtomicBool::new(false),
            }),
        };
        runtime.spawn_process_monitor();
        runtime
    }

    pub fn service_id(&self) -> ServiceId {
        self.inner.definition.service_id
    }

    pub fn start_timeout(&self) -> Duration {
        self.inner.start_timeout
    }

    pub fn try_operation_gate(&self) -> Result<OwnedMutexGuard<()>, OperationRejection> {
        self.inner
            .operation_gate
            .clone()
            .try_lock_owned()
            .map_err(|_| OperationRejection {
                code: "operation_in_progress",
                message: format!(
                    "A conflicting {} Service Operation is already in progress.",
                    service_label(self.service_id())
                ),
                remediation: "Wait for the current operation to finish before retrying.",
            })
    }

    pub fn desired_state(&self) -> DesiredState {
        self.inner
            .state_store
            .desired(self.inner.definition.service_id)
            .unwrap_or_else(|_| default_desired(self.inner.definition.service_id))
    }

    pub async fn reconcile(&self) -> anyhow::Result<()> {
        if self.detect_unmanaged().await {
            return Ok(());
        }
        if self.desired_state() == DesiredState::Stopped {
            let generation = 0;
            self.inner.observations.mark_stopped(
                self.inner.definition.service_id,
                generation,
                DesiredState::Stopped,
                "Desired State is stopped; no Managed Instance was launched.",
            );
            return Ok(());
        }
        let gate = self.inner.operation_gate.clone().lock_owned().await;
        self.start_and_wait(None, gate).await
    }
    pub fn validate_action(&self, action: OperationAction) -> Result<(), OperationRejection> {
        let service_id = self.inner.definition.service_id;
        let Some(observation) = self.inner.observations.service(service_id) else {
            return Err(OperationRejection {
                code: "service_not_found",
                message: "The requested Managed Service is not registered.".to_string(),
                remediation: "Refresh the Service Tree and retry.",
            });
        };
        if matches!(action, OperationAction::StartAll | OperationAction::StopAll) {
            return Err(OperationRejection {
                code: "operation_not_supported",
                message: "Stack Operations are handled separately from a root Service Operation."
                    .to_string(),
                remediation: "Submit the stack operation through its dedicated route.",
            });
        }
        if observation.instance_kind == Some(InstanceKind::Unmanaged) {
            return Err(OperationRejection {
                code: "unmanaged_instance_present",
                message: "A matching process is running outside the Service Supervisor."
                    .to_string(),
                remediation: "Stop the external process, then refresh the Service Tree and retry.",
            });
        }
        if observation.lifecycle_state == LifecycleState::StopTimedOut
            && matches!(
                action,
                OperationAction::Start | OperationAction::Restart | OperationAction::Stop
            )
        {
            return Err(OperationRejection {
                code: "force_stop_required",
                message: "The service did not stop gracefully and can only be Force Stopped."
                    .to_string(),
                remediation: "Review the dependency impact, confirm Force Stop, and retry.",
            });
        }
        if action == OperationAction::Start
            && matches!(
                observation.lifecycle_state,
                LifecycleState::Starting | LifecycleState::Running | LifecycleState::Stopping
            )
        {
            return Err(OperationRejection {
                code: "invalid_operation",
                message: "The service is not in a state that can be started.".to_string(),
                remediation: "Inspect the current state or use Restart.",
            });
        }
        if action == OperationAction::Stop
            && observation.instance_kind.is_none()
            && observation.lifecycle_state == LifecycleState::Stopped
        {
            return Err(OperationRejection {
                code: "invalid_operation",
                message: "The service is already stopped.".to_string(),
                remediation: "No stop operation is needed.",
            });
        }
        if action == OperationAction::ForceStop
            && observation.instance_kind != Some(InstanceKind::Managed)
        {
            return Err(OperationRejection {
                code: "invalid_operation",
                message: "The service has no Managed Instance to force stop.".to_string(),
                remediation: "Inspect the current state before retrying.",
            });
        }
        Ok(())
    }

    pub async fn run_action(
        &self,
        operation_id: &str,
        action: OperationAction,
        gate: OwnedMutexGuard<()>,
    ) -> anyhow::Result<()> {
        match action {
            OperationAction::Start => self.run_start(operation_id, gate).await,
            OperationAction::Stop => self.run_stop(operation_id, gate).await,
            OperationAction::Restart => self.run_restart(operation_id, gate).await,
            OperationAction::ForceStop => self.run_force_stop(operation_id, gate).await,
            OperationAction::Inspect | OperationAction::StartAll | OperationAction::StopAll => {
                anyhow::bail!("unsupported root Service Operation action")
            }
        }
    }

    async fn run_start(&self, operation_id: &str, gate: OwnedMutexGuard<()>) -> anyhow::Result<()> {
        self.start_and_wait(Some(operation_id), gate).await
    }

    async fn run_stop(&self, operation_id: &str, gate: OwnedMutexGuard<()>) -> anyhow::Result<()> {
        let (stopped, _gate) = self
            .graceful_stop(operation_id, DesiredState::Stopped, gate)
            .await?;
        if stopped {
            self.inner.observations.update_operation(
                operation_id,
                OperationStatus::Succeeded,
                1.0,
                "The Managed Service stopped after a graceful shutdown.",
            );
        }
        Ok(())
    }

    async fn run_restart(
        &self,
        operation_id: &str,
        gate: OwnedMutexGuard<()>,
    ) -> anyhow::Result<()> {
        let (stopped, gate) = self
            .graceful_stop(operation_id, DesiredState::Running, gate)
            .await?;
        if !stopped {
            return Ok(());
        }
        self.inner.observations.update_operation(
            operation_id,
            OperationStatus::Running,
            0.65,
            "The Managed Service stopped gracefully; waiting for the replacement instance to become healthy.",
        );
        self.start_and_wait(Some(operation_id), gate).await
    }

    async fn run_force_stop(
        &self,
        operation_id: &str,
        _gate: OwnedMutexGuard<()>,
    ) -> anyhow::Result<()> {
        let operation = self
            .inner
            .observations
            .operation(operation_id)
            .ok_or_else(|| anyhow::anyhow!("operation disappeared"))?;
        let mut process = self.inner.process.lock().await;
        let generation = process.generation;
        let Some(instance) = process.instance.as_mut() else {
            anyhow::bail!("Managed Instance is no longer available");
        };
        self.inner.observations.mark_stopping(
            self.inner.definition.service_id,
            generation,
            DesiredState::Stopped,
        );
        let force_result = instance.force_terminate().await;
        if let Err(error) = force_result {
            self.inner.observations.mark_stop_timed_out(
                self.inner.definition.service_id,
                generation,
                DesiredState::Stopped,
            );
            self.inner.observations.update_operation(
                operation_id,
                OperationStatus::Failed,
                1.0,
                format!("Force Stop failed: {error:#}"),
            );
            self.inner.observations.record_force_stop_audit(
                &operation,
                AuditOutcome::Failed,
                format!("Force Stop of the Managed Service failed: {error:#}"),
            );
            return Ok(());
        }

        let deadline = std::time::Instant::now() + Duration::from_secs(5);
        loop {
            match instance.status() {
                Ok(Some(_)) => {
                    process.instance.take();
                    process.abort_tasks();
                    self.inner.observations.mark_stopped(
                        self.inner.definition.service_id,
                        generation,
                        DesiredState::Stopped,
                        "The Managed Service was force stopped after confirmation.",
                    );
                    self.inner.observations.update_operation(
                        operation_id,
                        OperationStatus::Succeeded,
                        1.0,
                        "The Managed Instance and its process tree were force stopped.",
                    );
                    self.inner.observations.record_force_stop_audit(
                        &operation,
                        AuditOutcome::Succeeded,
                        "Owner confirmed Force Stop; the Managed Instance process tree was terminated.",
                    );
                    return Ok(());
                }
                Ok(None) if std::time::Instant::now() < deadline => {
                    tokio::time::sleep(OPERATION_POLL_INTERVAL).await;
                }
                Ok(None) => {
                    self.inner.observations.mark_stop_timed_out(
                        self.inner.definition.service_id,
                        generation,
                        DesiredState::Stopped,
                    );
                    self.inner.observations.update_operation(
                        operation_id,
                        OperationStatus::Failed,
                        1.0,
                        "Force Stop was requested but the process did not exit.",
                    );
                    self.inner.observations.record_force_stop_audit(
                        &operation,
                        AuditOutcome::Failed,
                        "Owner confirmed Force Stop, but the process did not exit.",
                    );
                    return Ok(());
                }
                Err(error) => {
                    self.inner.observations.mark_stop_timed_out(
                        self.inner.definition.service_id,
                        generation,
                        DesiredState::Stopped,
                    );
                    self.inner.observations.update_operation(
                        operation_id,
                        OperationStatus::Failed,
                        1.0,
                        format!("Could not verify Force Stop result: {error:#}"),
                    );
                    self.inner.observations.record_force_stop_audit(
                        &operation,
                        AuditOutcome::Failed,
                        format!("Force Stop result could not be verified: {error:#}"),
                    );
                    return Ok(());
                }
            }
        }
    }
    async fn start_and_wait(
        &self,
        operation_id: Option<&str>,
        gate: OwnedMutexGuard<()>,
    ) -> anyhow::Result<()> {
        if self.detect_unmanaged().await {
            drop(gate);
            if operation_id.is_some() {
                anyhow::bail!("A matching Unmanaged Instance is already running");
            }
            return Ok(());
        }
        let generation = self.spawn_instance(operation_id).await?;
        if let Some(operation_id) = operation_id {
            self.inner.observations.update_operation(
                operation_id,
                OperationStatus::Running,
                0.35,
                "The process started; waiting for three successful health probes.",
            );
        }

        let deadline = std::time::Instant::now() + self.inner.start_timeout;
        loop {
            if self
                .inner
                .observations
                .is_healthy(self.inner.definition.service_id, generation)
            {
                self.inner
                    .observations
                    .mark_start_succeeded(self.inner.definition.service_id, generation);
                if let Some(operation_id) = operation_id {
                    self.inner.observations.update_operation(
                        operation_id,
                        OperationStatus::Succeeded,
                        1.0,
                        "Start succeeded after reaching healthy state.",
                    );
                }
                drop(gate);
                return Ok(());
            }
            match self
                .inner
                .observations
                .lifecycle_state(self.inner.definition.service_id, generation)
            {
                Some(
                    LifecycleState::Stopped | LifecycleState::Failed | LifecycleState::Unknown,
                ) => {
                    anyhow::bail!("the process exited before reaching healthy state");
                }
                _ if std::time::Instant::now() >= deadline => {
                    if let Some(operation_id) = operation_id {
                        self.inner.observations.update_operation(
                            operation_id,
                            OperationStatus::Failed,
                            1.0,
                            "The service did not become healthy within the health window; the process was left running for inspection.",
                        );
                    }
                    drop(gate);
                    return Ok(());
                }
                _ => tokio::time::sleep(OPERATION_POLL_INTERVAL).await,
            }
        }
    }

    pub async fn ensure_healthy_for_stack(&self) -> StackStartOutcome {
        let service_id = self.inner.definition.service_id;
        if self.detect_unmanaged().await {
            return StackStartOutcome::Failed {
                reason_code: "unmanaged_instance_present",
                message: "A matching process is running outside the Service Supervisor."
                    .to_string(),
                failure_category: None,
            };
        }
        let Some(observation) = self.inner.observations.service(service_id) else {
            return StackStartOutcome::Failed {
                reason_code: "service_not_found",
                message: "The required Managed Service is not registered.".to_string(),
                failure_category: None,
            };
        };
        if observation.lifecycle_state == LifecycleState::StopTimedOut {
            return StackStartOutcome::Failed {
                reason_code: "force_stop_required",
                message: "The service previously timed out while stopping and requires Force Stop."
                    .to_string(),
                failure_category: None,
            };
        }

        let mut generation = self
            .inner
            .observations
            .current_generation(service_id)
            .unwrap_or(0);
        if observation.lifecycle_state == LifecycleState::Running
            && observation.health_state == HealthState::Healthy
        {
            self.inner
                .observations
                .mark_start_succeeded(service_id, generation);
            return StackStartOutcome::AlreadySatisfied;
        }

        let has_instance = self.inner.process.lock().await.instance.is_some();
        if !has_instance
            && matches!(
                observation.lifecycle_state,
                LifecycleState::Stopped | LifecycleState::Failed | LifecycleState::Unknown
            )
        {
            generation = match self.spawn_instance(None).await {
                Ok(generation) => generation,
                Err(error) => {
                    return StackStartOutcome::Failed {
                        reason_code: "start_failed",
                        message: format!("The service process failed to start: {error:#}"),
                        failure_category: Some(failure_category(service_id)),
                    };
                }
            };
        }

        let deadline = std::time::Instant::now() + self.inner.start_timeout;
        loop {
            if self.inner.observations.is_healthy(service_id, generation) {
                self.inner
                    .observations
                    .mark_start_succeeded(service_id, generation);
                return StackStartOutcome::Started;
            }
            match self
                .inner
                .observations
                .lifecycle_state(service_id, generation)
            {
                Some(
                    LifecycleState::Stopped | LifecycleState::Failed | LifecycleState::Unknown,
                ) => {
                    return StackStartOutcome::Failed {
                        reason_code: "start_failed",
                        message: "The service exited before reaching healthy state.".to_string(),
                        failure_category: Some(failure_category(service_id)),
                    };
                }
                _ if std::time::Instant::now() >= deadline => {
                    return StackStartOutcome::Failed {
                        reason_code: "health_timeout",
                        message: format!(
                            "{} did not become healthy within {} seconds; the process was left running for inspection.",
                            service_label(service_id),
                            self.inner.start_timeout.as_secs_f32()
                        ),
                        failure_category: None,
                    };
                }
                _ => tokio::time::sleep(OPERATION_POLL_INTERVAL).await,
            }
        }
    }

    pub async fn graceful_stop_for_stack(&self) -> StackStopOutcome {
        let service_id = self.inner.definition.service_id;
        let mut process = self.inner.process.lock().await;
        let generation = process.generation;
        let Some(instance) = process.instance.as_mut() else {
            self.inner.observations.mark_stopped(
                service_id,
                generation,
                DesiredState::Stopped,
                "The service is already stopped.",
            );
            return StackStopOutcome::AlreadyStopped;
        };
        self.inner
            .observations
            .mark_stopping(service_id, generation, DesiredState::Stopped);
        if let Err(error) = instance.request_shutdown() {
            self.inner.observations.mark_stop_timed_out(
                service_id,
                generation,
                DesiredState::Stopped,
            );
            return StackStopOutcome::TimedOut {
                reason_code: "control_channel_failed",
                message: format!(
                    "The graceful shutdown control channel failed; Force Stop is required: {error:#}"
                ),
            };
        }

        let deadline = std::time::Instant::now() + self.inner.stop_timeout;
        loop {
            match instance.status() {
                Ok(Some(_)) => {
                    process.instance.take();
                    process.abort_tasks();
                    self.inner.observations.mark_stopped(
                        service_id,
                        generation,
                        DesiredState::Stopped,
                        "The service stopped after the graceful shutdown command.",
                    );
                    return StackStopOutcome::Stopped;
                }
                Ok(None) if std::time::Instant::now() < deadline => {
                    tokio::time::sleep(OPERATION_POLL_INTERVAL).await;
                }
                Ok(None) => {
                    self.inner.observations.mark_stop_timed_out(
                        service_id,
                        generation,
                        DesiredState::Stopped,
                    );
                    return StackStopOutcome::TimedOut {
                        reason_code: "graceful_stop_timeout",
                        message: format!(
                            "{} did not stop within {} seconds; Force Stop is required.",
                            service_label(service_id),
                            self.inner.stop_timeout.as_secs_f32()
                        ),
                    };
                }
                Err(error) => {
                    self.inner.observations.mark_stop_timed_out(
                        service_id,
                        generation,
                        DesiredState::Stopped,
                    );
                    return StackStopOutcome::Failed {
                        reason_code: "stop_verification_failed",
                        message: format!(
                            "Could not verify graceful stop for {}: {error:#}. Force Stop is required.",
                            service_label(service_id)
                        ),
                        failure_category: Some(failure_category(service_id)),
                    };
                }
            }
        }
    }

    pub async fn force_stop_for_stack(&self) -> StackStopOutcome {
        let service_id = self.inner.definition.service_id;
        let mut process = self.inner.process.lock().await;
        let generation = process.generation;
        let Some(instance) = process.instance.as_mut() else {
            self.inner.observations.mark_stopped(
                service_id,
                generation,
                DesiredState::Stopped,
                "The service is already stopped.",
            );
            return StackStopOutcome::AlreadyStopped;
        };
        self.inner
            .observations
            .mark_stopping(service_id, generation, DesiredState::Stopped);
        if let Err(error) = instance.force_terminate().await {
            self.inner.observations.mark_stop_timed_out(
                service_id,
                generation,
                DesiredState::Stopped,
            );
            return StackStopOutcome::Failed {
                reason_code: "force_stop_failed",
                message: format!("Force Stop failed: {error:#}"),
                failure_category: Some(failure_category(service_id)),
            };
        }

        let deadline = std::time::Instant::now() + Duration::from_secs(5);
        loop {
            match instance.status() {
                Ok(Some(_)) => {
                    process.instance.take();
                    process.abort_tasks();
                    self.inner.observations.mark_stopped(
                        service_id,
                        generation,
                        DesiredState::Stopped,
                        "The Managed Service and its process tree were force stopped.",
                    );
                    return StackStopOutcome::Stopped;
                }
                Ok(None) if std::time::Instant::now() < deadline => {
                    tokio::time::sleep(OPERATION_POLL_INTERVAL).await;
                }
                Ok(None) => {
                    self.inner.observations.mark_stop_timed_out(
                        service_id,
                        generation,
                        DesiredState::Stopped,
                    );
                    return StackStopOutcome::Failed {
                        reason_code: "force_stop_did_not_exit",
                        message: "Force Stop was requested but the process did not exit."
                            .to_string(),
                        failure_category: Some(failure_category(service_id)),
                    };
                }
                Err(error) => {
                    self.inner.observations.mark_stop_timed_out(
                        service_id,
                        generation,
                        DesiredState::Stopped,
                    );
                    return StackStopOutcome::Failed {
                        reason_code: "force_stop_verification_failed",
                        message: format!("Could not verify Force Stop result: {error:#}"),
                        failure_category: Some(failure_category(service_id)),
                    };
                }
            }
        }
    }

    async fn spawn_instance(&self, operation_id: Option<&str>) -> anyhow::Result<u64> {
        let mut process = self.inner.process.lock().await;
        if process.instance.is_some() {
            anyhow::bail!("the service already has a Managed Instance");
        }
        process.abort_tasks();
        let generation = self
            .inner
            .observations
            .begin_start(self.inner.definition.service_id);
        let instance = match ManagedInstance::spawn(&self.inner.definition) {
            Ok(instance) => instance,
            Err(error) => {
                let message = format!("service process failed to start: {error:#}");
                self.inner.observations.mark_spawn_failed(
                    self.inner.definition.service_id,
                    generation,
                    &message,
                    failure_category(self.inner.definition.service_id),
                );
                anyhow::bail!(message);
            }
        };
        let identity = instance.identity().clone();
        self.inner.observations.mark_running(
            self.inner.definition.service_id,
            generation,
            identity.pid,
            &identity.instance_id,
        );
        if let Some(operation_id) = operation_id {
            self.inner.observations.update_operation(
                operation_id,
                OperationStatus::Running,
                0.2,
                format!("process {} started as a Managed Instance.", identity.pid),
            );
        }

        let (health_task, stale_task) = self.spawn_health_tasks(generation, &identity.instance_id);
        process.instance = Some(instance);
        process.generation = generation;
        process.health_task = Some(health_task);
        process.stale_task = Some(stale_task);
        Ok(generation)
    }

    fn spawn_health_tasks(
        &self,
        generation: u64,
        expected_instance_id: &str,
    ) -> (JoinHandle<()>, JoinHandle<()>) {
        let health = self.inner.definition.health.clone();
        let client = Client::builder()
            .no_proxy()
            .redirect(reqwest::redirect::Policy::none())
            .timeout(health.timeout)
            .build()
            .expect("build health client");
        let health_store = self.inner.observations.clone();
        let state_store = self.inner.state_store.clone();
        let service_id = self.inner.definition.service_id;
        let management = self.inner.definition.management.clone();
        let healthy_reset = self.inner.healthy_reset;
        let expected_instance_id = expected_instance_id.to_string();
        let health_task = tokio::spawn(async move {
            tokio::time::sleep(health.startup_interval).await;
            let mut healthy_since = None;
            loop {
                if service_id == ServiceId::Gateway {
                    let report = probe_gateway(&client, &health, &expected_instance_id).await;
                    health_store.record_probe(
                        service_id,
                        generation,
                        report.result,
                        report.failure_category,
                        report.checked_at,
                    );
                } else if let Some(management) = &management {
                    let report = probe_host_agent(&client, management, &expected_instance_id).await;
                    if let Some(connectivity) = report.gateway_connectivity {
                        health_store.set_gateway_connectivity(service_id, connectivity);
                    } else {
                        health_store
                            .set_gateway_connectivity(service_id, GatewayConnectivity::Unknown);
                    }
                    health_store.record_probe(
                        service_id,
                        generation,
                        report.result,
                        report.failure_category,
                        report.checked_at.clone(),
                    );
                    if let Some(app_server) = &report.app_server {
                        health_store.update_app_server(app_server);
                    } else if let Some(category) = report.app_server_failure {
                        health_store.mark_app_server_unavailable(
                            category,
                            "Codex app-server observation is unavailable through Host Agent.",
                        );
                    } else if let Some(category) = report.failure_category {
                        health_store.mark_app_server_unavailable(
                            category,
                            "Codex app-server cannot be observed without valid Host Agent health evidence.",
                        );
                    }
                }

                if health_store.is_healthy(service_id, generation) {
                    let now = now_ms();
                    if healthy_since.is_none() {
                        healthy_since = Some(now);
                        if let Err(error) = state_store.mark_healthy(service_id, now) {
                            error!(%error, ?service_id, "could not persist healthy recovery evidence");
                        }
                    }
                    if healthy_since.is_some()
                        && state_store
                            .reset_recovery_after_stable_health_for(service_id, now, healthy_reset)
                            .unwrap_or(false)
                    {
                        healthy_since = Some(now);
                        tracing::info!(?service_id, "recovery window reset after stable health");
                    }
                } else {
                    healthy_since = None;
                }

                let next_interval = if health_store.is_healthy(service_id, generation) {
                    health.interval
                } else {
                    health.startup_interval
                };
                tokio::time::sleep(next_interval).await;
            }
        });

        let stale_after = self.inner.definition.health.stale_after;
        let stale_interval = stale_interval(stale_after);
        let stale_store = self.inner.observations.clone();
        let stale_service_id = self.inner.definition.service_id;
        let stale_task = tokio::spawn(async move {
            let mut ticker = tokio::time::interval(stale_interval);
            ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
            loop {
                ticker.tick().await;
                stale_store.mark_stale(stale_service_id, generation, stale_after);
            }
        });
        (health_task, stale_task)
    }
    async fn graceful_stop(
        &self,
        operation_id: &str,
        desired_after_stop: DesiredState,
        gate: OwnedMutexGuard<()>,
    ) -> anyhow::Result<(bool, OwnedMutexGuard<()>)> {
        let mut process = self.inner.process.lock().await;
        let generation = process.generation;
        let Some(instance) = process.instance.as_mut() else {
            self.inner.observations.mark_stopped(
                self.inner.definition.service_id,
                generation,
                desired_after_stop,
                "The service is already stopped.",
            );
            return Ok((true, gate));
        };
        self.inner.observations.mark_stopping(
            self.inner.definition.service_id,
            generation,
            desired_after_stop,
        );
        self.inner.observations.update_operation(
            operation_id,
            OperationStatus::Running,
            0.35,
            "Graceful shutdown was requested through the fixed Supervisor control channel.",
        );
        if let Err(error) = instance.request_shutdown() {
            self.inner.observations.mark_stop_timed_out(
                self.inner.definition.service_id,
                generation,
                desired_after_stop,
            );
            self.inner.observations.update_operation(
                operation_id,
                OperationStatus::Failed,
                1.0,
                format!("The control channel failed; Force Stop is required: {error:#}"),
            );
            return Ok((false, gate));
        }

        let deadline = std::time::Instant::now() + self.inner.stop_timeout;
        loop {
            match instance.status() {
                Ok(Some(_)) => {
                    process.instance.take();
                    process.abort_tasks();
                    self.inner.observations.mark_stopped(
                        self.inner.definition.service_id,
                        generation,
                        desired_after_stop,
                        "The service stopped after the graceful shutdown command.",
                    );
                    return Ok((true, gate));
                }
                Ok(None) if std::time::Instant::now() < deadline => {
                    tokio::time::sleep(OPERATION_POLL_INTERVAL).await;
                }
                Ok(None) => {
                    self.inner.observations.mark_stop_timed_out(
                        self.inner.definition.service_id,
                        generation,
                        desired_after_stop,
                    );
                    self.inner.observations.update_operation(
                        operation_id,
                        OperationStatus::StopTimedOut,
                        1.0,
                        format!(
                            "The service did not stop within {} seconds. It remains running; Force Stop is required.",
                            self.inner.stop_timeout.as_secs_f32()
                        ),
                    );
                    return Ok((false, gate));
                }
                Err(error) => {
                    self.inner.observations.mark_stop_timed_out(
                        self.inner.definition.service_id,
                        generation,
                        desired_after_stop,
                    );
                    self.inner.observations.update_operation(
                        operation_id,
                        OperationStatus::Failed,
                        1.0,
                        format!(
                            "Could not verify graceful stop: {error:#}. Force Stop is required."
                        ),
                    );
                    return Ok((false, gate));
                }
            }
        }
    }

    async fn detect_unmanaged(&self) -> bool {
        if self.inner.process.lock().await.instance.is_some() {
            return false;
        }
        if self
            .inner
            .observations
            .service(self.inner.definition.service_id)
            .is_some_and(|observation| observation.instance_kind == Some(InstanceKind::Unmanaged))
        {
            return true;
        }
        let service_id = self.inner.definition.service_id;
        if service_id == ServiceId::Gateway {
            let health = self.inner.definition.health.clone();
            let client = Client::builder()
                .no_proxy()
                .redirect(reqwest::redirect::Policy::none())
                .timeout(health.timeout)
                .build()
                .expect("build unmanaged Gateway probe client");
            let report = probe_unmanaged_gateway(&client, &health).await;
            if report.result == HealthProbeResult::Healthy {
                self.inner.observations.mark_unmanaged(
                    service_id,
                    HealthState::Healthy,
                    None,
                    Some(report.checked_at),
                );
                return true;
            }
            if endpoint_open(&health.url, health.timeout).await {
                self.inner.observations.mark_unmanaged(
                    service_id,
                    HealthState::Unknown,
                    report.failure_category,
                    Some(report.checked_at),
                );
                return true;
            }
            return false;
        }

        let Some(management) = self.inner.definition.management.as_ref() else {
            return false;
        };
        let timeout = self.inner.definition.health.timeout;
        if host_agent_management_matches(&management.health_url, timeout).await {
            self.inner
                .observations
                .mark_unmanaged(service_id, HealthState::Unknown, None, None);
            return true;
        }
        false
    }

    fn spawn_process_monitor(&self) {
        let runtime = self.clone();
        tokio::spawn(async move {
            loop {
                tokio::time::sleep(PROCESS_MONITOR_INTERVAL).await;
                let mut process = runtime.inner.process.lock().await;
                let Some(instance) = process.instance.as_mut() else {
                    continue;
                };
                match instance.status() {
                    Ok(Some(status)) => {
                        let generation = process.generation;
                        process.instance.take();
                        process.abort_tasks();
                        drop(process);
                        runtime.handle_unexpected_exit(generation, &status);
                    }
                    Ok(None) => {}
                    Err(error) => {
                        let generation = process.generation;
                        process.instance.take();
                        process.abort_tasks();
                        drop(process);
                        runtime.handle_unexpected_exit(
                            generation,
                            &format!("status query failed: {error:#}"),
                        );
                    }
                }
            }
        });
    }

    fn handle_unexpected_exit(&self, generation: u64, status: &str) {
        let service_id = self.inner.definition.service_id;
        self.inner.observations.process_exited(
            service_id,
            generation,
            status,
            failure_category(service_id),
        );
        if service_id == ServiceId::HostAgent {
            self.inner.observations.mark_app_server_unavailable(
                failure_category(service_id),
                "Codex app-server cannot be observed because Host Agent exited.",
            );
        }
        let desired = self
            .inner
            .observations
            .service(service_id)
            .map(|observation| observation.desired_state)
            .unwrap_or(DesiredState::Stopped);
        if desired == DesiredState::Running && self.inner.definition.restart_policy.automatic {
            self.schedule_recovery();
        }
    }

    fn schedule_recovery(&self) {
        if self
            .inner
            .recovery_scheduled
            .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
            .is_err()
        {
            return;
        }
        let runtime = self.clone();
        tokio::spawn(async move {
            let service_id = runtime.inner.definition.service_id;
            match runtime.recovery_decision() {
                RecoveryDecision::Exhausted => {
                    let _ = runtime
                        .inner
                        .state_store
                        .mark_recovery_exhausted(service_id);
                    runtime
                        .inner
                        .recovery_scheduled
                        .store(false, Ordering::Release);
                }
                RecoveryDecision::Attempt { delay, .. } => {
                    tokio::time::sleep(delay).await;
                    runtime
                        .inner
                        .recovery_scheduled
                        .store(false, Ordering::Release);
                    if runtime.desired_state() != DesiredState::Running {
                        return;
                    }
                    let gate = runtime.inner.operation_gate.clone().lock_owned().await;
                    if runtime.desired_state() != DesiredState::Running
                        || runtime.inner.process.lock().await.instance.is_some()
                    {
                        return;
                    }
                    let _ = runtime
                        .inner
                        .state_store
                        .record_recovery_attempt(service_id, now_ms());
                    if let Err(error) = runtime.start_and_wait(None, gate).await {
                        error!(%error, ?service_id, "automatic recovery attempt failed");
                        runtime.schedule_recovery();
                    }
                }
            }
        });
    }

    fn recovery_decision(&self) -> RecoveryDecision {
        let service_id = self.inner.definition.service_id;
        if self
            .inner
            .state_store
            .recovery_exhausted(service_id)
            .unwrap_or(false)
        {
            return RecoveryDecision::Exhausted;
        }
        let attempts = self
            .inner
            .state_store
            .recovery_attempts(service_id)
            .unwrap_or_default();
        self.inner.recovery_policy.decide(now_ms(), &attempts)
    }
}
impl RuntimeTasks {
    pub async fn start(
        _config: &SupervisorConfig,
        observations: ObservationStore,
        state_store: StateStore,
        gateway: RootServiceRuntime,
        host_agent: RootServiceRuntime,
    ) -> Self {
        let retention_store = state_store.clone();
        let retention = tokio::spawn(async move {
            let mut interval = tokio::time::interval(RETENTION_SWEEP_INTERVAL);
            loop {
                interval.tick().await;
                if let Err(error) =
                    retention_store.prune_journal_at(now_ms(), RetentionLimits::production())
                {
                    error!(%error, "operations journal retention sweep failed");
                }
            }
        });

        let boot = tokio::spawn(async move {
            if let Err(error) = gateway.reconcile().await {
                error!(%error, "Gateway startup reconciliation failed");
            }
            let gateway_ready =
                observations
                    .service(ServiceId::Gateway)
                    .is_some_and(|observation| {
                        observation.lifecycle_state == LifecycleState::Running
                            && (observation.health_state == HealthState::Healthy
                                || observation.instance_kind == Some(InstanceKind::Unmanaged))
                    });
            if gateway_ready
                && state_store
                    .desired(ServiceId::HostAgent)
                    .unwrap_or(DesiredState::Running)
                    == DesiredState::Running
                && let Err(error) = host_agent.reconcile().await
            {
                error!(%error, "Host Agent startup reconciliation failed");
            }
        });
        Self {
            handles: vec![boot, retention],
        }
    }
}

impl RootProcess {
    fn abort_tasks(&mut self) {
        if let Some(task) = self.health_task.take() {
            task.abort();
        }
        if let Some(task) = self.stale_task.take() {
            task.abort();
        }
    }
}

impl Drop for RuntimeTasks {
    fn drop(&mut self) {
        for handle in &self.handles {
            handle.abort();
        }
    }
}

fn stale_interval(stale_after: Duration) -> Duration {
    stale_after
        .checked_div(5)
        .unwrap_or(Duration::from_secs(1))
        .min(Duration::from_secs(1))
        .max(Duration::from_millis(10))
}

fn service_label(service_id: ServiceId) -> &'static str {
    match service_id {
        ServiceId::Gateway => "Gateway",
        ServiceId::HostAgent => "Host Agent",
        ServiceId::CodexAppServer => "Codex app-server",
    }
}

fn failure_category(service_id: ServiceId) -> FailureCategory {
    match service_id {
        ServiceId::Gateway => FailureCategory::GatewayUnreachable,
        ServiceId::HostAgent => FailureCategory::HostAgentUnreachable,
        ServiceId::CodexAppServer => FailureCategory::AppServerStartFailed,
    }
}

fn default_desired(_service_id: ServiceId) -> DesiredState {
    DesiredState::Running
}

async fn host_agent_management_matches(url: &str, timeout: Duration) -> bool {
    let client = match Client::builder()
        .no_proxy()
        .redirect(reqwest::redirect::Policy::none())
        .timeout(timeout)
        .build()
    {
        Ok(client) => client,
        Err(_) => return false,
    };
    let Ok(response) = client.get(url).send().await else {
        return false;
    };
    if response.status() != reqwest::StatusCode::UNAUTHORIZED {
        return false;
    }
    response
        .json::<serde_json::Value>()
        .await
        .is_ok_and(|body| body["error"]["code"] == "not_authorized")
}

async fn endpoint_open(url: &str, timeout: Duration) -> bool {
    let Some(port) = endpoint_port(url) else {
        return false;
    };
    tokio::time::timeout(timeout, tokio::net::TcpStream::connect(("127.0.0.1", port)))
        .await
        .is_ok_and(|result| result.is_ok())
}

fn endpoint_port(url: &str) -> Option<u16> {
    let authority = url.split_once("://")?.1.split('/').next()?;
    authority.rsplit(':').next()?.parse().ok()
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis()
        .min(u64::MAX as u128) as u64
}
