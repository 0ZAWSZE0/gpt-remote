use chrono::{SecondsFormat, Utc};
use rusqlite::backup::Backup;
use rusqlite::{Connection, OpenFlags};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::fmt;
use std::fs;
use std::path::{Component, Path, PathBuf};
use std::time::Duration;
use uuid::Uuid;

const DATABASE_FILE: &str = "gpt-remote.db";
const STAGING_DIRECTORY: &str = ".staging";
const RECEIPT_FILE: &str = "migration-receipt.json";
const REQUIRED_TABLES: &[&str] = &[
    "hosts",
    "leases",
    "owner",
    "sessions",
    "settings",
    "thread_summaries",
    "__drizzle_migrations",
];
const MIGRATION_TOOL_VERSION: &str = env!("CARGO_PKG_VERSION");

#[derive(Clone, Debug)]
pub struct LegacyMigrationRequest {
    pub source_dir: PathBuf,
    pub data_root: PathBuf,
    pub confirmed: bool,
    pub expected_migration_hashes: Vec<String>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct MigrationReport {
    pub destination: PathBuf,
    pub already_migrated: bool,
    pub source_files_unchanged: bool,
    pub wal_rows_included: bool,
    pub destination_database_sha256: String,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum MigrationErrorCode {
    ConfirmationRequired,
    InvalidPath,
    SourceMissing,
    SourceInvalid,
    SourceLocked,
    MigrationSchemaUnknown,
    MigrationSchemaTooNew,
    DestinationExists,
    DestinationInvalid,
    BackupFailed,
    SourceChanged,
}

impl MigrationErrorCode {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::ConfirmationRequired => "migration_confirmation_required",
            Self::InvalidPath => "migration_invalid_path",
            Self::SourceMissing => "migration_source_missing",
            Self::SourceInvalid => "migration_source_invalid",
            Self::SourceLocked => "migration_source_locked",
            Self::MigrationSchemaUnknown => "migration_schema_unknown",
            Self::MigrationSchemaTooNew => "migration_schema_too_new",
            Self::DestinationExists => "migration_destination_exists",
            Self::DestinationInvalid => "migration_destination_invalid",
            Self::BackupFailed => "migration_backup_failed",
            Self::SourceChanged => "migration_source_changed",
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct MigrationError {
    pub code: MigrationErrorCode,
    pub message: String,
    pub remediation: String,
}

impl MigrationError {
    fn new(
        code: MigrationErrorCode,
        message: impl Into<String>,
        remediation: impl Into<String>,
    ) -> Self {
        Self {
            code,
            message: message.into(),
            remediation: remediation.into(),
        }
    }
}

impl fmt::Display for MigrationError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            formatter,
            "{}: {}. {}",
            self.code.as_str(),
            self.message,
            self.remediation
        )
    }
}

