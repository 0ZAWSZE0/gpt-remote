use crate::definition::ServiceDefinition;
use crate::operations_contract::{
    AuditEntry, AuditOutcome, AuditSeverity, DesiredState, EventEnvelope, EventSeverity, EventType,
    FailureCategory, HealthEvidence, HealthProbeResult, HealthState, InstanceKind, LifecycleState,
    OperationAction, OperationStatus, PROTOCOL_MAJOR, PROTOCOL_VERSION, RestartPolicy,
    ServiceEvent, ServiceEventKind, ServiceId, ServiceObservation, ServiceOperation,
    ServiceTreeSnapshot, StackSummary,
};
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
}

struct ObservationInner {
    observation: ServiceObservation,
    sequence: u64,
    generation: u64,
    consecutive_successes: u32,
    consecutive_failures: u32,
    last_valid_result_at: Instant,
    // Ticket 09 owns durable stream storage and replay. Ticket 03 keeps the same
    // operation/audit seam in memory so runtime and API code do not encode storage.
    operations: HashMap<String, ServiceOperation>,
    client_operations: HashMap<String, String>,
    audit_entries: Vec<AuditEntry>,
    recent_envelopes: VecDeque<EventEnvelope>,
}

impl ObservationStore {
    pub fn new(definition: ServiceDefinition) -> Self {
        let (sender, _) = broadcast::channel(EVENT_BUFFER_CAPACITY);
        let observation = ServiceObservation {
            service_id: definition.service_id,
            parent_service_id: definition.parent_service_id,
            lifecycle_state: LifecycleState::Stopped,
            health_state: HealthState::Unknown,
            desired_state: DesiredState::Running,
            gateway_connectivity: None,
            failure_category: None,
            instance_kind: None,
            instance_id: None,
            health_evidence: None,
            restart_policy: RestartPolicy {
                automatic: definition.restart_policy.automatic,
            },
            last_transition_at: timestamp(),
            current_operation_id: None,
        };
        Self {
            inner: Arc::new(Mutex::new(ObservationInner {
                observation,
                sequence: 0,
                generation: 0,
                consecutive_successes: 0,
                consecutive_failures: 0,
                last_valid_result_at: Instant::now(),
                operations: HashMap::new(),
                client_operations: HashMap::new(),
                audit_entries: Vec::new(),
                recent_envelopes: VecDeque::new(),
            })),
            sender,
        }
    }

    pub fn begin_start(&self) -> u64 {
        let mut inner = self.inner.lock().expect("observation store poisoned");
        inner.generation = inner.generation.wrapping_add(1);
        let generation = inner.generation;
        inner.observation.lifecycle_state = LifecycleState::Starting;
        inner.observation.health_state = HealthState::Unknown;
        inner.observation.failure_category = None;
        inner.observation.instance_kind = None;
        inner.observation.instance_id = None;
        inner.observation.health_evidence = None;
        inner.consecutive_successes = 0;
        inner.consecutive_failures = 0;
        inner.last_valid_result_at = Instant::now();
        inner.publish_state_change(
            &self.sender,
            ServiceEventKind::Lifecycle,
            EventSeverity::Info,
            "Gateway Managed Instance is starting.",
        );
        generation
    }

    pub fn mark_running(&self, generation: u64, process_id: u32, instance_id: &str) {
        let mut inner = self.inner.lock().expect("observation store poisoned");
        if inner.generation != generation {
            return;
        }
        inner.observation.lifecycle_state = LifecycleState::Running;
        inner.observation.health_state = HealthState::Unknown;
        inner.observation.failure_category = None;
        inner.observation.instance_kind = Some(InstanceKind::Managed);
        inner.observation.instance_id = Some(instance_id.to_string());
        inner.last_valid_result_at = Instant::now();
        inner.publish_state_change(
            &self.sender,
            ServiceEventKind::Lifecycle,
            EventSeverity::Info,
            &format!("Gateway process {process_id} is running as a Managed Instance."),
        );
    }

