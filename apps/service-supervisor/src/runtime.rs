use crate::config::SupervisorConfig;
use crate::definition::ServiceDefinition;
use crate::health::{probe_gateway, probe_host_agent};
use crate::observation::ObservationStore;
use crate::operations_contract::{
    AuditOutcome, DesiredState, FailureCategory, GatewayConnectivity, LifecycleState,
    OperationAction, OperationStatus, ServiceId, ServiceOperation,
};
use crate::process::ManagedInstance;
use reqwest::Client;
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::sync::{Mutex, OwnedMutexGuard};
use tokio::task::JoinHandle;
use tracing::error;

const OPERATION_POLL_INTERVAL: Duration = Duration::from_millis(25);

pub struct RuntimeTasks {
    handles: Vec<JoinHandle<()>>,
}

#[derive(Clone)]
pub struct GatewayRuntime {
    inner: Arc<GatewayRuntimeInner>,
}

struct GatewayRuntimeInner {
    definition: ServiceDefinition,
    observations: ObservationStore,
    process: Arc<Mutex<GatewayProcess>>,
    operation_gate: Arc<Mutex<()>>,
    submission_gate: Arc<Mutex<()>>,
    start_timeout: Duration,
    stop_timeout: Duration,
}

#[derive(Default)]
struct GatewayProcess {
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

#[derive(Debug, Clone)]
pub enum SubmittedOperation {
    Accepted(ServiceOperation),
    Duplicate(ServiceOperation),
}

impl GatewayRuntime {
    pub fn start(config: &SupervisorConfig, observations: ObservationStore) -> Self {
        let definition = ServiceDefinition::gateway(config);
        let runtime = Self {
            inner: Arc::new(GatewayRuntimeInner {
                definition: definition.clone(),
                observations: observations.clone(),
                process: Arc::new(Mutex::new(GatewayProcess::default())),
                operation_gate: Arc::new(Mutex::new(())),
                submission_gate: Arc::new(Mutex::new(())),
                start_timeout: config.gateway.start_timeout,
                stop_timeout: config.gateway.stop_timeout,
            }),
        };
        runtime.spawn_process_monitor();

        let bootstrap = runtime.clone();
        tokio::spawn(async move {
            let gate = bootstrap.inner.operation_gate.clone().lock_owned().await;
            if let Err(error) = bootstrap.start_and_wait(None, gate).await {
                error!(%error, "Gateway bootstrap start failed");
            }
        });

        runtime
    }

    pub async fn submit_operation(
        &self,
        service_id: ServiceId,
        client_operation_id: &str,
        action: OperationAction,
    ) -> Result<SubmittedOperation, OperationRejection> {
        let _submission = self.inner.submission_gate.lock().await;
        if let Some(existing) = self
            .inner
            .observations
            .operation_for_client(client_operation_id)
        {
            if existing.service_id == Some(service_id) && existing.action == action {
                return Ok(SubmittedOperation::Duplicate(existing));
            }
            return Err(OperationRejection {
                code: "invalid_operation",
                message: "The client operation ID was already used for a different request."
                    .to_string(),
                remediation: "Generate a new client operation ID for each distinct request.",
            });
        }

        if action == OperationAction::Inspect {
            let operation =
                self.inner
                    .observations
                    .create_operation(client_operation_id, service_id, action);
            let completed = self
                .inner
                .observations
                .update_operation(
                    &operation.id,
                    OperationStatus::Succeeded,
                    1.0,
                    "Service Observation is available from GET /v1/services/{id}.",
                )
                .expect("inspect operation exists");
            return Ok(SubmittedOperation::Accepted(completed));
        }

        self.validate_action(service_id, action)?;

        let gate = self
            .inner
            .operation_gate
            .clone()
            .try_lock_owned()
            .map_err(|_| OperationRejection {
                code: "operation_in_progress",
                message: "A conflicting Service Operation is already in progress.".to_string(),
                remediation: "Wait for the current operation to finish before retrying.",
            })?;

        let operation =
            self.inner
                .observations
                .create_operation(client_operation_id, service_id, action);
        let accepted = operation.clone();
        let runtime = self.clone();
        tokio::spawn(async move {
            let result = match action {
                OperationAction::Start => runtime.run_start(&operation.id, gate).await,
                OperationAction::Stop => runtime.run_stop(&operation.id, gate).await,
                OperationAction::Restart => runtime.run_restart(&operation.id, gate).await,
                OperationAction::ForceStop => runtime.run_force_stop(&operation.id, gate).await,
                _ => Err(anyhow::anyhow!("unsupported Service Operation action")),
            };
            if let Err(error) = result {
                error!(%error, operation_id = %operation.id, "Service Operation failed");
                runtime.inner.observations.update_operation(
                    &operation.id,
                    OperationStatus::Failed,
                    1.0,
                    format!("Service Operation failed: {error:#}"),
                );
            }
        });
        Ok(SubmittedOperation::Accepted(accepted))
    }

