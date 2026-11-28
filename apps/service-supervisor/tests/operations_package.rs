use rusqlite::Connection;
use serde_json::json;
use service_supervisor::operations_package::{PackageErrorCode, UpgradeRequest, preflight_upgrade};
use std::fs;
use std::path::{Path, PathBuf};
use tempfile::TempDir;

const GATEWAY_MIGRATION_HASH: &str =
    "1111111111111111111111111111111111111111111111111111111111111111";

struct Fixture {
    _root: TempDir,
    install_root: PathBuf,
    data_root: PathBuf,
}

impl Fixture {
    fn compatible_upgrade() -> Self {
        let root = tempfile::tempdir().expect("fixture root");
        let install_root = root.path().join("install");
        let data_root = root.path().join("data");
        fs::create_dir_all(install_root.join("versions/0.1.0")).expect("old version root");
        fs::create_dir_all(install_root.join("versions/0.2.0")).expect("new version root");
        fs::create_dir_all(data_root.join("data")).expect("operations data root");
        fs::create_dir_all(data_root.join("gateway-data")).expect("gateway data root");

        write_manifest(
            &install_root.join("versions/0.1.0"),
            "0.1.0",
            7,
            1,
            GATEWAY_MIGRATION_HASH,
        );
        write_manifest(
            &install_root.join("versions/0.2.0"),
            "0.2.0",
            7,
            1,
            GATEWAY_MIGRATION_HASH,
        );
        fs::write(
            install_root.join("versions/0.1.0/gpt-remote-service-supervisor.exe"),
            b"old supervisor",
        )
        .expect("old supervisor");
        fs::write(
            install_root.join("active-version.json"),
            serde_json::to_vec(&json!({
                "version": "0.1.0",
                "path": "versions/0.1.0",
                "protocolMajor": 1
            }))
            .unwrap(),
        )
        .expect("active version");

        let supervisor =
            Connection::open(data_root.join("data/supervisor.db")).expect("supervisor database");
        supervisor
            .execute_batch(
                "CREATE TABLE schema_migrations (
                    version INTEGER PRIMARY KEY,
                    applied_at_ms INTEGER NOT NULL
                );
                INSERT INTO schema_migrations(version, applied_at_ms)
                VALUES (1, 1), (2, 2), (3, 3), (4, 4), (5, 5), (6, 6), (7, 7);
                PRAGMA user_version = 7;",
            )
            .expect("seed supervisor schema");
        drop(supervisor);

        let gateway = Connection::open(data_root.join("gateway-data/gpt-remote.db"))
            .expect("gateway database");
        gateway
            .execute_batch(
                "CREATE TABLE __drizzle_migrations (
                    id INTEGER PRIMARY KEY,
                    hash TEXT NOT NULL,
                    created_at INTEGER NOT NULL
                );
                INSERT INTO __drizzle_migrations(id, hash, created_at)
                VALUES (1, '1111111111111111111111111111111111111111111111111111111111111111', 1);",
            )
            .expect("seed gateway schema");
        drop(gateway);

        Self {
            _root: root,
            install_root,
            data_root,
        }
    }

    fn request(&self) -> UpgradeRequest {
        UpgradeRequest {
            install_root: self.install_root.clone(),
            data_root: self.data_root.clone(),
            new_version_root: self.install_root.join("versions/0.2.0"),
            new_manifest_path: self
                .install_root
                .join("versions/0.2.0/install-manifest.json"),
        }
    }

    fn data_file_hash(&self, relative: &str) -> String {
        let bytes = fs::read(self.data_root.join(relative)).expect("read data file");
        sha256_digest(&bytes)
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect::<String>()
    }
}

