use crate::definition::ServiceDefinition;
use crate::operations_contract::{
    AppServerInitializationState, AppServerObservation, AuditEntry, AuditOutcome, AuditSeverity,
    DesiredState, EventEnvelope, EventSeverity, EventType, FailureCategory, GatewayConnectivity,
    HealthEvidence, HealthProbeResult, HealthState, InstanceKind, LifecycleState, OperationAction,
    OperationStatus, PROTOCOL_MAJOR, PROTOCOL_VERSION, ServiceEvent, ServiceEventKind, ServiceId,
    ServiceObservation, ServiceOperation, ServiceTreeSnapshot, StackSummary,
};
use crate::persistence::StateStore;
use chrono::{SecondsFormat, Utc};
use serde_json::Value;
use std::collections::{HashMap, VecDeque};
use std::sync::{Arc, Mutex};
use std::time::Instant;
use tokio::sync::broadcast;
use uuid::Uuid;

const EVENT_BUFFER_CAPACITY: usize = 1024;
const RECENT_ENVELOPE_CAPACITY: usize = 1024;

#[derive(Clone)]
pub struct ObservationStore {
    inner: Arc<Mutex<ObservationInner>>,
    sender: broadcast::Sender<EventEnvelope>,
    state_store: Option<StateStore>,
}

struct ObservationInner {
    services: Vec<ServiceRuntime>,
    sequence: u64,
    // Ticket 09 owns durable stream storage and replay. Ticket 03 keeps the operation/audit
    // seam in memory so runtime and API code do not encode a storage schema.
    operations: HashMap<String, ServiceOperation>,
    client_operations: HashMap<String, String>,
    audit_entries: Vec<AuditEntry>,
    recent_envelopes: VecDeque<EventEnvelope>,
    sender: broadcast::Sender<EventEnvelope>,
}

struct ServiceRuntime {
    observation: ServiceObservation,
    generation: u64,
    consecutive_successes: u32,
    consecutive_failures: u32,
    last_valid_result_at: Instant,
}

impl ObservationStore {
    pub fn new(definitions: Vec<ServiceDefinition>) -> Self {
        Self::build(definitions, None)
    }

    pub fn with_state(definitions: Vec<ServiceDefinition>, state_store: StateStore) -> Self {
        Self::build(definitions, Some(state_store))
    }

    fn build(definitions: Vec<ServiceDefinition>, state_store: Option<StateStore>) -> Self {
        let (sender, _) = broadcast::channel(EVENT_BUFFER_CAPACITY);
        let services = definitions
            .into_iter()
            .map(|definition| {
                let desired_state = if definition.service_id == ServiceId::CodexAppServer {
                    state_store
                        .as_ref()
                        .and_then(|store| store.desired(ServiceId::HostAgent).ok())
                        .unwrap_or(DesiredState::Running)
                } else {
                    state_store
                        .as_ref()
                        .and_then(|store| store.desired(definition.service_id).ok())
                        .unwrap_or_else(|| default_desired(definition.service_id))
                };
                ServiceRuntime {
                    observation: initial_observation(&definition, desired_state),
                    generation: 0,
                    consecutive_successes: 0,
                    consecutive_failures: 0,
                    last_valid_result_at: Instant::now(),
                }
            })
            .collect();
        Self {
            inner: Arc::new(Mutex::new(ObservationInner {
                services,
                sequence: 0,
                operations: HashMap::new(),
                client_operations: HashMap::new(),
                audit_entries: Vec::new(),
                recent_envelopes: VecDeque::new(),
                sender: sender.clone(),
            })),
            sender,
            state_store,
        }
    }

    pub fn begin_start(&self, service_id: ServiceId) -> u64 {
        let mut inner = self.inner.lock().expect("observation store poisoned");
        let Some(index) = inner.index(service_id) else {
            return 0;
        };
        let runtime = &mut inner.services[index];
        runtime.generation = runtime.generation.wrapping_add(1);
        let generation = runtime.generation;
        runtime.observation.lifecycle_state = LifecycleState::Starting;
        runtime.observation.health_state = HealthState::Unknown;
        runtime.observation.gateway_connectivity = None;
        runtime.observation.failure_category = None;
        runtime.observation.initialization_state = None;
        runtime.observation.instance_kind = None;
        runtime.observation.instance_id = None;
        runtime.observation.health_evidence = None;
        runtime.consecutive_successes = 0;
        runtime.consecutive_failures = 0;
        runtime.last_valid_result_at = Instant::now();
        inner.publish_state_change(
            index,
            ServiceEventKind::Lifecycle,
            EventSeverity::Info,
            &format!("{} is starting.", service_label(service_id)),
        );
        generation
    }

