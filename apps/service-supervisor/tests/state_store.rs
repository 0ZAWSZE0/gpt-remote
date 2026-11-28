use service_supervisor::operations_contract::{
    DesiredState, OperationAction, OperationStatus, ServiceId, ServiceOperation, StackChoice,
    StackChoicePrompt, StackOperationView, StackStep, StackStepStatus,
};
use service_supervisor::persistence::{JournalPort, JournalRecord, StateStore};
use std::sync::{Arc, Mutex};

#[derive(Default)]
struct RecordingJournal {
    records: Mutex<Vec<JournalRecord>>,
}

impl JournalPort for RecordingJournal {
    fn append(&self, record: &JournalRecord) -> anyhow::Result<()> {
        self.records.lock().unwrap().push(record.clone());
        Ok(())
    }
}

#[test]
fn desired_state_and_recovery_attempts_survive_a_supervisor_restart() {
    let directory = tempfile::tempdir().expect("state directory");
    let journal = Arc::new(RecordingJournal::default());

    {
        let store = StateStore::open_with_journal(directory.path(), journal.clone())
            .expect("open state store");
        assert_eq!(
            store.desired(ServiceId::Gateway).unwrap(),
            DesiredState::Running
        );
        store
            .set_desired(ServiceId::Gateway, DesiredState::Stopped)
            .unwrap();
        store
            .record_recovery_attempt(ServiceId::Gateway, 1_000)
            .unwrap();
        store
            .record_recovery_attempt(ServiceId::Gateway, 2_000)
            .unwrap();
    }

    let reopened = StateStore::open(directory.path()).expect("reopen state store");
    assert_eq!(
        reopened.desired(ServiceId::Gateway).unwrap(),
        DesiredState::Stopped
    );
    assert_eq!(
        reopened.recovery_attempts(ServiceId::Gateway).unwrap(),
        vec![1_000, 2_000]
    );
    let records = journal.records.lock().unwrap();
    assert_eq!(records.len(), 3);
    assert!(matches!(
        records[0].kind,
        service_supervisor::persistence::JournalKind::DesiredState
    ));
}

#[test]
fn stable_health_resets_recovery_state_after_ten_minutes() {
    let store = StateStore::open_in_memory().expect("in-memory state store");
    for attempted_at in [10_000, 20_000, 30_000] {
        store
            .record_recovery_attempt(ServiceId::HostAgent, attempted_at)
            .unwrap();
    }
    store.mark_recovery_exhausted(ServiceId::HostAgent).unwrap();
    store.mark_healthy(ServiceId::HostAgent, 40_000).unwrap();

    assert!(
        !store
            .reset_recovery_after_stable_health(ServiceId::HostAgent, 609_999)
            .unwrap()
    );
    assert_eq!(
        store.recovery_attempts(ServiceId::HostAgent).unwrap(),
        vec![10_000, 20_000, 30_000]
    );

    assert!(
        store
            .reset_recovery_after_stable_health(ServiceId::HostAgent, 640_000)
            .unwrap()
    );
    assert!(
        store
            .recovery_attempts(ServiceId::HostAgent)
            .unwrap()
            .is_empty()
    );
    assert!(!store.recovery_exhausted(ServiceId::HostAgent).unwrap());
}