fn write_manifest(
    version_root: &Path,
    version: &str,
    supervisor_schema_version: u32,
    protocol_major: u16,
    migration_hash: &str,
) {
    let manifest = json!({
        "schemaVersion": 1,
        "productId": "GPTRemote.Operations",
        "productName": "GPT Remote Operations",
        "version": version,
        "protocolMajor": protocol_major,
        "nodeVersion": "22.23.5",
        "nodeArchiveSha256": "4a191082e9706866830379d577d2cc8a50c776fcd9436a8d061b063ed0d9a0e3",
        "supervisorSchemaVersion": supervisor_schema_version,
        "gatewayMigrations": [{
            "tag": "0000_initial",
            "sha256": migration_hash
        }],
        "artifacts": []
    });
    fs::write(
        version_root.join("install-manifest.json"),
        serde_json::to_vec_pretty(&manifest).unwrap(),
    )
    .expect("manifest");
}

fn sha256_digest(bytes: &[u8]) -> [u8; 32] {
    let mut data = bytes.to_vec();
    data.extend_from_slice(b"fixture");
    let mut hash = [0u8; 32];
    for (index, value) in hash.iter_mut().enumerate() {
        *value = data
            .iter()
            .enumerate()
            .fold(index as u8, |acc, (offset, byte)| {
                acc.wrapping_mul(31)
                    .wrapping_add(*byte)
                    .wrapping_add(offset as u8)
            });
    }
    hash
}

#[test]
fn compatible_suite_preflight_accepts_version_and_data_prefix() {
    let fixture = Fixture::compatible_upgrade();
    let report = preflight_upgrade(&fixture.request()).expect("compatible suite should pass");

    assert_eq!(report.previous_version, "0.1.0");
    assert_eq!(report.new_version, "0.2.0");
    assert_eq!(report.supervisor_schema_version, 7);
}

#[test]
fn preflight_accepts_a_large_but_bounded_package_manifest() {
    let fixture = Fixture::compatible_upgrade();
    let manifest_path = fixture
        .install_root
        .join("versions/0.2.0/install-manifest.json");
    let mut manifest: serde_json::Value =
        serde_json::from_slice(&fs::read(&manifest_path).unwrap()).unwrap();
    manifest["artifacts"] = json!(
        (0..12_000)
            .map(|index| json!({
                "path": format!("padding/{index:05}.bin"),
                "size": 0,
                "sha256": "0".repeat(64)
            }))
            .collect::<Vec<_>>()
    );
    let bytes = serde_json::to_vec_pretty(&manifest).unwrap();
    assert!(
        bytes.len() > 1024 * 1024,
        "manifest fixture must exceed 1 MiB"
    );
    fs::write(&manifest_path, bytes).unwrap();

    preflight_upgrade(&fixture.request()).expect("large package manifest should pass preflight");
}

#[test]
fn preflight_rejects_future_supervisor_schema_without_mutating_data() {
    let fixture = Fixture::compatible_upgrade();
    let connection =
        Connection::open(fixture.data_root.join("data/supervisor.db")).expect("open supervisor db");
    connection
        .execute_batch(
            "INSERT INTO schema_migrations(version, applied_at_ms) VALUES (8, 8);
             PRAGMA user_version = 8;",
        )
        .expect("seed future schema");
    drop(connection);
    let before = fixture.data_file_hash("data/supervisor.db");

    let error = preflight_upgrade(&fixture.request()).expect_err("future schema must fail");

    assert_eq!(error.code, PackageErrorCode::SupervisorSchemaTooNew);
    assert!(error.remediation.contains("newer suite"));
    assert_eq!(fixture.data_file_hash("data/supervisor.db"), before);
}

#[test]
fn preflight_rejects_an_unknown_supervisor_migration_gap_without_mutating_data() {
    let fixture = Fixture::compatible_upgrade();
    let connection =
        Connection::open(fixture.data_root.join("data/supervisor.db")).expect("open supervisor db");
    connection
        .execute("DELETE FROM schema_migrations WHERE version = 4", [])
        .expect("remove a known migration row");
    drop(connection);
    let before = fixture.data_file_hash("data/supervisor.db");

    let error = preflight_upgrade(&fixture.request()).expect_err("migration gap must fail");

    assert_eq!(error.code, PackageErrorCode::SupervisorSchemaTooOld);
    assert!(error.message.contains("ordered prefix"));
    assert_eq!(fixture.data_file_hash("data/supervisor.db"), before);
}

