use crate::cancellation::OperationCancellationRegistry;
use crate::observation::ObservationStore;
use crate::operation_action::wire_name;
use crate::operations_contract::{
    AuditOutcome, AuditSeverity, EventSeverity, FailureCategory, HealthState, InstanceKind,
    LifecycleState, OperationAction, OperationStatus, ServiceEventKind, ServiceId,
    ServiceOperation, StackChoice, StackChoicePrompt, StackOperationView, StackStep,
    StackStepStatus,
};
use crate::persistence::StateStore;
use crate::runtime::{OperationRejection, RootServiceRuntime, StackStartOutcome, StackStopOutcome};
use chrono::{SecondsFormat, Utc};
use std::collections::HashMap;
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::sync::{Mutex, Notify, OwnedMutexGuard};
use tracing::error;
use uuid::Uuid;

const STACK_POLL_INTERVAL: Duration = Duration::from_millis(25);

#[derive(Debug, Clone)]
pub enum SubmittedStackOperation {
    Accepted(ServiceOperation),
    Duplicate(ServiceOperation),
}

#[derive(Clone)]
pub struct StackOperationCoordinator {
    gateway: RootServiceRuntime,
    host_agent: RootServiceRuntime,
    observations: ObservationStore,
    state_store: StateStore,
    submission_gate: Arc<Mutex<()>>,
    choices: Arc<Mutex<HashMap<String, ChoiceSlot>>>,
    cancellations: OperationCancellationRegistry,
}

struct ChoiceSlot {
    selected: Option<StackChoice>,
    notify: Arc<Notify>,
}

impl StackOperationCoordinator {
    pub fn new(
        gateway: RootServiceRuntime,
        host_agent: RootServiceRuntime,
        observations: ObservationStore,
        state_store: StateStore,
        submission_gate: Arc<Mutex<()>>,
        cancellations: OperationCancellationRegistry,
    ) -> Self {
        Self {
            gateway,
            host_agent,
            observations,
            state_store,
            submission_gate,
            choices: Arc::new(Mutex::new(HashMap::new())),
            cancellations,
        }
    }

    pub async fn submit(
        &self,
        client_operation_id: &str,
        action: OperationAction,
        confirmation: Option<&str>,
    ) -> Result<SubmittedStackOperation, OperationRejection> {
        if !matches!(action, OperationAction::StartAll | OperationAction::StopAll) {
            return Err(OperationRejection {
                code: "operation_not_supported",
                message: "Only Start all and Stop all are accepted by the Stack Operation route."
                    .to_string(),
                remediation: "Use a Managed Service operation route for this action.",
            });
        }
        if confirmation != Some(wire_name(action)) {
            return Err(OperationRejection {
                code: "confirmation_required",
                message:
                    "The Stack Operation requires the exact confirmation value for this action."
                        .to_string(),
                remediation: "Confirm the complete Stack Operation in the Operations App and retry.",
            });
        }

        let _submission = self.submission_gate.lock().await;
        if let Some(existing) = self.observations.operation_for_client(client_operation_id) {
            if existing.service_id.is_none() && existing.action == action {
                return Ok(SubmittedStackOperation::Duplicate(existing));
            }
            return Err(OperationRejection {
                code: "invalid_operation",
                message: "The client operation ID was already used for a different request."
                    .to_string(),
                remediation: "Generate a new client operation ID for each distinct request.",
            });
        }
        if let Ok(Some(existing)) = self
            .state_store
            .stack_operation_for_client(client_operation_id)
        {
            if existing.action == action {
                return Ok(SubmittedStackOperation::Duplicate(existing));
            }
            return Err(OperationRejection {
                code: "invalid_operation",
                message: "The client operation ID was already used for a different request."
                    .to_string(),
                remediation: "Generate a new client operation ID for each distinct request.",
            });
        }

        self.preflight()?;
        let gateway_claim = self.gateway.try_operation_gate()?;
        let host_agent_claim = self.host_agent.try_operation_gate()?;

        let operation = build_operation(client_operation_id, action);
        self.state_store
            .upsert_stack_operation(&operation)
            .map_err(|error| OperationRejection {
                code: "supervisor_unavailable",
                message: format!("Could not persist the Stack Operation: {error:#}"),
                remediation: "Check local Supervisor storage and retry.",
            })?;
        self.choices.lock().await.insert(
            operation.id.clone(),
            ChoiceSlot {
                selected: None,
                notify: Arc::new(Notify::new()),
            },
        );
        self.observations
            .register_stack_operation(operation.clone());
        self.cancellations.register(&operation.id);
        let accepted = operation.clone();
        let coordinator = self.clone();
        tokio::spawn(async move {
            match action {
                OperationAction::StartAll => {
                    coordinator
                        .run_start_all(operation, gateway_claim, host_agent_claim)
                        .await;
                }
                OperationAction::StopAll => {
                    coordinator
                        .run_stop_all(operation, gateway_claim, host_agent_claim)
                        .await;
                }
                _ => unreachable!("stack action validated"),
            }
        });
        Ok(SubmittedStackOperation::Accepted(accepted))
    }

