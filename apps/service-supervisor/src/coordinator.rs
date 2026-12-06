use crate::cancellation::{CancelOutcome, OperationCancellationRegistry};
use crate::config::SupervisorConfig;
use crate::definition::ServiceDefinition;
use crate::observation::ObservationStore;
use crate::operation_action::wire_name;
use crate::operations_contract::{
    AppServerObservation, AuditOutcome, AuditSeverity, EventSeverity, LifecycleState,
    OperationAction, OperationStatus, PROTOCOL_MAJOR, PROTOCOL_MAJOR_HEADER, ServiceEventKind,
    ServiceId, ServiceOperation, ServiceOperationRequest,
};
use crate::persistence::StateStore;
use crate::runtime::RootServiceRuntime;
use crate::settings::HealthSchedule;
use crate::stack::{StackOperationCoordinator, SubmittedStackOperation};
use reqwest::Client;
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::Mutex;
use tracing::error;

pub use crate::runtime::OperationRejection;

const OPERATION_POLL_INTERVAL: Duration = Duration::from_millis(25);

#[derive(Debug, Clone)]
pub enum SubmittedOperation {
    Accepted(ServiceOperation),
    Duplicate(ServiceOperation),
}

#[derive(Clone)]
pub struct ServiceRuntimeCoordinator {
    gateway: RootServiceRuntime,
    host_agent: RootServiceRuntime,
    observations: ObservationStore,
    submission_gate: Arc<Mutex<()>>,
    host_management: crate::definition::ManagementEndpointSpec,
    operation_client: Client,
    stack: StackOperationCoordinator,
    cancellations: OperationCancellationRegistry,
}

impl ServiceRuntimeCoordinator {
    pub fn start(
        config: &SupervisorConfig,
        observations: ObservationStore,
        state_store: StateStore,
        host_management_port: u16,
        host_management_token: &str,
        health_schedule: HealthSchedule,
    ) -> Self {
        let host_agent_definition =
            ServiceDefinition::host_agent(config, host_management_port, host_management_token);
        let host_management = host_agent_definition
            .management
            .clone()
            .expect("Host Agent definition must include management endpoint");
        let cancellations = OperationCancellationRegistry::from_env();
        let gateway = RootServiceRuntime::start(
            config,
            observations.clone(),
            state_store.clone(),
            health_schedule.clone(),
            cancellations.clone(),
        );
        let host_agent = RootServiceRuntime::new(
            host_agent_definition,
            observations.clone(),
            state_store.clone(),
            config,
            health_schedule,
            cancellations.clone(),
        );
        let submission_gate = Arc::new(Mutex::new(()));
        let stack = StackOperationCoordinator::new(
            gateway.clone(),
            host_agent.clone(),
            observations.clone(),
            state_store,
            submission_gate.clone(),
            cancellations.clone(),
        );
        Self {
            gateway,
            host_agent,
            observations,
            submission_gate,
            host_management,
            stack,
            cancellations,
            operation_client: Client::builder()
                .no_proxy()
                .redirect(reqwest::redirect::Policy::none())
                .timeout(Duration::from_secs(5))
                .build()
                .expect("build Host Agent operation client"),
        }
    }

    pub fn gateway_runtime(&self) -> RootServiceRuntime {
        self.gateway.clone()
    }

    pub fn host_agent_runtime(&self) -> RootServiceRuntime {
        self.host_agent.clone()
    }

    pub async fn shutdown_managed_stack(&self) {
        self.host_agent.shutdown_for_supervisor_exit().await;
        self.gateway.shutdown_for_supervisor_exit().await;
    }

    pub async fn choose_stack_operation(
        &self,
        operation_id: &str,
        choice: crate::operations_contract::StackChoice,
        confirmation: &str,
    ) -> Result<ServiceOperation, OperationRejection> {
        self.stack.choose(operation_id, choice, confirmation).await
    }

    pub async fn submit_stack_operation(
        &self,
        client_operation_id: &str,
        action: OperationAction,
        confirmation: Option<&str>,
    ) -> Result<SubmittedStackOperation, OperationRejection> {
        self.stack
            .submit(client_operation_id, action, confirmation)
            .await
    }