    pub fn mark_start_succeeded(&self, generation: u64) {
        let mut inner = self.inner.lock().expect("observation store poisoned");
        if inner.generation != generation {
            return;
        }
        inner.observation.desired_state = DesiredState::Running;
        inner.publish_state_change(
            &self.sender,
            ServiceEventKind::Lifecycle,
            EventSeverity::Info,
            "Gateway start succeeded after reaching healthy state.",
        );
    }

    pub fn mark_stopping(&self, generation: u64, desired_state: DesiredState) {
        let mut inner = self.inner.lock().expect("observation store poisoned");
        if inner.generation != generation {
            return;
        }
        inner.observation.lifecycle_state = LifecycleState::Stopping;
        inner.observation.health_state = HealthState::Unknown;
        inner.observation.desired_state = desired_state;
        inner.observation.failure_category = None;
        inner.publish_state_change(
            &self.sender,
            ServiceEventKind::Lifecycle,
            EventSeverity::Info,
            "Gateway is stopping after graceful shutdown was requested.",
        );
    }

    pub fn mark_stopped(&self, generation: u64, desired_state: DesiredState, message: &str) {
        let mut inner = self.inner.lock().expect("observation store poisoned");
        if inner.generation != generation {
            return;
        }
        inner.observation.lifecycle_state = LifecycleState::Stopped;
        inner.observation.health_state = HealthState::Unknown;
        inner.observation.desired_state = desired_state;
        inner.observation.failure_category = None;
        inner.observation.instance_kind = None;
        inner.observation.instance_id = None;
        inner.observation.health_evidence = None;
        inner.consecutive_successes = 0;
        inner.consecutive_failures = 0;
        inner.publish_state_change(
            &self.sender,
            ServiceEventKind::Lifecycle,
            EventSeverity::Info,
            message,
        );
    }

    pub fn mark_stop_timed_out(&self, generation: u64, desired_state: DesiredState) {
        let mut inner = self.inner.lock().expect("observation store poisoned");
        if inner.generation != generation {
            return;
        }
        inner.observation.lifecycle_state = LifecycleState::StopTimedOut;
        inner.observation.health_state = HealthState::Unknown;
        inner.observation.desired_state = desired_state;
        inner.observation.failure_category = Some(FailureCategory::GatewayUnreachable);
        inner.publish_state_change(
            &self.sender,
            ServiceEventKind::Lifecycle,
            EventSeverity::Warning,
            "Gateway did not stop within the graceful shutdown window. Force Stop is required.",
        );
    }

    pub fn mark_spawn_failed(&self, generation: u64, message: &str) {
        let mut inner = self.inner.lock().expect("observation store poisoned");
        if inner.generation != generation {
            return;
        }
        inner.observation.lifecycle_state = LifecycleState::Failed;
        inner.observation.health_state = HealthState::Unknown;
        inner.observation.failure_category = Some(FailureCategory::GatewayUnreachable);
        inner.observation.instance_kind = None;
        inner.observation.instance_id = None;
        inner.publish_state_change(
            &self.sender,
            ServiceEventKind::Process,
            EventSeverity::Error,
            message,
        );
    }

    pub fn process_exited(&self, generation: u64, status: &str) {
        let mut inner = self.inner.lock().expect("observation store poisoned");
        if inner.generation != generation
            || inner.observation.lifecycle_state == LifecycleState::Stopped
        {
            return;
        }
        if inner.observation.desired_state == DesiredState::Stopped
            && matches!(
                inner.observation.lifecycle_state,
                LifecycleState::Stopping | LifecycleState::StopTimedOut
            )
        {
            inner.observation.lifecycle_state = LifecycleState::Stopped;
            inner.observation.health_state = HealthState::Unknown;
            inner.observation.failure_category = None;
            inner.observation.instance_kind = None;
            inner.observation.instance_id = None;
            inner.publish_state_change(
                &self.sender,
                ServiceEventKind::Process,
                EventSeverity::Info,
                &format!("Gateway stopped after the graceful timeout ({status})."),
            );
            return;
        }
        inner.observation.lifecycle_state = LifecycleState::Failed;
        inner.observation.health_state = HealthState::Unknown;
        inner.observation.failure_category = Some(FailureCategory::GatewayUnreachable);
        inner.observation.instance_kind = None;
        inner.observation.instance_id = None;
        inner.publish_state_change(
            &self.sender,
            ServiceEventKind::Process,
            EventSeverity::Error,
            &format!("Gateway process exited unexpectedly ({status})."),
        );
    }