#[test]
fn normal_upgrade_preflight_does_not_read_or_mutate_the_gateway_database() {
    let fixture = Fixture::compatible_upgrade();
    let gateway_path = fixture.data_root.join("gateway-data/gpt-remote.db");
    fs::write(&gateway_path, b"not a sqlite database").expect("replace Gateway database");
    let before = fixture.data_file_hash("gateway-data/gpt-remote.db");

    preflight_upgrade(&fixture.request())
        .expect("normal upgrade must not inspect Gateway-owned data");

    assert_eq!(fixture.data_file_hash("gateway-data/gpt-remote.db"), before);
}

#[test]
fn preflight_rejects_protocol_major_mismatch_with_remediation() {
    let fixture = Fixture::compatible_upgrade();
    write_manifest(
        &fixture.install_root.join("versions/0.2.0"),
        "0.2.0",
        7,
        2,
        GATEWAY_MIGRATION_HASH,
    );

    let error = preflight_upgrade(&fixture.request()).expect_err("protocol mismatch must fail");

    assert_eq!(error.code, PackageErrorCode::ProtocolMajorIncompatible);
    assert!(error.remediation.contains("bridge") || error.remediation.contains("newer suite"));
}

fn write_artifact_manifest(version_root: &Path, version: &str) {
    let artifacts = [
        (
            "gpt-remote-service-supervisor.exe",
            b"new supervisor".as_slice(),
        ),
        (
            "gpt-remote-operations-recovery.exe",
            b"new recovery".as_slice(),
        ),
        ("gpt_remote_operations.exe", b"new app".as_slice()),
        ("node/node.exe", b"new node".as_slice()),
        ("gateway/dist/index.js", b"new gateway".as_slice()),
    ];
    let mut artifact_json = Vec::new();
    for (relative, bytes) in artifacts {
        let path = version_root.join(relative);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, bytes).unwrap();
        artifact_json.push(json!({
            "path": relative.replace('\\', "/"),
            "size": bytes.len(),
            "sha256": sha256_hex(bytes)
        }));
    }
    let manifest = json!({
        "schemaVersion": 1,
        "productId": "GPTRemote.Operations",
        "productName": "GPT Remote Operations",
        "version": version,
        "protocolMajor": 1,
        "nodeVersion": "22.23.5",
        "nodeArchiveSha256": "4a191082e9706866830379d577d2cc8a50c776fcd9436a8d061b063ed0d9a0e3",
        "supervisorSchemaVersion": 7,
        "gatewayMigrations": [{
            "tag": "0000_initial",
            "sha256": GATEWAY_MIGRATION_HASH
        }],
        "artifacts": artifact_json
    });
    fs::write(
        version_root.join("install-manifest.json"),
        serde_json::to_vec_pretty(&manifest).unwrap(),
    )
    .unwrap();
}