    pub async fn choose(
        &self,
        operation_id: &str,
        choice: StackChoice,
        confirmation: &str,
    ) -> Result<ServiceOperation, OperationRejection> {
        let expected_confirmation = match choice {
            StackChoice::ForceStop => "force-stop:host-agent",
            StackChoice::ContinueWithoutGateway => "continue-without-gateway",
        };
        if confirmation != expected_confirmation {
            return Err(OperationRejection {
                code: "confirmation_required",
                message: "The timeout choice requires its exact confirmation phrase.".to_string(),
                remediation: "Complete the timeout-choice confirmation and retry.",
            });
        }
        let operation =
            self.observations
                .operation(operation_id)
                .ok_or_else(|| OperationRejection {
                    code: "invalid_operation",
                    message: "The Stack Operation is not available.".to_string(),
                    remediation: "Refresh the operation before retrying.",
                })?;
        let mut choices = self.choices.lock().await;
        let Some(slot) = choices.get_mut(operation_id) else {
            return Err(OperationRejection {
                code: "operation_in_progress",
                message: "The Stack Operation is not waiting for an Owner choice.".to_string(),
                remediation: "Inspect the current operation state before retrying.",
            });
        };
        if let Some(selected) = slot.selected {
            if selected == choice {
                return Ok(operation);
            }
            return Err(OperationRejection {
                code: "operation_in_progress",
                message: "A different timeout choice was already accepted.".to_string(),
                remediation: "Wait for the accepted choice to complete.",
            });
        }
        if operation.status != OperationStatus::WaitingForUserChoice {
            return Err(OperationRejection {
                code: "operation_in_progress",
                message: "The Stack Operation is not waiting for an Owner choice.".to_string(),
                remediation: "Inspect the current operation state before retrying.",
            });
        }
        slot.selected = Some(choice);
        slot.notify.notify_waiters();
        Ok(operation)
    }

    async fn wait_for_choice(&self, operation_id: &str) -> Option<StackChoice> {
        loop {
            let notify = {
                let choices = self.choices.lock().await;
                let slot = choices.get(operation_id)?;
                if let Some(selected) = slot.selected {
                    return Some(selected);
                }
                slot.notify.clone()
            };
            notify.notified().await;
        }
    }

    fn preflight(&self) -> Result<(), OperationRejection> {
        for service_id in [
            ServiceId::Gateway,
            ServiceId::HostAgent,
            ServiceId::CodexAppServer,
        ] {
            let observation =
                self.observations
                    .service(service_id)
                    .ok_or_else(|| OperationRejection {
                        code: "service_not_found",
                        message: "A required Managed Service is not registered.".to_string(),
                        remediation: "Refresh the Service Tree and retry.",
                    })?;
            if matches!(service_id, ServiceId::Gateway | ServiceId::HostAgent)
                && observation.instance_kind == Some(InstanceKind::Unmanaged)
            {
                return Err(OperationRejection {
                    code: "unmanaged_instance_present",
                    message: "A required root service is running outside the Service Supervisor."
                        .to_string(),
                    remediation: "Ask the Owner to stop the Unmanaged root process manually, refresh and confirm it exited, then Start the stack. The Supervisor never signals, adopts, or terminates an external process.",
                });
            }
            if observation.lifecycle_state == LifecycleState::Stopping {
                return Err(OperationRejection {
                    code: "operation_in_progress",
                    message: "A required root service is already stopping.".to_string(),
                    remediation: "Wait for the current lifecycle operation to finish.",
                });
            }
            if observation.lifecycle_state == LifecycleState::StopTimedOut {
                return Err(OperationRejection {
                    code: "force_stop_required",
                    message: "A required root service has an unresolved stop timeout.".to_string(),
                    remediation: "Resolve the timed-out service with its Force Stop control first.",
                });
            }
        }
        Ok(())
    }