#[test]
fn version_two_appends_stack_storage_without_renumbering_core_migrations() {
    let directory = tempfile::tempdir().expect("state directory");
    let database = directory.path().join("supervisor.db");
    {
        let connection =
            rusqlite::Connection::open(&database).expect("create version-one database");
        connection
            .execute_batch(
                "CREATE TABLE schema_migrations (
                     version INTEGER PRIMARY KEY,
                     applied_at_ms INTEGER NOT NULL
                 );
                 INSERT INTO schema_migrations(version, applied_at_ms) VALUES (1, 1000);
                 CREATE TABLE service_desired_state (
                     service_id TEXT PRIMARY KEY,
                     desired_state TEXT NOT NULL,
                     updated_at_ms INTEGER NOT NULL
                 );
                 CREATE TABLE recovery_attempt (
                     service_id TEXT NOT NULL,
                     attempted_at_ms INTEGER NOT NULL,
                     PRIMARY KEY (service_id, attempted_at_ms)
                 );
                 CREATE TABLE recovery_state (
                     service_id TEXT PRIMARY KEY,
                     healthy_since_ms INTEGER,
                     exhausted INTEGER NOT NULL DEFAULT 0,
                     updated_at_ms INTEGER NOT NULL
                 );",
            )
            .expect("seed version-one schema");
    }

    drop(StateStore::open(directory.path()).expect("apply version-two migration"));

    let connection = rusqlite::Connection::open(&database).expect("reopen migrated database");
    let mut statement = connection
        .prepare("SELECT version FROM schema_migrations ORDER BY version")
        .expect("prepare migration query");
    let versions = statement
        .query_map([], |row| row.get::<_, i64>(0))
        .expect("query migrations")
        .collect::<Result<Vec<_>, _>>()
        .expect("read migrations");
    assert_eq!(versions, vec![1, 2, 3, 4, 5, 6, 7, 8]);
    for table in [
        "service_desired_state",
        "stack_operation",
        "service_operation",
    ] {
        let exists: i64 = connection
            .query_row(
                "SELECT COUNT(*) FROM sqlite_master WHERE type = 'table' AND name = ?1",
                [table],
                |row| row.get(0),
            )
            .expect("query table existence");
        assert_eq!(exists, 1, "missing migrated table {table}");
    }
}

fn service_operation_fixture(id: &str, status: OperationStatus) -> ServiceOperation {
    ServiceOperation {
        id: id.to_string(),
        client_operation_id: format!("client-{id}"),
        service_id: Some(ServiceId::Gateway),
        action: OperationAction::Stop,
        status,
        progress: 0.4,
        message: Some("Stopping Gateway.".to_string()),
        created_at: "2026-11-27T10:00:00.000Z".to_string(),
        updated_at: "2026-11-27T10:00:01.000Z".to_string(),
        stack: None,
    }
}

#[test]
fn service_operation_idempotency_and_restart_recovery_survive_reopen() {
    let directory = tempfile::tempdir().expect("state directory");
    let operation = service_operation_fixture("service-1", OperationStatus::Running);
    {
        let store = StateStore::open(directory.path()).expect("open state store");
        store
            .upsert_service_operation(&operation)
            .expect("persist service operation");
        assert_eq!(
            store
                .service_operation_for_client("client-service-1")
                .expect("load by client ID"),
            Some(operation.clone())
        );
    }

    let reopened = StateStore::open(directory.path()).expect("reopen state store");
    let interrupted = reopened
        .fail_interrupted_service_operations()
        .expect("fail interrupted service operations");
    assert_eq!(interrupted.len(), 1);
    assert_eq!(interrupted[0].status, OperationStatus::Failed);
    assert_eq!(
        reopened
            .service_operation_for_client("client-service-1")
            .expect("load failed client operation"),
        Some(interrupted[0].clone())
    );
    assert_eq!(
        reopened
            .service_operation("service-1")
            .expect("load by operation ID"),
        Some(interrupted[0].clone())
    );
}

#[test]
fn service_operation_client_ids_are_unique_across_operation_ids() {
    let store = StateStore::open_in_memory().expect("in-memory state store");
    let first = service_operation_fixture("service-1", OperationStatus::Running);
    let mut conflicting = service_operation_fixture("service-2", OperationStatus::Running);
    conflicting.client_operation_id = first.client_operation_id.clone();

    store
        .upsert_service_operation(&first)
        .expect("persist first operation");

    assert!(
        store.upsert_service_operation(&conflicting).is_err(),
        "one client operation ID must map to at most one durable operation"
    );
}

