use service_supervisor::definition::ServiceDefinition;
use service_supervisor::observation::ObservationStore;
use service_supervisor::operations_contract::{
    AuditEntry, AuditOutcome, AuditSeverity, DesiredState, EventSeverity, FailureCategory,
    HealthState, LifecycleState, OperationAction, ServiceEventKind, ServiceId,
};
use service_supervisor::persistence::{
    AuditEntryQuery, NewServiceEvent, RetentionLimits, ServiceEventQuery, StateStore,
};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64
}

fn event(message: &str, occurred_at_ms: u64) -> NewServiceEvent {
    NewServiceEvent {
        service_id: ServiceId::Gateway,
        kind: ServiceEventKind::Health,
        severity: EventSeverity::Warning,
        occurred_at_ms,
        lifecycle_state: LifecycleState::Running,
        health_state: HealthState::Unhealthy,
        desired_state: DesiredState::Running,
        failure_category: Some(FailureCategory::GatewayUnreachable),
        operation_id: Some("operation-1".to_string()),
        client_operation_id: Some("client-1".to_string()),
        message: message.to_string(),
    }
}

fn audit(message: &str, occurred_at_ms: u64) -> AuditEntry {
    AuditEntry {
        id: "audit-1".to_string(),
        sequence: 0,
        service_id: ServiceId::Gateway,
        operation_id: "operation-1".to_string(),
        client_operation_id: "client-1".to_string(),
        action: OperationAction::Restart,
        severity: AuditSeverity::High,
        outcome: AuditOutcome::Succeeded,
        occurred_at: chrono::DateTime::from_timestamp_millis(occurred_at_ms as i64)
            .unwrap()
            .to_rfc3339_opts(chrono::SecondsFormat::Millis, true),
        message: message.to_string(),
    }
}

#[test]
fn service_events_and_audit_entries_share_a_stable_order_across_restart() {
    let directory = tempfile::tempdir().expect("state directory");
    let first_event;
    let audit_entry;
    let second_event;

    {
        let store = StateStore::open(directory.path()).expect("open state store");
        first_event = store
            .append_service_event(event("first", now_ms()))
            .expect("append first event");
        audit_entry = store
            .append_audit_entry(audit("audit", now_ms()))
            .expect("append audit");
        second_event = store
            .append_service_event(event("second", now_ms()))
            .expect("append second event");
        assert_eq!(
            vec![
                first_event.event_id,
                audit_entry.sequence,
                second_event.event_id
            ],
            vec![1, 2, 3]
        );
    }

    let reopened = StateStore::open(directory.path()).expect("reopen state store");
    let replay = reopened
        .replay_stream(0, reopened.current_stream_sequence().unwrap())
        .expect("replay after restart");
    assert_eq!(replay.items.len(), 3);
    assert_eq!(
        replay
            .items
            .iter()
            .map(|envelope| envelope.sequence)
            .collect::<Vec<_>>(),
        vec![1, 2, 3]
    );
    assert_eq!(replay.items[0].payload["eventId"], 1);
    assert_eq!(replay.items[1].payload["sequence"], 2);
    assert!(!replay.replay_gap);

    let next = reopened
        .append_service_event(event("third", now_ms()))
        .expect("append after restart");
    assert_eq!(next.event_id, 4);
}

#[test]
fn history_pages_filter_and_cursor_without_skipping_rows() {
    let store = StateStore::open_in_memory().expect("in-memory state store");
    for index in 0..5 {
        let mut item = event(&format!("event-{index}"), now_ms() + index);
        if index % 2 == 0 {
            item.severity = EventSeverity::Error;
        }
        store.append_service_event(item).expect("append event");
    }

    let first = store
        .service_events_page(&ServiceEventQuery {
            service_id: ServiceId::Gateway,
            after: 0,
            limit: 2,
            severity: None,
            failure_category: None,
            kind: None,
            operation_id: None,
        })
        .expect("first page");
    assert_eq!(first.items.len(), 2);
    assert_eq!(first.items[0].event_id, 1);
    assert_eq!(first.next_cursor, Some(2));

    let second = store
        .service_events_page(&ServiceEventQuery {
            service_id: ServiceId::Gateway,
            after: first.next_cursor.unwrap(),
            limit: 2,
            severity: None,
            failure_category: None,
            kind: None,
            operation_id: None,
        })
        .expect("second page");
    assert_eq!(
        second
            .items
            .iter()
            .map(|item| item.event_id)
            .collect::<Vec<_>>(),
        vec![3, 4]
    );

    let errors = store
        .service_events_page(&ServiceEventQuery {
            service_id: ServiceId::Gateway,
            after: 0,
            limit: 10,
            severity: Some(EventSeverity::Error),
            failure_category: None,
            kind: None,
            operation_id: None,
        })
        .expect("filtered page");
    assert_eq!(
        errors
            .items
            .iter()
            .map(|item| item.event_id)
            .collect::<Vec<_>>(),
        vec![1, 3, 5]
    );

    let audits = store
        .audit_entries_page(&AuditEntryQuery {
            service_id: ServiceId::Gateway,
            after: 0,
            limit: 10,
            severity: None,
            outcome: None,
            action: Some(OperationAction::Restart),
            operation_id: None,
        })
        .expect("empty filtered audit page");
    assert!(audits.items.is_empty());
}