    async fn run_start_all(
        &self,
        mut operation: ServiceOperation,
        _gateway_claim: OwnedMutexGuard<()>,
        _host_agent_claim: OwnedMutexGuard<()>,
    ) {
        if !self.cancellations.claim_mutation(&operation.id).await {
            self.choices.lock().await.remove(&operation.id);
            self.cancellations.clear(&operation.id);
            return;
        }
        if let Err(error) = self
            .run_start_all_inner(&mut operation, &_gateway_claim, &_host_agent_claim)
            .await
        {
            error!(%error, operation_id = %operation.id, "Stack Operation failed internally");
            fail_remaining_steps(
                &mut operation,
                "internal_error",
                &format!("Stack Operation failed internally: {error:#}"),
                Some(FailureCategory::UnknownFailure),
            );
            self.publish_operation(&mut operation);
        }
        self.choices.lock().await.remove(&operation.id);
        self.cancellations.clear(&operation.id);
    }

    async fn run_start_all_inner(
        &self,
        operation: &mut ServiceOperation,
        _gateway_claim: &OwnedMutexGuard<()>,
        _host_agent_claim: &OwnedMutexGuard<()>,
    ) -> anyhow::Result<()> {
        start_step(operation, 0);
        self.publish_operation(operation);

        let gateway_outcome = self.gateway.ensure_healthy_for_stack().await;
        match gateway_outcome {
            StackStartOutcome::AlreadySatisfied => {
                finish_step(
                    operation,
                    0,
                    StackStepStatus::Succeeded,
                    "already_satisfied",
                    None,
                );
                self.record_step_success(
                    operation,
                    ServiceId::Gateway,
                    "Gateway was already healthy for Start all.",
                );
                self.publish_operation(operation);
            }
            StackStartOutcome::Started => {
                finish_step(operation, 0, StackStepStatus::Succeeded, "started", None);
                self.record_step_success(
                    operation,
                    ServiceId::Gateway,
                    "Gateway became healthy for Start all.",
                );
                self.publish_operation(operation);
            }
            StackStartOutcome::Failed {
                reason_code,
                message,
                failure_category,
            } => {
                fail_step_and_skip_rest(operation, 0, reason_code, &message, failure_category);
                self.record_step_failure(operation, ServiceId::Gateway, &message);
                self.publish_operation(operation);
                return Ok(());
            }
        }

        start_step(operation, 1);
        self.publish_operation(operation);
        let host_outcome = self.host_agent.ensure_healthy_for_stack().await;
        match host_outcome {
            StackStartOutcome::AlreadySatisfied => {
                finish_step(
                    operation,
                    1,
                    StackStepStatus::Succeeded,
                    "already_satisfied",
                    None,
                );
                self.record_step_success(
                    operation,
                    ServiceId::HostAgent,
                    "Host Agent was already healthy for Start all.",
                );
                self.publish_operation(operation);
            }
            StackStartOutcome::Started => {
                finish_step(operation, 1, StackStepStatus::Succeeded, "started", None);
                self.record_step_success(
                    operation,
                    ServiceId::HostAgent,
                    "Host Agent became healthy for Start all.",
                );
                self.publish_operation(operation);
            }
            StackStartOutcome::Failed {
                reason_code,
                message,
                failure_category,
            } => {
                fail_step_and_skip_rest(operation, 1, reason_code, &message, failure_category);
                self.record_step_failure(operation, ServiceId::HostAgent, &message);
                self.publish_operation(operation);
                return Ok(());
            }
        }

        start_step(operation, 2);
        self.publish_operation(operation);
        let deadline = Instant::now() + self.host_agent.start_timeout();
        while let Some(app_server) = self.observations.service(ServiceId::CodexAppServer) {
            if app_server.health_state == HealthState::Healthy
                && app_server.lifecycle_state == LifecycleState::Running
            {
                finish_step(
                    operation,
                    2,
                    StackStepStatus::Succeeded,
                    "app_server_ready",
                    None,
                );
                operation.status = OperationStatus::Succeeded;
                operation.message =
                    Some("Gateway, Host Agent, and Codex app-server are healthy.".to_string());
                operation.updated_at = timestamp();
                self.observations.record_service_event(
                    ServiceId::CodexAppServer,
                    ServiceEventKind::Health,
                    EventSeverity::Info,
                    "Codex app-server is initialized and healthy for Start all.",
                );
                self.publish_operation(operation);
                return Ok(());
            }
            if app_server.lifecycle_state == LifecycleState::Failed {
                fail_step_and_skip_rest(
                    operation,
                    2,
                    "app_server_not_ready",
                    "Codex app-server is not ready. Host Agent remains running for inspection.",
                    app_server.failure_category,
                );
                self.record_step_failure(
                    operation,
                    ServiceId::CodexAppServer,
                    "Codex app-server failed to initialize.",
                );
                self.publish_operation(operation);
                return Ok(());
            }
            if Instant::now() >= deadline {
                fail_step_and_skip_rest(
                    operation,
                    2,
                    "health_timeout",
                    "Codex app-server did not become healthy within the start timeout.",
                    None,
                );
                self.record_step_failure(
                    operation,
                    ServiceId::CodexAppServer,
                    "Codex app-server did not become healthy.",
                );
                self.publish_operation(operation);
                return Ok(());
            }
            tokio::time::sleep(STACK_POLL_INTERVAL).await;
        }
        fail_step_and_skip_rest(
            operation,
            2,
            "service_not_found",
            "Codex app-server observation is unavailable.",
            None,
        );
        self.publish_operation(operation);
        Ok(())
    }

