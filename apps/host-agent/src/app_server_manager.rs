use crate::app_server::{AppEvent, AppServer};
use crate::operations_contract::{
    AppServerInitializationState, AppServerObservation, FailureCategory, HealthState,
    LifecycleState, PROTOCOL_MAJOR, PROTOCOL_VERSION,
};
use chrono::{SecondsFormat, Utc};
use std::sync::{Arc, Mutex};
use tokio::sync::broadcast;
use tracing::{error, info};
use uuid::Uuid;

const APP_EVENT_CAPACITY: usize = 4096;

#[derive(Clone)]
pub struct AppServerManager {
    inner: Arc<Mutex<AppServerManagerState>>,
    events: broadcast::Sender<AppEvent>,
}

struct AppServerManagerState {
    observation: AppServerObservation,
    server: Option<Arc<AppServer>>,
}

impl AppServerManager {
    pub fn start(codex_command: String) -> Arc<Self> {
        let (events, _) = broadcast::channel(APP_EVENT_CAPACITY);
        let manager = Arc::new(Self {
            inner: Arc::new(Mutex::new(AppServerManagerState {
                observation: AppServerObservation {
                    protocol_version: PROTOCOL_VERSION.to_string(),
                    protocol_major: PROTOCOL_MAJOR,
                    initialization_state: AppServerInitializationState::Initializing,
                    lifecycle_state: LifecycleState::Starting,
                    health_state: HealthState::Unknown,
                    failure_category: None,
                    instance_id: None,
                    user_agent: None,
                    server_capabilities: None,
                    checked_at: timestamp(),
                },
                server: None,
            })),
            events,
        });
        let startup = Arc::clone(&manager);
        tokio::spawn(async move {
            startup.start_once(codex_command).await;
        });
        manager
    }

    pub fn subscribe(&self) -> broadcast::Receiver<AppEvent> {
        self.events.subscribe()
    }

    pub fn server(&self) -> Option<Arc<AppServer>> {
        self.inner
            .lock()
            .expect("app-server manager lock poisoned")
            .server
            .clone()
    }

    pub fn observation(&self) -> AppServerObservation {
        self.inner
            .lock()
            .expect("app-server manager lock poisoned")
            .observation
            .clone()
    }

    async fn start_once(&self, codex_command: String) {
        let instance_id = Uuid::new_v4().to_string();
        match AppServer::start(&codex_command).await {
            Ok((server, mut events)) => {
                let user_agent = server.user_agent();
                let server_capabilities = server.server_capabilities();
                {
                    let mut inner = self.inner.lock().expect("app-server manager lock poisoned");
                    inner.observation.initialization_state =
                        AppServerInitializationState::Initialized;
                    inner.observation.lifecycle_state = LifecycleState::Running;
                    inner.observation.health_state = HealthState::Healthy;
                    inner.observation.failure_category = None;
                    inner.observation.instance_id = Some(instance_id);
                    inner.observation.user_agent = user_agent;
                    inner.observation.server_capabilities = server_capabilities;
                    inner.observation.checked_at = timestamp();
                    inner.server = Some(Arc::clone(&server));
                }
                info!("nested Codex app-server initialized");

                let manager = self.clone();
                let events_tx = self.events.clone();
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
                        if let AppEvent::Exited { status } = &event {
                            let mut inner = manager
                                .inner
                                .lock()
                                .expect("app-server manager lock poisoned");
                            inner.server = None;
                            inner.observation.initialization_state =
                                AppServerInitializationState::Failed;
                            inner.observation.lifecycle_state = LifecycleState::Failed;
                            inner.observation.health_state = HealthState::Unhealthy;
                            inner.observation.failure_category =
                                Some(FailureCategory::AppServerCrashed);
                            inner.observation.checked_at = timestamp();
                            error!(status, "nested Codex app-server exited unexpectedly");
                        }
                        let _ = events_tx.send(event);
                    }
                });
            }
            Err(error) => {
                let category = classify_start_failure(&error);
                error!(%error, ?category, "nested Codex app-server failed to initialize");
                let mut inner = self.inner.lock().expect("app-server manager lock poisoned");
                inner.server = None;
                inner.observation.initialization_state = AppServerInitializationState::Failed;
                inner.observation.lifecycle_state = LifecycleState::Failed;
                inner.observation.health_state = HealthState::Unhealthy;
                inner.observation.failure_category = Some(category);
                inner.observation.instance_id = Some(instance_id);
                inner.observation.user_agent = None;
                inner.observation.server_capabilities = None;
                inner.observation.checked_at = timestamp();
            }
        }
    }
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
