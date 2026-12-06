use crate::app_server::{AppEvent, AppServer};
use crate::log_relay::AppServerLogRelay;
use crate::operations_contract::{
    AppServerInitializationState, AppServerObservation, FailureCategory, HealthState,
    HostAgentLogPage, LifecycleState, OperationAction, OperationStatus, PROTOCOL_MAJOR,
    PROTOCOL_VERSION, ServiceId, ServiceOperation,
};
use chrono::{SecondsFormat, Utc};
use serde_json::Value;
use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex as StdMutex};
use std::time::Duration;
use tokio::sync::{Mutex, OwnedMutexGuard, broadcast};
use tokio::time::sleep;
use tracing::{error, info};
use uuid::Uuid;

const APP_EVENT_CAPACITY: usize = 4096;
const OPERATION_POLL_INTERVAL: Duration = Duration::from_millis(25);

#[derive(Clone)]
pub struct AppServerManager {
    inner: Arc<AppServerManagerInner>,
}

struct AppServerManagerInner {
    state: StdMutex<AppServerManagerState>,
    events: broadcast::Sender<AppEvent>,
    codex_command: String,
    stop_timeout: Duration,
    lifecycle_gate: Arc<Mutex<()>>,
    submission_gate: Arc<Mutex<()>>,
    log_relay: AppServerLogRelay,
}

struct AppServerManagerState {
    observation: AppServerObservation,
    server: Option<Arc<AppServer>>,
    expected_exit_instance_id: Option<String>,
    operations: HashMap<String, ServiceOperation>,
    client_operations: HashMap<String, String>,
    active_turns: HashSet<String>,
    anon_active_turns: usize,
}

#[derive(Debug, Clone)]
pub struct AppServerOperationRejection {
    pub code: &'static str,
    pub message: String,
    pub remediation: &'static str,
}

#[derive(Debug, Clone)]
pub enum SubmittedAppServerOperation {
    Accepted(ServiceOperation),
    Duplicate(ServiceOperation),
}

impl AppServerManager {
    pub fn start(codex_command: String, stop_timeout: Duration) -> Self {
        let (events, _) = broadcast::channel(APP_EVENT_CAPACITY);
        let manager = Self {
            inner: Arc::new(AppServerManagerInner {
                state: StdMutex::new(AppServerManagerState {
                    observation: initial_observation(),
                    server: None,
                    expected_exit_instance_id: None,
                    operations: HashMap::new(),
                    client_operations: HashMap::new(),
                    active_turns: HashSet::new(),
                    anon_active_turns: 0,
                }),
                events,
                codex_command,
                stop_timeout,
                lifecycle_gate: Arc::new(Mutex::new(())),
                submission_gate: Arc::new(Mutex::new(())),
                log_relay: AppServerLogRelay::new(),
            }),
        };
        let startup = manager.clone();
        tokio::spawn(async move {
            let gate = startup.inner.lifecycle_gate.clone().lock_owned().await;
            if let Err(error) = startup.start_once().await {
                error!(%error, "nested Codex app-server failed to initialize");
            }
            drop(gate);
        });
        manager
    }

    pub fn log_page(&self, after: u64, limit: usize) -> HostAgentLogPage {
        self.inner.log_relay.page(after, limit)
    }

    pub fn subscribe(&self) -> broadcast::Receiver<AppEvent> {
        self.inner.events.subscribe()
    }

    pub fn server(&self) -> Option<Arc<AppServer>> {
        self.inner
            .state
            .lock()
            .expect("app-server manager lock poisoned")
            .server
            .clone()
    }

    pub fn observation(&self) -> AppServerObservation {
        self.inner
            .state
            .lock()
            .expect("app-server manager lock poisoned")
            .observation
            .clone()
    }

    pub fn operation(&self, operation_id: &str) -> Option<ServiceOperation> {
        self.inner
            .state
            .lock()
            .expect("app-server manager lock poisoned")
            .operations
            .get(operation_id)
            .cloned()
    }