    async fn run_stop_all(
        &self,
        mut operation: ServiceOperation,
        _gateway_claim: OwnedMutexGuard<()>,
        _host_agent_claim: OwnedMutexGuard<()>,
    ) {
        if !self.cancellations.claim_mutation(&operation.id).await {
            self.choices.lock().await.remove(&operation.id);
            self.cancellations.clear(&operation.id);
            return;
        }
        if let Err(error) = self
            .run_stop_all_inner(&mut operation, &_gateway_claim, &_host_agent_claim)
            .await
        {
            error!(%error, operation_id = %operation.id, "Stack Operation failed internally");
            fail_remaining_steps(
                &mut operation,
                "internal_error",
                &format!("Stack Operation failed internally: {error:#}"),
                Some(FailureCategory::UnknownFailure),
            );
            self.publish_operation(&mut operation);
        }
        self.cancellations.clear(&operation.id);
    }

    pub fn mark_cancelled_pre_mutation(&self, mut operation: ServiceOperation) -> ServiceOperation {
        let now = timestamp();
        if let Some(stack) = operation.stack.as_mut() {
            for step in &mut stack.steps {
                if matches!(
                    step.status,
                    StackStepStatus::Pending | StackStepStatus::Running
                ) {
                    step.status = StackStepStatus::Cancelled;
                    step.reason_code = Some("cancelled_before_mutation".to_string());
                    step.failure_category = None;
                    step.message = Some("Cancelled before the first process mutation.".to_string());
                    step.finished_at = Some(now.clone());
                }
            }
            stack.current_step_id = None;
        }
        operation.status = OperationStatus::Cancelled;
        operation.progress = 1.0;
        operation.message = Some("Cancelled before an irreversible process mutation.".to_string());
        operation.updated_at = now;
        self.publish_operation(&mut operation);
        operation
    }

