use serde_json::json;
use service_supervisor::configuration::parse_global_settings;
use service_supervisor::operations_contract::{
    ConfigurationAttemptStatus, FailureCategory, GatewayConfiguration, GlobalSettings,
    HostAgentConfiguration, ServiceId,
};
use service_supervisor::persistence::{ServiceConfiguration, StateStore};

fn bootstrap(store: &StateStore, root: &std::path::Path) {
    store
        .bootstrap_configuration(
            GatewayConfiguration {
                port: 8787,
                data_directory: root.join("gateway-data").display().to_string(),
            },
            HostAgentConfiguration {
                display_name: "Owner desktop".to_string(),
                codex_cli_path: "C:\\Tools\\codex.exe".to_string(),
            },
            GlobalSettings {
                health_interval_seconds: 5,
                log_retention_days: 7,
                lan_address: Some("192.168.1.20".to_string()),
                supervisor_login_start: true,
                operations_app_login_start: false,
            },
        )
        .expect("bootstrap configuration");
}

#[test]
fn pending_configuration_and_revision_pointers_survive_a_supervisor_restart() {
    let directory = tempfile::tempdir().expect("state directory");
    let candidate = GatewayConfiguration {
        port: 9898,
        data_directory: directory
            .path()
            .join("candidate-data")
            .display()
            .to_string(),
    };

    {
        let store = StateStore::open(directory.path()).expect("open state store");
        bootstrap(&store, directory.path());
        let saved = store
            .save_pending_configuration(ServiceConfiguration::Gateway(candidate.clone()), true)
            .expect("save pending configuration");
        assert!(saved.restart_required);
        assert_eq!(
            saved.pending.as_ref().unwrap().gateway.as_ref().unwrap(),
            &candidate
        );
        assert_eq!(
            saved
                .active
                .as_ref()
                .unwrap()
                .gateway
                .as_ref()
                .unwrap()
                .port,
            8787
        );
    }

    let reopened = StateStore::open(directory.path()).expect("reopen state store");
    let state = reopened
        .configuration(ServiceId::Gateway, true)
        .expect("configuration state");
    assert!(state.restart_required);
    assert_eq!(
        state.pending.unwrap().gateway.unwrap(),
        candidate,
        "Pending Configuration must survive Supervisor restart"
    );
    assert_eq!(state.active.unwrap().gateway.unwrap().port, 8787);
}

#[test]
fn successful_health_promotes_applied_and_last_known_good_and_clears_pending() {
    let directory = tempfile::tempdir().expect("state directory");
    let store = StateStore::open(directory.path()).expect("open state store");
    bootstrap(&store, directory.path());
    let candidate = GatewayConfiguration {
        port: 9898,
        data_directory: directory
            .path()
            .join("candidate-data")
            .display()
            .to_string(),
    };
    let pending = store
        .save_pending_configuration(ServiceConfiguration::Gateway(candidate.clone()), true)
        .expect("save pending");
    let revision_id = pending.pending.as_ref().unwrap().revision_id;

    let attempt = store
        .begin_configuration_attempt(ServiceId::Gateway, "attempt-success", revision_id)
        .expect("begin attempt");
    assert_eq!(attempt.status, ConfigurationAttemptStatus::AwaitingHealth);
    store
        .mark_configuration_attempt_succeeded("attempt-success")
        .expect("mark success");

    let state = store
        .configuration(ServiceId::Gateway, true)
        .expect("configuration state");
    assert!(state.pending.is_none());
    assert!(!state.restart_required);
    assert!(!state.rollback_available);
    assert!(state.failed_attempt.is_none());
    assert_eq!(
        state.active.as_ref().unwrap().gateway.as_ref().unwrap(),
        &candidate
    );
    assert_eq!(
        state.applied.as_ref().unwrap().gateway.as_ref().unwrap(),
        &candidate
    );
    assert_eq!(
        state
            .last_known_good
            .as_ref()
            .unwrap()
            .gateway
            .as_ref()
            .unwrap(),
        &candidate
    );
}