    pub fn mark_running(
        &self,
        service_id: ServiceId,
        generation: u64,
        process_id: u32,
        instance_id: &str,
    ) {
        let mut inner = self.inner.lock().expect("observation store poisoned");
        let Some(index) = inner.current_generation(service_id, generation) else {
            return;
        };
        let runtime = &mut inner.services[index];
        runtime.observation.lifecycle_state = LifecycleState::Running;
        runtime.observation.health_state = HealthState::Unknown;
        runtime.observation.failure_category = None;
        runtime.observation.instance_kind = Some(InstanceKind::Managed);
        runtime.observation.instance_id = Some(instance_id.to_string());
        runtime.last_valid_result_at = Instant::now();
        inner.publish_state_change(
            index,
            ServiceEventKind::Lifecycle,
            EventSeverity::Info,
            &format!(
                "{} process {process_id} is running as a Managed Instance.",
                service_label(service_id)
            ),
        );
    }

    pub fn mark_start_succeeded(&self, service_id: ServiceId, generation: u64) {
        let mut inner = self.inner.lock().expect("observation store poisoned");
        let Some(index) = inner.current_generation(service_id, generation) else {
            return;
        };
        inner.services[index].observation.desired_state = DesiredState::Running;
        self.persist_desired(service_id, DesiredState::Running);
        inner.publish_state_change(
            index,
            ServiceEventKind::Lifecycle,
            EventSeverity::Info,
            &format!(
                "{} start succeeded after reaching healthy state.",
                service_label(service_id)
            ),
        );
    }

    pub fn mark_stopping(
        &self,
        service_id: ServiceId,
        generation: u64,
        desired_state: DesiredState,
    ) {
        let mut inner = self.inner.lock().expect("observation store poisoned");
        let Some(index) = inner.current_generation(service_id, generation) else {
            return;
        };
        let runtime = &mut inner.services[index];
        runtime.observation.lifecycle_state = LifecycleState::Stopping;
        runtime.observation.health_state = HealthState::Unknown;
        runtime.observation.desired_state = desired_state;
        runtime.observation.failure_category = None;
        self.persist_desired(service_id, desired_state);
        inner.publish_state_change(
            index,
            ServiceEventKind::Lifecycle,
            EventSeverity::Info,
            &format!(
                "{} is stopping after graceful shutdown was requested.",
                service_label(service_id)
            ),
        );
    }

    pub fn mark_stopped(
        &self,
        service_id: ServiceId,
        generation: u64,
        desired_state: DesiredState,
        message: &str,
    ) {
        let mut inner = self.inner.lock().expect("observation store poisoned");
        let Some(index) = inner.current_generation(service_id, generation) else {
            return;
        };
        let runtime = &mut inner.services[index];
        runtime.observation.lifecycle_state = LifecycleState::Stopped;
        runtime.observation.health_state = HealthState::Unknown;
        runtime.observation.desired_state = desired_state;
        runtime.observation.failure_category = None;
        runtime.observation.initialization_state = None;
        self.persist_desired(service_id, desired_state);
        runtime.observation.instance_kind = None;
        runtime.observation.instance_id = None;
        runtime.observation.health_evidence = None;
        runtime.consecutive_successes = 0;
        runtime.consecutive_failures = 0;
        inner.publish_state_change(
            index,
            ServiceEventKind::Lifecycle,
            EventSeverity::Info,
            message,
        );
    }

    pub fn mark_stop_timed_out(
        &self,
        service_id: ServiceId,
        generation: u64,
        desired_state: DesiredState,
    ) {
        let mut inner = self.inner.lock().expect("observation store poisoned");
        let Some(index) = inner.current_generation(service_id, generation) else {
            return;
        };
        let runtime = &mut inner.services[index];
        runtime.observation.lifecycle_state = LifecycleState::StopTimedOut;
        runtime.observation.health_state = HealthState::Unknown;
        runtime.observation.desired_state = desired_state;
        runtime.observation.failure_category = Some(FailureCategory::GatewayUnreachable);
        self.persist_desired(service_id, desired_state);
        inner.publish_state_change(
            index,
            ServiceEventKind::Lifecycle,
            EventSeverity::Warning,
            &format!(
                "{} did not stop within the graceful shutdown window. Force Stop is required.",
                service_label(service_id)
            ),
        );
    }