    pub async fn submit_operation(
        &self,
        client_operation_id: &str,
        action: OperationAction,
    ) -> Result<SubmittedAppServerOperation, AppServerOperationRejection> {
        let _submission = self.inner.submission_gate.lock().await;
        if let Some(existing) = self.operation_for_client(client_operation_id) {
            if existing.action == action {
                return Ok(SubmittedAppServerOperation::Duplicate(existing));
            }
            return Err(AppServerOperationRejection {
                code: "invalid_operation",
                message: "The client operation ID was already used for a different request."
                    .to_string(),
                remediation: "Generate a new client operation ID for each distinct request.",
            });
        }

        if !matches!(action, OperationAction::Inspect | OperationAction::Restart) {
            return Err(AppServerOperationRejection {
                code: "operation_not_supported",
                message: "The Host Agent owns the Codex app-server and supports only inspect and restart for it.".to_string(),
                remediation: "Use Restart on Codex app-server, or Restart/Force Stop Host Agent when the nested service cannot recover.",
            });
        }

        if action == OperationAction::Inspect {
            let operation = self.create_operation(client_operation_id, action);
            let completed = self
                .update_operation(
                    &operation.id,
                    OperationStatus::Succeeded,
                    1.0,
                    "Nested app-server observation is available from GET /v1/app-server.",
                )
                .expect("inspect operation exists");
            return Ok(SubmittedAppServerOperation::Accepted(completed));
        }

        let observation = self.observation();
        if observation.lifecycle_state == LifecycleState::StopTimedOut {
            return Err(AppServerOperationRejection {
                code: "operation_not_supported",
                message: "The previous app-server generation did not stop gracefully and is still observable.".to_string(),
                remediation: "Restart or Force Stop Host Agent. The nested app-server is never force-stopped by PID.",
            });
        }

        let gate = self
            .inner
            .lifecycle_gate
            .clone()
            .try_lock_owned()
            .map_err(|_| AppServerOperationRejection {
                code: "operation_in_progress",
                message: "A conflicting nested app-server operation is already in progress."
                    .to_string(),
                remediation: "Wait for the current operation to finish before retrying.",
            })?;

        let operation = self.create_operation(client_operation_id, action);
        let accepted = operation.clone();
        let manager = self.clone();
        tokio::spawn(async move {
            if let Err(error) = manager.restart(operation.id.clone(), gate).await {
                error!(%error, operation_id = %operation.id, "nested app-server restart failed");
                manager.update_operation(
                    &operation.id,
                    OperationStatus::Failed,
                    1.0,
                    format!("Nested app-server restart failed: {error:#}"),
                );
            }
        });
        Ok(SubmittedAppServerOperation::Accepted(accepted))
    }

    fn operation_for_client(&self, client_operation_id: &str) -> Option<ServiceOperation> {
        let state = self
            .inner
            .state
            .lock()
            .expect("app-server manager lock poisoned");
        state
            .client_operations
            .get(client_operation_id)
            .and_then(|operation_id| state.operations.get(operation_id))
            .cloned()
    }

    fn create_operation(
        &self,
        client_operation_id: &str,
        action: OperationAction,
    ) -> ServiceOperation {
        let mut state = self
            .inner
            .state
            .lock()
            .expect("app-server manager lock poisoned");
        let operation = ServiceOperation {
            id: Uuid::new_v4().to_string(),
            client_operation_id: client_operation_id.to_string(),
            service_id: Some(ServiceId::CodexAppServer),
            action,
            status: OperationStatus::Running,
            progress: 0.0,
            message: Some("Nested app-server operation accepted.".to_string()),
            created_at: timestamp(),
            updated_at: timestamp(),
            stack: None,
        };
        state
            .client_operations
            .insert(client_operation_id.to_string(), operation.id.clone());
        state
            .operations
            .insert(operation.id.clone(), operation.clone());
        operation
    }

    fn update_operation(
        &self,
        operation_id: &str,
        status: OperationStatus,
        progress: f64,
        message: impl Into<String>,
    ) -> Option<ServiceOperation> {
        let mut state = self
            .inner
            .state
            .lock()
            .expect("app-server manager lock poisoned");
        let operation = state.operations.get_mut(operation_id)?;
        if is_terminal(operation.status) {
            return Some(operation.clone());
        }
        operation.status = status;
        operation.progress = progress.clamp(0.0, 1.0);
        operation.message = Some(message.into());
        operation.updated_at = timestamp();
        Some(operation.clone())
    }

