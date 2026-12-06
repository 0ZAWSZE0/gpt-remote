use service_supervisor::definition::{HealthCheckSpec, LaunchSpec, ServiceDefinition};
use service_supervisor::notifications::{
    Clock, NOTIFICATION_COOLDOWN, NotificationCandidate, NotificationDecision,
    NotificationDispatcher, NotificationSink, NotificationTrigger, ToastError, ToastMessage,
    ToastPort, ToastReceipt,
};
use service_supervisor::observation::ObservationStore;
use service_supervisor::operations_contract::{
    AppServerInitializationState, AppServerObservation, DesiredState, EventType, FailureCategory,
    HealthProbeResult, HealthState, LifecycleState, RestartPolicy, ServiceId,
};
use service_supervisor::persistence::{
    NotificationDeliveryState, NotificationReservation, ServiceEventQuery, StateStore,
};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{Receiver, channel};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

#[derive(Default)]
struct RecordingSink {
    failures: Mutex<Vec<NotificationCandidate>>,
    recoveries: Mutex<Vec<ServiceId>>,
}

impl NotificationSink for RecordingSink {
    fn on_failure(&self, candidate: NotificationCandidate) -> anyhow::Result<NotificationDecision> {
        self.failures.lock().unwrap().push(candidate);
        Ok(NotificationDecision::Scheduled)
    }

    fn on_recovery(&self, service_id: ServiceId) -> anyhow::Result<()> {
        self.recoveries.lock().unwrap().push(service_id);
        Ok(())
    }
}

fn gateway_definition() -> ServiceDefinition {
    ServiceDefinition {
        service_id: ServiceId::Gateway,
        parent_service_id: None,
        restart_policy: RestartPolicy { automatic: true },
        launch: LaunchSpec {
            program: "gateway-fixture.exe".into(),
            arguments: Vec::new(),
            environment: Vec::new(),
        },
        health: HealthCheckSpec {
            url: "http://127.0.0.1:1/api/health".to_string(),
            expected_service: "gpt-remote-gateway".to_string(),
            startup_interval: Duration::from_millis(10),
            interval: Duration::from_millis(10),
            timeout: Duration::from_millis(10),
            stale_after: Duration::from_secs(1),
        },
        management: None,
    }
}

#[test]
fn failed_lifecycle_notifies_only_when_entering_failed() {
    let sink = Arc::new(RecordingSink::default());
    let store = ObservationStore::try_with_state_and_notifications(
        vec![gateway_definition()],
        StateStore::open_in_memory().expect("state store"),
        sink.clone(),
    )
    .expect("observation store");
    let generation = store.begin_start(ServiceId::Gateway);
    store.mark_running(ServiceId::Gateway, generation, 4242, "instance-1");

    store.process_exited(
        ServiceId::Gateway,
        generation,
        "exit code 1",
        FailureCategory::GatewayUnreachable,
    );
    store.process_exited(
        ServiceId::Gateway,
        generation,
        "exit code 2",
        FailureCategory::GatewayUnreachable,
    );

    let failures = sink.failures.lock().unwrap();
    assert_eq!(
        failures.len(),
        1,
        "failed state is an edge, not a polling state"
    );
    assert_eq!(failures[0].service_id, ServiceId::Gateway);
    assert_eq!(failures[0].trigger, NotificationTrigger::LifecycleFailed);
    assert_eq!(
        failures[0].failure_category,
        FailureCategory::GatewayUnreachable
    );
}