    pub fn mark_spawn_failed(
        &self,
        service_id: ServiceId,
        generation: u64,
        message: &str,
        failure_category: FailureCategory,
    ) {
        let mut inner = self.inner.lock().expect("observation store poisoned");
        let Some(index) = inner.current_generation(service_id, generation) else {
            return;
        };
        let runtime = &mut inner.services[index];
        runtime.observation.lifecycle_state = LifecycleState::Failed;
        runtime.observation.health_state = HealthState::Unknown;
        runtime.observation.failure_category = Some(failure_category);
        runtime.observation.instance_kind = None;
        runtime.observation.instance_id = None;
        inner.publish_state_change(
            index,
            ServiceEventKind::Process,
            EventSeverity::Error,
            message,
        );
    }

    pub fn process_exited(
        &self,
        service_id: ServiceId,
        generation: u64,
        status: &str,
        failure_category: FailureCategory,
    ) {
        let mut inner = self.inner.lock().expect("observation store poisoned");
        let Some(index) = inner.current_generation(service_id, generation) else {
            return;
        };
        if inner.services[index].observation.lifecycle_state == LifecycleState::Stopped {
            return;
        }
        let runtime = &mut inner.services[index];
        if runtime.observation.desired_state == DesiredState::Stopped
            && matches!(
                runtime.observation.lifecycle_state,
                LifecycleState::Stopping | LifecycleState::StopTimedOut
            )
        {
            runtime.observation.lifecycle_state = LifecycleState::Stopped;
            runtime.observation.health_state = HealthState::Unknown;
            runtime.observation.failure_category = None;
            runtime.observation.initialization_state = None;
            runtime.observation.instance_kind = None;
            runtime.observation.instance_id = None;
            runtime.observation.health_evidence = None;
            runtime.consecutive_successes = 0;
            runtime.consecutive_failures = 0;
            inner.publish_state_change(
                index,
                ServiceEventKind::Process,
                EventSeverity::Info,
                &format!(
                    "{} stopped after the graceful timeout ({status}).",
                    service_label(service_id)
                ),
            );
            return;
        }
        runtime.observation.lifecycle_state = LifecycleState::Failed;
        runtime.observation.health_state = HealthState::Unknown;
        runtime.observation.failure_category = Some(failure_category);
        runtime.observation.initialization_state = None;
        runtime.observation.instance_kind = None;
        runtime.observation.instance_id = None;
        runtime.observation.health_evidence = None;
        runtime.consecutive_successes = 0;
        runtime.consecutive_failures = 0;
        inner.publish_state_change(
            index,
            ServiceEventKind::Process,
            EventSeverity::Error,
            &format!(
                "{} process exited unexpectedly ({status}).",
                service_label(service_id)
            ),
        );
    }

    pub fn record_probe(
        &self,
        service_id: ServiceId,
        generation: u64,
        result: HealthProbeResult,
        failure_category: Option<FailureCategory>,
        checked_at: String,
    ) {
        let mut inner = self.inner.lock().expect("observation store poisoned");
        let Some(index) = inner.current_generation(service_id, generation) else {
            return;
        };
        if inner.services[index].observation.lifecycle_state != LifecycleState::Running {
            return;
        }

        let runtime = &mut inner.services[index];
        runtime.last_valid_result_at = Instant::now();
        match result {
            HealthProbeResult::Healthy => {
                runtime.consecutive_successes = runtime.consecutive_successes.saturating_add(1);
                runtime.consecutive_failures = 0;
            }
            HealthProbeResult::Unhealthy => {
                runtime.consecutive_failures = runtime.consecutive_failures.saturating_add(1);
                runtime.consecutive_successes = 0;
                if runtime.observation.health_state == HealthState::Unhealthy
                    && let Some(category) = failure_category
                {
                    runtime.observation.failure_category = Some(category);
                }
            }
        }
        runtime.observation.health_evidence = Some(HealthEvidence {
            result,
            checked_at,
            consecutive_successes: runtime.consecutive_successes,
            consecutive_failures: runtime.consecutive_failures,
            failure_category,
        });

        match result {
            HealthProbeResult::Healthy
                if runtime.consecutive_successes >= 3
                    && runtime.observation.health_state != HealthState::Healthy =>
            {
                runtime.observation.health_state = HealthState::Healthy;
                runtime.observation.failure_category = None;
                inner.publish_state_change(
                    index,
                    ServiceEventKind::Health,
                    EventSeverity::Info,
                    &format!(
                        "{} health became healthy after three consecutive successful probes.",
                        service_label(service_id)
                    ),
                );
                return;
            }
            HealthProbeResult::Unhealthy
                if runtime.consecutive_failures >= 3
                    && runtime.observation.health_state != HealthState::Unhealthy =>
            {
                runtime.observation.health_state = HealthState::Unhealthy;
                runtime.observation.failure_category = failure_category;
                inner.publish_state_change(
                    index,
                    ServiceEventKind::Health,
                    EventSeverity::Warning,
                    &format!(
                        "{} health became unhealthy after three consecutive failed probes.",
                        service_label(service_id)
                    ),
                );
                return;
            }
            _ => {}
        }

        inner.publish_observation(index);
    }