    pub async fn submit_operation(
        &self,
        service_id: ServiceId,
        client_operation_id: &str,
        action: OperationAction,
        confirmation: Option<&str>,
    ) -> Result<SubmittedOperation, OperationRejection> {
        let _submission = self.submission_gate.lock().await;
        if let Some(existing) = self.observations.operation_for_client(client_operation_id) {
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
            let operation = self
                .observations
                .create_operation(client_operation_id, service_id, action)
                .map_err(|error| OperationRejection {
                    code: "invalid_operation",
                    message: format!("The Service Operation could not be persisted: {error:#}"),
                    remediation: "Verify current-Owner access to the Operations data directory and retry.",
                })?;
            let completed = self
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

        let (runtime, gate) = match service_id {
            ServiceId::Gateway => {
                self.gateway.validate_action(action)?;
                (
                    Some(self.gateway.clone()),
                    Some(self.gateway.try_operation_gate()?),
                )
            }
            ServiceId::HostAgent => {
                self.host_agent.validate_action(action)?;
                (
                    Some(self.host_agent.clone()),
                    Some(self.host_agent.try_operation_gate()?),
                )
            }
            ServiceId::CodexAppServer => {
                self.validate_nested_action(action)?;
                (None, Some(self.host_agent.try_operation_gate()?))
            }
        };

        let operation = self
            .observations
            .create_operation(client_operation_id, service_id, action)
            .map_err(|error| OperationRejection {
                code: "invalid_operation",
                message: format!("The Service Operation could not be persisted: {error:#}"),
                remediation: "Verify current-Owner access to the Operations data directory and retry.",
            })?;
        self.cancellations.register(&operation.id);
        if service_id == ServiceId::CodexAppServer {
            self.observations.record_service_event_for_operation(
                &operation,
                ServiceEventKind::Process,
                EventSeverity::Info,
                "Codex app-server restart was requested through Host Agent.",
            );
        }
        let accepted = operation.clone();
        let coordinator = self.clone();
        let confirmation = confirmation.map(ToString::to_string);
        tokio::spawn(async move {
            let nested = runtime.is_none();
            let result = if let Some(runtime) = runtime {
                runtime
                    .run_action(&operation.id, action, gate.expect("root gate"))
                    .await
            } else {
                coordinator
                    .run_app_server_operation(
                        operation.clone(),
                        gate.expect("nested operation gate"),
                        confirmation,
                    )
                    .await
            };
            if let Err(error) = result {
                error!(%error, operation_id = %operation.id, "Service Operation failed");
                coordinator.observations.update_operation(
                    &operation.id,
                    OperationStatus::Failed,
                    1.0,
                    format!("Service Operation failed: {error:#}"),
                );
                if nested {
                    coordinator.observations.record_service_event_for_operation(
                        &operation,
                        ServiceEventKind::Process,
                        EventSeverity::Error,
                        &format!("Codex app-server Service Operation failed: {error:#}"),
                    );
                    coordinator.observations.record_operation_audit(
                        &operation,
                        AuditOutcome::Failed,
                        format!(
                            "Codex app-server {} failed: {error:#}",
                            wire_name(operation.action)
                        ),
                        AuditSeverity::High,
                    );
                } else if operation.service_id.is_some() {
                    coordinator.observations.record_service_event_for_operation(
                        &operation,
                        ServiceEventKind::Process,
                        EventSeverity::Error,
                        &format!("Service Operation failed: {error:#}"),
                    );
                }
            }
            coordinator.cancellations.clear(&operation.id);
        });
        Ok(SubmittedOperation::Accepted(accepted))
    }

    pub async fn cancel_operation(
        &self,
        operation_id: &str,
    ) -> Result<ServiceOperation, OperationRejection> {
        let operation =
            self.observations
                .operation(operation_id)
                .ok_or_else(|| OperationRejection {
                    code: "operation_not_found",
                    message: "The requested Service Operation is not available.".to_string(),
                    remediation: "Refresh the operation and retry.",
                })?;
        if is_terminal(operation.status) {
            return Err(OperationRejection {
                code: "operation_terminal",
                message: "The Service Operation is already terminal and cannot be cancelled."
                    .to_string(),
                remediation: "Inspect the operation result instead of attempting cancellation.",
            });
        }
        match self.cancellations.cancel(operation_id) {
            Some(CancelOutcome::Cancelled) => {
                if operation.service_id.is_none() {
                    return Ok(self.stack.mark_cancelled_pre_mutation(operation));
                }
                let cancelled = self
                    .observations
                    .update_operation(
                        operation_id,
                        OperationStatus::Cancelled,
                        1.0,
                        "Cancelled before an irreversible process mutation.",
                    )
                    .expect("cancelled operation exists");
                self.observations.record_service_event_for_operation(
                    &cancelled,
                    ServiceEventKind::Process,
                    EventSeverity::Warning,
                    "Service Operation cancelled before process mutation.",
                );
                self.observations.record_operation_audit(
                    &cancelled,
                    AuditOutcome::Failed,
                    "Owner cancelled the Service Operation before process mutation.",
                    AuditSeverity::High,
                );
                Ok(cancelled)
            }
            Some(CancelOutcome::TooLate) => Err(OperationRejection {
                code: "operation_too_late",
                message: "The Service Operation has reached an irreversible process mutation."
                    .to_string(),
                remediation: "Wait for the operation to finish and inspect its result.",
            }),
            None => Err(OperationRejection {
                code: "operation_too_late",
                message: "The Supervisor cannot prove that the Service Operation is still before an irreversible process mutation.".to_string(),
                remediation: "Wait for the operation to finish and inspect its result.",
            }),
        }
    }

    fn validate_nested_action(&self, action: OperationAction) -> Result<(), OperationRejection> {
        if action != OperationAction::Restart {
            return Err(OperationRejection {
                code: "operation_not_supported",
                message: "The Host Agent owns Codex app-server and supports only inspect and restart for it.".to_string(),
                remediation: "Use Restart on Codex app-server, or Restart/Force Stop Host Agent when the nested service cannot recover.",
            });
        }
        let observation = self
            .observations
            .service(ServiceId::CodexAppServer)
            .ok_or_else(|| OperationRejection {
                code: "service_not_found",
                message: "Codex app-server is not registered.".to_string(),
                remediation: "Refresh the Service Tree and retry.",
            })?;
        if observation.lifecycle_state == LifecycleState::StopTimedOut {
            return Err(OperationRejection {
                code: "operation_not_supported",
                message: "The previous app-server generation did not stop gracefully and is still observable.".to_string(),
                remediation: "Restart or Force Stop Host Agent. The Supervisor never controls the app-server by PID.",
            });
        }
        Ok(())
    }

    async fn run_app_server_operation(
        &self,
        operation: ServiceOperation,
        gate: tokio::sync::OwnedMutexGuard<()>,
        confirmation: Option<String>,
    ) -> anyhow::Result<()> {
        if !self.cancellations.claim_mutation(&operation.id).await {
            return Ok(());
        }
        let request = ServiceOperationRequest {
            client_operation_id: operation.client_operation_id.clone(),
            action: operation.action,
            confirmation,
        };
        let response = self
            .operation_client
            .post(&self.host_management.app_server_operations_url)
            .bearer_auth(&self.host_management.token)
            .header(PROTOCOL_MAJOR_HEADER, PROTOCOL_MAJOR.to_string())
            .json(&request)
            .send()
            .await?;
        let status = response.status();
        if !status.is_success() {
            let body = response.text().await.unwrap_or_default();
            anyhow::bail!("Host Agent rejected the nested operation ({status}): {body}");
        }
        let mut remote = response.json::<ServiceOperation>().await?;
        self.observations.update_operation(
            &operation.id,
            OperationStatus::Running,
            0.35,
            "Host Agent accepted the nested app-server restart.",
        );

        while !is_terminal(remote.status) {
            tokio::time::sleep(OPERATION_POLL_INTERVAL).await;
            let response = self
                .operation_client
                .get(format!(
                    "{}/{}",
                    self.host_management.app_server_operations_url, remote.id
                ))
                .bearer_auth(&self.host_management.token)
                .header(PROTOCOL_MAJOR_HEADER, PROTOCOL_MAJOR.to_string())
                .send()
                .await?;
            if !response.status().is_success() {
                anyhow::bail!(
                    "Host Agent nested operation lookup failed with {}",
                    response.status()
                );
            }
            remote = response.json::<ServiceOperation>().await?;
            self.observations.update_operation(
                &operation.id,
                OperationStatus::Running,
                0.35 + remote.progress.clamp(0.0, 1.0) * 0.5,
                remote
                    .message
                    .clone()
                    .unwrap_or_else(|| "Host Agent is restarting Codex app-server.".to_string()),
            );
        }

        let _ = self.refresh_app_server_observation().await;
        match remote.status {
            OperationStatus::Succeeded => {
                drop(gate);
                self.observations.update_operation(
                    &operation.id,
                    OperationStatus::Succeeded,
                    1.0,
                    remote
                        .message
                        .unwrap_or_else(|| "Codex app-server restarted.".to_string()),
                );
                self.observations.record_service_event_for_operation(
                    &operation,
                    ServiceEventKind::Process,
                    EventSeverity::Info,
                    "Codex app-server restart succeeded through Host Agent.",
                );
                self.observations.record_operation_audit(
                    &operation,
                    AuditOutcome::Succeeded,
                    "Owner confirmed app-server restart; Host Agent initialized a replacement generation.",
                    AuditSeverity::High,
                );
            }
            OperationStatus::StopTimedOut => {
                drop(gate);
                self.observations.update_operation(
                    &operation.id,
                    OperationStatus::StopTimedOut,
                    1.0,
                    remote.message.unwrap_or_else(|| {
                        "Codex app-server did not stop gracefully; the old generation remains observable."
                            .to_string()
                    }),
                );
                self.observations.record_service_event_for_operation(
                    &operation,
                    ServiceEventKind::Process,
                    EventSeverity::Warning,
                    "Codex app-server restart timed out without an implicit Force Stop. Restart or Force Stop Host Agent.",
                );
                self.observations.record_operation_audit(
                    &operation,
                    AuditOutcome::Failed,
                    "Owner confirmed app-server restart, but graceful termination timed out; the old generation was retained.",
                    AuditSeverity::High,
                );
            }
            OperationStatus::Cancelled => {
                drop(gate);
                self.observations.update_operation(
                    &operation.id,
                    OperationStatus::Cancelled,
                    1.0,
                    remote.message.unwrap_or_else(|| {
                        "Host Agent cancelled the app-server restart.".to_string()
                    }),
                );
                self.observations.record_operation_audit(
                    &operation,
                    AuditOutcome::Failed,
                    "Host Agent cancelled the app-server restart.",
                    AuditSeverity::High,
                );
            }
            _ => {
                drop(gate);
                let message = remote.message.unwrap_or_else(|| {
                    "Host Agent could not restart Codex app-server.".to_string()
                });
                self.observations.update_operation(
                    &operation.id,
                    OperationStatus::Failed,
                    1.0,
                    message.clone(),
                );
                self.observations.record_service_event_for_operation(
                    &operation,
                    ServiceEventKind::Process,
                    EventSeverity::Error,
                    &message,
                );
                self.observations.record_operation_audit(
                    &operation,
                    AuditOutcome::Failed,
                    message,
                    AuditSeverity::High,
                );
            }
        }
        Ok(())
    }

    async fn refresh_app_server_observation(&self) -> anyhow::Result<()> {
        let response = self
            .operation_client
            .get(&self.host_management.app_server_url)
            .bearer_auth(&self.host_management.token)
            .header(PROTOCOL_MAJOR_HEADER, PROTOCOL_MAJOR.to_string())
            .send()
            .await?;
        if !response.status().is_success() {
            anyhow::bail!(
                "Host Agent app-server observation failed: {}",
                response.status()
            );
        }
        let observation = response.json::<AppServerObservation>().await?;
        self.observations.update_app_server(&observation);
        Ok(())
    }
}

fn is_terminal(status: OperationStatus) -> bool {
    matches!(
        status,
        OperationStatus::Succeeded
            | OperationStatus::Failed
            | OperationStatus::Cancelled
            | OperationStatus::StopTimedOut
    )
}