#[test]
fn third_consecutive_health_failure_notifies_once_and_recovery_clears_the_edge() {
    let sink = Arc::new(RecordingSink::default());
    let store = ObservationStore::try_with_state_and_notifications(
        vec![gateway_definition()],
        StateStore::open_in_memory().expect("state store"),
        sink.clone(),
    )
    .expect("observation store");
    let generation = store.begin_start(ServiceId::Gateway);
    store.mark_running(ServiceId::Gateway, generation, 4242, "instance-1");

    for _ in 0..2 {
        store.record_probe(
            ServiceId::Gateway,
            generation,
            HealthProbeResult::Unhealthy,
            Some(FailureCategory::GatewayUnreachable),
            "2026-11-27T00:00:00.000Z".to_string(),
        );
    }
    assert!(sink.failures.lock().unwrap().is_empty());

    store.record_probe(
        ServiceId::Gateway,
        generation,
        HealthProbeResult::Unhealthy,
        Some(FailureCategory::GatewayUnreachable),
        "2026-11-27T00:00:01.000Z".to_string(),
    );
    store.record_probe(
        ServiceId::Gateway,
        generation,
        HealthProbeResult::Unhealthy,
        Some(FailureCategory::GatewayUnreachable),
        "2026-11-27T00:00:02.000Z".to_string(),
    );
    {
        let failures = sink.failures.lock().unwrap();
        assert_eq!(failures.len(), 1);
        assert_eq!(
            failures[0].trigger,
            NotificationTrigger::ConsecutiveHealthFailures
        );
    }

    for _ in 0..3 {
        store.record_probe(
            ServiceId::Gateway,
            generation,
            HealthProbeResult::Healthy,
            None,
            "2026-11-27T00:00:03.000Z".to_string(),
        );
    }
    assert_eq!(*sink.recoveries.lock().unwrap(), vec![ServiceId::Gateway]);

    for _ in 0..3 {
        store.record_probe(
            ServiceId::Gateway,
            generation,
            HealthProbeResult::Unhealthy,
            Some(FailureCategory::GatewayUnreachable),
            "2026-11-27T00:00:04.000Z".to_string(),
        );
    }
    assert_eq!(sink.failures.lock().unwrap().len(), 2);
}

#[test]
fn stopping_stop_timeout_and_stale_states_do_not_notify() {
    let sink = Arc::new(RecordingSink::default());
    let store = ObservationStore::try_with_state_and_notifications(
        vec![gateway_definition()],
        StateStore::open_in_memory().expect("state store"),
        sink.clone(),
    )
    .expect("observation store");
    let generation = store.begin_start(ServiceId::Gateway);
    store.mark_running(ServiceId::Gateway, generation, 4242, "instance-1");

    store.mark_stale(ServiceId::Gateway, generation, Duration::ZERO);
    store.mark_stopping(ServiceId::Gateway, generation, DesiredState::Stopped);
    store.mark_stopped(
        ServiceId::Gateway,
        generation,
        DesiredState::Stopped,
        "owner stopped the service",
    );
    store.mark_stop_timed_out(ServiceId::Gateway, generation, DesiredState::Stopped);

    assert!(sink.failures.lock().unwrap().is_empty());
    assert!(sink.recoveries.lock().unwrap().is_empty());
}

#[test]
fn nested_app_server_failure_coalesces_failed_and_unhealthy_and_uses_unknown_category() {
    let sink = Arc::new(RecordingSink::default());
    let store = ObservationStore::try_with_state_and_notifications(
        vec![ServiceDefinition::observed_app_server()],
        StateStore::open_in_memory().expect("state store"),
        sink.clone(),
    )
    .expect("observation store");
    let failed = AppServerObservation {
        protocol_version: "1.0.0".to_string(),
        protocol_major: 1,
        initialization_state: AppServerInitializationState::Failed,
        lifecycle_state: LifecycleState::Failed,
        health_state: HealthState::Unhealthy,
        failure_category: None,
        instance_id: None,
        user_agent: None,
        server_capabilities: None,
        checked_at: "2026-11-27T00:00:00.000Z".to_string(),
        active_turn_count: 0,
    };

    store.update_app_server(&failed);
    store.update_app_server(&failed);

    let failures = sink.failures.lock().unwrap();
    assert_eq!(failures.len(), 1);
    assert_eq!(failures[0].trigger, NotificationTrigger::LifecycleFailed);
    assert_eq!(
        failures[0].failure_category,
        FailureCategory::UnknownFailure
    );
}