    pub fn mark_stale(
        &self,
        service_id: ServiceId,
        generation: u64,
        stale_after: std::time::Duration,
    ) -> bool {
        let mut inner = self.inner.lock().expect("observation store poisoned");
        let Some(index) = inner.current_generation(service_id, generation) else {
            return false;
        };
        let runtime = &mut inner.services[index];
        if runtime.observation.lifecycle_state != LifecycleState::Running
            || runtime.observation.health_state == HealthState::Unknown
            || runtime.last_valid_result_at.elapsed() < stale_after
        {
            return false;
        }

        runtime.observation.health_state = HealthState::Unknown;
        runtime.observation.failure_category = None;
        runtime.consecutive_successes = 0;
        runtime.consecutive_failures = 0;
        inner.publish_state_change(
            index,
            ServiceEventKind::Health,
            EventSeverity::Warning,
            &format!(
                "{} health evidence is stale; health is unknown.",
                service_label(service_id)
            ),
        );
        true
    }

    pub fn set_gateway_connectivity(
        &self,
        service_id: ServiceId,
        connectivity: GatewayConnectivity,
    ) {
        let mut inner = self.inner.lock().expect("observation store poisoned");
        let Some(index) = inner.index(service_id) else {
            return;
        };
        let runtime = &mut inner.services[index];
        if runtime.observation.gateway_connectivity == Some(connectivity) {
            return;
        }
        runtime.observation.gateway_connectivity = Some(connectivity);
        inner.publish_state_change(
            index,
            ServiceEventKind::Process,
            EventSeverity::Info,
            &format!(
                "{} Gateway Connectivity changed to {}.",
                service_label(service_id),
                connectivity_name(connectivity)
            ),
        );
    }

    pub fn update_app_server(&self, app_server: &AppServerObservation) {
        let mut inner = self.inner.lock().expect("observation store poisoned");
        let Some(index) = inner.index(ServiceId::CodexAppServer) else {
            return;
        };
        let runtime = &mut inner.services[index];
        let lifecycle_state = app_server.lifecycle_state;
        let health_state = app_server.health_state;
        let expected_instance_kind = (app_server.instance_id.is_some()
            && matches!(
                lifecycle_state,
                LifecycleState::Running | LifecycleState::Stopping | LifecycleState::StopTimedOut
            ))
        .then_some(InstanceKind::Managed);
        let changed = runtime.observation.lifecycle_state != lifecycle_state
            || runtime.observation.health_state != health_state
            || runtime.observation.failure_category != app_server.failure_category
            || runtime.observation.initialization_state != Some(app_server.initialization_state)
            || runtime.observation.instance_id != app_server.instance_id
            || runtime.observation.instance_kind != expected_instance_kind;
        runtime.observation.lifecycle_state = lifecycle_state;
        runtime.observation.health_state = health_state;
        runtime.observation.failure_category = app_server.failure_category;
        runtime.observation.initialization_state = Some(app_server.initialization_state);
        runtime.observation.instance_kind = expected_instance_kind;
        runtime.observation.instance_id = app_server.instance_id.clone();
        runtime.observation.health_evidence = match health_state {
            HealthState::Healthy => Some(HealthEvidence {
                result: HealthProbeResult::Healthy,
                checked_at: app_server.checked_at.clone(),
                consecutive_successes: 1,
                consecutive_failures: 0,
                failure_category: None,
            }),
            HealthState::Unhealthy => Some(HealthEvidence {
                result: HealthProbeResult::Unhealthy,
                checked_at: app_server.checked_at.clone(),
                consecutive_successes: 0,
                consecutive_failures: 1,
                failure_category: app_server.failure_category,
            }),
            HealthState::Unknown => None,
        };
        if changed {
            inner.publish_state_change(
                index,
                ServiceEventKind::Process,
                match health_state {
                    HealthState::Unhealthy => EventSeverity::Error,
                    HealthState::Unknown => EventSeverity::Warning,
                    HealthState::Healthy => EventSeverity::Info,
                },
                &format!(
                    "Codex app-server initialization is {}.",
                    initialization_name(app_server.initialization_state)
                ),
            );
        }
    }