#[test]
fn in_flight_configuration_attempt_is_not_a_failed_attempt_or_rollback_offer() {
    let directory = tempfile::tempdir().expect("state directory");
    let store = StateStore::open(directory.path()).expect("open state store");
    bootstrap(&store, directory.path());
    let original = store
        .configuration(ServiceId::Gateway, true)
        .expect("initial configuration state");
    let candidate = GatewayConfiguration {
        port: 9898,
        data_directory: directory
            .path()
            .join("candidate-data")
            .display()
            .to_string(),
    };
    let pending = store
        .save_pending_configuration(ServiceConfiguration::Gateway(candidate), true)
        .expect("save pending");
    let revision_id = pending.pending.as_ref().unwrap().revision_id;
    store
        .begin_configuration_attempt(ServiceId::Gateway, "attempt-awaiting", revision_id)
        .expect("begin attempt");

    let awaiting = store
        .configuration(ServiceId::Gateway, true)
        .expect("awaiting configuration state");
    assert_eq!(awaiting.active.as_ref().unwrap().revision_id, revision_id);
    assert_eq!(
        awaiting.applied.as_ref().unwrap().revision_id,
        original.applied.as_ref().unwrap().revision_id
    );
    assert_eq!(
        awaiting.last_known_good.as_ref().unwrap().revision_id,
        original.last_known_good.as_ref().unwrap().revision_id
    );
    assert!(!awaiting.rollback_available);
    assert!(awaiting.failed_attempt.is_none());
}

#[test]
fn failed_health_keeps_the_active_candidate_and_exposes_explicit_rollback() {
    let directory = tempfile::tempdir().expect("state directory");
    let store = StateStore::open(directory.path()).expect("open state store");
    bootstrap(&store, directory.path());
    let original = store
        .configuration(ServiceId::Gateway, true)
        .expect("initial state")
        .last_known_good
        .unwrap();
    let candidate = GatewayConfiguration {
        port: 9898,
        data_directory: directory
            .path()
            .join("candidate-data")
            .display()
            .to_string(),
    };
    let pending = store
        .save_pending_configuration(ServiceConfiguration::Gateway(candidate.clone()), true)
        .expect("save pending");
    let revision_id = pending.pending.as_ref().unwrap().revision_id;
    store
        .begin_configuration_attempt(ServiceId::Gateway, "attempt-failed", revision_id)
        .expect("begin attempt");
    store
        .mark_configuration_attempt_failed(
            "attempt-failed",
            Some(FailureCategory::GatewayUnreachable),
            "health threshold was not reached",
            false,
        )
        .expect("mark failure");

    let failed = store
        .configuration(ServiceId::Gateway, true)
        .expect("failed configuration state");
    assert!(failed.pending.is_some());
    assert!(failed.rollback_available);
    assert_eq!(failed.active.as_ref().unwrap().revision_id, revision_id);
    assert_eq!(
        failed.applied.as_ref().unwrap().revision_id,
        original.revision_id
    );
    assert_eq!(
        failed.last_known_good.as_ref().unwrap().revision_id,
        original.revision_id
    );
    let attempt = failed.failed_attempt.expect("failed attempt retained");
    assert_eq!(attempt.status, ConfigurationAttemptStatus::Failed);
    assert_eq!(
        attempt.failure_category,
        Some(FailureCategory::GatewayUnreachable)
    );

    let rollback_revision = store
        .set_pending_to_last_known_good(ServiceId::Gateway)
        .expect("prepare rollback");
    assert_eq!(rollback_revision.revision_id, original.revision_id);
    let rollback_attempt = store
        .begin_configuration_attempt(
            ServiceId::Gateway,
            "attempt-rollback",
            rollback_revision.revision_id,
        )
        .expect("begin rollback attempt");
    assert_eq!(rollback_attempt.revision_id, original.revision_id);
    store
        .mark_configuration_attempt_succeeded("attempt-rollback")
        .expect("rollback success");

    let recovered = store
        .configuration(ServiceId::Gateway, true)
        .expect("rolled back state");
    assert_eq!(recovered.active.unwrap().revision_id, original.revision_id);
    assert_eq!(recovered.applied.unwrap().revision_id, original.revision_id);
    assert_eq!(
        recovered.last_known_good.unwrap().revision_id,
        original.revision_id
    );
    assert!(recovered.pending.is_none());
    assert!(!recovered.restart_required);
    assert!(!recovered.rollback_available);
    assert!(recovered.failed_attempt.is_none());
}

#[test]
fn global_settings_persist_separately_from_restartable_configuration() {
    let directory = tempfile::tempdir().expect("state directory");
    let changed = GlobalSettings {
        health_interval_seconds: 30,
        log_retention_days: 3,
        lan_address: None,
        supervisor_login_start: false,
        operations_app_login_start: true,
    };
    {
        let store = StateStore::open(directory.path()).expect("open state store");
        bootstrap(&store, directory.path());
        let initial = store.global_settings().expect("initial settings");
        assert_eq!(initial.revision, 1);
        let saved = store
            .save_global_settings(changed.clone())
            .expect("save global settings");
        assert_eq!(saved.revision, 2);
        assert_eq!(saved.settings, changed);
        assert!(
            !store
                .configuration(ServiceId::Gateway, true)
                .expect("configuration state")
                .restart_required,
            "global settings are not service configuration revisions"
        );
    }
    let reopened = StateStore::open(directory.path()).expect("reopen state store");
    assert_eq!(reopened.global_settings().unwrap().settings, changed);
}