#[test]
fn update_app_server_propagates_active_turn_count_and_emits_observation_without_event_spam() {
    let sink = Arc::new(RecordingSink::default());
    let store = ObservationStore::try_with_state_and_notifications(
        vec![ServiceDefinition::observed_app_server()],
        StateStore::open_in_memory().expect("state store"),
        sink,
    )
    .expect("observation store");
    let (_, _, _, mut rx) = store.subscribe(None);

    let mut observation = AppServerObservation {
        protocol_version: "1.0.0".to_string(),
        protocol_major: 1,
        initialization_state: AppServerInitializationState::Initialized,
        lifecycle_state: LifecycleState::Running,
        health_state: HealthState::Healthy,
        failure_category: None,
        instance_id: Some("app-server-1".to_string()),
        user_agent: Some("codex/1.0".to_string()),
        server_capabilities: None,
        checked_at: "2026-11-27T00:00:00.000Z".to_string(),
        active_turn_count: 0,
    };
    store.update_app_server(&observation);
    assert_eq!(
        store
            .service(ServiceId::CodexAppServer)
            .expect("app-server observation")
            .active_turn_count,
        0
    );

    // Drain initial state-change frames.
    while rx.try_recv().is_ok() {}

    observation.active_turn_count = 2;
    store.update_app_server(&observation);

    assert_eq!(
        store
            .service(ServiceId::CodexAppServer)
            .expect("app-server observation")
            .active_turn_count,
        2
    );
    let emitted = rx.try_recv().expect("service.observation event");
    assert_eq!(emitted.event_type, EventType::ServiceObservation);
    assert!(
        rx.try_recv().is_err(),
        "turn count update should not emit extra service.event entries"
    );

    store.mark_app_server_unavailable(
        FailureCategory::HostAgentUnreachable,
        "Host Agent unreachable",
    );
    assert_eq!(
        store
            .service(ServiceId::CodexAppServer)
            .expect("app-server observation")
            .active_turn_count,
        0
    );
}

struct ManualClock {
    now_ms: AtomicU64,
}

impl ManualClock {
    fn new(now_ms: u64) -> Self {
        Self {
            now_ms: AtomicU64::new(now_ms),
        }
    }

    fn advance(&self, duration: Duration) {
        self.now_ms
            .fetch_add(duration.as_millis() as u64, Ordering::SeqCst);
    }
}

impl Clock for ManualClock {
    fn now_ms(&self) -> u64 {
        self.now_ms.load(Ordering::SeqCst)
    }
}

#[derive(Default)]
struct RecordingToastPort {
    messages: Mutex<Vec<ToastMessage>>,
}

impl ToastPort for RecordingToastPort {
    fn show(&self, message: ToastMessage) -> Result<ToastReceipt, ToastError> {
        self.messages.lock().unwrap().push(message);
        Ok(ToastReceipt::Delivered)
    }
}

fn wait_for_toast_count(port: &RecordingToastPort, expected: usize) {
    let deadline = Instant::now() + Duration::from_secs(2);
    while port.messages.lock().unwrap().len() < expected {
        assert!(
            Instant::now() < deadline,
            "timed out waiting for {expected} toast deliveries"
        );
        std::thread::sleep(Duration::from_millis(10));
    }
}

#[test]
fn all_migrations_include_notifications_logs_and_readiness_storage() {
    let directory = tempfile::tempdir().expect("state directory");
    let store = StateStore::open(directory.path()).expect("state store");
    let connection = rusqlite::Connection::open(directory.path().join("supervisor.db"))
        .expect("open state database");
    let mut statement = connection
        .prepare("SELECT version FROM schema_migrations ORDER BY version")
        .expect("prepare migration query");
    let versions = statement
        .query_map([], |row| row.get::<_, i64>(0))
        .expect("query migrations")
        .collect::<rusqlite::Result<Vec<_>>>()
        .expect("read migrations");
    assert_eq!(versions, vec![1, 2, 3, 4, 5, 6, 7, 8]);
    for table in [
        "notification_suppression",
        "service_log_retention",
        "network_readiness_result",
        "network_readiness_latest",
    ] {
        let table_count = connection
            .query_row(
                "SELECT COUNT(*) FROM sqlite_master WHERE type = 'table' AND name = ?1",
                [table],
                |row| row.get::<_, i64>(0),
            )
            .expect("query migrated table");
        assert_eq!(table_count, 1, "missing migrated table {table}");
    }
    drop(statement);
    drop(connection);
    drop(store);
}