    pub fn mark_app_server_unavailable(&self, failure_category: FailureCategory, message: &str) {
        let mut inner = self.inner.lock().expect("observation store poisoned");
        let Some(index) = inner.index(ServiceId::CodexAppServer) else {
            return;
        };
        let runtime = &mut inner.services[index];
        let changed = runtime.observation.lifecycle_state != LifecycleState::Unknown
            || runtime.observation.health_state != HealthState::Unknown
            || runtime.observation.failure_category != Some(failure_category)
            || runtime.observation.initialization_state.is_some();
        if !changed {
            return;
        }
        runtime.observation.lifecycle_state = LifecycleState::Unknown;
        runtime.observation.health_state = HealthState::Unknown;
        runtime.observation.failure_category = Some(failure_category);
        runtime.observation.initialization_state = None;
        runtime.observation.instance_kind = None;
        runtime.observation.instance_id = None;
        runtime.observation.health_evidence = None;
        inner.publish_state_change(
            index,
            ServiceEventKind::Process,
            EventSeverity::Warning,
            message,
        );
    }

    pub fn current_generation(&self, service_id: ServiceId) -> Option<u64> {
        let inner = self.inner.lock().expect("observation store poisoned");
        inner
            .services
            .get(inner.index(service_id)?)
            .map(|service| service.generation)
    }

    pub fn register_stack_operation(&self, operation: ServiceOperation) {
        let affected = stack_service_ids(&operation);
        let mut inner = self.inner.lock().expect("observation store poisoned");
        inner
            .client_operations
            .insert(operation.client_operation_id.clone(), operation.id.clone());
        inner
            .operations
            .insert(operation.id.clone(), operation.clone());
        for service_id in &affected {
            if let Some(index) = inner.index(*service_id) {
                inner.services[index].observation.current_operation_id = Some(operation.id.clone());
            }
        }
        inner.publish_operation(&operation);
        for service_id in affected {
            if let Some(index) = inner.index(service_id) {
                inner.publish_observation(index);
            }
        }
    }

    pub fn update_stack_operation(&self, operation: ServiceOperation) {
        let affected = stack_service_ids(&operation);
        let terminal = operation.status.is_terminal();
        let mut inner = self.inner.lock().expect("observation store poisoned");
        inner
            .client_operations
            .insert(operation.client_operation_id.clone(), operation.id.clone());
        inner
            .operations
            .insert(operation.id.clone(), operation.clone());
        inner.publish_operation(&operation);
        if terminal {
            for service_id in affected {
                if let Some(index) = inner.index(service_id)
                    && inner.services[index]
                        .observation
                        .current_operation_id
                        .as_deref()
                        == Some(operation.id.as_str())
                {
                    inner.services[index].observation.current_operation_id = None;
                    inner.publish_observation(index);
                }
            }
        }
    }

    pub fn load_stack_operations(&self, operations: Vec<ServiceOperation>) {
        let mut inner = self.inner.lock().expect("observation store poisoned");
        for operation in operations {
            inner
                .client_operations
                .insert(operation.client_operation_id.clone(), operation.id.clone());
            inner.operations.insert(operation.id.clone(), operation);
        }
    }

    pub fn operation_for_client(&self, client_operation_id: &str) -> Option<ServiceOperation> {
        let inner = self.inner.lock().expect("observation store poisoned");
        inner
            .client_operations
            .get(client_operation_id)
            .and_then(|operation_id| inner.operations.get(operation_id))
            .cloned()
    }

    pub fn operation(&self, operation_id: &str) -> Option<ServiceOperation> {
        let inner = self.inner.lock().expect("observation store poisoned");
        inner.operations.get(operation_id).cloned()
    }

    pub fn create_operation(
        &self,
        client_operation_id: &str,
        service_id: ServiceId,
        action: OperationAction,
    ) -> ServiceOperation {
        let mut inner = self.inner.lock().expect("observation store poisoned");
        if let Some(existing_id) = inner.client_operations.get(client_operation_id)
            && let Some(existing) = inner.operations.get(existing_id)
        {
            return existing.clone();
        }
        let now = timestamp();
        let operation = ServiceOperation {
            id: Uuid::new_v4().to_string(),
            client_operation_id: client_operation_id.to_string(),
            service_id: Some(service_id),
            action,
            status: OperationStatus::Running,
            progress: 0.05,
            message: Some("Service Operation started.".to_string()),
            created_at: now.clone(),
            updated_at: now,
            stack: None,
        };
        inner
            .client_operations
            .insert(client_operation_id.to_string(), operation.id.clone());
        inner
            .operations
            .insert(operation.id.clone(), operation.clone());
        if let Some(index) = inner.index(service_id)
            && action != OperationAction::Inspect
        {
            inner.services[index].observation.current_operation_id = Some(operation.id.clone());
        }
        inner.publish_operation(&operation);
        if let Some(index) = inner.index(service_id)
            && action != OperationAction::Inspect
        {
            inner.publish_observation(index);
        }
        operation
    }