    async fn run_stop_all_inner(
        &self,
        operation: &mut ServiceOperation,
        _gateway_claim: &OwnedMutexGuard<()>,
        _host_agent_claim: &OwnedMutexGuard<()>,
    ) -> anyhow::Result<()> {
        start_step(operation, 0);
        self.publish_operation(operation);

        match self.host_agent.graceful_stop_for_stack().await {
            StackStopOutcome::AlreadyStopped => {
                finish_step(
                    operation,
                    0,
                    StackStepStatus::Succeeded,
                    "already_satisfied",
                    None,
                );
                finish_derived_app_server_stop(operation, "host_agent_stopped", false);
                self.record_step_success(
                    operation,
                    ServiceId::HostAgent,
                    "Host Agent was already stopped for Stop all.",
                );
                self.publish_operation(operation);
            }
            StackStopOutcome::Stopped => {
                finish_step(operation, 0, StackStepStatus::Succeeded, "stopped", None);
                finish_derived_app_server_stop(operation, "host_agent_stopped", false);
                self.record_step_success(
                    operation,
                    ServiceId::HostAgent,
                    "Host Agent and its process tree stopped gracefully for Stop all.",
                );
                self.publish_operation(operation);
            }
            StackStopOutcome::TimedOut {
                reason_code,
                message,
            } => {
                let now = timestamp();
                if let Some(stack) = operation.stack.as_mut() {
                    if let Some(host_step) = stack.steps.get_mut(0) {
                        host_step.status = StackStepStatus::StopTimedOut;
                        host_step.reason_code = Some(reason_code.to_string());
                        host_step.message = Some(message.clone());
                        host_step.finished_at = Some(now.clone());
                    }
                    if let Some(app_step) = stack.steps.get_mut(1) {
                        app_step.status = StackStepStatus::StopTimedOut;
                        app_step.reason_code = Some("host_agent_stop_timeout".to_string());
                        app_step.message =
                            Some("The nested process remains owned by Host Agent.".to_string());
                        app_step.started_at = Some(now.clone());
                        app_step.finished_at = Some(now);
                    }
                    stack.current_step_id = Some("host-agent-stop".to_string());
                    stack.choice = Some(StackChoicePrompt {
                        reason: "host-agent-stop-timeout".to_string(),
                        options: vec![StackChoice::ForceStop, StackChoice::ContinueWithoutGateway],
                    });
                }
                operation.status = OperationStatus::WaitingForUserChoice;
                operation.message = Some(message.clone());
                operation.updated_at = timestamp();
                self.observations.record_service_event(
                    ServiceId::HostAgent,
                    ServiceEventKind::Process,
                    EventSeverity::Warning,
                    &message,
                );
                self.observations.record_stack_operation_audit(
                    operation,
                    ServiceId::HostAgent,
                    AuditOutcome::Failed,
                    &message,
                    AuditSeverity::High,
                );
                self.publish_operation(operation);

                match self.wait_for_choice(&operation.id).await {
                    Some(StackChoice::ContinueWithoutGateway) => {
                        if let Some(stack) = operation.stack.as_mut() {
                            if let Some(gateway_step) = stack.steps.get_mut(2) {
                                gateway_step.status = StackStepStatus::Skipped;
                                gateway_step.reason_code =
                                    Some("host_agent_stop_timed_out".to_string());
                                gateway_step.message = Some(
                                    "Gateway was not stopped because Host Agent remained running."
                                        .to_string(),
                                );
                                gateway_step.finished_at = Some(timestamp());
                            }
                            stack.current_step_id = None;
                            stack.choice = None;
                        }
                        operation.status = OperationStatus::StopTimedOut;
                        operation.message = Some(
                            "Stop all ended without stopping Gateway because Host Agent did not stop gracefully."
                                .to_string(),
                        );
                        operation.updated_at = timestamp();
                        self.publish_operation(operation);
                        return Ok(());
                    }
                    Some(StackChoice::ForceStop) => {
                        if let Some(stack) = operation.stack.as_mut() {
                            stack.choice = None;
                        }
                        operation.status = OperationStatus::Running;
                        operation.message = Some(
                            "Owner confirmed Force Stop for the timed-out Host Agent.".to_string(),
                        );
                        operation.updated_at = timestamp();
                        self.publish_operation(operation);
                    }
                    None => return Ok(()),
                }
            }
            StackStopOutcome::Failed {
                reason_code,
                message,
                failure_category,
            } => {
                fail_step_and_skip_rest(operation, 0, reason_code, &message, failure_category);
                self.record_step_failure(operation, ServiceId::HostAgent, &message);
                self.publish_operation(operation);
                return Ok(());
            }
        }

        if operation
            .stack
            .as_ref()
            .is_some_and(|stack| stack.steps[0].status == StackStepStatus::StopTimedOut)
        {
            match self.host_agent.force_stop_for_stack().await {
                StackStopOutcome::Stopped | StackStopOutcome::AlreadyStopped => {
                    force_finish_host_and_app_server(operation);
                    self.observations.record_service_event(
                        ServiceId::HostAgent,
                        ServiceEventKind::Process,
                        EventSeverity::Warning,
                        "Owner confirmed Force Stop after the Host Agent graceful timeout.",
                    );
                    self.observations.record_stack_operation_audit(
                        operation,
                        ServiceId::HostAgent,
                        AuditOutcome::Succeeded,
                        "Owner confirmed Force Stop; the Host Agent process tree was terminated.",
                        AuditSeverity::High,
                    );
                    self.publish_operation(operation);
                }
                StackStopOutcome::TimedOut {
                    reason_code,
                    message,
                } => {
                    fail_step_and_skip_rest(operation, 0, reason_code, &message, None);
                    self.record_step_failure(operation, ServiceId::HostAgent, &message);
                    self.publish_operation(operation);
                    return Ok(());
                }
                StackStopOutcome::Failed {
                    reason_code,
                    message,
                    failure_category,
                } => {
                    fail_step_and_skip_rest(operation, 0, reason_code, &message, failure_category);
                    self.record_step_failure(operation, ServiceId::HostAgent, &message);
                    self.publish_operation(operation);
                    return Ok(());
                }
            }
        }

        start_step(operation, 2);
        self.publish_operation(operation);
        match self.gateway.graceful_stop_for_stack().await {
            StackStopOutcome::AlreadyStopped => {
                finish_step(
                    operation,
                    2,
                    StackStepStatus::Succeeded,
                    "already_satisfied",
                    None,
                );
                operation.status = OperationStatus::Succeeded;
                operation.message =
                    Some("Gateway was already stopped; Stop all succeeded.".to_string());
                operation.updated_at = timestamp();
                self.record_step_success(
                    operation,
                    ServiceId::Gateway,
                    "Gateway was already stopped for Stop all.",
                );
                self.publish_operation(operation);
            }
            StackStopOutcome::Stopped => {
                finish_step(operation, 2, StackStepStatus::Succeeded, "stopped", None);
                operation.status = OperationStatus::Succeeded;
                operation.message =
                    Some("Gateway stopped gracefully; Stop all succeeded.".to_string());
                operation.updated_at = timestamp();
                self.record_step_success(
                    operation,
                    ServiceId::Gateway,
                    "Gateway stopped gracefully for Stop all.",
                );
                self.publish_operation(operation);
            }
            StackStopOutcome::TimedOut {
                reason_code,
                message,
            } => {
                let now = timestamp();
                if let Some(stack) = operation.stack.as_mut() {
                    if let Some(step) = stack.steps.get_mut(2) {
                        step.status = StackStepStatus::StopTimedOut;
                        step.reason_code = Some(reason_code.to_string());
                        step.message = Some(message.clone());
                        step.finished_at = Some(now);
                    }
                    stack.current_step_id = None;
                }
                operation.status = OperationStatus::StopTimedOut;
                operation.message = Some(message.clone());
                operation.updated_at = timestamp();
                self.observations.record_service_event(
                    ServiceId::Gateway,
                    ServiceEventKind::Process,
                    EventSeverity::Warning,
                    &message,
                );
                self.observations.record_stack_operation_audit(
                    operation,
                    ServiceId::Gateway,
                    AuditOutcome::Failed,
                    &message,
                    AuditSeverity::High,
                );
                self.publish_operation(operation);
            }
            StackStopOutcome::Failed {
                reason_code,
                message,
                failure_category,
            } => {
                fail_step_and_skip_rest(operation, 2, reason_code, &message, failure_category);
                self.record_step_failure(operation, ServiceId::Gateway, &message);
                self.publish_operation(operation);
            }
        }
        Ok(())
    }