#[test]
fn redaction_happens_before_persistence_and_replay() {
    let directory = tempfile::tempdir().expect("state directory");
    let secret = "super-secret-token";
    {
        let store = StateStore::open(directory.path()).expect("open state store");
        store
            .append_service_event(event(
                &format!(
                    "Authorization: Bearer {secret} password=letmein Cookie: session=cookie-secret"
                ),
                now_ms(),
            ))
            .expect("append sensitive event");
    }

    let reopened = StateStore::open(directory.path()).expect("reopen state store");
    let page = reopened
        .service_events_page(&ServiceEventQuery {
            service_id: ServiceId::Gateway,
            after: 0,
            limit: 10,
            severity: None,
            failure_category: None,
            kind: None,
            operation_id: None,
        })
        .expect("read event page");
    assert!(!page.items[0].message.contains(secret));
    assert!(!page.items[0].message.contains("letmein"));
    assert!(!page.items[0].message.contains("cookie-secret"));
    assert!(page.items[0].message.contains("<redacted>"));
}

#[test]
fn retention_boundaries_prune_without_reusing_sequence_ids() {
    let store = StateStore::open_in_memory().expect("in-memory state store");
    let now = now_ms();
    for index in 0..4 {
        store
            .append_service_event(event(&format!("event-{index}"), now))
            .expect("append event");
    }
    store
        .append_audit_entry(audit("audit", now))
        .expect("append audit");

    let pruned = store
        .prune_journal_at(
            now,
            RetentionLimits {
                service_event_age: Duration::from_secs(7 * 24 * 60 * 60),
                service_event_rows: 2,
                audit_age: Duration::from_secs(90 * 24 * 60 * 60),
                audit_rows: 1,
            },
        )
        .expect("prune journal");
    assert_eq!(pruned.service_events_deleted, 2);
    assert_eq!(pruned.audit_entries_deleted, 0);
    assert_eq!(pruned.replay_floor_sequence, 2);

    let page = store
        .service_events_page(&ServiceEventQuery {
            service_id: ServiceId::Gateway,
            after: 0,
            limit: 10,
            severity: None,
            failure_category: None,
            kind: None,
            operation_id: None,
        })
        .expect("page after prune");
    assert_eq!(
        page.items
            .iter()
            .map(|item| item.event_id)
            .collect::<Vec<_>>(),
        vec![3, 4]
    );
    assert!(page.replay_gap);

    let next = store
        .append_service_event(event("after-prune", now))
        .expect("append after prune");
    assert_eq!(next.event_id, 6);
}

#[test]
fn production_retention_matches_ticket_limits() {
    let policy = RetentionLimits::production();
    assert_eq!(
        policy.service_event_age,
        Duration::from_secs(7 * 24 * 60 * 60)
    );
    assert_eq!(policy.service_event_rows, 10_000);
    assert_eq!(policy.audit_age, Duration::from_secs(90 * 24 * 60 * 60));
    assert_eq!(policy.audit_rows, 20_000);
}

#[test]
fn future_cursor_is_reported_as_gap_and_replay_is_bounded_by_high_water() {
    let store = StateStore::open_in_memory().expect("in-memory state store");
    let first = store
        .append_service_event(event("first", now_ms()))
        .expect("append event");
    let high_water = store.current_stream_sequence().expect("high water");

    let future = store
        .replay_stream(high_water + 1, high_water)
        .expect("future replay");
    assert!(future.items.is_empty());
    assert!(future.replay_gap);
    assert_eq!(future.as_of_sequence, high_water);

    let bounded = store
        .replay_stream(0, first.event_id)
        .expect("bounded replay");
    assert_eq!(bounded.as_of_sequence, first.event_id);
    assert_eq!(bounded.items.len(), 1);
    assert!(!bounded.replay_gap);
}