    pub fn update_operation(
        &self,
        operation_id: &str,
        status: OperationStatus,
        progress: f64,
        message: impl Into<String>,
    ) -> Option<ServiceOperation> {
        let mut inner = self.inner.lock().expect("observation store poisoned");
        let (updated, service_id, terminal) = {
            let operation = inner.operations.get_mut(operation_id)?;
            if operation.status.is_terminal() {
                return Some(operation.clone());
            }
            operation.status = status;
            operation.progress = progress.clamp(0.0, 1.0);
            operation.message = Some(message.into());
            operation.updated_at = timestamp();
            (
                operation.clone(),
                operation.service_id,
                status.is_terminal(),
            )
        };
        inner.publish_operation(&updated);
        if terminal
            && let Some(service_id) = service_id
            && let Some(index) = inner.index(service_id)
            && inner.services[index]
                .observation
                .current_operation_id
                .as_deref()
                == Some(operation_id)
        {
            inner.services[index].observation.current_operation_id = None;
            inner.publish_observation(index);
        }
        Some(updated)
    }

    pub fn record_operation_audit(
        &self,
        operation: &ServiceOperation,
        outcome: AuditOutcome,
        message: impl Into<String>,
        severity: AuditSeverity,
    ) -> AuditEntry {
        let mut inner = self.inner.lock().expect("observation store poisoned");
        let entry = AuditEntry {
            id: Uuid::new_v4().to_string(),
            sequence: inner.sequence + 1,
            service_id: operation
                .service_id
                .expect("audited operation has a Service ID"),
            operation_id: operation.id.clone(),
            client_operation_id: operation.client_operation_id.clone(),
            action: operation.action,
            severity,
            outcome,
            occurred_at: timestamp(),
            message: message.into(),
        };
        inner.audit_entries.push(entry.clone());
        inner.publish(
            EventType::AuditEntry,
            serde_json::to_value(&entry).expect("serialize Audit Entry"),
        );
        entry
    }

    pub fn record_stack_operation_audit(
        &self,
        operation: &ServiceOperation,
        service_id: ServiceId,
        outcome: AuditOutcome,
        message: impl Into<String>,
        severity: AuditSeverity,
    ) -> AuditEntry {
        let mut inner = self.inner.lock().expect("observation store poisoned");
        let entry = AuditEntry {
            id: Uuid::new_v4().to_string(),
            sequence: inner.sequence + 1,
            service_id,
            operation_id: operation.id.clone(),
            client_operation_id: operation.client_operation_id.clone(),
            action: operation.action,
            severity,
            outcome,
            occurred_at: timestamp(),
            message: message.into(),
        };
        inner.audit_entries.push(entry.clone());
        inner.publish(
            EventType::AuditEntry,
            serde_json::to_value(&entry).expect("serialize Audit Entry"),
        );
        entry
    }

    pub fn record_force_stop_audit(
        &self,
        operation: &ServiceOperation,
        outcome: AuditOutcome,
        message: impl Into<String>,
    ) -> AuditEntry {
        let mut inner = self.inner.lock().expect("observation store poisoned");
        let entry = AuditEntry {
            id: Uuid::new_v4().to_string(),
            sequence: inner.sequence + 1,
            service_id: operation.service_id.expect("force stop has a Service ID"),
            operation_id: operation.id.clone(),
            client_operation_id: operation.client_operation_id.clone(),
            action: operation.action,
            severity: AuditSeverity::High,
            outcome,
            occurred_at: timestamp(),
            message: message.into(),
        };
        inner.audit_entries.push(entry.clone());
        inner.publish(
            EventType::AuditEntry,
            serde_json::to_value(&entry).expect("serialize Audit Entry"),
        );
        entry
    }

    pub fn record_service_event(
        &self,
        service_id: ServiceId,
        kind: ServiceEventKind,
        severity: EventSeverity,
        message: &str,
    ) {
        let mut inner = self.inner.lock().expect("observation store poisoned");
        if let Some(index) = inner.index(service_id) {
            inner.publish_state_change(index, kind, severity, message);
        }
    }

