use rusqlite::Connection;
use service_supervisor::gateway_migration::{LegacyMigrationRequest, migrate_legacy_gateway_data};
use sha2::{Digest, Sha256};
use std::fs;
use std::path::Path;
use tempfile::TempDir;

const BOOTSTRAP_TOKEN: &str = "fixture-token-that-must-not-leak";

struct WalFixture {
    _root: TempDir,
    source: std::path::PathBuf,
    data_root: std::path::PathBuf,
    writer: Connection,
}

impl WalFixture {
    fn new() -> Self {
        let root = tempfile::tempdir().expect("fixture root");
        let source = root.path().join("legacy-gateway-data");
        let data_root = root.path().join("operations");
        fs::create_dir_all(&source).expect("source directory");
        fs::create_dir_all(&data_root).expect("data root");
        let database = source.join("gpt-remote.db");
        let writer = Connection::open(&database).expect("open source writer");
        writer
            .execute_batch(
                "PRAGMA journal_mode = WAL;
                 PRAGMA wal_autocheckpoint = 0;
                 PRAGMA foreign_keys = ON;",
            )
            .expect("enable WAL");
        writer
            .execute_batch(include_str!("../../gateway/drizzle/0000_initial.sql"))
            .expect("seed Gateway schema");
        writer
            .execute_batch(
                "CREATE TABLE __drizzle_migrations (
                    id INTEGER PRIMARY KEY,
                    hash TEXT NOT NULL,
                    created_at INTEGER NOT NULL
                );
                INSERT INTO __drizzle_migrations(id, hash, created_at)
                VALUES (1, '1111111111111111111111111111111111111111111111111111111111111111', 1);
                PRAGMA wal_checkpoint(TRUNCATE);
                INSERT INTO settings(key, value) VALUES ('wal-only', 'present');",
            )
            .expect("commit WAL-only row");
        fs::write(source.join("bootstrap-token"), BOOTSTRAP_TOKEN).expect("bootstrap token");
        assert!(source.join("gpt-remote.db-wal").exists(), "WAL must exist");
        Self {
            _root: root,
            source,
            data_root,
            writer,
        }
    }

    fn request(&self) -> LegacyMigrationRequest {
        LegacyMigrationRequest {
            source_dir: self.source.clone(),
            data_root: self.data_root.clone(),
            confirmed: true,
            expected_migration_hashes: vec![
                "1111111111111111111111111111111111111111111111111111111111111111".to_string(),
            ],
        }
    }
}