#[test]
fn cooldown_is_per_service_and_category_and_recovery_clears_all_rows() {
    let store = StateStore::open_in_memory().expect("state store");
    let clock = Arc::new(ManualClock::new(1_000_000));
    let port = Arc::new(RecordingToastPort::default());
    let dispatcher =
        NotificationDispatcher::new(store, port.clone(), clock.clone(), NOTIFICATION_COOLDOWN);

    assert_eq!(
        dispatcher
            .on_failure(failure_candidate(
                ServiceId::Gateway,
                FailureCategory::GatewayUnreachable,
            ))
            .expect("first notification"),
        NotificationDecision::Scheduled
    );
    wait_for_toast_count(&port, 1);
    assert_eq!(
        dispatcher
            .on_failure(failure_candidate(
                ServiceId::Gateway,
                FailureCategory::GatewayUnreachable,
            ))
            .expect("suppressed notification"),
        NotificationDecision::Suppressed
    );
    assert_eq!(port.messages.lock().unwrap().len(), 1);

    assert_eq!(
        dispatcher
            .on_failure(failure_candidate(
                ServiceId::HostAgent,
                FailureCategory::GatewayUnreachable,
            ))
            .expect("different service"),
        NotificationDecision::Scheduled
    );
    wait_for_toast_count(&port, 2);
    assert_eq!(
        dispatcher
            .on_failure(failure_candidate(
                ServiceId::Gateway,
                FailureCategory::GatewayInvalidResponse,
            ))
            .expect("different category"),
        NotificationDecision::Scheduled
    );
    wait_for_toast_count(&port, 3);

    clock.advance(NOTIFICATION_COOLDOWN - Duration::from_millis(1));
    assert_eq!(
        dispatcher
            .on_failure(failure_candidate(
                ServiceId::Gateway,
                FailureCategory::GatewayUnreachable,
            ))
            .expect("still cooling down"),
        NotificationDecision::Suppressed
    );

    clock.advance(Duration::from_millis(1));
    assert_eq!(
        dispatcher
            .on_failure(failure_candidate(
                ServiceId::Gateway,
                FailureCategory::GatewayUnreachable,
            ))
            .expect("cooldown expired"),
        NotificationDecision::Scheduled
    );
    wait_for_toast_count(&port, 4);

    dispatcher
        .on_recovery(ServiceId::Gateway)
        .expect("clear recovery cooldowns");
    assert_eq!(
        dispatcher
            .on_failure(failure_candidate(
                ServiceId::Gateway,
                FailureCategory::GatewayInvalidResponse,
            ))
            .expect("recovery clears cooldown"),
        NotificationDecision::Scheduled
    );
    wait_for_toast_count(&port, 5);
}

fn failure_candidate(
    service_id: ServiceId,
    failure_category: FailureCategory,
) -> NotificationCandidate {
    NotificationCandidate {
        service_id,
        failure_category,
        trigger: NotificationTrigger::LifecycleFailed,
        lifecycle_state: LifecycleState::Failed,
        health_state: HealthState::Unknown,
        desired_state: DesiredState::Running,
        occurred_at_ms: 1_000_000,
    }
}

struct FailingToastPort;

impl ToastPort for FailingToastPort {
    fn show(&self, _message: ToastMessage) -> Result<ToastReceipt, ToastError> {
        Err(ToastError::NotificationsDisabled)
    }
}

struct BlockingToastPort {
    entered: Arc<AtomicU64>,
    release: Mutex<Receiver<()>>,
}

impl ToastPort for BlockingToastPort {
    fn show(&self, _message: ToastMessage) -> Result<ToastReceipt, ToastError> {
        self.entered.fetch_add(1, Ordering::SeqCst);
        self.release
            .lock()
            .unwrap()
            .recv_timeout(Duration::from_secs(5))
            .map_err(|_| ToastError::WorkerTimeout)?;
        Ok(ToastReceipt::Delivered)
    }
}

#[test]
fn delivery_failure_is_persisted_without_crashing_the_dispatcher() {
    let store = StateStore::open_in_memory().expect("state store");
    let clock = Arc::new(ManualClock::new(2_000_000));
    let dispatcher = NotificationDispatcher::new(
        store.clone(),
        Arc::new(FailingToastPort),
        clock,
        NOTIFICATION_COOLDOWN,
    );
    dispatcher
        .on_failure(failure_candidate(
            ServiceId::Gateway,
            FailureCategory::GatewayUnreachable,
        ))
        .expect("reserve failed delivery");
    wait_for_delivery_state(
        &store,
        ServiceId::Gateway,
        FailureCategory::GatewayUnreachable,
        NotificationDeliveryState::Unavailable,
    );

    wait_for_service_event_message(&store, ServiceId::Gateway, "delivery failed");
    dispatcher
        .on_recovery(ServiceId::Gateway)
        .expect("dispatcher remains usable after delivery failure");
}