    fn record_step_success(
        &self,
        operation: &ServiceOperation,
        service_id: ServiceId,
        message: &str,
    ) {
        self.observations.record_service_event(
            service_id,
            ServiceEventKind::Lifecycle,
            EventSeverity::Info,
            message,
        );
        self.observations.record_stack_operation_audit(
            operation,
            service_id,
            AuditOutcome::Succeeded,
            message,
            AuditSeverity::High,
        );
    }

    fn record_step_failure(
        &self,
        operation: &ServiceOperation,
        service_id: ServiceId,
        message: &str,
    ) {
        self.observations.record_service_event(
            service_id,
            ServiceEventKind::Process,
            EventSeverity::Error,
            message,
        );
        self.observations.record_stack_operation_audit(
            operation,
            service_id,
            AuditOutcome::Failed,
            message,
            AuditSeverity::High,
        );
    }

    fn publish_operation(&self, operation: &mut ServiceOperation) {
        operation.progress = progress_for(operation);
        if let Err(error) = self.state_store.upsert_stack_operation(operation) {
            error!(%error, operation_id = %operation.id, "could not persist Stack Operation progress");
        }
        self.observations.update_stack_operation(operation.clone());
    }
}

fn build_operation(client_operation_id: &str, action: OperationAction) -> ServiceOperation {
    let now = timestamp();
    let steps = match action {
        OperationAction::StartAll => vec![
            pending_step("gateway-start", ServiceId::Gateway),
            pending_step("host-agent-start", ServiceId::HostAgent),
            pending_step("codex-app-server-ready", ServiceId::CodexAppServer),
        ],
        OperationAction::StopAll => vec![
            pending_step("host-agent-stop", ServiceId::HostAgent),
            pending_step("codex-app-server-stop", ServiceId::CodexAppServer),
            pending_step("gateway-stop", ServiceId::Gateway),
        ],
        _ => unreachable!("stack action validated"),
    };
    ServiceOperation {
        id: Uuid::new_v4().to_string(),
        client_operation_id: client_operation_id.to_string(),
        service_id: None,
        action,
        status: OperationStatus::Running,
        progress: 0.05,
        message: Some("Stack Operation accepted.".to_string()),
        created_at: now.clone(),
        updated_at: now,
        stack: Some(StackOperationView {
            steps,
            current_step_id: None,
            choice: None,
        }),
    }
}