    pub fn record_probe(
        &self,
        generation: u64,
        result: HealthProbeResult,
        failure_category: Option<FailureCategory>,
        checked_at: String,
    ) {
        let mut inner = self.inner.lock().expect("observation store poisoned");
        if inner.generation != generation
            || inner.observation.lifecycle_state != LifecycleState::Running
        {
            return;
        }

        inner.last_valid_result_at = Instant::now();
        match result {
            HealthProbeResult::Healthy => {
                inner.consecutive_successes = inner.consecutive_successes.saturating_add(1);
                inner.consecutive_failures = 0;
            }
            HealthProbeResult::Unhealthy => {
                inner.consecutive_failures = inner.consecutive_failures.saturating_add(1);
                inner.consecutive_successes = 0;
                if inner.observation.health_state == HealthState::Unhealthy
                    && let Some(category) = failure_category
                {
                    inner.observation.failure_category = Some(category);
                }
            }
        }
        inner.observation.health_evidence = Some(HealthEvidence {
            result,
            checked_at,
            consecutive_successes: inner.consecutive_successes,
            consecutive_failures: inner.consecutive_failures,
            failure_category,
        });

        match result {
            HealthProbeResult::Healthy
                if inner.consecutive_successes >= 3
                    && inner.observation.health_state != HealthState::Healthy =>
            {
                inner.observation.health_state = HealthState::Healthy;
                inner.observation.failure_category = None;
                inner.publish_state_change(
                    &self.sender,
                    ServiceEventKind::Health,
                    EventSeverity::Info,
                    "Gateway health became healthy after three consecutive successful probes.",
                );
                return;
            }
            HealthProbeResult::Unhealthy
                if inner.consecutive_failures >= 3
                    && inner.observation.health_state != HealthState::Unhealthy =>
            {
                inner.observation.health_state = HealthState::Unhealthy;
                inner.observation.failure_category = failure_category;
                inner.publish_state_change(
                    &self.sender,
                    ServiceEventKind::Health,
                    EventSeverity::Warning,
                    "Gateway health became unhealthy after three consecutive failed probes.",
                );
                return;
            }
            _ => {}
        }

        inner.publish_observation(&self.sender);
    }

    pub fn mark_stale(&self, generation: u64, stale_after: std::time::Duration) -> bool {
        let mut inner = self.inner.lock().expect("observation store poisoned");
        if inner.generation != generation
            || inner.observation.lifecycle_state != LifecycleState::Running
            || inner.observation.health_state == HealthState::Unknown
            || inner.last_valid_result_at.elapsed() < stale_after
        {
            return false;
        }

        inner.observation.health_state = HealthState::Unknown;
        inner.observation.failure_category = None;
        inner.consecutive_successes = 0;
        inner.consecutive_failures = 0;
        inner.publish_state_change(
            &self.sender,
            ServiceEventKind::Health,
            EventSeverity::Warning,
            "Gateway health evidence is stale; health is unknown.",
        );
        true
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
        };
        inner
            .client_operations
            .insert(client_operation_id.to_string(), operation.id.clone());
        inner
            .operations
            .insert(operation.id.clone(), operation.clone());
        if action != OperationAction::Inspect {
            inner.observation.current_operation_id = Some(operation.id.clone());
        }
        inner.publish_operation(&self.sender, &operation);
        if action != OperationAction::Inspect {
            inner.publish_observation(&self.sender);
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
        let operation = inner.operations.get_mut(operation_id)?;
        if operation.status.is_terminal() {
            return Some(operation.clone());
        }
        operation.status = status;
        operation.progress = progress.clamp(0.0, 1.0);
        operation.message = Some(message.into());
        operation.updated_at = timestamp();
        let updated = operation.clone();
        inner.publish_operation(&self.sender, &updated);
        if status.is_terminal()
            && inner.observation.current_operation_id.as_deref() == Some(operation_id)
        {
            inner.observation.current_operation_id = None;
            inner.publish_observation(&self.sender);
        }
        Some(updated)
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
            &self.sender,
            EventType::AuditEntry,
            serde_json::to_value(&entry).expect("serialize Audit Entry"),
        );
        entry
    }

    pub fn snapshot(&self) -> ServiceTreeSnapshot {
        let inner = self.inner.lock().expect("observation store poisoned");
        inner.snapshot()
    }

    pub fn service(&self, service_id: ServiceId) -> Option<ServiceObservation> {
        let inner = self.inner.lock().expect("observation store poisoned");
        (inner.observation.service_id == service_id).then(|| inner.observation.clone())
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

    pub fn is_healthy(&self, generation: u64) -> bool {
        let inner = self.inner.lock().expect("observation store poisoned");
        inner.generation == generation && inner.observation.health_state == HealthState::Healthy
    }

    pub fn lifecycle_state(&self, generation: u64) -> Option<LifecycleState> {
        let inner = self.inner.lock().expect("observation store poisoned");
        (inner.generation == generation).then_some(inner.observation.lifecycle_state)
    }

    pub fn generation(&self) -> u64 {
        let inner = self.inner.lock().expect("observation store poisoned");
        inner.generation
    }
}

