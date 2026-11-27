use service_supervisor::operations_contract::{
    EventType, GatewayConfiguration, GlobalSettings, HostAgentConfiguration, LogGapReason,
    LogStream, ServiceId,
};
use service_supervisor::persistence::{
    LogExcerptQuery, LogRetentionLimits, NewLogExcerpt, RetentionLimits, StateStore,
};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64
}

fn raw(service_id: ServiceId, bytes: &[u8], occurred_at_ms: u64) -> NewLogExcerpt {
    NewLogExcerpt::from_bytes(
        service_id,
        LogStream::Stdout,
        "generation-1",
        1,
        1,
        bytes.to_vec(),
        occurred_at_ms,
        false,
        false,
        None,
        None,
    )
}

#[test]
fn log_excerpts_are_lossily_decoded_and_redacted_before_persistence() {
    let store = StateStore::open_in_memory().expect("state store");
    let secret = "super-secret-token";
    let mut bytes =
        format!("Authorization: Bearer {secret}\r\npassword=hunter2\ninvalid=ok").into_bytes();
    bytes.push(0xFF);
    bytes.extend_from_slice(b"\ncookie: session=abc123\n");
    let excerpt = raw(ServiceId::Gateway, &bytes, now_ms());
    let saved = store.append_log_excerpt(excerpt).expect("append log");
    assert!(saved.had_invalid_utf8);
    assert!(saved.text.contains('\n'));
    assert!(!saved.text.contains(secret));
    assert!(!saved.text.contains("hunter2"));
    assert!(!saved.text.contains("abc123"));
    assert!(saved.text.contains("<redacted>"));

    let page = store
        .log_excerpts_page(&LogExcerptQuery {
            service_id: ServiceId::Gateway,
            after: 0,
            limit: 200,
            max_bytes: 65536,
        })
        .expect("log page");
    assert_eq!(page.items.len(), 1);
    assert_eq!(page.items[0].sequence, saved.sequence);
    assert_eq!(page.retention_days, 7);
    assert_eq!(page.retention_bytes, 2 * 1024 * 1024);
    assert!(!page.gap);
}

#[test]
fn log_retention_enforces_age_and_byte_limits_without_reusing_sequences() {
    let store = StateStore::open_in_memory().expect("state store");
    let now = now_ms();
    let limits = LogRetentionLimits {
        max_age: Duration::from_secs(60 * 60),
        max_bytes: 900,
    };
    let old = store
        .append_log_excerpt_with_limits(
            raw(
                ServiceId::Gateway,
                b"old\n",
                now.saturating_sub(2 * 60 * 60 * 1000),
            ),
            limits,
        )
        .expect("old log");
    let first = store
        .append_log_excerpt_with_limits(raw(ServiceId::Gateway, b"first\n", now), limits)
        .expect("first log");
    let second = store
        .append_log_excerpt_with_limits(raw(ServiceId::Gateway, b"second\n", now), limits)
        .expect("second log");
    let third = store
        .append_log_excerpt_with_limits(
            raw(ServiceId::Gateway, b"third with more bytes\n", now),
            limits,
        )
        .expect("third log");
    assert!(first.sequence < second.sequence);
    assert!(second.sequence < third.sequence);
    assert_ne!(old.sequence, first.sequence);

    let fresh = store
        .append_log_excerpt_with_limits(raw(ServiceId::Gateway, b"fresh\n", now), limits)
        .expect("fresh log");
    let page = store
        .log_excerpts_page(&LogExcerptQuery {
            service_id: ServiceId::Gateway,
            after: 0,
            limit: 200,
            max_bytes: 65536,
        })
        .expect("retained log page");
    assert!(page.gap);
    assert!(
        page.items
            .iter()
            .any(|item| item.sequence == fresh.sequence)
    );
    assert!(page.pruned_through_sequence >= first.sequence);
    assert!(page.items.iter().all(|item| item.sequence >= old.sequence));
    let replay = store
        .replay_stream(0, store.current_stream_sequence().expect("high water"))
        .expect("replay");
    assert!(
        replay
            .items
            .iter()
            .any(|item| matches!(item.event_type, EventType::LogExcerpt))
    );
    assert!(replay.replay_gap);
}