fn pending_step(step_id: &str, service_id: ServiceId) -> StackStep {
    StackStep {
        step_id: step_id.to_string(),
        service_id,
        status: StackStepStatus::Pending,
        forced: false,
        reason_code: None,
        failure_category: None,
        message: None,
        started_at: None,
        finished_at: None,
    }
}

fn start_step(operation: &mut ServiceOperation, index: usize) {
    let now = timestamp();
    if let Some(stack) = operation.stack.as_mut()
        && let Some(step) = stack.steps.get_mut(index)
    {
        stack.current_step_id = Some(step.step_id.clone());
        step.status = StackStepStatus::Running;
        step.started_at = Some(now.clone());
        step.finished_at = None;
    }
    operation.status = OperationStatus::Running;
    operation.message = operation
        .stack
        .as_ref()
        .and_then(|stack| stack.current_step_id.as_ref())
        .map(|step_id| format!("Running {step_id}."));
    operation.updated_at = now;
}

fn finish_step(
    operation: &mut ServiceOperation,
    index: usize,
    status: StackStepStatus,
    reason_code: &str,
    failure_category: Option<FailureCategory>,
) {
    let now = timestamp();
    if let Some(stack) = operation.stack.as_mut()
        && let Some(step) = stack.steps.get_mut(index)
    {
        step.status = status;
        step.reason_code = Some(reason_code.to_string());
        step.failure_category = failure_category;
        step.finished_at = Some(now.clone());
        step.message = Some(format!("{reason_code}."));
    }
    operation.updated_at = now;
}

fn fail_step_and_skip_rest(
    operation: &mut ServiceOperation,
    index: usize,
    reason_code: &str,
    message: &str,
    failure_category: Option<FailureCategory>,
) {
    if let Some(stack) = operation.stack.as_mut() {
        if let Some(step) = stack.steps.get_mut(index) {
            step.status = StackStepStatus::Failed;
            step.reason_code = Some(reason_code.to_string());
            step.failure_category = failure_category;
            step.message = Some(message.to_string());
            step.finished_at = Some(timestamp());
        }
        for step in stack.steps.iter_mut().skip(index + 1) {
            step.status = StackStepStatus::Skipped;
            step.reason_code = Some("prerequisite_failed".to_string());
            step.message = Some("A prerequisite Stack Operation step failed.".to_string());
            step.finished_at = Some(timestamp());
        }
        stack.current_step_id = None;
    }
    operation.status = OperationStatus::Failed;
    operation.progress = 1.0;
    operation.message = Some(message.to_string());
    operation.updated_at = timestamp();
}

fn fail_remaining_steps(
    operation: &mut ServiceOperation,
    reason_code: &str,
    message: &str,
    failure_category: Option<FailureCategory>,
) {
    let now = timestamp();
    if let Some(stack) = operation.stack.as_mut() {
        for step in &mut stack.steps {
            if matches!(
                step.status,
                StackStepStatus::Pending | StackStepStatus::Running
            ) {
                step.status = StackStepStatus::Failed;
                step.reason_code = Some(reason_code.to_string());
                step.failure_category = failure_category;
                step.message = Some(message.to_string());
                step.finished_at = Some(now.clone());
            }
        }
        stack.current_step_id = None;
    }
    operation.status = OperationStatus::Failed;
    operation.progress = 1.0;
    operation.message = Some(message.to_string());
    operation.updated_at = now;
}

fn progress_for(operation: &ServiceOperation) -> f64 {
    let Some(stack) = operation.stack.as_ref() else {
        return operation.progress;
    };
    if is_terminal(operation.status) {
        return 1.0;
    }
    let completed = stack
        .steps
        .iter()
        .filter(|step| {
            matches!(
                step.status,
                StackStepStatus::Succeeded
                    | StackStepStatus::Failed
                    | StackStepStatus::Skipped
                    | StackStepStatus::StopTimedOut
                    | StackStepStatus::Cancelled
            )
        })
        .count();
    (completed as f64 / stack.steps.len() as f64).clamp(0.05, 0.95)
}