fn stack_operation_fixture(id: &str, status: OperationStatus) -> ServiceOperation {
    ServiceOperation {
        id: id.to_string(),
        client_operation_id: format!("client-{id}"),
        service_id: None,
        action: OperationAction::StopAll,
        status,
        progress: 0.5,
        message: Some("Host Agent did not stop gracefully.".to_string()),
        created_at: "2026-11-27T10:00:00.000Z".to_string(),
        updated_at: "2026-11-27T10:00:15.000Z".to_string(),
        stack: Some(StackOperationView {
            current_step_id: Some("host-agent-stop".to_string()),
            choice: Some(StackChoicePrompt {
                reason: "host-agent-stop-timeout".to_string(),
                options: vec![StackChoice::ForceStop, StackChoice::ContinueWithoutGateway],
            }),
            steps: vec![
                StackStep {
                    step_id: "host-agent-stop".to_string(),
                    service_id: ServiceId::HostAgent,
                    status: StackStepStatus::StopTimedOut,
                    forced: false,
                    reason_code: Some("graceful_stop_timeout".to_string()),
                    failure_category: None,
                    message: Some("Host Agent did not stop.".to_string()),
                    started_at: Some("2026-11-27T10:00:00.000Z".to_string()),
                    finished_at: Some("2026-11-27T10:00:15.000Z".to_string()),
                },
                StackStep {
                    step_id: "codex-app-server-stop".to_string(),
                    service_id: ServiceId::CodexAppServer,
                    status: StackStepStatus::StopTimedOut,
                    forced: false,
                    reason_code: Some("host_agent_stop_timeout".to_string()),
                    failure_category: None,
                    message: Some("The nested process remains owned by Host Agent.".to_string()),
                    started_at: Some("2026-11-27T10:00:00.000Z".to_string()),
                    finished_at: Some("2026-11-27T10:00:15.000Z".to_string()),
                },
                StackStep {
                    step_id: "gateway-stop".to_string(),
                    service_id: ServiceId::Gateway,
                    status: StackStepStatus::Pending,
                    forced: false,
                    reason_code: None,
                    failure_category: None,
                    message: None,
                    started_at: None,
                    finished_at: None,
                },
            ],
        }),
    }
}

#[test]
fn stack_operation_steps_and_choice_survive_a_supervisor_restart() {
    let directory = tempfile::tempdir().expect("state directory");
    let operation = stack_operation_fixture("stack-1", OperationStatus::WaitingForUserChoice);
    {
        let store = StateStore::open(directory.path()).expect("open state store");
        store
            .upsert_stack_operation(&operation)
            .expect("persist stack operation");
    }

    let reopened = StateStore::open(directory.path()).expect("reopen state store");
    let loaded = reopened.stack_operations().expect("load stack operations");
    assert_eq!(loaded, vec![operation.clone()]);
}

#[test]
fn startup_marks_interrupted_stack_operations_failed_without_resuming_them() {
    let store = StateStore::open_in_memory().expect("in-memory state store");
    let operation = stack_operation_fixture("stack-2", OperationStatus::WaitingForUserChoice);
    store
        .upsert_stack_operation(&operation)
        .expect("persist stack operation");

    let interrupted = store
        .fail_interrupted_stack_operations()
        .expect("fail interrupted stack operations");
    assert_eq!(interrupted.len(), 1);
    let failed = &interrupted[0];
    assert_eq!(failed.status, OperationStatus::Failed);
    let stack = failed.stack.as_ref().expect("stack view");
    assert_eq!(stack.current_step_id, None);
    assert_eq!(stack.choice, None);
    assert_eq!(stack.steps[0].status, StackStepStatus::StopTimedOut);
    assert_eq!(stack.steps[2].status, StackStepStatus::Skipped);
    assert_eq!(
        stack.steps[2].reason_code.as_deref(),
        Some("supervisor_restarted")
    );
    assert_eq!(
        store.stack_operations().unwrap()[0].status,
        OperationStatus::Failed
    );
}