#[test]
fn log_page_paginates_by_sequence_and_is_bounded_by_bytes() {
    let store = StateStore::open_in_memory().expect("state store");
    for index in 0..5 {
        store
            .append_log_excerpt(raw(
                ServiceId::HostAgent,
                format!("line-{index}").as_bytes(),
                now_ms(),
            ))
            .expect("append log");
    }
    let first = store
        .log_excerpts_page(&LogExcerptQuery {
            service_id: ServiceId::HostAgent,
            after: 0,
            limit: 2,
            max_bytes: 65536,
        })
        .expect("first page");
    assert_eq!(first.items.len(), 2);
    assert!(first.has_more);
    let second = store
        .log_excerpts_page(&LogExcerptQuery {
            service_id: ServiceId::HostAgent,
            after: first.items[1].sequence,
            limit: 10,
            max_bytes: 1,
        })
        .expect("second page");
    assert!(second.items.is_empty());
    assert!(second.has_more);
}

#[test]
fn log_gap_reason_is_preserved_on_synthetic_excerpts() {
    let store = StateStore::open_in_memory().expect("state store");
    let mut candidate = raw(
        ServiceId::CodexAppServer,
        b"relay dropped bytes\n",
        now_ms(),
    );
    candidate.gap = true;
    candidate.gap_reason = Some(LogGapReason::RelayOverflow);
    candidate.dropped_bytes = Some(4096);
    let saved = store.append_log_excerpt(candidate).expect("gap log");
    assert!(saved.gap);
    assert_eq!(saved.gap_reason, Some(LogGapReason::RelayOverflow));
    assert_eq!(saved.dropped_bytes, Some(4096));
}

#[test]
fn default_log_retention_preserves_the_exact_seven_day_boundary() {
    let store = StateStore::open_in_memory().expect("state store");
    let now = now_ms();
    let cutoff = now.saturating_sub(7 * 24 * 60 * 60 * 1000);
    let limits = LogRetentionLimits {
        max_age: Duration::from_secs(7 * 24 * 60 * 60),
        max_bytes: 2 * 1024 * 1024,
    };
    let expired = store
        .append_log_excerpt_with_limits_at(
            raw(
                ServiceId::Gateway,
                b"expired boundary",
                cutoff.saturating_sub(1),
            ),
            limits,
            cutoff,
        )
        .expect("expired boundary log");
    let boundary = store
        .append_log_excerpt_with_limits_at(
            raw(ServiceId::Gateway, b"retained boundary", cutoff),
            limits,
            cutoff,
        )
        .expect("retained boundary log");

    let pruned = store
        .prune_journal_at(now, RetentionLimits::production())
        .expect("retention sweep");
    assert_eq!(pruned.log_excerpts_deleted, 1);
    let page = store
        .log_excerpts_page(&LogExcerptQuery {
            service_id: ServiceId::Gateway,
            after: 0,
            limit: 200,
            max_bytes: 65536,
        })
        .expect("retained log page");
    assert_eq!(page.items.len(), 1);
    assert_eq!(page.items[0].sequence, boundary.sequence);
    assert!(page.pruned_through_sequence >= expired.sequence);
    assert!(page.gap);
}

#[test]
fn invalid_utf8_around_secret_values_is_replaced_and_still_redacted() {
    let store = StateStore::open_in_memory().expect("state store");
    let mut bytes = b"before\xFF token=token".to_vec();
    bytes.push(0xFF);
    bytes.extend_from_slice(b"secret\npassword=hunter2");
    bytes.push(0xFF);
    bytes.extend_from_slice(b"\nafter");
    let saved = store
        .append_log_excerpt(raw(ServiceId::Gateway, &bytes, now_ms()))
        .expect("append invalid UTF-8 log");
    assert!(saved.had_invalid_utf8);
    assert!(saved.text.contains('\u{FFFD}'));
    assert!(!saved.text.contains("tokensecret"));
    assert!(!saved.text.contains("hunter2"));
}