fn timestamp() -> String {
    Utc::now().to_rfc3339_opts(SecondsFormat::Millis, true)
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

fn finish_derived_app_server_stop(
    operation: &mut ServiceOperation,
    reason_code: &str,
    forced: bool,
) {
    let now = timestamp();
    if let Some(stack) = operation.stack.as_mut()
        && let Some(step) = stack.steps.get_mut(1)
    {
        step.status = StackStepStatus::Succeeded;
        step.forced = forced;
        step.reason_code = Some(reason_code.to_string());
        step.message = Some(if forced {
            "The Host Agent Job Object terminated the nested process tree.".to_string()
        } else {
            "The nested process exited with Host Agent.".to_string()
        });
        step.started_at = Some(now.clone());
        step.finished_at = Some(now);
        stack.current_step_id = None;
    }
}

fn force_finish_host_and_app_server(operation: &mut ServiceOperation) {
    let now = timestamp();
    if let Some(stack) = operation.stack.as_mut() {
        if let Some(host_step) = stack.steps.get_mut(0) {
            host_step.status = StackStepStatus::Succeeded;
            host_step.forced = true;
            host_step.reason_code = Some("force_stopped".to_string());
            host_step.message =
                Some("Host Agent and its process tree were force stopped.".to_string());
            host_step.finished_at = Some(now.clone());
        }
        if let Some(app_step) = stack.steps.get_mut(1) {
            app_step.status = StackStepStatus::Succeeded;
            app_step.forced = true;
            app_step.reason_code = Some("host_agent_force_stopped".to_string());
            app_step.message =
                Some("The nested process tree was terminated with Host Agent.".to_string());
            app_step.finished_at = Some(now);
        }
        stack.current_step_id = None;
    }
    operation.status = OperationStatus::Running;
    operation.updated_at = timestamp();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stack_plans_freeze_dependency_order() {
        let start = build_operation("start-plan", OperationAction::StartAll);
        let start_steps = &start.stack.as_ref().unwrap().steps;
        assert_eq!(
            start_steps
                .iter()
                .map(|step| (step.step_id.as_str(), step.service_id))
                .collect::<Vec<_>>(),
            vec![
                ("gateway-start", ServiceId::Gateway),
                ("host-agent-start", ServiceId::HostAgent),
                ("codex-app-server-ready", ServiceId::CodexAppServer),
            ]
        );

        let stop = build_operation("stop-plan", OperationAction::StopAll);
        let stop_steps = &stop.stack.as_ref().unwrap().steps;
        assert_eq!(
            stop_steps
                .iter()
                .map(|step| (step.step_id.as_str(), step.service_id))
                .collect::<Vec<_>>(),
            vec![
                ("host-agent-stop", ServiceId::HostAgent),
                ("codex-app-server-stop", ServiceId::CodexAppServer),
                ("gateway-stop", ServiceId::Gateway),
            ]
        );
    }

    #[test]
    fn prerequisite_failure_preserves_completed_progress_and_skips_the_rest() {
        let mut operation = build_operation("partial-start", OperationAction::StartAll);
        finish_step(
            &mut operation,
            0,
            StackStepStatus::Succeeded,
            "started",
            None,
        );
        fail_step_and_skip_rest(
            &mut operation,
            1,
            "health_timeout",
            "Host Agent did not become healthy.",
            None,
        );

        assert_eq!(operation.status, OperationStatus::Failed);
        let stack = operation.stack.as_ref().unwrap();
        assert_eq!(stack.steps[0].status, StackStepStatus::Succeeded);
        assert_eq!(stack.steps[1].status, StackStepStatus::Failed);
        assert_eq!(
            stack.steps[1].reason_code.as_deref(),
            Some("health_timeout")
        );
        assert_eq!(stack.steps[2].status, StackStepStatus::Skipped);
        assert_eq!(
            stack.steps[2].reason_code.as_deref(),
            Some("prerequisite_failed")
        );
    }

    #[test]
    fn force_stop_outcome_marks_host_and_nested_app_server_as_forced() {
        let mut operation = build_operation("stop-force", OperationAction::StopAll);
        set_stop_timeout_waiting_for_test(&mut operation);
        force_finish_host_and_app_server(&mut operation);

        let stack = operation.stack.as_ref().unwrap();
        assert_eq!(stack.steps[0].status, StackStepStatus::Succeeded);
        assert!(stack.steps[0].forced);
        assert_eq!(stack.steps[1].status, StackStepStatus::Succeeded);
        assert!(stack.steps[1].forced);
        assert_eq!(stack.steps[2].status, StackStepStatus::Pending);
    }

    fn set_stop_timeout_waiting_for_test(operation: &mut ServiceOperation) {
        let stack = operation.stack.as_mut().unwrap();
        stack.steps[0].status = StackStepStatus::StopTimedOut;
        stack.steps[1].status = StackStepStatus::StopTimedOut;
        operation.status = OperationStatus::WaitingForUserChoice;
    }
}