    async fn restart(&self, operation_id: String, gate: OwnedMutexGuard<()>) -> anyhow::Result<()> {
        let current = self.server();
        if let Some(server) = current {
            let instance_id = self.observation().instance_id.ok_or_else(|| {
                anyhow::anyhow!("running app-server generation has no instance ID")
            })?;
            {
                let mut state = self
                    .inner
                    .state
                    .lock()
                    .expect("app-server manager lock poisoned");
                state.expected_exit_instance_id = Some(instance_id.clone());
                state.observation.lifecycle_state = LifecycleState::Stopping;
                state.observation.health_state = HealthState::Unknown;
                state.observation.failure_category = None;
                state.observation.checked_at = timestamp();
            }
            self.update_operation(
                &operation_id,
                OperationStatus::Running,
                0.25,
                "Closing app-server stdin and requesting graceful termination.",
            );

            if let Err(error) = server.request_shutdown().await {
                drop(gate);
                self.mark_stop_timed_out();
                self.update_operation(
                    &operation_id,
                    OperationStatus::Failed,
                    1.0,
                    format!("App-server graceful shutdown request failed: {error:#}. Restart or Force Stop Host Agent."),
                );
                return Ok(());
            }

            let deadline = tokio::time::Instant::now() + self.inner.stop_timeout;
            loop {
                match server.is_running().await {
                    Ok(false) => break,
                    Ok(true) if tokio::time::Instant::now() < deadline => {
                        sleep(OPERATION_POLL_INTERVAL).await;
                    }
                    Ok(true) => {
                        drop(gate);
                        self.mark_stop_timed_out();
                        self.update_operation(
                            &operation_id,
                            OperationStatus::StopTimedOut,
                            1.0,
                            format!(
                                "App-server did not exit within {} after stdin closed. The old generation remains observable; Restart or Force Stop Host Agent to recover.",
                                duration_label(self.inner.stop_timeout)
                            ),
                        );
                        return Ok(());
                    }
                    Err(error) => {
                        drop(gate);
                        self.mark_stop_timed_out();
                        self.update_operation(
                            &operation_id,
                            OperationStatus::Failed,
                            1.0,
                            format!("Could not verify app-server graceful exit: {error:#}. Restart or Force Stop Host Agent."),
                        );
                        return Ok(());
                    }
                }
            }

            {
                let mut state = self
                    .inner
                    .state
                    .lock()
                    .expect("app-server manager lock poisoned");
                if state
                    .server
                    .as_ref()
                    .is_some_and(|current| Arc::ptr_eq(current, &server))
                {
                    state.server = None;
                    state.expected_exit_instance_id = None;
                    state.observation.lifecycle_state = LifecycleState::Stopped;
                    state.observation.health_state = HealthState::Unknown;
                    state.observation.initialization_state =
                        AppServerInitializationState::NotStarted;
                    state.observation.failure_category = None;
                    state.observation.instance_id = None;
                    state.observation.user_agent = None;
                    state.observation.server_capabilities = None;
                    clear_active_turns(&mut state);
                    state.observation.checked_at = timestamp();
                }
            }
            self.update_operation(
                &operation_id,
                OperationStatus::Running,
                0.65,
                "Old app-server generation exited; starting a replacement generation.",
            );
        }

        match self.start_once().await {
            Ok(()) => {
                drop(gate);
                self.update_operation(
                    &operation_id,
                    OperationStatus::Succeeded,
                    1.0,
                    "Codex app-server restarted and initialized.",
                );
                Ok(())
            }
            Err(error) => {
                drop(gate);
                self.update_operation(
                    &operation_id,
                    OperationStatus::Failed,
                    1.0,
                    format!("Codex app-server replacement failed to initialize: {error:#}"),
                );
                Ok(())
            }
        }
    }

    fn mark_stop_timed_out(&self) {
        let mut state = self
            .inner
            .state
            .lock()
            .expect("app-server manager lock poisoned");
        state.observation.lifecycle_state = LifecycleState::StopTimedOut;
        state.observation.health_state = HealthState::Unknown;
        state.observation.checked_at = timestamp();
    }