#[test]
fn blocked_toast_worker_never_blocks_failure_handling_or_recovery() {
    let store = StateStore::open_in_memory().expect("state store");
    let clock = Arc::new(ManualClock::new(3_000_000));
    let entered = Arc::new(AtomicU64::new(0));
    let (release, release_receiver) = channel::<()>();
    let dispatcher = NotificationDispatcher::new(
        store,
        Arc::new(BlockingToastPort {
            entered: entered.clone(),
            release: Mutex::new(release_receiver),
        }),
        clock,
        NOTIFICATION_COOLDOWN,
    );

    let started = Instant::now();
    dispatcher
        .on_failure(failure_candidate(
            ServiceId::HostAgent,
            FailureCategory::HostAgentUnreachable,
        ))
        .expect("queue failure notification");
    assert!(
        started.elapsed() < Duration::from_secs(1),
        "failure handling must not wait for the toast worker"
    );
    wait_for_counter(&entered, 1);
    let recovery_started = Instant::now();
    dispatcher
        .on_recovery(ServiceId::HostAgent)
        .expect("recovery cleanup remains available while toast is blocked");
    assert!(recovery_started.elapsed() < Duration::from_secs(1));
    release.send(()).expect("release toast worker");
}

#[test]
fn pending_delivery_becomes_unknown_after_restart_and_is_not_resent() {
    let directory = tempfile::tempdir().expect("state directory");
    let now = 4_000_000;
    {
        let store = StateStore::open(directory.path()).expect("state store");
        let reservation = store
            .reserve_notification(
                ServiceId::Gateway,
                FailureCategory::GatewayUnreachable,
                now,
                NOTIFICATION_COOLDOWN,
            )
            .expect("reserve pending notification");
        assert!(matches!(reservation, NotificationReservation::Scheduled(_)));
    }

    let reopened = StateStore::open(directory.path()).expect("reopen state store");
    assert_eq!(
        reopened
            .mark_interrupted_notifications_unknown(now + 1)
            .expect("recover pending notification"),
        1
    );
    let record = reopened
        .notification_suppression(ServiceId::Gateway, FailureCategory::GatewayUnreachable)
        .expect("read notification record")
        .expect("notification record");
    assert_eq!(
        record.last_delivery_state,
        NotificationDeliveryState::DeliveryUnknown
    );

    let port = Arc::new(RecordingToastPort::default());
    let dispatcher = NotificationDispatcher::new(
        reopened,
        port.clone(),
        Arc::new(ManualClock::new(now + 2)),
        NOTIFICATION_COOLDOWN,
    );
    assert_eq!(
        dispatcher
            .on_failure(failure_candidate(
                ServiceId::Gateway,
                FailureCategory::GatewayUnreachable,
            ))
            .expect("pending delivery keeps cooldown"),
        NotificationDecision::Suppressed
    );
    std::thread::sleep(Duration::from_millis(100));
    assert!(port.messages.lock().unwrap().is_empty());
}

fn wait_for_service_event_message(store: &StateStore, service_id: ServiceId, expected: &str) {
    let deadline = Instant::now() + Duration::from_secs(2);
    loop {
        let page = store
            .service_events_page(&ServiceEventQuery {
                service_id,
                after: 0,
                limit: 50,
                severity: None,
                failure_category: None,
                kind: None,
                operation_id: None,
            })
            .expect("read service event history");
        if page
            .items
            .iter()
            .any(|event| event.message.contains(expected))
        {
            return;
        }
        assert!(
            Instant::now() < deadline,
            "timed out waiting for service event containing {expected:?}: {page:?}"
        );
        std::thread::sleep(Duration::from_millis(10));
    }
}

fn wait_for_delivery_state(
    store: &StateStore,
    service_id: ServiceId,
    failure_category: FailureCategory,
    expected: NotificationDeliveryState,
) {
    let deadline = Instant::now() + Duration::from_secs(2);
    loop {
        let record = store
            .notification_suppression(service_id, failure_category)
            .expect("read notification state")
            .expect("notification record");
        if record.last_delivery_state == expected {
            return;
        }
        assert!(
            Instant::now() < deadline,
            "timed out waiting for {expected:?}; last state was {:?}",
            record.last_delivery_state
        );
        std::thread::sleep(Duration::from_millis(10));
    }
}

fn wait_for_counter(counter: &AtomicU64, expected: u64) {
    let deadline = Instant::now() + Duration::from_secs(2);
    while counter.load(Ordering::SeqCst) < expected {
        assert!(Instant::now() < deadline, "timed out waiting for counter");
        std::thread::sleep(Duration::from_millis(10));
    }
}
