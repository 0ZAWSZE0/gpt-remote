use crate::definition::ServiceDefinition;
use crate::health::{probe_gateway, probe_host_agent};
use crate::observation::ObservationStore;
use crate::operations_contract::{
    AuditOutcome, DesiredState, FailureCategory, GatewayConnectivity, LifecycleState,
    OperationAction, OperationStatus, ServiceId,
};
use crate::process::ManagedInstance;
use reqwest::Client;
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::sync::{Mutex, OwnedMutexGuard};
use tokio::task::JoinHandle;
use tracing::error;

const OPERATION_POLL_INTERVAL: Duration = Duration::from_millis(25);

#[derive(Clone)]
pub struct RootServiceRuntime {
    inner: Arc<RootServiceRuntimeInner>,
}

struct RootServiceRuntimeInner {
    definition: ServiceDefinition,
    observations: ObservationStore,
    process: Arc<Mutex<RootProcess>>,
    operation_gate: Arc<Mutex<()>>,
    start_timeout: Duration,
    stop_timeout: Duration,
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
        definition: ServiceDefinition,
        observations: ObservationStore,
        start_timeout: Duration,
        stop_timeout: Duration,
    ) -> Self {
        let runtime = Self {
            inner: Arc::new(RootServiceRuntimeInner {
                definition,
                observations,
                process: Arc::new(Mutex::new(RootProcess::default())),
                operation_gate: Arc::new(Mutex::new(())),
                start_timeout,
                stop_timeout,
            }),
        };
        runtime.spawn_process_monitor();

        let bootstrap = runtime.clone();
        tokio::spawn(async move {
            let gate = bootstrap.inner.operation_gate.clone().lock_owned().await;
            if let Err(error) = bootstrap.start_and_wait(None, gate).await {
                error!(
                    %error,
                    service = service_label(bootstrap.service_id()),
                    "Managed Service bootstrap start failed"
                );
            }
        });
        runtime
    }

    pub fn service_id(&self) -> ServiceId {
        self.inner.definition.service_id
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

    pub fn validate_action(&self, action: OperationAction) -> Result<(), OperationRejection> {
        let label = service_label(self.service_id());
        let Some(observation) = self.inner.observations.service(self.service_id()) else {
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
                message: format!(
                    "The {label} did not stop gracefully and can only be Force Stopped."
                ),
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
                message: format!("The {label} is not in a state that can be started."),
                remediation: "Inspect the current state or use Restart.",
            });
        }
        if action == OperationAction::Stop
            && observation.instance_kind.is_none()
            && observation.lifecycle_state == LifecycleState::Stopped
        {
            return Err(OperationRejection {
                code: "invalid_operation",
                message: format!("The {label} is already stopped."),
                remediation: "No stop operation is needed.",
            });
        }
        if action == OperationAction::ForceStop && observation.instance_kind.is_none() {
            return Err(OperationRejection {
                code: "invalid_operation",
                message: format!("The {label} has no Managed Instance to force stop."),
                remediation: "Inspect the current state before retrying.",
            });
        }
        if matches!(action, OperationAction::StartAll | OperationAction::StopAll) {
            return Err(OperationRejection {
                code: "operation_not_supported",
                message: "Stack Operations are handled separately from a root Service Operation."
                    .to_string(),
                remediation: "Submit the stack operation through its dedicated route.",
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
            _ => anyhow::bail!("unsupported root Service Operation action"),
        }
    }

    async fn run_start(&self, operation_id: &str, gate: OwnedMutexGuard<()>) -> anyhow::Result<()> {
        self.start_and_wait(Some(operation_id), gate).await
    }

    async fn run_stop(&self, operation_id: &str, gate: OwnedMutexGuard<()>) -> anyhow::Result<()> {
        let (stopped, gate) = self
            .graceful_stop(operation_id, DesiredState::Stopped, gate)
            .await?;
        if let Some(gate) = gate {
            drop(gate);
        }
        if stopped {
            self.inner.observations.update_operation(
                operation_id,
                OperationStatus::Succeeded,
                1.0,
                format!(
                    "{} stopped after a graceful shutdown.",
                    service_label(self.service_id())
                ),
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
        let gate = gate.expect("stopped Service retains its operation gate");
        self.inner.observations.update_operation(
            operation_id,
            OperationStatus::Running,
            0.65,
            format!(
                "{} stopped gracefully; waiting for the replacement instance to become healthy.",
                service_label(self.service_id())
            ),
        );
        self.start_and_wait(Some(operation_id), gate).await
    }

    async fn run_force_stop(
        &self,
        operation_id: &str,
        gate: OwnedMutexGuard<()>,
    ) -> anyhow::Result<()> {
        let service_id = self.service_id();
        let label = service_label(service_id);
        let operation = self
            .inner
            .observations
            .operation(operation_id)
            .ok_or_else(|| anyhow::anyhow!("operation disappeared"))?;
        let mut process = self.inner.process.lock().await;
        let generation = process.generation;
        let Some(instance) = process.instance.as_mut() else {
            anyhow::bail!("{label} Managed Instance is no longer available");
        };
        self.inner
            .observations
            .mark_stopping(service_id, generation, DesiredState::Stopped);
        if let Err(error) = instance.force_terminate().await {
            drop(gate);
            self.inner.observations.mark_stop_timed_out(
                service_id,
                generation,
                DesiredState::Stopped,
            );
            self.inner.observations.update_operation(
                operation_id,
                OperationStatus::Failed,
                1.0,
                format!("{label} Force Stop failed: {error:#}"),
            );
            self.inner.observations.record_force_stop_audit(
                &operation,
                AuditOutcome::Failed,
                format!("Force Stop of {label} failed: {error:#}"),
            );
            return Ok(());
        }

        let deadline = Instant::now() + Duration::from_secs(5);
        loop {
            match instance.status() {
                Ok(Some(_)) => {
                    process.instance.take();
                    process.abort_tasks();
                    drop(gate);
                    self.inner.observations.mark_stopped(
                        service_id,
                        generation,
                        DesiredState::Stopped,
                        &format!("{label} was force stopped after confirmation."),
                    );
                    self.mark_nested_unavailable();
                    self.inner.observations.update_operation(
                        operation_id,
                        OperationStatus::Succeeded,
                        1.0,
                        format!("{label} and its process tree were force stopped."),
                    );
                    self.inner.observations.record_force_stop_audit(
                        &operation,
                        AuditOutcome::Succeeded,
                        format!("Owner confirmed Force Stop; {label} process tree was terminated."),
                    );
                    return Ok(());
                }
                Ok(None) if Instant::now() < deadline => {
                    tokio::time::sleep(OPERATION_POLL_INTERVAL).await;
                }
                Ok(None) => {
                    drop(gate);
                    self.inner.observations.mark_stop_timed_out(
                        service_id,
                        generation,
                        DesiredState::Stopped,
                    );
                    self.inner.observations.update_operation(
                        operation_id,
                        OperationStatus::Failed,
                        1.0,
                        format!("Force Stop was requested but {label} did not exit."),
                    );
                    self.inner.observations.record_force_stop_audit(
                        &operation,
                        AuditOutcome::Failed,
                        format!("Owner confirmed Force Stop, but {label} did not exit."),
                    );
                    return Ok(());
                }
                Err(error) => {
                    drop(gate);
                    self.inner.observations.mark_stop_timed_out(
                        service_id,
                        generation,
                        DesiredState::Stopped,
                    );
                    self.inner.observations.update_operation(
                        operation_id,
                        OperationStatus::Failed,
                        1.0,
                        format!("Could not verify {label} Force Stop result: {error:#}"),
                    );
                    self.inner.observations.record_force_stop_audit(
                        &operation,
                        AuditOutcome::Failed,
                        format!("{label} Force Stop result could not be verified: {error:#}"),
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
        let service_id = self.service_id();
        let label = service_label(service_id);
        let generation = self.spawn_instance(operation_id).await?;
        if let Some(operation_id) = operation_id {
            self.inner.observations.update_operation(
                operation_id,
                OperationStatus::Running,
                0.35,
                format!("{label} process started; waiting for three successful health probes."),
            );
        }

        let deadline = Instant::now() + self.inner.start_timeout;
        loop {
            if self.inner.observations.is_healthy(service_id, generation) {
                self.inner
                    .observations
                    .mark_start_succeeded(service_id, generation);
                drop(gate);
                if let Some(operation_id) = operation_id {
                    self.inner.observations.update_operation(
                        operation_id,
                        OperationStatus::Succeeded,
                        1.0,
                        format!("{label} start succeeded after reaching healthy state."),
                    );
                }
                return Ok(());
            }
            match self
                .inner
                .observations
                .lifecycle_state(service_id, generation)
            {
                Some(
                    LifecycleState::Stopped | LifecycleState::Failed | LifecycleState::Unknown,
                ) => anyhow::bail!("{label} exited before reaching healthy state"),
                _ if Instant::now() >= deadline => {
                    drop(gate);
                    if let Some(operation_id) = operation_id {
                        self.inner.observations.update_operation(
                            operation_id,
                            OperationStatus::Failed,
                            1.0,
                            format!(
                                "{label} did not become healthy within the {} health window; the process was left running for inspection.",
                                duration_label(self.inner.start_timeout)
                            ),
                        );
                    }
                    return Ok(());
                }
                _ => tokio::time::sleep(OPERATION_POLL_INTERVAL).await,
            }
        }
    }

    async fn spawn_instance(&self, operation_id: Option<&str>) -> anyhow::Result<u64> {
        let service_id = self.service_id();
        let label = service_label(service_id);
        let mut process = self.inner.process.lock().await;
        if process.instance.is_some() {
            anyhow::bail!("{label} already has a Managed Instance");
        }
        process.abort_tasks();
        let generation = self.inner.observations.begin_start(service_id);
        let instance = match ManagedInstance::spawn(&self.inner.definition) {
            Ok(instance) => instance,
            Err(error) => {
                let message = format!("{label} process failed to start: {error:#}");
                self.inner.observations.mark_spawn_failed(
                    service_id,
                    generation,
                    &message,
                    failure_category(service_id),
                );
                self.mark_nested_unavailable();
                anyhow::bail!(message);
            }
        };
        let identity = instance.identity().clone();
        self.inner.observations.mark_running(
            service_id,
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
                    "{label} process {} started as a Managed Instance.",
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
            .expect("build Managed Service health client");
        let health_store = self.inner.observations.clone();
        let expected_instance_id = expected_instance_id.to_string();
        let service_id = self.service_id();
        let definition = self.inner.definition.clone();
        let health_task = tokio::spawn(async move {
            tokio::time::sleep(health.startup_interval).await;
            loop {
                match service_id {
                    ServiceId::Gateway => {
                        let report = probe_gateway(&client, &health, &expected_instance_id).await;
                        health_store.record_probe(
                            service_id,
                            generation,
                            report.result,
                            report.failure_category,
                            report.checked_at,
                        );
                    }
                    ServiceId::HostAgent => {
                        let management = definition
                            .management
                            .as_ref()
                            .expect("Host Agent definition must include management endpoint");
                        let report =
                            probe_host_agent(&client, management, &expected_instance_id).await;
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
                        } else {
                            let category = report
                                .failure_category
                                .unwrap_or(FailureCategory::HostAgentUnreachable);
                            health_store.mark_app_server_unavailable(
                                category,
                                "Codex app-server cannot be observed without valid Host Agent health evidence.",
                            );
                        }
                    }
                    ServiceId::CodexAppServer => break,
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
        let stale_task = tokio::spawn(async move {
            let mut ticker = tokio::time::interval(stale_interval);
            ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
            loop {
                ticker.tick().await;
                stale_store.mark_stale(service_id, generation, stale_after);
            }
        });
        (health_task, stale_task)
    }

    async fn graceful_stop(
        &self,
        operation_id: &str,
        desired_after_stop: DesiredState,
        gate: OwnedMutexGuard<()>,
    ) -> anyhow::Result<(bool, Option<OwnedMutexGuard<()>>)> {
        let service_id = self.service_id();
        let label = service_label(service_id);
        let mut process = self.inner.process.lock().await;
        let generation = process.generation;
        let Some(instance) = process.instance.as_mut() else {
            self.inner.observations.mark_stopped(
                service_id,
                generation,
                desired_after_stop,
                &format!("{label} is already stopped."),
            );
            return Ok((true, Some(gate)));
        };
        self.inner
            .observations
            .mark_stopping(service_id, generation, desired_after_stop);
        self.inner.observations.update_operation(
            operation_id,
            OperationStatus::Running,
            0.35,
            "Graceful shutdown was requested through the fixed Supervisor control channel.",
        );
        if let Err(error) = instance.request_shutdown() {
            drop(gate);
            self.inner
                .observations
                .mark_stop_timed_out(service_id, generation, desired_after_stop);
            self.inner.observations.update_operation(
                operation_id,
                OperationStatus::Failed,
                1.0,
                format!("{label} control channel failed; Force Stop is required: {error:#}"),
            );
            return Ok((false, None));
        }

        let deadline = Instant::now() + self.inner.stop_timeout;
        loop {
            match instance.status() {
                Ok(Some(_)) => {
                    process.instance.take();
                    process.abort_tasks();
                    self.inner.observations.mark_stopped(
                        service_id,
                        generation,
                        desired_after_stop,
                        &format!("{label} stopped after the graceful shutdown command."),
                    );
                    self.mark_nested_unavailable();
                    return Ok((true, Some(gate)));
                }
                Ok(None) if Instant::now() < deadline => {
                    tokio::time::sleep(OPERATION_POLL_INTERVAL).await;
                }
                Ok(None) => {
                    drop(gate);
                    self.inner.observations.mark_stop_timed_out(
                        service_id,
                        generation,
                        desired_after_stop,
                    );
                    self.inner.observations.update_operation(
                        operation_id,
                        OperationStatus::StopTimedOut,
                        1.0,
                        format!(
                            "{label} did not stop within {}. It remains running; Force Stop is required.",
                            duration_label(self.inner.stop_timeout)
                        ),
                    );
                    return Ok((false, None));
                }
                Err(error) => {
                    drop(gate);
                    self.inner.observations.mark_stop_timed_out(
                        service_id,
                        generation,
                        desired_after_stop,
                    );
                    self.inner.observations.update_operation(
                        operation_id,
                        OperationStatus::Failed,
                        1.0,
                        format!(
                            "Could not verify {label} graceful stop: {error:#}. Force Stop is required."
                        ),
                    );
                    return Ok((false, None));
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
                            runtime.service_id(),
                            generation,
                            &status,
                            failure_category(runtime.service_id()),
                        );
                        runtime.mark_nested_unavailable();
                    }
                    Ok(None) => {}
                    Err(error) => {
                        let generation = process.generation;
                        process.instance.take();
                        process.abort_tasks();
                        drop(process);
                        error!(
                            %error,
                            service = service_label(runtime.service_id()),
                            "could not query Managed Service process status"
                        );
                        runtime.inner.observations.process_exited(
                            runtime.service_id(),
                            generation,
                            &format!("status query failed: {error:#}"),
                            failure_category(runtime.service_id()),
                        );
                        runtime.mark_nested_unavailable();
                    }
                }
            }
        });
    }

    fn mark_nested_unavailable(&self) {
        if self.service_id() == ServiceId::HostAgent {
            self.inner.observations.mark_app_server_unavailable(
                FailureCategory::HostAgentUnreachable,
                "Codex app-server cannot be observed because Host Agent is not available.",
            );
        }
    }
}

fn failure_category(service_id: ServiceId) -> FailureCategory {
    match service_id {
        ServiceId::Gateway => FailureCategory::GatewayUnreachable,
        ServiceId::HostAgent | ServiceId::CodexAppServer => FailureCategory::HostAgentUnreachable,
    }
}

fn service_label(service_id: ServiceId) -> &'static str {
    match service_id {
        ServiceId::Gateway => "Gateway",
        ServiceId::HostAgent => "Host Agent",
        ServiceId::CodexAppServer => "Codex app-server",
    }
}

fn stale_interval(stale_after: Duration) -> Duration {
    stale_after
        .checked_div(5)
        .unwrap_or(Duration::from_secs(1))
        .min(Duration::from_secs(1))
        .max(Duration::from_millis(10))
}

fn duration_label(duration: Duration) -> String {
    if duration.as_millis().is_multiple_of(1_000) {
        format!("{} seconds", duration.as_secs())
    } else {
        format!("{} ms", duration.as_millis())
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
