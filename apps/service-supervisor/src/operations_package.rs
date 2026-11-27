use anyhow::{Context, Result};
use chrono::{SecondsFormat, Utc};
use rusqlite::backup::Backup;
use rusqlite::{Connection, OpenFlags};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::fmt;
use std::fs::{self, File, OpenOptions};
use std::io::{Read, Write};
use std::path::{Component, Path, PathBuf};
use std::time::Duration;
use uuid::Uuid;
const ACTIVE_VERSION_FILE: &str = "active-version.json";
const INSTALL_MANIFEST_FILE: &str = "install-manifest.json";
pub const MAX_METADATA_BYTES: u64 = 16 * 1024 * 1024;
const SUPPORTED_PROTOCOL_MAJOR: u16 = 1;
const PRODUCT_ID: &str = "GPTRemote.Operations";

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ActiveVersion {
    pub version: String,
    pub path: String,
    pub protocol_major: u16,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct InstallManifest {
    pub schema_version: u32,
    pub product_id: String,
    pub product_name: String,
    pub version: String,
    pub protocol_major: u16,
    pub node_version: String,
    pub node_archive_sha256: String,
    pub supervisor_schema_version: u32,
    pub gateway_migrations: Vec<GatewayMigration>,
    pub artifacts: Vec<PackageArtifact>,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct GatewayMigration {
    pub tag: String,
    pub sha256: String,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PackageArtifact {
    pub path: String,
    pub size: u64,
    pub sha256: String,
}

#[derive(Clone, Debug)]
pub struct UpgradeRequest {
    pub install_root: PathBuf,
    pub data_root: PathBuf,
    pub new_version_root: PathBuf,
    pub new_manifest_path: PathBuf,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PreflightReport {
    pub previous_version: String,
    pub new_version: String,
    pub supervisor_schema_version: u32,
    pub gateway_migrations: usize,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum PackageErrorCode {
    PackageManifestInvalid,
    PackageVersionUnsupported,
    ProtocolMajorIncompatible,
    SupervisorSchemaTooNew,
    SupervisorSchemaTooOld,
    GatewaySchemaUnknown,
    GatewaySchemaTooNew,
}

impl PackageErrorCode {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::PackageManifestInvalid => "package_manifest_invalid",
            Self::PackageVersionUnsupported => "package_version_unsupported",
            Self::ProtocolMajorIncompatible => "protocol_major_incompatible",
            Self::SupervisorSchemaTooNew => "supervisor_schema_too_new",
            Self::SupervisorSchemaTooOld => "supervisor_schema_too_old",
            Self::GatewaySchemaUnknown => "gateway_schema_unknown",
            Self::GatewaySchemaTooNew => "gateway_schema_too_new",
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PackageError {
    pub code: PackageErrorCode,
    pub message: String,
    pub remediation: String,
}

impl PackageError {
    fn new(
        code: PackageErrorCode,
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

impl fmt::Display for PackageError {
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

impl std::error::Error for PackageError {}

pub fn preflight_upgrade(request: &UpgradeRequest) -> Result<PreflightReport, PackageError> {
    let manifest = read_new_manifest(request)?;
    validate_manifest_identity(request, &manifest)?;
    let previous = read_active_version(&request.install_root)?;
    validate_upgrade_versions(&previous, &manifest)?;

    let old_manifest_path = request
        .install_root
        .join(&previous.path)
        .join(INSTALL_MANIFEST_FILE);
    let old_manifest: InstallManifest = read_json(&old_manifest_path).map_err(|error| {
        PackageError::new(
            PackageErrorCode::PackageManifestInvalid,
            format!("The active suite manifest could not be read: {error:#}"),
            "Repair or reinstall the currently active GPT Remote Operations suite before upgrading.",
        )
    })?;
    if old_manifest.product_id != PRODUCT_ID || old_manifest.version != previous.version {
        return Err(PackageError::new(
            PackageErrorCode::PackageManifestInvalid,
            "The active suite manifest does not match active-version.json.",
            "Restore a consistent active suite or reinstall the matching version before upgrading.",
        ));
    }
    let old_supervisor = request
        .install_root
        .join(&previous.path)
        .join("gpt-remote-service-supervisor.exe");
    if !old_supervisor.is_file() {
        return Err(PackageError::new(
            PackageErrorCode::PackageManifestInvalid,
            format!(
                "The active Service Supervisor executable is missing: {}",
                old_supervisor.display()
            ),
            "Repair the active installation before upgrading.",
        ));
    }

    let supervisor_schema_version =
        validate_supervisor_schema(&request.data_root, manifest.supervisor_schema_version)?;
    let gateway_migrations =
        validate_gateway_schema(&request.data_root, &manifest.gateway_migrations)?;

    Ok(PreflightReport {
        previous_version: previous.version,
        new_version: manifest.version,
        supervisor_schema_version,
        gateway_migrations,
    })
}

fn read_new_manifest(request: &UpgradeRequest) -> Result<InstallManifest, PackageError> {
    let manifest = read_json(&request.new_manifest_path).map_err(|error| {
        PackageError::new(
            PackageErrorCode::PackageManifestInvalid,
            format!("The new suite manifest is invalid: {error:#}"),
            "Download or build the installer again and verify its SHA-256 before retrying.",
        )
    })?;
    if request
        .new_manifest_path
        .file_name()
        .and_then(|name| name.to_str())
        != Some(INSTALL_MANIFEST_FILE)
    {
        return Err(PackageError::new(
            PackageErrorCode::PackageManifestInvalid,
            "The upgrade request does not point to an install-manifest.json file.",
            "Use the installer-provided upgrade request without moving or editing package files.",
        ));
    }
    Ok(manifest)
}

fn validate_manifest_identity(
    request: &UpgradeRequest,
    manifest: &InstallManifest,
) -> Result<(), PackageError> {
    if manifest.schema_version != 1 || manifest.product_id != PRODUCT_ID {
        return Err(PackageError::new(
            PackageErrorCode::PackageManifestInvalid,
            "The package manifest has an unsupported schema or product identity.",
            "Use a GPT Remote Operations installer built for this product.",
        ));
    }
    let directory_version = request
        .new_version_root
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or_default();
    if directory_version != manifest.version {
        return Err(PackageError::new(
            PackageErrorCode::PackageManifestInvalid,
            format!(
                "Manifest version {} does not match version directory {}.",
                manifest.version, directory_version
            ),
            "Rebuild the package so the manifest and immutable directory agree.",
        ));
    }
    if manifest.protocol_major != SUPPORTED_PROTOCOL_MAJOR {
        return Err(PackageError::new(
            PackageErrorCode::ProtocolMajorIncompatible,
            format!(
                "Package protocol major {} is not supported by this installer helper (expected {}).",
                manifest.protocol_major, SUPPORTED_PROTOCOL_MAJOR
            ),
            "Install the matching newer suite or run a supported bridge version before upgrading.",
        ));
    }
    if manifest.node_version.trim().is_empty()
        || manifest.node_archive_sha256.len() != 64
        || !manifest
            .node_archive_sha256
            .bytes()
            .all(|byte| byte.is_ascii_hexdigit())
    {
        return Err(PackageError::new(
            PackageErrorCode::PackageManifestInvalid,
            "The package manifest has an invalid pinned Node identity.",
            "Rebuild the package with the pinned Node version and archive SHA-256.",
        ));
    }
    if manifest.gateway_migrations.iter().any(|migration| {
        migration.tag.trim().is_empty()
            || migration.sha256.len() != 64
            || !migration
                .sha256
                .bytes()
                .all(|byte| byte.is_ascii_hexdigit())
    }) {
        return Err(PackageError::new(
            PackageErrorCode::PackageManifestInvalid,
            "The package manifest has an invalid Gateway migration list.",
            "Rebuild the package and verify all Drizzle migration hashes.",
        ));
    }
    Ok(())
}

fn validate_upgrade_versions(
    previous: &ActiveVersion,
    manifest: &InstallManifest,
) -> Result<(), PackageError> {
    if previous.protocol_major != manifest.protocol_major {
        return Err(PackageError::new(
            PackageErrorCode::ProtocolMajorIncompatible,
            format!(
                "The active suite uses protocol major {} but the package uses {}.",
                previous.protocol_major, manifest.protocol_major
            ),
            "Install the matching newer suite or run a supported bridge version before upgrading.",
        ));
    }
    let previous_version = parse_version(&previous.version).ok_or_else(|| {
        PackageError::new(
            PackageErrorCode::PackageManifestInvalid,
            format!("The active suite version {} is invalid.", previous.version),
            "Repair the active installation with a versioned release before upgrading.",
        )
    })?;
    let new_version = parse_version(&manifest.version).ok_or_else(|| {
        PackageError::new(
            PackageErrorCode::PackageManifestInvalid,
            format!("The package version {} is invalid.", manifest.version),
            "Use a release installer with a numeric major.minor.patch version.",
        )
    })?;
    if new_version <= previous_version {
        return Err(PackageError::new(
            PackageErrorCode::PackageVersionUnsupported,
            format!(
                "Package version {} is not newer than active version {}.",
                manifest.version, previous.version
            ),
            "Install a newer matching suite; downgrades are refused because they can corrupt data.",
        ));
    }
    Ok(())
}

fn validate_supervisor_schema(data_root: &Path, new_schema: u32) -> Result<u32, PackageError> {
    let database = data_root.join("data").join("supervisor.db");
    if !database.exists() {
        return Err(PackageError::new(
            PackageErrorCode::SupervisorSchemaTooOld,
            format!(
                "The Supervisor database is missing at {}.",
                database.display()
            ),
            "Restore the documented pre-upgrade backup or reinstall the active suite before upgrading.",
        ));
    }
    let connection = open_read_only(&database).map_err(|error| {
        PackageError::new(
            PackageErrorCode::PackageManifestInvalid,
            format!("The Supervisor database could not be read: {error:#}"),
            "Close the legacy Gateway/Supervisor writer, restore a valid backup, and retry.",
        )
    })?;
    let user_version: u32 = connection
        .pragma_query_value(None, "user_version", |row| row.get(0))
        .map_err(|error| {
            PackageError::new(
                PackageErrorCode::PackageManifestInvalid,
                format!("The Supervisor database user_version could not be read: {error}"),
                "Restore the documented pre-upgrade backup and retry.",
            )
        })?;
    if user_version > new_schema {
        return Err(PackageError::new(
            PackageErrorCode::SupervisorSchemaTooNew,
            format!(
                "The Supervisor database schema {user_version} is newer than package schema {new_schema}."
            ),
            "Install the matching newer suite or restore the documented pre-upgrade backup.",
        ));
    }
    let versions = read_schema_migrations(&connection)?;
    if versions.is_empty() {
        return Err(PackageError::new(
            PackageErrorCode::SupervisorSchemaTooOld,
            "The Supervisor database has no applied migrations.",
            "Restore the documented pre-upgrade backup or reinstall the active suite before upgrading.",
        ));
    }
    if let Some(unknown) = versions
        .iter()
        .copied()
        .filter(|version| *version > new_schema)
        .max()
    {
        return Err(PackageError::new(
            PackageErrorCode::SupervisorSchemaTooNew,
            format!(
                "The Supervisor database uses migration {unknown}, which is newer than package schema {new_schema}."
            ),
            "Install the matching newer suite or restore the documented pre-upgrade backup.",
        ));
    }
    if let Some((index, _)) = versions
        .iter()
        .enumerate()
        .find(|(index, version)| u32::try_from(index + 1).ok() != Some(**version))
    {
        return Err(PackageError::new(
            PackageErrorCode::SupervisorSchemaTooOld,
            format!(
                "The Supervisor migration history is not an ordered prefix at migration {}.",
                index + 1
            ),
            "Restore the documented pre-upgrade backup or reinstall the active suite before upgrading.",
        ));
    }
    let highest_migration = versions.last().copied().unwrap_or_default();
    if user_version != highest_migration {
        return Err(PackageError::new(
            PackageErrorCode::SupervisorSchemaTooOld,
            format!(
                "The Supervisor database user_version {user_version} does not match its highest migration {highest_migration}."
            ),
            "Restore the documented pre-upgrade backup or reinstall the active suite before upgrading.",
        ));
    }
    Ok(user_version)
}

fn read_schema_migrations(connection: &Connection) -> Result<Vec<u32>, PackageError> {
    let mut statement = connection
        .prepare("SELECT version FROM schema_migrations ORDER BY version")
        .map_err(|error| {
            PackageError::new(
                PackageErrorCode::SupervisorSchemaTooOld,
                format!("The Supervisor schema_migrations table is unavailable: {error}"),
                "Restore the documented pre-upgrade backup or reinstall the active suite before upgrading.",
            )
        })?;
    let rows = statement
        .query_map([], |row| row.get::<_, i64>(0))
        .map_err(|error| {
            PackageError::new(
                PackageErrorCode::SupervisorSchemaTooOld,
                format!("The Supervisor schema_migrations table could not be queried: {error}"),
                "Restore the documented pre-upgrade backup and retry.",
            )
        })?;
    rows.collect::<rusqlite::Result<Vec<_>>>()
        .map_err(|error| {
            PackageError::new(
                PackageErrorCode::SupervisorSchemaTooOld,
                format!("The Supervisor migration rows are invalid: {error}"),
                "Restore the documented pre-upgrade backup and retry.",
            )
        })
        .and_then(|values| {
            values
                .into_iter()
                .map(|value| {
                    u32::try_from(value).map_err(|_| {
                        PackageError::new(
                            PackageErrorCode::SupervisorSchemaTooNew,
                            format!("The Supervisor database has invalid migration version {value}."),
                            "Install the matching newer suite or restore the documented pre-upgrade backup.",
                        )
                    })
                })
                .collect()
        })
}

fn validate_gateway_schema(
    data_root: &Path,
    packaged_migrations: &[GatewayMigration],
) -> Result<usize, PackageError> {
    let database = data_root.join("gateway-data").join("gpt-remote.db");
    if !database.exists() {
        return Ok(0);
    }
    let connection = open_read_only(&database).map_err(|error| {
        PackageError::new(
            PackageErrorCode::GatewaySchemaUnknown,
            format!("The Gateway database could not be read: {error:#}"),
            "Stop the legacy Gateway, verify the database with SQLite quick_check, and retry.",
        )
    })?;
    let seed = connection
        .query_row(
            "SELECT name FROM pragma_table_info('__drizzle_migrations') LIMIT 1",
            [],
            |row| row.get::<_, String>(0),
        )
        .optional()
        .map_err(|error| {
            PackageError::new(
                PackageErrorCode::GatewaySchemaUnknown,
                format!("The Gateway migration table could not be inspected: {error}"),
                "Restore a valid Gateway backup or migrate the legacy database explicitly.",
            )
        })?;
    if seed.is_none() {
        return Err(PackageError::new(
            PackageErrorCode::GatewaySchemaUnknown,
            "The Gateway database has no __drizzle_migrations table.",
            "Restore a valid Gateway backup or select a valid legacy Gateway data directory.",
        ));
    }
    let mut statement = connection
        .prepare("SELECT hash FROM __drizzle_migrations ORDER BY id")
        .map_err(|error| {
            PackageError::new(
                PackageErrorCode::GatewaySchemaUnknown,
                format!("The Gateway migration history could not be queried: {error}"),
                "Restore a valid Gateway backup and retry.",
            )
        })?;
    let hashes = statement
        .query_map([], |row| row.get::<_, String>(0))
        .map_err(|error| {
            PackageError::new(
                PackageErrorCode::GatewaySchemaUnknown,
                format!("The Gateway migration history could not be read: {error}"),
                "Restore a valid Gateway backup and retry.",
            )
        })?
        .collect::<rusqlite::Result<Vec<_>>>()
        .map_err(|error| {
            PackageError::new(
                PackageErrorCode::GatewaySchemaUnknown,
                format!("The Gateway migration history contains invalid hashes: {error}"),
                "Restore a valid Gateway backup and retry.",
            )
        })?;
    if hashes.len() > packaged_migrations.len() {
        return Err(PackageError::new(
            PackageErrorCode::GatewaySchemaTooNew,
            format!(
                "The Gateway database has {} migrations but the package supports {}.",
                hashes.len(),
                packaged_migrations.len()
            ),
            "Install the matching newer suite or restore the documented pre-upgrade backup.",
        ));
    }
    for (index, (actual, expected)) in hashes.iter().zip(packaged_migrations).enumerate() {
        if !actual.eq_ignore_ascii_case(&expected.sha256) {
            return Err(PackageError::new(
                PackageErrorCode::GatewaySchemaUnknown,
                format!(
                    "Gateway migration {} hash {} is not the packaged migration {}.",
                    index + 1,
                    actual,
                    expected.tag
                ),
                "Restore the documented backup or use the suite version that created this database.",
            ));
        }
    }
    Ok(hashes.len())
}

fn read_active_version(install_root: &Path) -> Result<ActiveVersion, PackageError> {
    read_json(&install_root.join(ACTIVE_VERSION_FILE)).map_err(|error| {
        PackageError::new(
            PackageErrorCode::PackageManifestInvalid,
            format!("The active suite pointer is invalid: {error:#}"),
            "Run the fixed recovery helper status command and repair or reinstall the active suite.",
        )
    })
}

fn read_json<T: for<'de> Deserialize<'de>>(path: &Path) -> Result<T> {
    let metadata =
        fs::metadata(path).with_context(|| format!("read metadata for {}", path.display()))?;
    if !metadata.is_file() || metadata.len() == 0 || metadata.len() > MAX_METADATA_BYTES {
        anyhow::bail!("{} must be a bounded regular JSON file", path.display());
    }
    let bytes = fs::read(path).with_context(|| format!("read {}", path.display()))?;
    serde_json::from_slice(&bytes).with_context(|| format!("parse {}", path.display()))
}

fn open_read_only(path: &Path) -> Result<Connection> {
    Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY)
        .with_context(|| format!("open {} read-only", path.display()))
}

fn parse_version(value: &str) -> Option<(u64, u64, u64)> {
    let mut parts = value.split('.');
    let major = parts.next()?.parse().ok()?;
    let minor = parts.next()?.parse().ok()?;
    let patch = parts.next()?.parse().ok()?;
    if parts.next().is_some() {
        return None;
    }
    Some((major, minor, patch))
}

trait OptionalRow<T> {
    fn optional(self) -> rusqlite::Result<Option<T>>;
}

impl<T> OptionalRow<T> for rusqlite::Result<T> {
    fn optional(self) -> rusqlite::Result<Option<T>> {
        match self {
            Ok(value) => Ok(Some(value)),
            Err(rusqlite::Error::QueryReturnedNoRows) => Ok(None),
            Err(error) => Err(error),
        }
    }
}

#[derive(Clone, Debug)]
pub struct UpgradeBackupRequest {
    pub install_root: PathBuf,
    pub data_root: PathBuf,
    pub backup_root: PathBuf,
    pub new_version: String,
    pub logon_trigger_enabled: bool,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct UpgradeBackupReport {
    pub path: PathBuf,
    pub previous_version: String,
    pub supervisor_database_sha256: Option<String>,
    pub gateway_database_sha256: Option<String>,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct BackupFileRecord {
    relative_path: String,
    sha256: String,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct UpgradeBackupManifest {
    schema_version: u32,
    previous_version: String,
    new_version: String,
    created_at: String,
    source_modified: bool,
    supervisor_database: Option<BackupFileRecord>,
    gateway_database: Option<BackupFileRecord>,
    host_agent_data_included: bool,
    logon_trigger_enabled: bool,
    desired_states: std::collections::BTreeMap<String, String>,
}

pub fn activate_installed_version(request: &UpgradeRequest) -> Result<ActiveVersion, PackageError> {
    preflight_upgrade(request)?;
    let manifest = read_new_manifest(request)?;
    validate_manifest_identity(request, &manifest)?;
    verify_installed_artifacts(request, &manifest)?;
    let install_root = fs::canonicalize(&request.install_root).map_err(|error| {
        PackageError::new(
            PackageErrorCode::PackageManifestInvalid,
            format!("The install root could not be resolved for activation: {error}"),
            "Repair the current-user installation before retrying the upgrade.",
        )
    })?;
    let version_root = fs::canonicalize(&request.new_version_root).map_err(|error| {
        PackageError::new(
            PackageErrorCode::PackageManifestInvalid,
            format!("The staged version directory could not be resolved: {error}"),
            "Rebuild and reinstall the package; the incomplete version directory was not activated.",
        )
    })?;
    if !version_root.starts_with(&install_root) {
        return Err(PackageError::new(
            PackageErrorCode::PackageManifestInvalid,
            "The staged suite payload is outside the install root.",
            "Rebuild the package so all version files remain under the install root.",
        ));
    }
    let relative = version_root
        .strip_prefix(&install_root)
        .map_err(|_| {
            PackageError::new(
                PackageErrorCode::PackageManifestInvalid,
                "The staged suite payload could not be made relative to the install root.",
                "Repair the installation layout and retry.",
            )
        })?
        .to_string_lossy()
        .replace('\\', "/");
    let active = ActiveVersion {
        version: manifest.version,
        path: relative,
        protocol_major: manifest.protocol_major,
    };
    write_active_version_atomic(&request.install_root, &active)?;
    Ok(active)
}

fn verify_installed_artifacts(
    request: &UpgradeRequest,
    manifest: &InstallManifest,
) -> Result<(), PackageError> {
    const REQUIRED: &[&str] = &[
        "gpt-remote-service-supervisor.exe",
        "gpt-remote-operations-recovery.exe",
        "gpt_remote_operations.exe",
        "node/node.exe",
        "gateway/dist/index.js",
    ];
    let version_root = fs::canonicalize(&request.new_version_root).map_err(|error| {
        PackageError::new(
            PackageErrorCode::PackageManifestInvalid,
            format!("The staged version directory is unavailable: {error}"),
            "Rebuild and reinstall the package; the incomplete version directory was not activated.",
        )
    })?;
    let mut seen = std::collections::HashSet::new();
    for artifact in &manifest.artifacts {
        let relative = Path::new(&artifact.path);
        if relative.as_os_str().is_empty()
            || relative.is_absolute()
            || relative
                .components()
                .any(|component| !matches!(component, Component::Normal(_)))
        {
            return Err(PackageError::new(
                PackageErrorCode::PackageManifestInvalid,
                format!("Package artifact path is unsafe: {}", artifact.path),
                "Rebuild the package with relative artifact paths and retry.",
            ));
        }
        if !seen.insert(artifact.path.replace('\\', "/")) {
            return Err(PackageError::new(
                PackageErrorCode::PackageManifestInvalid,
                format!("Package artifact path is duplicated: {}", artifact.path),
                "Rebuild the package manifest without duplicate artifacts.",
            ));
        }
        let path = version_root.join(relative);
        let canonical = fs::canonicalize(&path).map_err(|error| {
            PackageError::new(
                PackageErrorCode::PackageManifestInvalid,
                format!("Package artifact {} is missing: {error}", artifact.path),
                "Reinstall the package; the incomplete version directory was not activated.",
            )
        })?;
        if !canonical.starts_with(&version_root) || !canonical.is_file() {
            return Err(PackageError::new(
                PackageErrorCode::PackageManifestInvalid,
                format!(
                    "Package artifact {} escapes or is not a file.",
                    artifact.path
                ),
                "Rebuild the package so every artifact remains inside its immutable version directory.",
            ));
        }
        let metadata = fs::metadata(&canonical).map_err(|error| {
            PackageError::new(
                PackageErrorCode::PackageManifestInvalid,
                format!(
                    "Package artifact {} could not be inspected: {error}",
                    artifact.path
                ),
                "Verify available disk space and reinstall the package.",
            )
        })?;
        if metadata.len() != artifact.size {
            return Err(PackageError::new(
                PackageErrorCode::PackageManifestInvalid,
                format!(
                    "Package artifact {} has size {}, expected {}.",
                    artifact.path,
                    metadata.len(),
                    artifact.size
                ),
                "Rebuild the package and verify its manifest hashes before upgrading.",
            ));
        }
        let actual_hash = sha256_file(&canonical).map_err(|error| {
            PackageError::new(
                PackageErrorCode::PackageManifestInvalid,
                format!(
                    "Package artifact {} could not be hashed: {error:#}",
                    artifact.path
                ),
                "Verify file permissions and reinstall the package.",
            )
        })?;
        if !actual_hash.eq_ignore_ascii_case(&artifact.sha256) {
            return Err(PackageError::new(
                PackageErrorCode::PackageManifestInvalid,
                format!(
                    "Package artifact {} failed its SHA-256 check.",
                    artifact.path
                ),
                "Reinstall the package; tampered or incomplete files are never activated.",
            ));
        }
    }
    for required in REQUIRED {
        if !seen.contains(*required) {
            return Err(PackageError::new(
                PackageErrorCode::PackageManifestInvalid,
                format!("Package manifest omits required artifact {required}."),
                "Rebuild the package so the complete version-consistent suite is present.",
            ));
        }
    }
    Ok(())
}

fn write_active_version_atomic(
    install_root: &Path,
    active: &ActiveVersion,
) -> Result<(), PackageError> {
    let bytes = serde_json::to_vec_pretty(active).map_err(|error| {
        PackageError::new(
            PackageErrorCode::PackageManifestInvalid,
            format!("The active version pointer could not be serialized: {error}"),
            "Repair the installation and retry the upgrade.",
        )
    })?;
    write_atomic_bytes(&install_root.join(ACTIVE_VERSION_FILE), &bytes).map_err(|error| {
        PackageError::new(
            PackageErrorCode::PackageManifestInvalid,
            format!("The active version pointer could not be replaced atomically: {error:#}"),
            "Close other installation processes, restore the previous active pointer, and retry.",
        )
    })
}

pub fn create_upgrade_backup(
    request: &UpgradeBackupRequest,
) -> Result<UpgradeBackupReport, PackageError> {
    let previous = read_active_version(&request.install_root)?;
    let previous_semver = parse_version(&previous.version).ok_or_else(|| {
        PackageError::new(
            PackageErrorCode::PackageManifestInvalid,
            format!(
                "The active version {} is not a supported release version.",
                previous.version
            ),
            "Repair the active installation before upgrading.",
        )
    })?;
    let new_semver = parse_version(&request.new_version).ok_or_else(|| {
        PackageError::new(
            PackageErrorCode::PackageManifestInvalid,
            format!(
                "The package version {} is not a supported release version.",
                request.new_version
            ),
            "Use a versioned release installer.",
        )
    })?;
    if new_semver <= previous_semver {
        return Err(PackageError::new(
            PackageErrorCode::PackageVersionUnsupported,
            "The pre-upgrade backup was requested for a non-upgrade version.",
            "Install a newer matching suite; downgrades are refused.",
        ));
    }
    if !request.backup_root.is_absolute() {
        return Err(PackageError::new(
            PackageErrorCode::PackageManifestInvalid,
            "The upgrade backup root must be an absolute path.",
            "Choose a local backups directory under the Operations data root and retry.",
        ));
    }
    fs::create_dir_all(&request.backup_root).map_err(|error| {
        PackageError::new(
            PackageErrorCode::PackageManifestInvalid,
            format!("The upgrade backup root could not be prepared: {error}"),
            "Verify current-Owner write access and available disk space, then retry.",
        )
    })?;
    let backup_root = request.backup_root.clone();
    let directory_name = format!(
        "pre-upgrade-{}-to-{}-{}",
        sanitize_version_component(&previous.version),
        sanitize_version_component(&request.new_version),
        Utc::now().format("%Y%m%dT%H%M%S%3fZ")
    );
    let backup_path = backup_root.join(directory_name);
    fs::create_dir(&backup_path).map_err(|error| {
        PackageError::new(
            PackageErrorCode::PackageManifestInvalid,
            format!("The pre-upgrade backup directory could not be created: {error}"),
            "Close other installers, verify available disk space, and retry.",
        )
    })?;

    let result = (|| {
        let supervisor_source = request.data_root.join("data").join("supervisor.db");
        let supervisor_record = if supervisor_source.is_file() {
            let destination = backup_path.join("data").join("supervisor.db");
            backup_database(&supervisor_source, &destination)?;
            Some(BackupFileRecord {
                relative_path: "data/supervisor.db".to_string(),
                sha256: sha256_file(&destination).map_err(package_io_error)?,
            })
        } else {
            None
        };
        let gateway_source = request.data_root.join("gateway-data").join("gpt-remote.db");
        let gateway_record = if gateway_source.is_file() {
            let destination = backup_path.join("gateway-data").join("gpt-remote.db");
            backup_database(&gateway_source, &destination)?;
            Some(BackupFileRecord {
                relative_path: "gateway-data/gpt-remote.db".to_string(),
                sha256: sha256_file(&destination).map_err(package_io_error)?,
            })
        } else {
            None
        };
        let host_agent_source = request.data_root.join("host-agent-data");
        let host_agent_data_included = host_agent_source.is_dir();
        if host_agent_data_included {
            copy_tree(&host_agent_source, &backup_path.join("host-agent-data"))?;
        }
        let manifest = UpgradeBackupManifest {
            schema_version: 1,
            previous_version: previous.version.clone(),
            new_version: request.new_version.clone(),
            created_at: Utc::now().to_rfc3339_opts(SecondsFormat::Millis, true),
            source_modified: false,
            supervisor_database: supervisor_record.clone(),
            gateway_database: gateway_record.clone(),
            host_agent_data_included,
            logon_trigger_enabled: request.logon_trigger_enabled,
            desired_states: read_desired_states(&request.data_root)?,
        };
        let bytes = serde_json::to_vec_pretty(&manifest).map_err(|error| {
            PackageError::new(
                PackageErrorCode::PackageManifestInvalid,
                format!("The upgrade backup manifest could not be serialized: {error}"),
                "Rebuild the installer and retry.",
            )
        })?;
        write_atomic_bytes(&backup_path.join("backup-manifest.json"), &bytes)
            .map_err(package_io_error)?;
        Ok(UpgradeBackupReport {
            path: backup_path.clone(),
            previous_version: previous.version,
            supervisor_database_sha256: supervisor_record.map(|record| record.sha256),
            gateway_database_sha256: gateway_record.map(|record| record.sha256),
        })
    })();
    if result.is_err() {
        remove_directory_if_owned(&backup_path, &backup_root);
    }
    result
}

pub fn restore_upgrade_backup(backup_path: &Path, data_root: &Path) -> Result<(), PackageError> {
    let manifest_path = backup_path.join("backup-manifest.json");
    let manifest: UpgradeBackupManifest = read_json(&manifest_path).map_err(|error| {
        PackageError::new(
            PackageErrorCode::PackageManifestInvalid,
            format!("The pre-upgrade backup manifest is invalid: {error:#}"),
            "Do not start the new suite; locate the documented pre-upgrade backup and follow recovery status.",
        )
    })?;
    if manifest.schema_version != 1 || manifest.source_modified {
        return Err(PackageError::new(
            PackageErrorCode::PackageManifestInvalid,
            "The pre-upgrade backup manifest has an unsupported schema or invalid source marker.",
            "Restore the documented backup manually and do not delete either suite version.",
        ));
    }
    if let Some(record) = &manifest.supervisor_database {
        restore_database(
            &backup_path.join(&record.relative_path),
            &data_root.join("data").join("supervisor.db"),
            &record.sha256,
        )?;
    }
    if let Some(record) = &manifest.gateway_database {
        restore_database(
            &backup_path.join(&record.relative_path),
            &data_root.join("gateway-data").join("gpt-remote.db"),
            &record.sha256,
        )?;
    }
    if manifest.host_agent_data_included {
        let source = backup_path.join("host-agent-data");
        let target = data_root.join("host-agent-data");
        if target.exists() {
            let quarantine =
                backup_path.join(format!("post-failure-host-agent-data-{}", Uuid::new_v4()));
            fs::rename(&target, &quarantine).map_err(package_io_error)?;
        }
        copy_tree(&source, &target)?;
    }
    Ok(())
}

fn backup_database(source: &Path, destination: &Path) -> Result<(), PackageError> {
    if let Some(parent) = destination.parent() {
        fs::create_dir_all(parent).map_err(package_io_error)?;
    }
    let source = Connection::open_with_flags(source, OpenFlags::SQLITE_OPEN_READ_ONLY)
        .map_err(package_io_error)?;
    let mut destination_connection = Connection::open(destination).map_err(package_io_error)?;
    {
        let backup = Backup::new(&source, &mut destination_connection).map_err(package_io_error)?;
        backup
            .run_to_completion(100, Duration::from_millis(10), None)
            .map_err(package_io_error)?;
    }
    destination_connection
        .execute_batch("PRAGMA journal_mode = DELETE;")
        .map_err(package_io_error)?;
    Ok(())
}

fn restore_database(
    backup_source: &Path,
    destination: &Path,
    expected_hash: &str,
) -> Result<(), PackageError> {
    let actual_hash = sha256_file(backup_source).map_err(package_io_error)?;
    if !actual_hash.eq_ignore_ascii_case(expected_hash) {
        return Err(PackageError::new(
            PackageErrorCode::PackageManifestInvalid,
            format!(
                "The backup database {} failed its SHA-256 check.",
                backup_source.display()
            ),
            "Restore the documented backup manually; do not delete either version.",
        ));
    }
    if let Some(parent) = destination.parent() {
        fs::create_dir_all(parent).map_err(package_io_error)?;
    }
    let restored = destination.with_file_name(format!(".restore-{}.db", Uuid::new_v4()));
    backup_database(backup_source, &restored)?;
    remove_sqlite_sidecars(destination)?;
    replace_file_atomically(&restored, destination).map_err(package_io_error)?;
    Ok(())
}

fn remove_sqlite_sidecars(database: &Path) -> Result<(), PackageError> {
    for suffix in ["-wal", "-shm"] {
        let sidecar = PathBuf::from(format!("{}{}", database.display(), suffix));
        if sidecar.exists() {
            fs::remove_file(&sidecar).map_err(package_io_error)?;
        }
    }
    Ok(())
}

fn copy_tree(source: &Path, destination: &Path) -> Result<(), PackageError> {
    fs::create_dir_all(destination).map_err(package_io_error)?;
    for entry in fs::read_dir(source).map_err(package_io_error)? {
        let entry = entry.map_err(package_io_error)?;
        let source_path = entry.path();
        let destination_path = destination.join(entry.file_name());
        let file_type = entry.file_type().map_err(package_io_error)?;
        if file_type.is_dir() {
            copy_tree(&source_path, &destination_path)?;
        } else if file_type.is_file() {
            fs::copy(&source_path, &destination_path).map_err(package_io_error)?;
        } else {
            return Err(PackageError::new(
                PackageErrorCode::PackageManifestInvalid,
                format!(
                    "Unsupported file type in upgrade data: {}",
                    source_path.display()
                ),
                "Remove reparse points or unsupported files from the Operations data root and retry.",
            ));
        }
    }
    Ok(())
}

fn sha256_file(path: &Path) -> Result<String> {
    let mut file = File::open(path).with_context(|| format!("open {}", path.display()))?;
    let mut digest = Sha256::new();
    let mut buffer = [0u8; 64 * 1024];
    loop {
        let read = file.read(&mut buffer)?;
        if read == 0 {
            break;
        }
        digest.update(&buffer[..read]);
    }
    Ok(digest
        .finalize()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect())
}

pub fn write_atomic_bytes(path: &Path, bytes: &[u8]) -> Result<()> {
    let parent = path.parent().context("atomic target has no parent")?;
    fs::create_dir_all(parent)?;
    let temporary = parent.join(format!(
        ".{}.{}.tmp",
        path.file_name()
            .and_then(|name| name.to_str())
            .unwrap_or("metadata"),
        Uuid::new_v4()
    ));
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&temporary)?;
    file.write_all(bytes)?;
    file.sync_all()?;
    drop(file);
    replace_file_atomically(&temporary, path).inspect_err(|_| {
        let _ = fs::remove_file(&temporary);
    })?;
    Ok(())
}

#[cfg(windows)]
fn replace_file_atomically(source: &Path, destination: &Path) -> Result<()> {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::Storage::FileSystem::{
        MOVEFILE_REPLACE_EXISTING, MOVEFILE_WRITE_THROUGH, MoveFileExW,
    };
    let source: Vec<u16> = source.as_os_str().encode_wide().chain(Some(0)).collect();
    let destination: Vec<u16> = destination
        .as_os_str()
        .encode_wide()
        .chain(Some(0))
        .collect();
    let result = unsafe {
        MoveFileExW(
            source.as_ptr(),
            destination.as_ptr(),
            MOVEFILE_REPLACE_EXISTING | MOVEFILE_WRITE_THROUGH,
        )
    };
    if result == 0 {
        return Err(std::io::Error::last_os_error().into());
    }
    Ok(())
}

#[cfg(not(windows))]
fn replace_file_atomically(source: &Path, destination: &Path) -> Result<()> {
    fs::rename(source, destination)?;
    Ok(())
}

fn sanitize_version_component(value: &str) -> String {
    value
        .chars()
        .map(|character| {
            if character.is_ascii_alphanumeric() || matches!(character, '.' | '-' | '_') {
                character
            } else {
                '_'
            }
        })
        .collect()
}

fn package_io_error(error: impl std::fmt::Display) -> PackageError {
    PackageError::new(
        PackageErrorCode::PackageManifestInvalid,
        format!("Upgrade filesystem operation failed: {error}"),
        "Verify available disk space and current-Owner permissions, then retry; do not force-stop any process.",
    )
}

fn remove_directory_if_owned(path: &Path, owned_root: &Path) {
    let Ok(canonical_root) = fs::canonicalize(owned_root) else {
        return;
    };
    let Ok(canonical_path) = fs::canonicalize(path) else {
        return;
    };
    if canonical_path.starts_with(&canonical_root) && canonical_path != canonical_root {
        let _ = fs::remove_dir_all(canonical_path);
    }
}

pub fn read_active_version_state(install_root: &Path) -> Result<ActiveVersion, PackageError> {
    read_active_version(install_root)
}

pub fn select_active_version(
    install_root: &Path,
    active: &ActiveVersion,
) -> Result<(), PackageError> {
    if active.path.trim().is_empty()
        || Path::new(&active.path).is_absolute()
        || Path::new(&active.path)
            .components()
            .any(|component| !matches!(component, Component::Normal(_)))
        || active.protocol_major != SUPPORTED_PROTOCOL_MAJOR
    {
        return Err(PackageError::new(
            PackageErrorCode::PackageManifestInvalid,
            "The recovery active-version record is invalid.",
            "Restore the previous active-version.json from the pre-upgrade backup and retry.",
        ));
    }
    write_active_version_atomic(install_root, active)
}

pub fn backup_desired_states(
    backup_path: &Path,
) -> Result<std::collections::BTreeMap<String, String>, PackageError> {
    let manifest: UpgradeBackupManifest =
        read_json(&backup_path.join("backup-manifest.json")).map_err(package_io_error)?;
    Ok(manifest.desired_states)
}

pub fn verify_desired_states_preserved(
    backup_path: &Path,
    data_root: &Path,
) -> Result<(), PackageError> {
    let expected = backup_desired_states(backup_path)?;
    let actual = read_desired_states(data_root)?;
    if expected != actual {
        return Err(PackageError::new(
            PackageErrorCode::PackageManifestInvalid,
            "Desired State was not restored after activating the new suite.",
            "Roll back to the pre-upgrade backup and inspect the Supervisor database before retrying.",
        ));
    }
    Ok(())
}

pub fn delete_operations_data(
    data_root: &Path,
    install_root: &Path,
    confirmed: bool,
) -> Result<(), PackageError> {
    if !confirmed {
        return Err(PackageError::new(
            PackageErrorCode::PackageManifestInvalid,
            "Deleting local Operations data requires explicit confirmation.",
            "Leave the uninstall data option unchecked to preserve the data root.",
        ));
    }
    if !data_root.is_absolute() || !install_root.is_absolute() || data_root.parent().is_none() {
        return Err(PackageError::new(
            PackageErrorCode::PackageManifestInvalid,
            "The Operations data and install roots must be absolute non-root paths.",
            "Use the fixed per-user install and data paths; unrelated files were not removed.",
        ));
    }
    let data_root = fs::canonicalize(data_root).map_err(package_io_error)?;
    let install_root = fs::canonicalize(install_root).map_err(package_io_error)?;
    if data_root == install_root
        || data_root.starts_with(&install_root)
        || install_root.starts_with(&data_root)
        || data_root.file_name().and_then(|name| name.to_str()) != Some("GPT Remote Operations")
    {
        return Err(PackageError::new(
            PackageErrorCode::PackageManifestInvalid,
            "The explicit deletion target is not the fixed GPT Remote Operations data root.",
            "No files were deleted. Use the uninstaller's fixed data-choice page.",
        ));
    }
    fs::remove_dir_all(&data_root).map_err(package_io_error)
}

fn read_desired_states(
    data_root: &Path,
) -> Result<std::collections::BTreeMap<String, String>, PackageError> {
    let mut states = std::collections::BTreeMap::new();
    let database = data_root.join("data").join("supervisor.db");
    if !database.is_file() {
        return Ok(states);
    }
    let connection = Connection::open_with_flags(&database, OpenFlags::SQLITE_OPEN_READ_ONLY)
        .map_err(package_io_error)?;
    let table_exists: i64 = connection
        .query_row(
            "SELECT COUNT(*) FROM sqlite_master WHERE type = 'table' AND name = 'service_desired_state'",
            [],
            |row| row.get(0),
        )
        .map_err(package_io_error)?;
    if table_exists == 0 {
        return Ok(states);
    }
    let mut statement = connection
        .prepare("SELECT service_id, desired_state FROM service_desired_state ORDER BY service_id")
        .map_err(package_io_error)?;
    let rows = statement
        .query_map([], |row| {
            Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
        })
        .map_err(package_io_error)?;
    for row in rows {
        let (service, desired) = row.map_err(package_io_error)?;
        states.insert(service, desired);
    }
    Ok(states)
}

pub fn activate_fresh_version(request: &UpgradeRequest) -> Result<ActiveVersion, PackageError> {
    if request.install_root.join(ACTIVE_VERSION_FILE).exists() {
        return Err(PackageError::new(
            PackageErrorCode::PackageManifestInvalid,
            "A fresh activation was requested while an active suite is already selected.",
            "Run preflight-upgrade and activate-upgrade for an existing installation.",
        ));
    }
    let manifest = read_new_manifest(request)?;
    validate_manifest_identity(request, &manifest)?;
    verify_installed_artifacts(request, &manifest)?;
    let install_root = fs::canonicalize(&request.install_root).map_err(package_io_error)?;
    let version_root = fs::canonicalize(&request.new_version_root).map_err(package_io_error)?;
    if !version_root.starts_with(&install_root) {
        return Err(PackageError::new(
            PackageErrorCode::PackageManifestInvalid,
            "The fresh suite payload is outside the install root.",
            "Rebuild the package so all version files remain under the install root.",
        ));
    }
    let active = ActiveVersion {
        version: manifest.version,
        path: version_root
            .strip_prefix(&install_root)
            .map_err(package_io_error)?
            .to_string_lossy()
            .replace('\\', "/"),
        protocol_major: manifest.protocol_major,
    };
    write_active_version_atomic(&request.install_root, &active)?;
    Ok(active)
}

pub fn preflight_fresh_version(request: &UpgradeRequest) -> Result<InstallManifest, PackageError> {
    let manifest = read_new_manifest(request)?;
    validate_manifest_identity(request, &manifest)?;
    verify_installed_artifacts(request, &manifest)?;
    Ok(manifest)
}