impl ObservationInner {
    fn snapshot(&self) -> ServiceTreeSnapshot {
        ServiceTreeSnapshot {
            summary: stack_summary(&self.observation),
            services: vec![self.observation.clone()],
        }
    }

    fn publish_state_change(
        &mut self,
        sender: &broadcast::Sender<EventEnvelope>,
        kind: ServiceEventKind,
        severity: EventSeverity,
        message: &str,
    ) {
        self.observation.last_transition_at = timestamp();
        let event_id = self.sequence + 1;
        let event = ServiceEvent {
            event_id,
            service_id: self.observation.service_id,
            kind,
            severity,
            occurred_at: self.observation.last_transition_at.clone(),
            lifecycle_state: self.observation.lifecycle_state,
            health_state: self.observation.health_state,
            desired_state: self.observation.desired_state,
            failure_category: self.observation.failure_category,
            message: message.to_string(),
        };
        self.publish(
            sender,
            EventType::ServiceEvent,
            serde_json::to_value(event).expect("serialize Service Event"),
        );
        self.publish_observation(sender);
    }

    fn publish_observation(&mut self, sender: &broadcast::Sender<EventEnvelope>) {
        self.publish(
            sender,
            EventType::ServiceObservation,
            serde_json::to_value(&self.observation).expect("serialize Service Observation"),
        );
    }

    fn publish_operation(
        &mut self,
        sender: &broadcast::Sender<EventEnvelope>,
        operation: &ServiceOperation,
    ) {
        self.publish(
            sender,
            EventType::Operation,
            serde_json::to_value(operation).expect("serialize Service Operation"),
        );
    }

    fn publish(
        &mut self,
        sender: &broadcast::Sender<EventEnvelope>,
        event_type: EventType,
        payload: Value,
    ) {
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
        let _ = sender.send(envelope);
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

fn stack_summary(observation: &ServiceObservation) -> StackSummary {
    if observation.desired_state == DesiredState::Stopped
        && observation.lifecycle_state == LifecycleState::Stopped
    {
        return StackSummary::Stopped;
    }
    if observation.lifecycle_state == LifecycleState::Failed
        || observation.lifecycle_state == LifecycleState::StopTimedOut
        || observation.health_state == HealthState::Unhealthy
    {
        return StackSummary::Unhealthy;
    }
    if observation.lifecycle_state == LifecycleState::Running
        && observation.health_state == HealthState::Healthy
    {
        return StackSummary::Healthy;
    }
    StackSummary::Unknown
}

fn timestamp() -> String {
    Utc::now().to_rfc3339_opts(SecondsFormat::Millis, true)
}