    pub fn mark_unmanaged(
        &self,
        service_id: ServiceId,
        health_state: HealthState,
        failure_category: Option<FailureCategory>,
        checked_at: Option<String>,
    ) {
        let mut inner = self.inner.lock().expect("observation store poisoned");
        let Some(index) = inner.index(service_id) else {
            return;
        };
        let runtime = &mut inner.services[index];
        runtime.generation = runtime.generation.wrapping_add(1);
        runtime.observation.lifecycle_state = LifecycleState::Running;
        runtime.observation.health_state = health_state;
        runtime.observation.failure_category = failure_category;
        runtime.observation.instance_kind = Some(InstanceKind::Unmanaged);
        runtime.observation.instance_id = None;
        runtime.observation.health_evidence = match health_state {
            HealthState::Healthy => checked_at.map(|checked_at| HealthEvidence {
                result: HealthProbeResult::Healthy,
                checked_at,
                consecutive_successes: 1,
                consecutive_failures: 0,
                failure_category: None,
            }),
            HealthState::Unhealthy => checked_at.map(|checked_at| HealthEvidence {
                result: HealthProbeResult::Unhealthy,
                checked_at,
                consecutive_successes: 0,
                consecutive_failures: 1,
                failure_category,
            }),
            HealthState::Unknown => None,
        };
        inner.publish_state_change(
            index,
            ServiceEventKind::Process,
            if health_state == HealthState::Healthy {
                EventSeverity::Warning
            } else {
                EventSeverity::Error
            },
            &format!(
                "{} is running as an Unmanaged Instance and will not be adopted or controlled.",
                service_label(service_id)
            ),
        );
    }

    fn persist_desired(&self, service_id: ServiceId, desired_state: DesiredState) {
        if let Some(store) = &self.state_store
            && let Err(error) = store.set_desired(service_id, desired_state)
        {
            tracing::error!(%error, ?service_id, ?desired_state, "could not persist Desired State");
        }
    }

    pub fn snapshot(&self) -> ServiceTreeSnapshot {
        let inner = self.inner.lock().expect("observation store poisoned");
        inner.snapshot()
    }

    pub fn service(&self, service_id: ServiceId) -> Option<ServiceObservation> {
        let inner = self.inner.lock().expect("observation store poisoned");
        inner
            .index(service_id)
            .map(|index| inner.services[index].observation.clone())
    }

    pub fn subscribe(
        &self,
        after: Option<u64>,
    ) -> (
        ServiceTreeSnapshot,
        u64,
        Vec<EventEnvelope>,
        broadcast::Receiver<EventEnvelope>,
    ) {
        let inner = self.inner.lock().expect("observation store poisoned");
        let receiver = self.sender.subscribe();
        let replay = after
            .map(|sequence| {
                inner
                    .recent_envelopes
                    .iter()
                    .filter(|event| event.sequence > sequence)
                    .cloned()
                    .collect()
            })
            .unwrap_or_default();
        (inner.snapshot(), inner.sequence, replay, receiver)
    }

    pub fn is_healthy(&self, service_id: ServiceId, generation: u64) -> bool {
        let inner = self.inner.lock().expect("observation store poisoned");
        inner
            .current_generation(service_id, generation)
            .is_some_and(|index| {
                inner.services[index].observation.health_state == HealthState::Healthy
            })
    }

    pub fn lifecycle_state(
        &self,
        service_id: ServiceId,
        generation: u64,
    ) -> Option<LifecycleState> {
        let inner = self.inner.lock().expect("observation store poisoned");
        inner
            .current_generation(service_id, generation)
            .map(|index| inner.services[index].observation.lifecycle_state)
    }
}

impl ObservationInner {
    fn index(&self, service_id: ServiceId) -> Option<usize> {
        self.services
            .iter()
            .position(|runtime| runtime.observation.service_id == service_id)
    }

    fn current_generation(&self, service_id: ServiceId, generation: u64) -> Option<usize> {
        self.index(service_id)
            .filter(|index| self.services[*index].generation == generation)
    }

    fn snapshot(&self) -> ServiceTreeSnapshot {
        let observations = self
            .services
            .iter()
            .map(|runtime| runtime.observation.clone())
            .collect::<Vec<_>>();
        ServiceTreeSnapshot {
            summary: stack_summary(&observations),
            services: observations,
        }
    }

    fn publish_state_change(
        &mut self,
        index: usize,
        kind: ServiceEventKind,
        severity: EventSeverity,
        message: &str,
    ) {
        let occurred_at = timestamp();
        self.services[index].observation.last_transition_at = occurred_at.clone();
        let event = ServiceEvent {
            event_id: self.sequence + 1,
            service_id: self.services[index].observation.service_id,
            kind,
            severity,
            occurred_at,
            lifecycle_state: self.services[index].observation.lifecycle_state,
            health_state: self.services[index].observation.health_state,
            desired_state: self.services[index].observation.desired_state,
            failure_category: self.services[index].observation.failure_category,
            message: message.to_string(),
        };
        self.publish(
            EventType::ServiceEvent,
            serde_json::to_value(event).expect("serialize Service Event"),
        );
        self.publish_observation(index);
    }