#[test]
fn registered_runtime_secrets_are_redacted_before_log_persistence() {
    let store = StateStore::open_in_memory().expect("state store");
    let runtime_secret = "bare-runtime-secret-0123456789abcdef";
    store.register_redaction_secrets([runtime_secret]);
    let saved = store
        .append_log_excerpt(raw(
            ServiceId::Gateway,
            format!("before {runtime_secret} after").as_bytes(),
            now_ms(),
        ))
        .expect("append registered-secret log");
    assert!(!saved.text.contains(runtime_secret));
    assert!(saved.text.contains("<redacted>"));

    let page = store
        .log_excerpts_page(&LogExcerptQuery {
            service_id: ServiceId::Gateway,
            after: 0,
            limit: 200,
            max_bytes: 65536,
        })
        .expect("log page");
    assert!(
        !serde_json::to_string(&page)
            .unwrap()
            .contains(runtime_secret)
    );
}

#[test]
fn persisted_log_retention_days_control_append_and_sweep_pruning() {
    let directory = tempfile::tempdir().expect("state directory");
    let store = StateStore::open(directory.path()).expect("open state store");
    store
        .bootstrap_configuration(
            GatewayConfiguration {
                port: 8787,
                data_directory: directory.path().join("gateway").display().to_string(),
            },
            HostAgentConfiguration {
                display_name: "Owner desktop".to_string(),
                codex_cli_path: "C:\\Tools\\codex.exe".to_string(),
            },
            GlobalSettings {
                health_interval_seconds: 5,
                log_retention_days: 7,
                lan_address: None,
                supervisor_login_start: false,
                operations_app_login_start: false,
            },
        )
        .expect("bootstrap configuration");
    store
        .save_global_settings(GlobalSettings {
            health_interval_seconds: 5,
            log_retention_days: 1,
            lan_address: None,
            supervisor_login_start: false,
            operations_app_login_start: false,
        })
        .expect("persist one-day retention");

    let now = now_ms();
    let two_days_ago = now.saturating_sub(2 * 24 * 60 * 60 * 1000);
    let auto_pruned = store
        .append_log_excerpt(raw(ServiceId::Gateway, b"too old", two_days_ago))
        .expect("append log subject to persisted retention");
    let retained = store
        .append_log_excerpt(raw(ServiceId::Gateway, b"retained", now))
        .expect("append fresh log");

    let page = store
        .log_excerpts_page(&LogExcerptQuery {
            service_id: ServiceId::Gateway,
            after: 0,
            limit: 200,
            max_bytes: 65536,
        })
        .expect("log page");
    assert_eq!(page.retention_days, 1);
    assert!(page.pruned_through_sequence >= auto_pruned.sequence);
    assert!(
        page.items
            .iter()
            .any(|item| item.sequence == retained.sequence)
    );
    assert!(
        page.items
            .iter()
            .all(|item| item.sequence != auto_pruned.sequence)
    );
    assert!(page.gap);

    let sweep_candidate = store
        .append_log_excerpt_with_limits(
            raw(
                ServiceId::Gateway,
                b"sweep me",
                two_days_ago.saturating_add(1),
            ),
            LogRetentionLimits {
                max_age: Duration::from_secs(7 * 24 * 60 * 60),
                max_bytes: 2 * 1024 * 1024,
            },
        )
        .expect("append log outside persisted limits");
    let pruned = store
        .prune_journal_at(now, RetentionLimits::production())
        .expect("retention sweep");
    assert_eq!(pruned.log_excerpts_deleted, 1);

    let page = store
        .log_excerpts_page(&LogExcerptQuery {
            service_id: ServiceId::Gateway,
            after: 0,
            limit: 200,
            max_bytes: 65536,
        })
        .expect("log page after sweep");
    assert!(page.pruned_through_sequence >= sweep_candidate.sequence);
    assert!(
        page.items
            .iter()
            .all(|item| item.sequence != sweep_candidate.sequence)
    );
}