impl std::error::Error for MigrationError {}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct SourceFile {
    name: String,
    size: u64,
    sha256: String,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct MigrationReceipt {
    schema_version: u32,
    source_path: String,
    destination_path: String,
    source_files: Vec<SourceFile>,
    destination_database_sha256: String,
    tool_version: String,
    migrated_at: String,
    source_modified: bool,
    wal_rows_included: bool,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct LegacyMigrationValidation {
    pub migration_count: usize,
    pub wal_present: bool,
    pub destination: PathBuf,
}

pub fn validate_legacy_gateway_data(
    request: &LegacyMigrationRequest,
) -> Result<LegacyMigrationValidation, MigrationError> {
    if !request.confirmed {
        return Err(MigrationError::new(
            MigrationErrorCode::ConfirmationRequired,
            "Legacy Gateway data migration was not explicitly confirmed.",
            "Select the copy option and confirm that the source will remain unchanged, or start with new data.",
        ));
    }
    let paths = validate_paths(request, false)?;
    let source_database = paths.source.join(DATABASE_FILE);
    if !source_database.is_file() {
        return Err(MigrationError::new(
            MigrationErrorCode::SourceMissing,
            format!("The selected folder has no {DATABASE_FILE}."),
            "Choose the GPT Remote Gateway data directory, not its parent or a backup archive.",
        ));
    }
    let before = snapshot_source(&paths.source)?;
    let source = open_source_read_only(&source_database)?;
    validate_source_database(&source, &request.expected_migration_hashes)?;
    let migration_count = gateway_migration_hashes(&source)?.len();
    drop(source);
    let after = snapshot_source(&paths.source)?;
    if before != after {
        return Err(MigrationError::new(
            MigrationErrorCode::SourceChanged,
            "The legacy Gateway source changed during read-only validation.",
            "Stop the legacy Gateway writer, verify its files, and retry from an unchanged source.",
        ));
    }
    let wal_present = after
        .iter()
        .any(|file| file.name == "gpt-remote.db-wal" && file.size > 0);
    if paths.destination.exists() {
        let receipt_path = request.data_root.join(RECEIPT_FILE);
        existing_destination_result(request, &paths, &receipt_path, false)?;
    }
    Ok(LegacyMigrationValidation {
        migration_count,
        wal_present,
        destination: paths.destination,
    })
}

pub fn migrate_legacy_gateway_data(
    request: &LegacyMigrationRequest,
) -> Result<MigrationReport, MigrationError> {
    if !request.confirmed {
        return Err(MigrationError::new(
            MigrationErrorCode::ConfirmationRequired,
            "Legacy Gateway data migration was not explicitly confirmed.",
            "Select the copy option and confirm that the source will remain unchanged, or start with new data.",
        ));
    }
    let paths = validate_paths(request, true)?;
    let receipt_path = request.data_root.join(RECEIPT_FILE);
    if paths.destination.exists() {
        return existing_destination_result(request, &paths, &receipt_path, true);
    }
    if !paths.source.is_dir() {
        return Err(MigrationError::new(
            MigrationErrorCode::SourceMissing,
            format!(
                "Legacy Gateway data was not found at {}.",
                paths.source.display()
            ),
            "Choose the folder that contains gpt-remote.db and retry.",
        ));
    }
    let source_database = paths.source.join(DATABASE_FILE);
    if !source_database.is_file() {
        return Err(MigrationError::new(
            MigrationErrorCode::SourceMissing,
            format!("The selected folder has no {DATABASE_FILE}."),
            "Choose the GPT Remote Gateway data directory, not its parent or a backup archive.",
        ));
    }

    let source_before = snapshot_source(&paths.source)?;
    let source = open_source_read_only(&source_database)?;
    validate_source_database(&source, &request.expected_migration_hashes)?;

    drop(source);

    let staging_parent = request.data_root.join(STAGING_DIRECTORY);
    fs::create_dir_all(&staging_parent).map_err(|error| {
        MigrationError::new(
            MigrationErrorCode::BackupFailed,
            format!("The migration staging directory could not be created: {error}"),
            "Verify the current Owner can write under the Operations data directory and retry.",
        )
    })?;
    let staging = staging_parent.join(format!("gateway-data-{}", Uuid::new_v4()));
    fs::create_dir(&staging).map_err(|error| {
        MigrationError::new(
            MigrationErrorCode::BackupFailed,
            format!("The migration staging directory could not be created: {error}"),
            "Close other installers, verify available disk space, and retry.",
        )
    })?;

    let result = perform_copy(&paths, &source_before, &staging, &receipt_path);
    if result.is_err() {
        remove_staging_if_owned(&staging, &request.data_root);
    }
    result
}

struct ValidatedPaths {
    source: PathBuf,
    destination: PathBuf,
}

fn validate_paths(
    request: &LegacyMigrationRequest,
    create_data_root: bool,
) -> Result<ValidatedPaths, MigrationError> {
    if !request.data_root.is_absolute() || !request.source_dir.is_absolute() {
        return Err(MigrationError::new(
            MigrationErrorCode::InvalidPath,
            "Legacy migration source and Operations data paths must be absolute.",
            "Choose the source folder with the installer picker and retry.",
        ));
    }
    if request.data_root.parent().is_none() || request.source_dir.parent().is_none() {
        return Err(MigrationError::new(
            MigrationErrorCode::InvalidPath,
            "Legacy migration cannot use a filesystem root as the source or destination.",
            "Choose a specific GPT Remote Gateway data directory.",
        ));
    }
    if has_unc_prefix(&request.source_dir) || has_unc_prefix(&request.data_root) {
        return Err(MigrationError::new(
            MigrationErrorCode::InvalidPath,
            "UNC paths are not supported for legacy Gateway migration.",
            "Copy the legacy data to a local fixed drive and choose that local directory.",
        ));
    }
    if request
        .data_root
        .components()
        .chain(request.source_dir.components())
        .any(|component| matches!(component, Component::CurDir | Component::ParentDir))
    {
        return Err(MigrationError::new(
            MigrationErrorCode::InvalidPath,
            "Legacy migration paths must be normalized absolute paths.",
            "Choose the source folder and Operations data folder without relative path segments.",
        ));
    }
    if request.data_root.exists() && !request.data_root.is_dir() {
        return Err(MigrationError::new(
            MigrationErrorCode::DestinationInvalid,
            format!(
                "The Operations data root is not a directory: {}",
                request.data_root.display()
            ),
            "Choose a writable directory for Operations data and retry.",
        ));
    }
    if create_data_root {
        fs::create_dir_all(&request.data_root).map_err(|error| {
            MigrationError::new(
                MigrationErrorCode::DestinationInvalid,
                format!("The Operations data root could not be prepared: {error}"),
                "Verify current-Owner write access and available disk space, then retry.",
            )
        })?;
    }
    let data_root = canonicalize_allow_missing(&request.data_root).map_err(|error| {
        MigrationError::new(
            MigrationErrorCode::DestinationInvalid,
            format!("The Operations data root could not be resolved: {error}"),
            "Create the Operations data directory and retry.",
        )
    })?;
    let source = fs::canonicalize(&request.source_dir).map_err(|error| {
        MigrationError::new(
            MigrationErrorCode::SourceMissing,
            format!("The selected legacy Gateway data directory could not be resolved: {error}"),
            "Choose an existing local folder that contains gpt-remote.db.",
        )
    })?;
    let destination = data_root.join("gateway-data");
    if source == destination || destination.starts_with(&source) || source.starts_with(&destination)
    {
        return Err(MigrationError::new(
            MigrationErrorCode::InvalidPath,
            "The legacy source and installed Gateway destination overlap.",
            "Choose the original legacy folder; the installer will copy it without changing the source.",
        ));
    }
    Ok(ValidatedPaths {
        source,
        destination,
    })
}

fn canonicalize_allow_missing(path: &Path) -> std::io::Result<PathBuf> {
    let mut current = path;
    let mut missing = Vec::new();
    loop {
        match fs::canonicalize(current) {
            Ok(mut resolved) => {
                for component in missing.iter().rev() {
                    resolved.push(component);
                }
                return Ok(resolved);
            }
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                let Some(name) = current.file_name() else {
                    return Err(error);
                };
                missing.push(name.to_os_string());
                current = current.parent().ok_or(error)?;
            }
            Err(error) => return Err(error),
        }
    }
}

fn has_unc_prefix(path: &Path) -> bool {
    matches!(path.components().next(), Some(Component::Prefix(prefix)) if prefix.as_os_str().to_string_lossy().starts_with("\\\\"))
}

fn open_source_read_only(path: &Path) -> Result<Connection, MigrationError> {
    Connection::open_with_flags(
        path,
        OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
    )
    .map_err(|error| {
        MigrationError::new(
            MigrationErrorCode::SourceLocked,
            format!("The legacy Gateway database could not be opened read-only: {error}"),
            "Stop the legacy Gateway process and retry; this migration never forces or kills it.",
        )
    })
}

fn validate_source_database(
    connection: &Connection,
    expected_migration_hashes: &[String],
) -> Result<(), MigrationError> {
    ensure_quick_check_ok(
        connection,
        MigrationErrorCode::SourceInvalid,
        "legacy Gateway",
    )?;
    ensure_required_tables(connection)?;
    let hashes = gateway_migration_hashes(connection)?;
    if expected_migration_hashes.is_empty() {
        return Err(MigrationError::new(
            MigrationErrorCode::MigrationSchemaUnknown,
            "The installer package did not provide a Gateway migration compatibility list.",
            "Use a complete GPT Remote Operations installer and retry.",
        ));
    }
    if hashes.len() > expected_migration_hashes.len() {
        return Err(MigrationError::new(
            MigrationErrorCode::MigrationSchemaTooNew,
            format!(
                "The legacy Gateway has {} migrations but the package supports {}.",
                hashes.len(),
                expected_migration_hashes.len()
            ),
            "Install the newer suite that created this Gateway data, or restore an older documented backup.",
        ));
    }
    for (index, (actual, expected)) in hashes.iter().zip(expected_migration_hashes).enumerate() {
        if !actual.eq_ignore_ascii_case(expected) {
            return Err(MigrationError::new(
                MigrationErrorCode::MigrationSchemaUnknown,
                format!(
                    "Legacy Gateway migration {} hash {actual} is not recognized by this package.",
                    index + 1
                ),
                "Use the suite version that created the legacy data or restore a documented backup.",
            ));
        }
    }
    Ok(())
}

fn ensure_required_tables(connection: &Connection) -> Result<(), MigrationError> {
    let mut statement = connection
        .prepare("SELECT name FROM sqlite_master WHERE type = 'table'")
        .map_err(|error| {
            MigrationError::new(
                MigrationErrorCode::SourceInvalid,
                format!("The legacy Gateway table list could not be read: {error}"),
                "Restore a valid Gateway backup and retry.",
            )
        })?;
    let tables = statement
        .query_map([], |row| row.get::<_, String>(0))
        .map_err(|error| {
            MigrationError::new(
                MigrationErrorCode::SourceInvalid,
                format!("The legacy Gateway table list could not be read: {error}"),
                "Restore a valid Gateway backup and retry.",
            )
        })?
        .collect::<rusqlite::Result<Vec<_>>>()
        .map_err(|error| {
            MigrationError::new(
                MigrationErrorCode::SourceInvalid,
                format!("The legacy Gateway table list is invalid: {error}"),
                "Restore a valid Gateway backup and retry.",
            )
        })?;
    for required in REQUIRED_TABLES {
        if !tables.iter().any(|table| table == required) {
            return Err(MigrationError::new(
                MigrationErrorCode::SourceInvalid,
                format!("The selected database is missing the Gateway table {required}."),
                "Choose the GPT Remote Gateway data directory, not another SQLite database.",
            ));
        }
    }
    Ok(())
}

fn gateway_migration_hashes(connection: &Connection) -> Result<Vec<String>, MigrationError> {
    let mut statement = connection
        .prepare("SELECT hash FROM __drizzle_migrations ORDER BY id")
        .map_err(|error| {
            MigrationError::new(
                MigrationErrorCode::MigrationSchemaUnknown,
                format!("The Gateway migration history could not be read: {error}"),
                "Restore a valid Gateway backup or choose another data directory.",
            )
        })?;
    statement
        .query_map([], |row| row.get::<_, String>(0))
        .map_err(|error| {
            MigrationError::new(
                MigrationErrorCode::MigrationSchemaUnknown,
                format!("The Gateway migration history could not be queried: {error}"),
                "Restore a valid Gateway backup or choose another data directory.",
            )
        })?
        .collect::<rusqlite::Result<Vec<_>>>()
        .map_err(|error| {
            MigrationError::new(
                MigrationErrorCode::MigrationSchemaUnknown,
                format!("The Gateway migration history is invalid: {error}"),
                "Restore a valid Gateway backup or choose another data directory.",
            )
        })
}

fn table_counts(connection: &Connection) -> Result<BTreeMap<String, u64>, MigrationError> {
    let mut counts = BTreeMap::new();
    for table in REQUIRED_TABLES {
        let sql = format!("SELECT COUNT(*) FROM \"{table}\"");
        let count: i64 = connection
            .query_row(&sql, [], |row| row.get(0))
            .map_err(|error| {
                MigrationError::new(
                    MigrationErrorCode::SourceInvalid,
                    format!("The row count for Gateway table {table} could not be read: {error}"),
                    "Restore a valid Gateway backup and retry.",
                )
            })?;
        counts.insert((*table).to_string(), u64::try_from(count).unwrap_or(0));
    }
    Ok(counts)
}

fn perform_copy(
    paths: &ValidatedPaths,
    source_before: &[SourceFile],
    staging: &Path,
    receipt_path: &Path,
) -> Result<MigrationReport, MigrationError> {
    let source_database = paths.source.join(DATABASE_FILE);
    let staging_database = staging.join(DATABASE_FILE);
    let source = open_source_read_only(&source_database)?;
    let mut destination = Connection::open(&staging_database).map_err(|error| {
        MigrationError::new(
            MigrationErrorCode::BackupFailed,
            format!("The migration destination database could not be created: {error}"),
            "Verify available disk space and current-Owner write access, then retry.",
        )
    })?;
    {
        let backup = Backup::new(&source, &mut destination).map_err(|error| {
            MigrationError::new(
                MigrationErrorCode::BackupFailed,
                format!("SQLite backup could not start: {error}"),
                "Stop the legacy Gateway writer, verify the source database, and retry.",
            )
        })?;
        backup
            .run_to_completion(100, Duration::from_millis(10), None)
            .map_err(|error| {
                MigrationError::new(
                    MigrationErrorCode::BackupFailed,
                    format!("SQLite backup could not complete consistently: {error}"),
                    "Stop the legacy Gateway writer, verify the source database, and retry.",
                )
            })?;
    }
    destination
        .execute_batch("PRAGMA journal_mode = DELETE;")
        .map_err(|error| {
            MigrationError::new(
                MigrationErrorCode::BackupFailed,
                format!("The staged Gateway database could not be finalized: {error}"),
                "Free disk space and retry; the source was not modified.",
            )
        })?;
    ensure_quick_check_ok(
        &destination,
        MigrationErrorCode::BackupFailed,
        "staged Gateway",
    )?;
    ensure_required_tables(&destination)?;
    if table_counts(&source)? != table_counts(&destination)? {
        return Err(MigrationError::new(
            MigrationErrorCode::BackupFailed,
            "The staged Gateway database row counts do not match the source.",
            "Stop the legacy Gateway writer and retry; the source was not modified.",
        ));
    }
    drop(destination);
    drop(source);

    copy_companion_file(&paths.source, staging, "bootstrap-token")?;
    let source_after = snapshot_source(&paths.source)?;
    if source_after != source_before {
        return Err(MigrationError::new(
            MigrationErrorCode::SourceChanged,
            "The legacy Gateway source changed while it was being copied.",
            "Stop the legacy Gateway writer, verify its files, and retry from an unchanged source.",
        ));
    }
    let destination_hash = hash_file(&staging_database)?;
    let wal_rows_included = source_before
        .iter()
        .any(|file| file.name == "gpt-remote.db-wal" && file.size > 0);
    let receipt = MigrationReceipt {
        schema_version: 1,
        source_path: paths.source.to_string_lossy().into_owned(),
        destination_path: paths.destination.to_string_lossy().into_owned(),
        source_files: source_before.to_vec(),
        destination_database_sha256: destination_hash.clone(),
        tool_version: MIGRATION_TOOL_VERSION.to_string(),
        migrated_at: Utc::now().to_rfc3339_opts(SecondsFormat::Millis, true),
        source_modified: false,
        wal_rows_included,
    };
    write_receipt(&staging.join(RECEIPT_FILE), &receipt)?;
    fs::rename(staging, &paths.destination).map_err(|error| {
        MigrationError::new(
            MigrationErrorCode::DestinationInvalid,
            format!("The validated Gateway snapshot could not be activated atomically: {error}"),
            "Close other processes, verify the destination does not exist, and retry.",
        )
    })?;
    write_receipt(receipt_path, &receipt)?;
    Ok(MigrationReport {
        destination: paths.destination.clone(),
        already_migrated: false,
        source_files_unchanged: true,
        wal_rows_included,
        destination_database_sha256: destination_hash,
    })
}

fn ensure_quick_check_ok(
    connection: &Connection,
    code: MigrationErrorCode,
    label: &str,
) -> Result<(), MigrationError> {
    let mut statement = connection.prepare("PRAGMA quick_check").map_err(|error| {
        MigrationError::new(
            code,
            format!("The {label} database could not be validated: {error}"),
            "Restore a valid Gateway backup or choose a valid data directory.",
        )
    })?;
    let rows = statement
        .query_map([], |row| row.get::<_, String>(0))
        .map_err(|error| {
            MigrationError::new(
                code,
                format!("The {label} database quick_check could not be queried: {error}"),
                "Restore a valid Gateway backup or choose a valid data directory.",
            )
        })?
        .collect::<rusqlite::Result<Vec<_>>>()
        .map_err(|error| {
            MigrationError::new(
                code,
                format!("The {label} database quick_check returned invalid data: {error}"),
                "Restore a valid Gateway backup or choose a valid data directory.",
            )
        })?;
    if rows.as_slice() != ["ok"] {
        return Err(MigrationError::new(
            code,
            format!(
                "The {label} database failed SQLite quick_check: {}",
                rows.join("; ")
            ),
            "Restore a valid Gateway backup or choose a valid data directory.",
        ));
    }
    Ok(())
}

fn copy_companion_file(
    source: &Path,
    destination: &Path,
    name: &str,
) -> Result<(), MigrationError> {
    let source_path = source.join(name);
    if !source_path.exists() {
        return Ok(());
    }
    if !source_path.is_file() {
        return Err(MigrationError::new(
            MigrationErrorCode::SourceInvalid,
            format!("Legacy companion {name} is not a regular file."),
            "Restore the Gateway data directory from a valid backup and retry.",
        ));
    }
    fs::copy(&source_path, destination.join(name)).map_err(|error| {
        MigrationError::new(
            MigrationErrorCode::BackupFailed,
            format!("Legacy companion {name} could not be copied: {error}"),
            "Verify available disk space and source read access, then retry.",
        )
    })?;
    Ok(())
}

fn snapshot_source(source: &Path) -> Result<Vec<SourceFile>, MigrationError> {
    let mut files = Vec::new();
    for entry in fs::read_dir(source).map_err(|error| {
        MigrationError::new(
            MigrationErrorCode::SourceInvalid,
            format!("The legacy Gateway data directory could not be listed: {error}"),
            "Verify source permissions and retry.",
        )
    })? {
        let entry = entry.map_err(|error| {
            MigrationError::new(
                MigrationErrorCode::SourceInvalid,
                format!("A legacy Gateway file could not be inspected: {error}"),
                "Verify source permissions and retry.",
            )
        })?;
        let path = entry.path();
        if path.file_name().and_then(|name| name.to_str()) == Some("gpt-remote.db-shm") {
            continue;
        }
        if path.is_file() {
            let metadata = fs::metadata(&path).map_err(|error| {
                MigrationError::new(
                    MigrationErrorCode::SourceInvalid,
                    format!("Legacy file metadata could not be read: {error}"),
                    "Verify source permissions and retry.",
                )
            })?;
            files.push(SourceFile {
                name: path
                    .file_name()
                    .and_then(|name| name.to_str())
                    .unwrap_or_default()
                    .to_string(),
                size: metadata.len(),
                sha256: hash_file(&path)?,
            });
        }
    }
    files.sort_by(|left, right| left.name.cmp(&right.name));
    Ok(files)
}

fn hash_file(path: &Path) -> Result<String, MigrationError> {
    let bytes = fs::read(path).map_err(|error| {
        MigrationError::new(
            MigrationErrorCode::SourceInvalid,
            format!("Migration file could not be read for hashing: {error}"),
            "Verify file permissions and retry.",
        )
    })?;
    Ok(Sha256::digest(bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect())
}

fn write_receipt(path: &Path, receipt: &MigrationReceipt) -> Result<(), MigrationError> {
    let bytes = serde_json::to_vec_pretty(receipt).map_err(|error| {
        MigrationError::new(
            MigrationErrorCode::BackupFailed,
            format!("The migration receipt could not be serialized: {error}"),
            "Rebuild the installer and retry.",
        )
    })?;
    let temporary = path.with_extension("json.tmp");
    fs::write(&temporary, bytes).map_err(|error| {
        MigrationError::new(
            MigrationErrorCode::BackupFailed,
            format!("The migration receipt could not be written: {error}"),
            "Verify available disk space and current-Owner write access, then retry.",
        )
    })?;
    fs::rename(&temporary, path).map_err(|error| {
        MigrationError::new(
            MigrationErrorCode::BackupFailed,
            format!("The migration receipt could not be committed atomically: {error}"),
            "Verify the Operations data directory and retry.",
        )
    })
}

fn existing_destination_result(
    request: &LegacyMigrationRequest,
    paths: &ValidatedPaths,
    receipt_path: &Path,
    repair_root_receipt: bool,
) -> Result<MigrationReport, MigrationError> {
    let root_receipt_exists = receipt_path.is_file();
    let receipt_bytes = match fs::read(receipt_path) {
        Ok(bytes) => bytes,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            fs::read(paths.destination.join(RECEIPT_FILE)).map_err(|_| {
                MigrationError::new(
                    MigrationErrorCode::DestinationExists,
                    format!(
                        "Gateway data already exists at {} and has no matching migration receipt.",
                        paths.destination.display()
                    ),
                    "Back up or move the existing destination outside the installer, then retry or use it without copying.",
                )
            })?
        }
        Err(_) => {
            return Err(MigrationError::new(
                MigrationErrorCode::DestinationExists,
                "The existing destination migration receipt could not be read.",
                "Back up or move the existing destination outside the installer, then retry.",
            ));
        }
    };
    let receipt: MigrationReceipt = serde_json::from_slice(&receipt_bytes).map_err(|_| {
        MigrationError::new(
            MigrationErrorCode::DestinationExists,
            "The existing destination has an unreadable migration receipt.",
            "Back up or move the existing destination outside the installer, then retry.",
        )
    })?;
    if receipt.schema_version != 1
        || receipt.source_path != paths.source.to_string_lossy()
        || receipt.destination_path != paths.destination.to_string_lossy()
    {
        return Err(MigrationError::new(
            MigrationErrorCode::DestinationExists,
            "The existing destination was not created from the selected legacy source.",
            "Back up or move the existing destination outside the installer, then retry.",
        ));
    }
    let current_source = snapshot_source(&request.source_dir)?;
    if receipt.source_files != current_source {
        return Err(MigrationError::new(
            MigrationErrorCode::DestinationExists,
            "The legacy source changed after the previous migration, so it cannot be reused automatically.",
            "Back up the destination, move it outside the installer, and explicitly migrate the updated source.",
        ));
    }
    let destination_database = paths.destination.join(DATABASE_FILE);
    let destination_hash = hash_file(&destination_database)?;
    if !destination_hash.eq_ignore_ascii_case(&receipt.destination_database_sha256) {
        return Err(MigrationError::new(
            MigrationErrorCode::DestinationInvalid,
            "The existing migrated Gateway database no longer matches its receipt.",
            "Restore the migrated destination from a backup or move it aside and migrate again explicitly.",
        ));
    }
    if repair_root_receipt && !root_receipt_exists {
        write_receipt(receipt_path, &receipt)?;
    }
    Ok(MigrationReport {
        destination: paths.destination.clone(),
        already_migrated: true,
        source_files_unchanged: true,
        wal_rows_included: receipt.wal_rows_included,
        destination_database_sha256: destination_hash,
    })
}

fn remove_staging_if_owned(staging: &Path, data_root: &Path) {
    let Ok(canonical_root) = fs::canonicalize(data_root) else {
        return;
    };
    let Ok(canonical_staging) = fs::canonicalize(staging) else {
        return;
    };
    if canonical_staging.starts_with(&canonical_root)
        && canonical_staging
            .parent()
            .and_then(Path::file_name)
            .and_then(|name| name.to_str())
            == Some(STAGING_DIRECTORY)
    {
        let _ = fs::remove_dir_all(canonical_staging);
    }
}