    fn publish_observation(&mut self, index: usize) {
        self.publish(
            EventType::ServiceObservation,
            serde_json::to_value(&self.services[index].observation)
                .expect("serialize Service Observation"),
        );
    }

    fn publish_operation(&mut self, operation: &ServiceOperation) {
        self.publish(
            EventType::Operation,
            serde_json::to_value(operation).expect("serialize Service Operation"),
        );
    }

    fn publish(&mut self, event_type: EventType, payload: Value) {
        self.sequence = self.sequence.wrapping_add(1);
        let envelope = EventEnvelope {
            protocol_version: PROTOCOL_VERSION.to_string(),
            protocol_major: PROTOCOL_MAJOR,
            sequence: self.sequence,
            event_type,
            payload,
        };
        self.recent_envelopes.push_back(envelope.clone());
        while self.recent_envelopes.len() > RECENT_ENVELOPE_CAPACITY {
            self.recent_envelopes.pop_front();
        }
        let _ = self.sender.send(envelope);
    }
}

impl OperationStatus {
    fn is_terminal(self) -> bool {
        matches!(
            self,
            Self::Succeeded | Self::Failed | Self::Cancelled | Self::StopTimedOut
        )
    }
}

fn initial_observation(
    definition: &ServiceDefinition,
    desired_state: DesiredState,
) -> ServiceObservation {
    ServiceObservation {
        service_id: definition.service_id,
        parent_service_id: definition.parent_service_id,
        lifecycle_state: LifecycleState::Stopped,
        health_state: HealthState::Unknown,
        desired_state,
        gateway_connectivity: None,
        failure_category: None,
        initialization_state: None,
        instance_kind: None,
        instance_id: None,
        health_evidence: None,
        restart_policy: definition.restart_policy.clone(),
        last_transition_at: timestamp(),
        current_operation_id: None,
    }
}

fn stack_summary(observations: &[ServiceObservation]) -> StackSummary {
    let roots = observations
        .iter()
        .filter(|service| service.parent_service_id.is_none())
        .collect::<Vec<_>>();
    if roots.is_empty() {
        return StackSummary::Unknown;
    }
    if roots.iter().all(|service| {
        service.desired_state == DesiredState::Stopped
            && service.lifecycle_state == LifecycleState::Stopped
    }) {
        return StackSummary::Stopped;
    }
    if roots.iter().any(|service| {
        service.lifecycle_state == LifecycleState::Failed
            || service.health_state == HealthState::Unhealthy
    }) {
        return StackSummary::Unhealthy;
    }

    let roots_healthy = roots.iter().all(|service| {
        service.lifecycle_state == LifecycleState::Running
            && service.health_state == HealthState::Healthy
    });
    if !roots_healthy {
        return StackSummary::Unknown;
    }

    let all_services_healthy = observations.iter().all(|service| {
        service.lifecycle_state == LifecycleState::Running
            && service.health_state == HealthState::Healthy
    });
    let connectivity_healthy = roots.iter().all(|service| {
        matches!(
            service.gateway_connectivity,
            None | Some(GatewayConnectivity::Connected)
        )
    });
    if all_services_healthy
        && connectivity_healthy
        && observations
            .iter()
            .all(|service| service.instance_kind != Some(InstanceKind::Unmanaged))
    {
        return StackSummary::Healthy;
    }

    // Healthy root processes with an impaired nested service or dependency are degraded.
    StackSummary::Degraded
}

fn default_desired(_service_id: ServiceId) -> DesiredState {
    DesiredState::Running
}

fn stack_service_ids(operation: &ServiceOperation) -> Vec<ServiceId> {
    operation
        .stack
        .as_ref()
        .map(|stack| stack.steps.iter().map(|step| step.service_id).collect())
        .unwrap_or_default()
}

fn service_label(service_id: ServiceId) -> &'static str {
    match service_id {
        ServiceId::Gateway => "Gateway",
        ServiceId::HostAgent => "Host Agent",
        ServiceId::CodexAppServer => "Codex app-server",
    }
}

fn connectivity_name(connectivity: GatewayConnectivity) -> &'static str {
    match connectivity {
        GatewayConnectivity::Connected => "connected",
        GatewayConnectivity::Disconnected => "disconnected",
        GatewayConnectivity::Unknown => "unknown",
    }
}

fn initialization_name(state: AppServerInitializationState) -> &'static str {
    match state {
        AppServerInitializationState::NotStarted => "not-started",
        AppServerInitializationState::Initializing => "initializing",
        AppServerInitializationState::Initialized => "initialized",
        AppServerInitializationState::Failed => "failed",
    }
}

fn timestamp() -> String {
    Utc::now().to_rfc3339_opts(SecondsFormat::Millis, true)
}