    fn validate_action(
        &self,
        service_id: ServiceId,
        action: OperationAction,
    ) -> Result<(), OperationRejection> {
        if service_id != ServiceId::Gateway {
            return Err(OperationRejection {
                code: "operation_not_supported",
                message: "This Managed Service control is not implemented yet.".to_string(),
                remediation: "Use the Gateway controls available in this release.",
            });
        }
        let Some(observation) = self.inner.observations.service(service_id) else {
            return Err(OperationRejection {
                code: "service_not_found",
                message: "The requested Managed Service is not registered.".to_string(),
                remediation: "Refresh the Service Tree and retry.",
            });
        };
        if observation.lifecycle_state == LifecycleState::StopTimedOut
            && matches!(
                action,
                OperationAction::Start | OperationAction::Restart | OperationAction::Stop
            )
        {
            return Err(OperationRejection {
                code: "force_stop_required",
                message: "The Gateway did not stop gracefully and can only be Force Stopped."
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
                message: "The Gateway is not in a state that can be started.".to_string(),
                remediation: "Inspect the current Gateway state or use Restart.",
            });
        }
        if action == OperationAction::Stop
            && observation.instance_kind.is_none()
            && observation.lifecycle_state == LifecycleState::Stopped
        {
            return Err(OperationRejection {
                code: "invalid_operation",
                message: "The Gateway is already stopped.".to_string(),
                remediation: "No stop operation is needed.",
            });
        }
        if action == OperationAction::ForceStop && observation.instance_kind.is_none() {
            return Err(OperationRejection {
                code: "invalid_operation",
                message: "The Gateway has no Managed Instance to force stop.".to_string(),
                remediation: "Inspect the Gateway state before retrying.",
            });
        }
        Ok(())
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
                "Gateway stopped after a graceful shutdown.",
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
            "Gateway stopped gracefully; waiting for the replacement instance to become healthy.",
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
            anyhow::bail!("Gateway Managed Instance is no longer available");
        };
        self.inner.observations.mark_stopping(
            ServiceId::Gateway,
            generation,
            DesiredState::Stopped,
        );
        let force_result = instance.force_terminate().await;
        if let Err(error) = force_result {
            self.inner.observations.mark_stop_timed_out(
                ServiceId::Gateway,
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
                format!("Force Stop of Gateway failed: {error:#}"),
            );
            return Ok(());
        }

