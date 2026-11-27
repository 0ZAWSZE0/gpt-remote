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
                &format!("Authorization: Bearer {secret} password=letmein"),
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