#[test]
fn global_settings_validate_the_complete_allowlist_and_private_lan_address() {
    let valid = parse_global_settings(json!({
        "healthIntervalSeconds": 30,
        "logRetentionDays": 3,
        "lanAddress": "10.20.30.40",
        "supervisorLoginStart": false,
        "operationsAppLoginStart": true
    }))
    .expect("valid settings");
    assert_eq!(valid.health_interval_seconds, 30);
    assert!(valid.operations_app_login_start);

    for value in [
        json!({
            "healthIntervalSeconds": 4,
            "logRetentionDays": 3,
            "lanAddress": null,
            "supervisorLoginStart": false,
            "operationsAppLoginStart": false
        }),
        json!({
            "healthIntervalSeconds": 30,
            "logRetentionDays": 8,
            "lanAddress": null,
            "supervisorLoginStart": false,
            "operationsAppLoginStart": false
        }),
        json!({
            "healthIntervalSeconds": 30,
            "logRetentionDays": 3,
            "lanAddress": "8.8.8.8",
            "supervisorLoginStart": false,
            "operationsAppLoginStart": false
        }),
        json!({
            "healthIntervalSeconds": 30,
            "logRetentionDays": 3,
            "lanAddress": null,
            "supervisorLoginStart": false,
            "operationsAppLoginStart": false,
            "unexpected": true
        }),
        json!({
            "healthIntervalSeconds": 30,
            "logRetentionDays": 3,
            "lanAddress": null,
            "supervisorLoginStart": false
        }),
    ] {
        assert!(
            parse_global_settings(value).is_err(),
            "invalid settings must fail closed"
        );
    }
}

#[test]
fn configuration_schema_uses_reserved_migration_version_three() {
    let directory = tempfile::tempdir().expect("state directory");
    drop(StateStore::open(directory.path()).expect("open state store"));
    let connection = rusqlite::Connection::open(directory.path().join("supervisor.db"))
        .expect("open sqlite database");
    let mut statement = connection
        .prepare("SELECT version FROM schema_migrations ORDER BY version")
        .expect("prepare migration query");
    let versions = statement
        .query_map([], |row| row.get::<_, i64>(0))
        .expect("query migrations")
        .collect::<Result<Vec<_>, _>>()
        .expect("read migrations");
    assert_eq!(versions, vec![1, 2, 3, 4, 5, 6, 7, 8]);
}

#[test]
fn reserved_version_three_applies_after_newer_migrations() {
    let directory = tempfile::tempdir().expect("state directory");
    {
        let store = StateStore::open(directory.path()).expect("open state store");
        bootstrap(&store, directory.path());
        assert_eq!(store.allocate_stream_sequence().unwrap(), 1);
    }

    let database = directory.path().join("supervisor.db");
    {
        let connection = rusqlite::Connection::open(&database).expect("open downgrade database");
        connection
            .execute_batch(
                "DROP TABLE network_readiness_latest;
                 DROP TABLE network_readiness_result;
                 DROP TABLE configuration_attempt;
                 DROP TABLE service_configuration_pointer;
                 DROP TABLE service_configuration_revision;
                 DROP TABLE app_settings;
                 DELETE FROM schema_migrations WHERE version IN (3, 7);",
            )
            .expect("simulate ticket 09 database before ticket 08 migration");
    }

    let reopened = StateStore::open(directory.path()).expect("upgrade to add version three");
    bootstrap(&reopened, directory.path());
    assert_eq!(reopened.current_stream_sequence().unwrap(), 1);
    assert_eq!(
        reopened
            .configuration(ServiceId::Gateway, false)
            .expect("configuration migrated")
            .active
            .unwrap()
            .gateway
            .unwrap()
            .port,
        8787
    );
    drop(reopened);

    let connection = rusqlite::Connection::open(&database).expect("verify migration state");
    let versions = connection
        .prepare("SELECT version FROM schema_migrations ORDER BY version")
        .unwrap()
        .query_map([], |row| row.get::<_, i64>(0))
        .unwrap()
        .collect::<Result<Vec<_>, _>>()
        .unwrap();
    assert_eq!(versions, vec![1, 2, 3, 4, 5, 6, 7, 8]);
    assert_eq!(
        connection
            .query_row("PRAGMA user_version", [], |row| row.get::<_, i64>(0))
            .unwrap(),
        8
    );
}