        let deadline = Instant::now() + Duration::from_secs(5);
        loop {
            match instance.status() {
                Ok(Some(_)) => {
                    process.instance.take();
                    process.abort_tasks();
                    self.inner.observations.mark_stopped(
                        ServiceId::Gateway,
                        generation,
                        DesiredState::Stopped,
                        "Gateway was force stopped after confirmation.",
                    );
                    self.inner.observations.update_operation(
                        operation_id,
                        OperationStatus::Succeeded,
                        1.0,
                        "Gateway and its process tree were force stopped.",
                    );
                    self.inner.observations.record_force_stop_audit(
                        &operation,
                        AuditOutcome::Succeeded,
                        "Owner confirmed Force Stop; Gateway process tree was terminated.",
                    );
                    return Ok(());
                }
                Ok(None) if Instant::now() < deadline => {
                    tokio::time::sleep(OPERATION_POLL_INTERVAL).await;
                }
                Ok(None) => {
                    self.inner.observations.mark_stop_timed_out(
                        ServiceId::Gateway,
                        generation,
                        DesiredState::Stopped,
                    );
                    self.inner.observations.update_operation(
                        operation_id,
                        OperationStatus::Failed,
                        1.0,
                        "Force Stop was requested but the Gateway process did not exit.",
                    );
                    self.inner.observations.record_force_stop_audit(
                        &operation,
                        AuditOutcome::Failed,
                        "Owner confirmed Force Stop, but the Gateway process did not exit.",
                    );
                    return Ok(());
                }
                Err(error) => {
                    self.inner.observations.mark_stop_timed_out(
                        ServiceId::Gateway,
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
        let generation = self.spawn_instance(operation_id).await?;
        if let Some(operation_id) = operation_id {
            self.inner.observations.update_operation(
                operation_id,
                OperationStatus::Running,
                0.35,
                "Gateway process started; waiting for three successful health probes.",
            );
        }

        let deadline = Instant::now() + self.inner.start_timeout;
        loop {
            if self
                .inner
                .observations
                .is_healthy(ServiceId::Gateway, generation)
            {
                self.inner
                    .observations
                    .mark_start_succeeded(ServiceId::Gateway, generation);
                if let Some(operation_id) = operation_id {
                    self.inner.observations.update_operation(
                        operation_id,
                        OperationStatus::Succeeded,
                        1.0,
                        "Gateway start succeeded after reaching healthy state.",
                    );
                }
                drop(gate);
                return Ok(());
            }
            match self
                .inner
                .observations
                .lifecycle_state(ServiceId::Gateway, generation)
            {
                Some(
                    LifecycleState::Stopped | LifecycleState::Failed | LifecycleState::Unknown,
                ) => {
                    anyhow::bail!("Gateway exited before reaching healthy state");
                }
                _ if Instant::now() >= deadline => {
                    if let Some(operation_id) = operation_id {
                        self.inner.observations.update_operation(
                            operation_id,
                            OperationStatus::Failed,
                            1.0,
                            "Gateway did not become healthy within the 60-second health window; the process was left running for inspection.",
                        );
                    }
                    drop(gate);
                    return Ok(());
                }
                _ => tokio::time::sleep(OPERATION_POLL_INTERVAL).await,
            }
        }
    }

    async fn spawn_instance(&self, operation_id: Option<&str>) -> anyhow::Result<u64> {
        let mut process = self.inner.process.lock().await;
        if process.instance.is_some() {
            anyhow::bail!("Gateway already has a Managed Instance");
        }
        process.abort_tasks();
        let generation = self.inner.observations.begin_start(ServiceId::Gateway);
        let instance = match ManagedInstance::spawn(&self.inner.definition) {
            Ok(instance) => instance,
            Err(error) => {
                let message = format!("Gateway process failed to start: {error:#}");
                self.inner.observations.mark_spawn_failed(
                    ServiceId::Gateway,
                    generation,
                    &message,
                    FailureCategory::GatewayUnreachable,
                );
                anyhow::bail!(message);
            }
        };
        let identity = instance.identity().clone();
        self.inner.observations.mark_running(
            ServiceId::Gateway,
            generation,
            identity.pid,
            &identity.instance_id,
        );
        if let Some(operation_id) = operation_id {
            self.inner.observations.update_operation(
                operation_id,
                OperationStatus::Running,
                0.2,
                format!(
                    "Gateway process {} started as a Managed Instance.",
                    identity.pid
                ),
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
            .expect("build Gateway health client");
        let health_store = self.inner.observations.clone();
        let expected_instance_id = expected_instance_id.to_string();
        let health_task = tokio::spawn(async move {
            tokio::time::sleep(health.startup_interval).await;
            loop {
                let report = probe_gateway(&client, &health, &expected_instance_id).await;
                health_store.record_probe(
                    ServiceId::Gateway,
                    generation,
                    report.result,
                    report.failure_category,
                    report.checked_at,
                );
                let next_interval = if health_store.is_healthy(ServiceId::Gateway, generation) {
                    health.interval
                } else {
                    health.startup_interval
                };
                tokio::time::sleep(next_interval).await;
            }
        });

        let stale_after = self.inner.definition.health.stale_after;
        let stale_interval = stale_after
            .checked_div(5)
            .unwrap_or(Duration::from_secs(1))
            .min(Duration::from_secs(1))
            .max(Duration::from_millis(10));
        let stale_store = self.inner.observations.clone();
        let stale_task = tokio::spawn(async move {
            let mut ticker = tokio::time::interval(stale_interval);
            ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
            loop {
                ticker.tick().await;
                stale_store.mark_stale(ServiceId::Gateway, generation, stale_after);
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
                ServiceId::Gateway,
                generation,
                desired_after_stop,
                "Gateway is already stopped.",
            );
            return Ok((true, gate));
        };
        self.inner
            .observations
            .mark_stopping(ServiceId::Gateway, generation, desired_after_stop);
        self.inner.observations.update_operation(
            operation_id,
            OperationStatus::Running,
            0.35,
            "Graceful shutdown was requested through the fixed Supervisor control channel.",
        );
        if let Err(error) = instance.request_shutdown() {
            self.inner.observations.mark_stop_timed_out(
                ServiceId::Gateway,
                generation,
                desired_after_stop,
            );
            self.inner.observations.update_operation(
                operation_id,
                OperationStatus::Failed,
                1.0,
                format!("Gateway control channel failed; Force Stop is required: {error:#}"),
            );
            return Ok((false, gate));
        }

        let deadline = Instant::now() + self.inner.stop_timeout;
        loop {
            match instance.status() {
                Ok(Some(_)) => {
                    process.instance.take();
                    process.abort_tasks();
                    self.inner.observations.mark_stopped(
                        ServiceId::Gateway,
                        generation,
                        desired_after_stop,
                        "Gateway stopped after the graceful shutdown command.",
                    );
                    return Ok((true, gate));
                }
                Ok(None) if Instant::now() < deadline => {
                    tokio::time::sleep(OPERATION_POLL_INTERVAL).await;
                }
                Ok(None) => {
                    self.inner.observations.mark_stop_timed_out(
                        ServiceId::Gateway,
                        generation,
                        desired_after_stop,
                    );
                    self.inner.observations.update_operation(
                        operation_id,
                        OperationStatus::StopTimedOut,
                        1.0,
                        "Gateway did not stop within 15 seconds. It remains running; Force Stop is required.",
                    );
                    return Ok((false, gate));
                }
                Err(error) => {
                    self.inner.observations.mark_stop_timed_out(
                        ServiceId::Gateway,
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

    fn spawn_process_monitor(&self) {
        let runtime = self.clone();
        tokio::spawn(async move {
            loop {
                tokio::time::sleep(Duration::from_millis(50)).await;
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
                        runtime.inner.observations.process_exited(
                            ServiceId::Gateway,
                            generation,
                            &status,
                            FailureCategory::GatewayUnreachable,
                        );
                    }
                    Ok(None) => {}
                    Err(error) => {
                        let generation = process.generation;
                        process.instance.take();
                        process.abort_tasks();
                        drop(process);
                        error!(%error, "could not query Gateway process status");
                        runtime.inner.observations.process_exited(
                            ServiceId::Gateway,
                            generation,
                            &format!("status query failed: {error:#}"),
                            FailureCategory::GatewayUnreachable,
                        );
                    }
                }
            }
        });
    }
}

impl RuntimeTasks {
    pub async fn start(
        config: &SupervisorConfig,
        observations: ObservationStore,
        host_management_port: u16,
        host_management_token: &str,
    ) -> Self {
        let handles = Self::start_host_agent(
            config,
            observations,
            host_management_port,
            host_management_token,
        )
        .await;
        Self { handles }
    }

    async fn start_host_agent(
        config: &SupervisorConfig,
        observations: ObservationStore,
        management_port: u16,
        management_token: &str,
    ) -> Vec<JoinHandle<()>> {
        let definition = ServiceDefinition::host_agent(config, management_port, management_token);
        let generation = observations.begin_start(ServiceId::HostAgent);
        let instance = match ManagedInstance::spawn(&definition) {
            Ok(instance) => instance,
            Err(error) => {
                let message = format!("Host Agent process failed to start: {error:#}");
                observations.mark_spawn_failed(
                    ServiceId::HostAgent,
                    generation,
                    &message,
                    FailureCategory::HostAgentUnreachable,
                );
                observations.mark_app_server_unavailable(
                    FailureCategory::HostAgentUnreachable,
                    "Codex app-server cannot be observed because Host Agent failed to start.",
                );
                error!(%error, "Host Agent process failed to start");
                return Vec::new();
            }
        };
        let identity = instance.identity().clone();
        observations.mark_running(
            ServiceId::HostAgent,
            generation,
            identity.pid,
            &identity.instance_id,
        );

        let monitor_store = observations.clone();
        let monitor = tokio::spawn(async move {
            let mut instance = instance;
            let status = instance
                .wait()
                .await
                .map(|status| status.to_string())
                .unwrap_or_else(|error| format!("wait failed: {error:#}"));
            monitor_store.process_exited(
                ServiceId::HostAgent,
                generation,
                &status,
                FailureCategory::HostAgentUnreachable,
            );
            monitor_store.mark_app_server_unavailable(
                FailureCategory::HostAgentUnreachable,
                "Codex app-server cannot be observed because Host Agent exited.",
            );
        });

        let management = definition
            .management
            .clone()
            .expect("Host Agent definition must include management endpoint");
        let health = definition.health.clone();
        let client = Client::builder()
            .no_proxy()
            .redirect(reqwest::redirect::Policy::none())
            .timeout(health.timeout)
            .build()
            .expect("build Host Agent health client");
        let health_store = observations.clone();
        let expected_instance_id = identity.instance_id.clone();
        let health_task = tokio::spawn(async move {
            tokio::time::sleep(health.startup_interval).await;
            loop {
                let report = probe_host_agent(&client, &management, &expected_instance_id).await;
                if let Some(connectivity) = report.gateway_connectivity {
                    health_store.set_gateway_connectivity(ServiceId::HostAgent, connectivity);
                } else {
                    health_store.set_gateway_connectivity(
                        ServiceId::HostAgent,
                        GatewayConnectivity::Unknown,
                    );
                }
                health_store.record_probe(
                    ServiceId::HostAgent,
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
                } else {
                    let category = report
                        .failure_category
                        .unwrap_or(FailureCategory::HostAgentUnreachable);
                    health_store.mark_app_server_unavailable(
                        category,
                        "Codex app-server cannot be observed without valid Host Agent health evidence.",
                    );
                }
                let next_interval = if health_store.is_healthy(ServiceId::HostAgent, generation) {
                    health.interval
                } else {
                    health.startup_interval
                };
                tokio::time::sleep(next_interval).await;
            }
        });

        let stale_after = definition.health.stale_after;
        let stale_interval = stale_interval(stale_after);
        let stale_store = observations;
        let stale_task = tokio::spawn(async move {
            let mut ticker = tokio::time::interval(stale_interval);
            ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
            loop {
                ticker.tick().await;
                stale_store.mark_stale(ServiceId::HostAgent, generation, stale_after);
            }
        });

        vec![monitor, health_task, stale_task]
    }
}

fn stale_interval(stale_after: Duration) -> Duration {
    stale_after
        .checked_div(5)
        .unwrap_or(Duration::from_secs(1))
        .min(Duration::from_secs(1))
        .max(Duration::from_millis(10))
}

impl Drop for RuntimeTasks {
    fn drop(&mut self) {
        for handle in &self.handles {
            handle.abort();
        }
    }
}

impl GatewayProcess {
    fn abort_tasks(&mut self) {
        if let Some(task) = self.health_task.take() {
            task.abort();
        }
        if let Some(task) = self.stale_task.take() {
            task.abort();
        }
    }
}