#[test]
fn snapshot_without_cursor_reports_the_persisted_replay_floor() {
    let directory = tempfile::tempdir().expect("state directory");
    let store = StateStore::open(directory.path()).expect("open state store");
    let now = now_ms();
    let expired_at = now.saturating_sub(8 * 24 * 60 * 60 * 1000);
    let expired = store
        .append_service_event(event("expired", expired_at))
        .expect("append expired event");
    store
        .prune_journal_at(now, RetentionLimits::production())
        .expect("prune expired event");

    let observations =
        ObservationStore::with_state(vec![ServiceDefinition::observed_app_server()], store);
    let (snapshot, high_water, replay, _receiver) = observations.subscribe(None);
    assert!(replay.is_empty());
    assert_eq!(snapshot.as_of_sequence, high_water);
    assert_eq!(snapshot.replay_floor_sequence, expired.event_id);
    assert!(!snapshot.replay_gap);

    let (future_snapshot, _, _, _) = observations.subscribe(Some(high_water + 1));
    assert!(future_snapshot.replay_gap);
}

#[test]
fn retention_age_boundaries_are_exact_for_events_and_audits() {
    let store = StateStore::open_in_memory().expect("in-memory state store");
    let now = now_ms().saturating_add(91 * 24 * 60 * 60 * 1000);
    let event_cutoff = now.saturating_sub(7 * 24 * 60 * 60 * 1000);
    let audit_cutoff = now.saturating_sub(90 * 24 * 60 * 60 * 1000);

    let expired_event = store
        .append_service_event(event("event-expired", event_cutoff.saturating_sub(1)))
        .expect("append expired event");
    let boundary_event = store
        .append_service_event(event("event-boundary", event_cutoff))
        .expect("append boundary event");
    let expired_audit = store
        .append_audit_entry(audit("audit-expired", audit_cutoff.saturating_sub(1)))
        .expect("append expired audit");
    let boundary_audit = store
        .append_audit_entry(audit("audit-boundary", audit_cutoff))
        .expect("append boundary audit");

    let pruned = store
        .prune_journal_at(now, RetentionLimits::production())
        .expect("prune exact boundaries");
    assert_eq!(pruned.service_events_deleted, 1);
    assert_eq!(pruned.audit_entries_deleted, 1);

    let events = store
        .service_events_page(&ServiceEventQuery {
            service_id: ServiceId::Gateway,
            after: 0,
            limit: 10,
            severity: None,
            failure_category: None,
            kind: None,
            operation_id: None,
        })
        .expect("event boundary page");
    assert_eq!(
        events
            .items
            .iter()
            .map(|item| item.event_id)
            .collect::<Vec<_>>(),
        vec![boundary_event.event_id]
    );
    assert_ne!(expired_event.event_id, boundary_event.event_id);

    let audits = store
        .audit_entries_page(&AuditEntryQuery {
            service_id: ServiceId::Gateway,
            after: 0,
            limit: 10,
            severity: None,
            outcome: None,
            action: None,
            operation_id: None,
        })
        .expect("audit boundary page");
    assert_eq!(
        audits
            .items
            .iter()
            .map(|item| item.sequence)
            .collect::<Vec<_>>(),
        vec![boundary_audit.sequence]
    );
    assert_ne!(expired_audit.sequence, boundary_audit.sequence);
}

#[test]
fn legacy_ticket_06_database_upgrades_without_losing_desired_state() {
    let directory = tempfile::tempdir().expect("state directory");
    let database = directory.path().join("supervisor.db");
    {
        let connection = rusqlite::Connection::open(&database).expect("legacy database");
        connection
            .execute_batch(
                "CREATE TABLE schema_migrations (
                     version INTEGER PRIMARY KEY,
                     applied_at_ms INTEGER NOT NULL
                 );
                 INSERT INTO schema_migrations(version, applied_at_ms) VALUES (1, 0);
                 CREATE TABLE service_desired_state (
                     service_id TEXT PRIMARY KEY,
                     desired_state TEXT NOT NULL,
                     updated_at_ms INTEGER NOT NULL
                 );",
            )
            .expect("legacy schema");
        connection
            .execute(
                "INSERT INTO service_desired_state(service_id, desired_state, updated_at_ms)
                 VALUES (?1, ?2, ?3)",
                rusqlite::params!["gateway", "stopped", now_ms()],
            )
            .expect("legacy desired state");
    }

    let store = StateStore::open(directory.path()).expect("upgrade state store");
    assert_eq!(
        store.desired(ServiceId::Gateway).expect("desired state"),
        DesiredState::Stopped
    );
    let upgraded_event = store
        .append_service_event(event("after-upgrade", now_ms()))
        .expect("append after upgrade");
    assert_eq!(upgraded_event.event_id, 1);
    drop(store);

    let connection = rusqlite::Connection::open(&database).expect("reopen database");
    let mut statement = connection
        .prepare("SELECT version FROM schema_migrations ORDER BY version")
        .expect("prepare migrations");
    let versions = statement
        .query_map([], |row| row.get::<_, i64>(0))
        .expect("query migrations")
        .collect::<rusqlite::Result<Vec<_>>>()
        .expect("collect migrations");
    assert_eq!(versions, vec![1, 2, 3, 4, 5, 6, 7, 8]);
}