fn hash(path: &Path) -> String {
    let bytes = fs::read(path).expect("read hash input");
    Sha256::digest(bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

#[test]
fn wal_backup_preserves_committed_rows_and_leaves_source_unchanged() {
    let fixture = WalFixture::new();
    let primary_before = hash(&fixture.source.join("gpt-remote.db"));
    let wal_before = hash(&fixture.source.join("gpt-remote.db-wal"));
    fs::remove_dir_all(&fixture.data_root).expect("remove empty data root");

    let report = migrate_legacy_gateway_data(&fixture.request()).expect("migration should succeed");

    assert!(
        fixture.data_root.is_dir(),
        "migration must create the data root"
    );
    let destination = fixture.data_root.join("gateway-data/gpt-remote.db");
    let migrated = Connection::open(destination).expect("open migrated database");
    let wal_only: String = migrated
        .query_row(
            "SELECT value FROM settings WHERE key = 'wal-only'",
            [],
            |row| row.get(0),
        )
        .expect("WAL row in destination");
    assert_eq!(wal_only, "present");
    assert_eq!(
        fs::read_to_string(fixture.data_root.join("gateway-data/bootstrap-token"))
            .expect("bootstrap token copied"),
        BOOTSTRAP_TOKEN
    );
    assert!(report.source_files_unchanged);
    assert!(report.wal_rows_included);
    assert_eq!(hash(&fixture.source.join("gpt-remote.db")), primary_before);
    assert_eq!(hash(&fixture.source.join("gpt-remote.db-wal")), wal_before);
    assert!(fixture.source.join("gpt-remote.db").exists());
    assert!(fixture.source.join("gpt-remote.db-wal").exists());

    let receipt = fs::read_to_string(fixture.data_root.join("migration-receipt.json"))
        .expect("migration receipt");
    assert!(receipt.contains("\"sourceModified\": false"));
    assert!(!receipt.contains(BOOTSTRAP_TOKEN));

    drop(migrated);
    drop(fixture.writer);
}

#[test]
fn explicit_legacy_migration_copies_opaque_thread_data_without_parsing_or_modifying_source() {
    let fixture = WalFixture::new();
    fixture
        .writer
        .execute_batch(
            "CREATE TABLE thread_messages (
                id TEXT PRIMARY KEY,
                opaque_content BLOB NOT NULL
            );
            INSERT INTO thread_messages(id, opaque_content)
            VALUES ('thread-1', X'0001FF544852454144');",
        )
        .expect("seed opaque thread data");
    let primary_before = hash(&fixture.source.join("gpt-remote.db"));
    let wal_before = hash(&fixture.source.join("gpt-remote.db-wal"));

    let report =
        migrate_legacy_gateway_data(&fixture.request()).expect("explicit migration succeeds");

    let migrated = Connection::open(fixture.data_root.join("gateway-data/gpt-remote.db"))
        .expect("open migrated database");
    let opaque: Vec<u8> = migrated
        .query_row(
            "SELECT opaque_content FROM thread_messages WHERE id = 'thread-1'",
            [],
            |row| row.get(0),
        )
        .expect("opaque thread data copied by SQLite backup");
    assert_eq!(
        opaque,
        vec![0x00, 0x01, 0xFF, b'T', b'H', b'R', b'E', b'A', b'D']
    );
    drop(migrated);

    assert!(report.source_files_unchanged);
    assert_eq!(hash(&fixture.source.join("gpt-remote.db")), primary_before);
    assert_eq!(hash(&fixture.source.join("gpt-remote.db-wal")), wal_before);
    drop(fixture.writer);
}

#[test]
fn migration_requires_explicit_confirmation_and_does_not_create_destination() {
    let fixture = WalFixture::new();
    let primary_before = hash(&fixture.source.join("gpt-remote.db"));
    let wal_before = hash(&fixture.source.join("gpt-remote.db-wal"));
    let mut request = fixture.request();
    request.confirmed = false;

    let error = migrate_legacy_gateway_data(&request).expect_err("unconfirmed migration must fail");

    assert_eq!(
        error.code,
        service_supervisor::gateway_migration::MigrationErrorCode::ConfirmationRequired
    );
    assert!(!fixture.data_root.join("gateway-data").exists());
    assert_eq!(hash(&fixture.source.join("gpt-remote.db")), primary_before);
    assert_eq!(hash(&fixture.source.join("gpt-remote.db-wal")), wal_before);
    drop(fixture.writer);
}

#[test]
fn destination_collision_is_rejected_without_overwriting_either_side() {
    let fixture = WalFixture::new();
    let destination = fixture.data_root.join("gateway-data");
    fs::create_dir_all(&destination).expect("existing destination");
    fs::write(destination.join("owned-marker"), b"keep-me").expect("destination marker");
    let source_before = hash(&fixture.source.join("gpt-remote.db"));
    let destination_before = hash(&destination.join("owned-marker"));

    let error = migrate_legacy_gateway_data(&fixture.request())
        .expect_err("existing destination must be rejected");

    assert_eq!(
        error.code,
        service_supervisor::gateway_migration::MigrationErrorCode::DestinationExists
    );
    assert_eq!(hash(&fixture.source.join("gpt-remote.db")), source_before);
    assert_eq!(hash(&destination.join("owned-marker")), destination_before);
    assert!(!destination.join("gpt-remote.db").exists());
    drop(fixture.writer);
}

#[test]
fn unknown_gateway_migration_is_rejected_with_source_unchanged() {
    let fixture = WalFixture::new();
    fixture
        .writer
        .execute(
            "UPDATE __drizzle_migrations SET hash = ?1 WHERE id = 1",
            ["2222222222222222222222222222222222222222222222222222222222222222"],
        )
        .expect("seed unknown migration");
    let primary_before = hash(&fixture.source.join("gpt-remote.db"));
    let wal_before = hash(&fixture.source.join("gpt-remote.db-wal"));

    let error = migrate_legacy_gateway_data(&fixture.request())
        .expect_err("unknown migration must be rejected");

    assert_eq!(
        error.code,
        service_supervisor::gateway_migration::MigrationErrorCode::MigrationSchemaUnknown
    );
    assert!(!fixture.data_root.join("gateway-data").exists());
    assert_eq!(hash(&fixture.source.join("gpt-remote.db")), primary_before);
    assert_eq!(hash(&fixture.source.join("gpt-remote.db-wal")), wal_before);
    drop(fixture.writer);
}

#[test]
fn read_only_validation_accepts_wal_source_without_creating_destination() {
    let fixture = WalFixture::new();
    let primary_before = hash(&fixture.source.join("gpt-remote.db"));
    let wal_before = hash(&fixture.source.join("gpt-remote.db-wal"));
    fs::remove_dir_all(&fixture.data_root).expect("remove empty data root");

    let validation =
        service_supervisor::gateway_migration::validate_legacy_gateway_data(&fixture.request())
            .expect("read-only validation");

    assert_eq!(validation.migration_count, 1);
    assert!(validation.wal_present);
    assert!(!fixture.data_root.exists());
    assert!(!fixture.data_root.join("gateway-data").exists());
    assert_eq!(hash(&fixture.source.join("gpt-remote.db")), primary_before);
    assert_eq!(hash(&fixture.source.join("gpt-remote.db-wal")), wal_before);
    drop(fixture.writer);
}

#[test]
fn repeated_migration_is_idempotent_and_preserves_both_sides() {
    let fixture = WalFixture::new();
    let first = migrate_legacy_gateway_data(&fixture.request()).expect("first migration");
    assert!(!first.already_migrated);
    let source_primary = hash(&fixture.source.join("gpt-remote.db"));
    let source_wal = hash(&fixture.source.join("gpt-remote.db-wal"));
    let destination = fixture.data_root.join("gateway-data/gpt-remote.db");
    let destination_before = hash(&destination);

    let second = migrate_legacy_gateway_data(&fixture.request()).expect("idempotent retry");

    assert!(second.already_migrated);
    assert_eq!(hash(&destination), destination_before);
    assert_eq!(hash(&fixture.source.join("gpt-remote.db")), source_primary);
    assert_eq!(hash(&fixture.source.join("gpt-remote.db-wal")), source_wal);
    drop(fixture.writer);
}

#[test]
fn embedded_receipt_recovers_a_missing_root_receipt_without_overwriting_data() {
    let fixture = WalFixture::new();
    migrate_legacy_gateway_data(&fixture.request()).expect("first migration");
    let root_receipt = fixture.data_root.join("migration-receipt.json");
    fs::remove_file(&root_receipt).expect("remove root receipt");
    let destination = fixture.data_root.join("gateway-data/gpt-remote.db");
    let destination_before = hash(&destination);

    let retry = migrate_legacy_gateway_data(&fixture.request()).expect("receipt recovery");

    assert!(retry.already_migrated);
    assert!(root_receipt.is_file());
    assert_eq!(hash(&destination), destination_before);
    drop(fixture.writer);
}

#[test]
fn corrupt_source_is_rejected_without_creating_destination() {
    let fixture = WalFixture::new();
    let request = fixture.request();
    drop(fixture.writer);
    let wal = fixture.source.join("gpt-remote.db-wal");
    if wal.exists() {
        fs::remove_file(&wal).expect("remove fixture WAL");
    }
    let shm = fixture.source.join("gpt-remote.db-shm");
    if shm.exists() {
        fs::remove_file(&shm).expect("remove fixture SHM");
    }
    let database = fixture.source.join("gpt-remote.db");
    fs::write(&database, b"not a SQLite database").expect("corrupt source fixture");
    let source_before = hash(&database);

    let error = migrate_legacy_gateway_data(&request).expect_err("corrupt source must be rejected");

    assert!(matches!(
        error.code,
        service_supervisor::gateway_migration::MigrationErrorCode::SourceInvalid
            | service_supervisor::gateway_migration::MigrationErrorCode::SourceLocked
    ));
    assert_eq!(hash(&database), source_before);
    assert!(!fixture.data_root.join("gateway-data").exists());
}