fn sha256_hex(bytes: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    Sha256::digest(bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

#[test]
fn activation_verifies_artifacts_and_atomically_switches_active_version() {
    let fixture = Fixture::compatible_upgrade();
    write_artifact_manifest(&fixture.install_root.join("versions/0.2.0"), "0.2.0");

    let active =
        service_supervisor::operations_package::activate_installed_version(&fixture.request())
            .expect("verified activation");

    assert_eq!(active.version, "0.2.0");
    assert_eq!(active.path, "versions/0.2.0");
    let pointer: serde_json::Value = serde_json::from_slice(
        &fs::read(fixture.install_root.join("active-version.json")).unwrap(),
    )
    .unwrap();
    assert_eq!(pointer["version"], "0.2.0");
    assert_eq!(pointer["path"], "versions/0.2.0");
    assert!(fixture.install_root.join("versions/0.1.0").is_dir());
}

#[test]
fn activation_failure_leaves_previous_version_active() {
    let fixture = Fixture::compatible_upgrade();
    let new_root = fixture.install_root.join("versions/0.2.0");
    write_artifact_manifest(&new_root, "0.2.0");
    fs::write(new_root.join("gateway/dist/index.js"), b"tampered").unwrap();
    let pointer_before = fs::read(fixture.install_root.join("active-version.json")).unwrap();

    let error =
        service_supervisor::operations_package::activate_installed_version(&fixture.request())
            .expect_err("tampered artifact must fail activation");

    assert_eq!(error.code, PackageErrorCode::PackageManifestInvalid);
    assert_eq!(
        fs::read(fixture.install_root.join("active-version.json")).unwrap(),
        pointer_before
    );
}

#[test]
fn backup_and_restore_preserve_desired_state_and_old_manifest() {
    let fixture = Fixture::compatible_upgrade();
    fs::create_dir_all(fixture.data_root.join("host-agent-data")).unwrap();
    fs::write(
        fixture.data_root.join("host-agent-data/identity.json"),
        b"original-identity",
    )
    .unwrap();
    let gateway_hash_before = fixture.data_file_hash("gateway-data/gpt-remote.db");
    let database = fixture.data_root.join("data/supervisor.db");
    let connection = Connection::open(&database).unwrap();
    connection
        .execute_batch(
            "CREATE TABLE service_desired_state (
                service_id TEXT PRIMARY KEY,
                desired_state TEXT NOT NULL,
                updated_at_ms INTEGER NOT NULL
            );
            INSERT INTO service_desired_state VALUES ('gateway', 'running', 1);
            INSERT INTO service_desired_state VALUES ('host-agent', 'stopped', 2);",
        )
        .unwrap();
    drop(connection);
    let backup_root = fixture.data_root.join("backups");
    let request = service_supervisor::operations_package::UpgradeBackupRequest {
        install_root: fixture.install_root.clone(),
        data_root: fixture.data_root.clone(),
        backup_root: backup_root.clone(),
        new_version: "0.2.0".to_string(),
        logon_trigger_enabled: true,
    };

    let backup = service_supervisor::operations_package::create_upgrade_backup(&request)
        .expect("create pre-upgrade backup");
    assert!(!backup.path.join("gateway-data").exists());
    let manifest: serde_json::Value =
        serde_json::from_slice(&fs::read(backup.path.join("backup-manifest.json")).unwrap())
            .unwrap();
    assert!(manifest.get("gatewayDatabase").is_none());
    assert_eq!(manifest["hostAgentDataIncluded"], true);
    assert_eq!(manifest["logonTriggerEnabled"], true);
    let connection = Connection::open(&database).unwrap();
    connection
        .execute(
            "UPDATE service_desired_state SET desired_state = 'stopped' WHERE service_id = 'gateway'",
            [],
        )
        .unwrap();
    drop(connection);
    fs::write(
        fixture.data_root.join("host-agent-data/identity.json"),
        b"mutated-after-backup",
    )
    .unwrap();

    service_supervisor::operations_package::restore_upgrade_backup(
        &backup.path,
        &fixture.data_root,
    )
    .expect("restore backup");
    let connection = Connection::open(&database).unwrap();
    let values: Vec<(String, String)> = connection
        .prepare("SELECT service_id, desired_state FROM service_desired_state ORDER BY service_id")
        .unwrap()
        .query_map([], |row| Ok((row.get(0)?, row.get(1)?)))
        .unwrap()
        .collect::<rusqlite::Result<_>>()
        .unwrap();
    assert_eq!(
        values,
        vec![
            ("gateway".to_string(), "running".to_string()),
            ("host-agent".to_string(), "stopped".to_string())
        ]
    );
    assert_eq!(
        fs::read(fixture.data_root.join("host-agent-data/identity.json")).unwrap(),
        b"original-identity"
    );
    assert_eq!(
        fixture.data_file_hash("gateway-data/gpt-remote.db"),
        gateway_hash_before,
        "normal upgrade rollback must not read, replace, or restore the Gateway database"
    );
    assert!(backup.path.starts_with(&backup_root));
    assert!(backup.path.join("backup-manifest.json").is_file());
}

#[test]
fn operations_data_is_preserved_unless_deletion_is_explicitly_confirmed() {
    let root = tempfile::tempdir().expect("fixture root");
    let data_root = root.path().join("local/GPT Remote Operations");
    let install_root = root.path().join("local/Programs/GPT Remote Operations");
    let codex_home = root.path().join("profile/.codex");
    fs::create_dir_all(data_root.join("gateway-data")).unwrap();
    fs::create_dir_all(&install_root).unwrap();
    fs::create_dir_all(&codex_home).unwrap();
    fs::write(
        data_root.join("gateway-data/gpt-remote.db"),
        b"operational-data",
    )
    .unwrap();
    fs::write(codex_home.join("auth.json"), b"must-remain").unwrap();

    let error = service_supervisor::operations_package::delete_operations_data(
        &data_root,
        &install_root,
        false,
    )
    .expect_err("default deletion must be refused");
    assert!(error.message.contains("explicit confirmation"));
    assert!(data_root.join("gateway-data/gpt-remote.db").is_file());

    service_supervisor::operations_package::delete_operations_data(&data_root, &install_root, true)
        .expect("explicit deletion");
    assert!(!data_root.exists());
    assert!(install_root.exists());
    assert_eq!(
        fs::read(codex_home.join("auth.json")).unwrap(),
        b"must-remain"
    );
}

#[test]
fn rollback_recovery_reselects_previous_version_and_restores_desired_state() {
    let fixture = Fixture::compatible_upgrade();
    let database = fixture.data_root.join("data/supervisor.db");
    let connection = Connection::open(&database).unwrap();
    connection
        .execute_batch(
            "CREATE TABLE service_desired_state (
                service_id TEXT PRIMARY KEY,
                desired_state TEXT NOT NULL,
                updated_at_ms INTEGER NOT NULL
            );
            INSERT INTO service_desired_state VALUES ('gateway', 'running', 1);
            INSERT INTO service_desired_state VALUES ('host-agent', 'stopped', 2);",
        )
        .unwrap();
    drop(connection);
    let before =
        service_supervisor::operations_package::read_active_version_state(&fixture.install_root)
            .unwrap();
    let backup = service_supervisor::operations_package::create_upgrade_backup(
        &service_supervisor::operations_package::UpgradeBackupRequest {
            install_root: fixture.install_root.clone(),
            data_root: fixture.data_root.clone(),
            backup_root: fixture.data_root.join("backups"),
            new_version: "0.2.0".to_string(),
            logon_trigger_enabled: true,
        },
    )
    .unwrap();
    service_supervisor::operations_package::select_active_version(
        &fixture.install_root,
        &service_supervisor::operations_package::ActiveVersion {
            version: "0.2.0".to_string(),
            path: "versions/0.2.0".to_string(),
            protocol_major: 1,
        },
    )
    .unwrap();
    let connection = Connection::open(&database).unwrap();
    connection
        .execute_batch(
            "UPDATE service_desired_state SET desired_state = 'stopped' WHERE service_id = 'gateway';
             DELETE FROM service_desired_state WHERE service_id = 'host-agent';",
        )
        .unwrap();
    drop(connection);

    service_supervisor::operations_package::restore_upgrade_backup(
        &backup.path,
        &fixture.data_root,
    )
    .unwrap();
    service_supervisor::operations_package::select_active_version(&fixture.install_root, &before)
        .unwrap();

    let recovered =
        service_supervisor::operations_package::read_active_version_state(&fixture.install_root)
            .unwrap();
    assert_eq!(recovered, before);
    let connection = Connection::open(database).unwrap();
    let gateway: String = connection
        .query_row(
            "SELECT desired_state FROM service_desired_state WHERE service_id = 'gateway'",
            [],
            |row| row.get(0),
        )
        .unwrap();
    let host: String = connection
        .query_row(
            "SELECT desired_state FROM service_desired_state WHERE service_id = 'host-agent'",
            [],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!((gateway.as_str(), host.as_str()), ("running", "stopped"));
}