    async fn start_once(&self) -> anyhow::Result<()> {
        let instance_id = Uuid::new_v4().to_string();
        {
            let mut state = self
                .inner
                .state
                .lock()
                .expect("app-server manager lock poisoned");
            state.server = None;
            state.expected_exit_instance_id = None;
            state.observation.initialization_state = AppServerInitializationState::Initializing;
            state.observation.lifecycle_state = LifecycleState::Starting;
            state.observation.health_state = HealthState::Unknown;
            state.observation.failure_category = None;
            state.observation.instance_id = None;
            state.observation.user_agent = None;
            state.observation.server_capabilities = None;
            clear_active_turns(&mut state);
            state.observation.checked_at = timestamp();
        }

        match AppServer::start(
            &self.inner.codex_command,
            self.inner.log_relay.clone(),
            instance_id.clone(),
        )
        .await
        {
            Ok((server, events)) => {
                let user_agent = server.user_agent();
                let server_capabilities = server.server_capabilities();
                {
                    let mut state = self
                        .inner
                        .state
                        .lock()
                        .expect("app-server manager lock poisoned");
                    state.observation.initialization_state =
                        AppServerInitializationState::Initialized;
                    state.observation.lifecycle_state = LifecycleState::Running;
                    state.observation.health_state = HealthState::Healthy;
                    state.observation.failure_category = None;
                    state.observation.instance_id = Some(instance_id.clone());
                    state.observation.user_agent = user_agent;
                    state.observation.server_capabilities = server_capabilities;
                    state.observation.checked_at = timestamp();
                    state.server = Some(Arc::clone(&server));
                }
                info!("nested Codex app-server initialized");
                self.monitor_server(server, instance_id, events);
                Ok(())
            }
            Err(error) => {
                let category = classify_start_failure(&error);
                let mut state = self
                    .inner
                    .state
                    .lock()
                    .expect("app-server manager lock poisoned");
                state.server = None;
                state.expected_exit_instance_id = None;
                state.observation.initialization_state = AppServerInitializationState::Failed;
                state.observation.lifecycle_state = LifecycleState::Failed;
                state.observation.health_state = HealthState::Unhealthy;
                state.observation.failure_category = Some(category);
                state.observation.instance_id = Some(instance_id);
                state.observation.user_agent = None;
                state.observation.server_capabilities = None;
                state.observation.checked_at = timestamp();
                Err(error)
            }
        }
    }

    fn monitor_server(
        &self,
        server: Arc<AppServer>,
        instance_id: String,
        mut events: broadcast::Receiver<AppEvent>,
    ) {
        let manager = self.clone();
        let events_tx = self.inner.events.clone();
        tokio::spawn(async move {
            loop {
                let event = match events.recv().await {
                    Ok(event) => event,
                    Err(broadcast::error::RecvError::Lagged(skipped)) => {
                        error!(skipped, "app-server lifecycle event stream lagged");
                        continue;
                    }
                    Err(broadcast::error::RecvError::Closed) => break,
                };
                if let AppEvent::Notification { method, params } = &event {
                    if matches!(
                        method.as_str(),
                        "turn/started" | "turn/completed" | "turn/interrupted"
                    ) {
                        let mut state = manager
                            .inner
                            .state
                            .lock()
                            .expect("app-server manager lock poisoned");
                        let current = state
                            .server
                            .as_ref()
                            .is_some_and(|current| Arc::ptr_eq(current, &server))
                            && state.observation.instance_id.as_deref()
                                == Some(instance_id.as_str());
                        if current {
                            record_turn_notification(&mut state, method, params);
                        }
                    }
                }
                if let AppEvent::Exited { status } = &event {
                    let mut state = manager
                        .inner
                        .state
                        .lock()
                        .expect("app-server manager lock poisoned");
                    let current = state
                        .server
                        .as_ref()
                        .is_some_and(|current| Arc::ptr_eq(current, &server))
                        && state.observation.instance_id.as_deref() == Some(instance_id.as_str());
                    if !current {
                        let _ = events_tx.send(event);
                        break;
                    }
                    let expected =
                        state.expected_exit_instance_id.as_deref() == Some(instance_id.as_str());
                    state.server = None;
                    state.expected_exit_instance_id = None;
                    state.observation.checked_at = timestamp();
                    state.observation.instance_id = None;
                    state.observation.user_agent = None;
                    state.observation.server_capabilities = None;
                    clear_active_turns(&mut state);
                    if expected {
                        state.observation.initialization_state =
                            AppServerInitializationState::NotStarted;
                        state.observation.lifecycle_state = LifecycleState::Stopped;
                        state.observation.health_state = HealthState::Unknown;
                        state.observation.failure_category = None;
                        info!(status, "nested Codex app-server stopped gracefully");
                    } else {
                        state.observation.initialization_state =
                            AppServerInitializationState::Failed;
                        state.observation.lifecycle_state = LifecycleState::Failed;
                        state.observation.health_state = HealthState::Unhealthy;
                        state.observation.failure_category =
                            Some(FailureCategory::AppServerCrashed);
                        error!(status, "nested Codex app-server exited unexpectedly");
                    }
                    let _ = events_tx.send(event);
                    break;
                }
                let _ = events_tx.send(event);
            }
        });
    }
}

fn initial_observation() -> AppServerObservation {
    AppServerObservation {
        protocol_version: PROTOCOL_VERSION.to_string(),
        protocol_major: PROTOCOL_MAJOR,
        initialization_state: AppServerInitializationState::NotStarted,
        lifecycle_state: LifecycleState::Stopped,
        health_state: HealthState::Unknown,
        failure_category: None,
        instance_id: None,
        user_agent: None,
        server_capabilities: None,
        checked_at: timestamp(),
        active_turn_count: 0,
    }
}

fn clear_active_turns(state: &mut AppServerManagerState) {
    state.active_turns.clear();
    state.anon_active_turns = 0;
    state.observation.active_turn_count = 0;
}

fn record_turn_notification(state: &mut AppServerManagerState, method: &str, params: &Value) {
    let key = extract_turn_key(params);
    match method {
        "turn/started" => {
            if let Some(key) = key {
                state.active_turns.insert(key);
            } else {
                state.anon_active_turns = state.anon_active_turns.saturating_add(1);
            }
        }
        "turn/completed" | "turn/interrupted" => {
            if let Some(key) = key {
                state.active_turns.remove(&key);
            } else {
                state.anon_active_turns = state.anon_active_turns.saturating_sub(1);
            }
        }
        _ => return,
    }
    state.observation.active_turn_count = u32::try_from(
        state
            .active_turns
            .len()
            .saturating_add(state.anon_active_turns),
    )
    .unwrap_or(u32::MAX);
}

fn extract_turn_key(params: &Value) -> Option<String> {
    let turn_id = params
        .get("turn")
        .and_then(|turn| turn.get("id"))
        .and_then(Value::as_str)
        .or_else(|| params.get("turnId").and_then(Value::as_str))?;
    let thread_id = params
        .get("thread")
        .and_then(|thread| thread.get("id"))
        .and_then(Value::as_str)
        .or_else(|| params.get("threadId").and_then(Value::as_str));
    Some(match thread_id {
        Some(thread_id) => format!("{thread_id}:{turn_id}"),
        None => turn_id.to_string(),
    })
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

fn classify_start_failure(error: &anyhow::Error) -> FailureCategory {
    let text = format!("{error:#}").to_ascii_lowercase();
    if error.chain().any(|cause| {
        cause
            .downcast_ref::<std::io::Error>()
            .is_some_and(|error| error.kind() == std::io::ErrorKind::NotFound)
    }) {
        return FailureCategory::CodexCliMissing;
    }
    if text.contains("not logged in")
        || text.contains("authentication")
        || text.contains("unauthorized")
    {
        return FailureCategory::CodexNotAuthenticated;
    }
    if text.contains("incompatible") || text.contains("protocol") {
        return FailureCategory::AppServerIncompatible;
    }
    FailureCategory::AppServerStartFailed
}

fn timestamp() -> String {
    Utc::now().to_rfc3339_opts(SecondsFormat::Millis, true)
}

fn duration_label(duration: Duration) -> String {
    if duration.as_millis().is_multiple_of(1_000) {
        format!("{} seconds", duration.as_secs())
    } else {
        format!("{} ms", duration.as_millis())
    }
}
