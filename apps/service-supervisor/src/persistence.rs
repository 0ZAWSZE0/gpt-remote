use std::fs;
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use anyhow::{Context, Result, bail};
use chrono::{SecondsFormat, TimeZone, Utc};
use rusqlite::{Connection, OptionalExtension, params};

use crate::operations_contract::{
    ConfigurationAttempt, ConfigurationAttemptStatus, ConfigurationRevision, DesiredState,
    FailureCategory, GatewayConfiguration, GlobalSettings, GlobalSettingsState,
    HostAgentConfiguration, ServiceConfigurationState, ServiceId,
};

pub trait JournalPort: Send + Sync {
    fn append(&self, record: &JournalRecord) -> Result<()>;
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum JournalKind {
    DesiredState,
    RecoveryAttempt,
    RecoveryExhausted,
    RecoveryReset,
    ConfigurationPending,
    ConfigurationApplyStarted,
    ConfigurationApplied,
    ConfigurationFailed,
    ConfigurationRollbackPrepared,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct JournalRecord {
    pub kind: JournalKind,
    pub service_id: ServiceId,
    pub desired_state: Option<DesiredState>,
    pub detail: Option<String>,
}

#[derive(Default)]
pub struct NoopJournal;

impl JournalPort for NoopJournal {
    fn append(&self, _record: &JournalRecord) -> Result<()> {
        Ok(())
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum ServiceConfiguration {
    Gateway(GatewayConfiguration),
    HostAgent(HostAgentConfiguration),
}

impl ServiceConfiguration {
    pub fn service_id(&self) -> ServiceId {
        match self {
            Self::Gateway(_) => ServiceId::Gateway,
            Self::HostAgent(_) => ServiceId::HostAgent,
        }
    }

    fn to_json(&self) -> Result<String> {
        match self {
            Self::Gateway(configuration) => serde_json::to_string(configuration),
            Self::HostAgent(configuration) => serde_json::to_string(configuration),
        }
        .context("serialize Service Configuration revision")
    }
}

const MIGRATIONS: &[(i64, &str)] = &[
    (
        1,
        "CREATE TABLE IF NOT EXISTS service_desired_state (
             service_id TEXT PRIMARY KEY,
             desired_state TEXT NOT NULL,
             updated_at_ms INTEGER NOT NULL
         );
         CREATE TABLE IF NOT EXISTS recovery_attempt (
             service_id TEXT NOT NULL,
             attempted_at_ms INTEGER NOT NULL,
             PRIMARY KEY (service_id, attempted_at_ms)
         );
         CREATE TABLE IF NOT EXISTS recovery_state (
             service_id TEXT PRIMARY KEY,
             healthy_since_ms INTEGER,
             exhausted INTEGER NOT NULL DEFAULT 0,
             updated_at_ms INTEGER NOT NULL
         );",
    ),
    (
        3,
        "CREATE TABLE IF NOT EXISTS service_configuration_revision (
             revision_id INTEGER PRIMARY KEY AUTOINCREMENT,
             service_id TEXT NOT NULL,
             configuration_json TEXT NOT NULL,
             created_at_ms INTEGER NOT NULL
         );
         CREATE INDEX IF NOT EXISTS service_configuration_revision_service
             ON service_configuration_revision(service_id, revision_id);
         CREATE TABLE IF NOT EXISTS service_configuration_pointer (
             service_id TEXT PRIMARY KEY,
             pending_revision_id INTEGER REFERENCES service_configuration_revision(revision_id),
             active_revision_id INTEGER REFERENCES service_configuration_revision(revision_id),
             applied_revision_id INTEGER REFERENCES service_configuration_revision(revision_id),
             lkg_revision_id INTEGER REFERENCES service_configuration_revision(revision_id),
             updated_at_ms INTEGER NOT NULL
         );
         CREATE TABLE IF NOT EXISTS configuration_attempt (
             id TEXT PRIMARY KEY,
             service_id TEXT NOT NULL,
             revision_id INTEGER NOT NULL REFERENCES service_configuration_revision(revision_id),
             previous_active_revision_id INTEGER REFERENCES service_configuration_revision(revision_id),
             status TEXT NOT NULL,
             failure_category TEXT,
             message TEXT NOT NULL,
             started_at_ms INTEGER NOT NULL,
             finished_at_ms INTEGER
         );
         CREATE INDEX IF NOT EXISTS configuration_attempt_service_started
             ON configuration_attempt(service_id, started_at_ms DESC);
         CREATE TABLE IF NOT EXISTS app_settings (
             id INTEGER PRIMARY KEY CHECK (id = 1),
             revision INTEGER NOT NULL CHECK (revision >= 1),
             health_interval_seconds INTEGER NOT NULL
                 CHECK (health_interval_seconds BETWEEN 5 AND 60),
             log_retention_days INTEGER NOT NULL
                 CHECK (log_retention_days BETWEEN 1 AND 7),
             lan_address TEXT,
             supervisor_login_start INTEGER NOT NULL
                 CHECK (supervisor_login_start IN (0, 1)),
             updated_at_ms INTEGER NOT NULL
         );",
    ),
];

#[derive(Clone)]
pub struct StateStore {
    inner: Arc<Mutex<Connection>>,
    journal: Arc<dyn JournalPort>,
}

impl std::fmt::Debug for StateStore {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.debug_struct("StateStore").finish_non_exhaustive()
    }
}

impl StateStore {
    pub fn open(directory: impl AsRef<Path>) -> Result<Self> {
        Self::open_with_journal(directory, Arc::new(NoopJournal))
    }

    pub fn open_with_journal(
        directory: impl AsRef<Path>,
        journal: Arc<dyn JournalPort>,
    ) -> Result<Self> {
        let directory = directory.as_ref();
        fs::create_dir_all(directory).with_context(|| {
            format!("create operations state directory {}", directory.display())
        })?;
        let connection = Connection::open(directory.join("supervisor.db")).with_context(|| {
            format!("open operations state database in {}", directory.display())
        })?;
        Self::from_connection(connection, journal)
    }

    pub fn open_in_memory() -> Result<Self> {
        Self::from_connection(Connection::open_in_memory()?, Arc::new(NoopJournal))
    }

    fn from_connection(mut connection: Connection, journal: Arc<dyn JournalPort>) -> Result<Self> {
        connection.execute_batch(
            "PRAGMA foreign_keys = ON;
             PRAGMA busy_timeout = 5000;
             PRAGMA journal_mode = WAL;
             CREATE TABLE IF NOT EXISTS schema_migrations (
                 version INTEGER PRIMARY KEY,
                 applied_at_ms INTEGER NOT NULL
             );",
        )?;
        for (version, sql) in MIGRATIONS {
            let applied = connection.query_row(
                "SELECT EXISTS(SELECT 1 FROM schema_migrations WHERE version = ?1)",
                params![version],
                |row| row.get::<_, i64>(0),
            )? != 0;
            if applied {
                continue;
            }
            let transaction = connection.transaction()?;
            transaction.execute_batch(sql)?;
            transaction.execute(
                "INSERT INTO schema_migrations(version, applied_at_ms) VALUES (?1, ?2)",
                params![version, i64::try_from(now_ms()).unwrap_or(i64::MAX)],
            )?;
            transaction.commit()?;
        }
        Ok(Self {
            inner: Arc::new(Mutex::new(connection)),
            journal,
        })
    }

    pub fn desired(&self, service_id: ServiceId) -> Result<DesiredState> {
        let value = self
            .inner
            .lock()
            .expect("state store poisoned")
            .query_row(
                "SELECT desired_state FROM service_desired_state WHERE service_id = ?1",
                params![service_key(service_id)],
                |row| row.get::<_, String>(0),
            )
            .optional()?;
        Ok(value
            .as_deref()
            .map(parse_desired_state)
            .transpose()?
            .unwrap_or_else(|| default_desired(service_id)))
    }

    pub fn set_desired(&self, service_id: ServiceId, desired_state: DesiredState) -> Result<()> {
        self.inner.lock().expect("state store poisoned").execute(
            "INSERT INTO service_desired_state(service_id, desired_state, updated_at_ms)
                 VALUES (?1, ?2, ?3)
                 ON CONFLICT(service_id) DO UPDATE SET
                   desired_state = excluded.desired_state,
                   updated_at_ms = excluded.updated_at_ms",
            params![
                service_key(service_id),
                desired_state_key(desired_state),
                i64::try_from(now_ms()).unwrap_or(i64::MAX)
            ],
        )?;
        self.journal.append(&JournalRecord {
            kind: JournalKind::DesiredState,
            service_id,
            desired_state: Some(desired_state),
            detail: None,
        })
    }

    pub fn record_recovery_attempt(
        &self,
        service_id: ServiceId,
        attempted_at_ms: u64,
    ) -> Result<()> {
        self.inner.lock().expect("state store poisoned").execute(
            "INSERT OR REPLACE INTO recovery_attempt(service_id, attempted_at_ms)
                 VALUES (?1, ?2)",
            params![
                service_key(service_id),
                i64::try_from(attempted_at_ms).unwrap_or(i64::MAX)
            ],
        )?;
        self.journal.append(&JournalRecord {
            kind: JournalKind::RecoveryAttempt,
            service_id,
            desired_state: None,
            detail: Some(attempted_at_ms.to_string()),
        })
    }

    pub fn recovery_attempts(&self, service_id: ServiceId) -> Result<Vec<u64>> {
        let connection = self.inner.lock().expect("state store poisoned");
        let mut statement = connection.prepare(
            "SELECT attempted_at_ms FROM recovery_attempt
             WHERE service_id = ?1 ORDER BY attempted_at_ms ASC",
        )?;
        let rows =
            statement.query_map(params![service_key(service_id)], |row| row.get::<_, i64>(0))?;
        let mut attempts = Vec::new();
        for row in rows {
            attempts.push(u64::try_from(row?).unwrap_or(0));
        }
        Ok(attempts)
    }

    pub fn mark_recovery_exhausted(&self, service_id: ServiceId) -> Result<()> {
        self.inner.lock().expect("state store poisoned").execute(
            "INSERT INTO recovery_state(service_id, exhausted, updated_at_ms)
                 VALUES (?1, 1, ?2)
                 ON CONFLICT(service_id) DO UPDATE SET
                   exhausted = 1,
                   updated_at_ms = excluded.updated_at_ms",
            params![
                service_key(service_id),
                i64::try_from(now_ms()).unwrap_or(i64::MAX)
            ],
        )?;
        self.journal.append(&JournalRecord {
            kind: JournalKind::RecoveryExhausted,
            service_id,
            desired_state: None,
            detail: None,
        })
    }

    pub fn recovery_exhausted(&self, service_id: ServiceId) -> Result<bool> {
        let exhausted = self
            .inner
            .lock()
            .expect("state store poisoned")
            .query_row(
                "SELECT exhausted FROM recovery_state WHERE service_id = ?1",
                params![service_key(service_id)],
                |row| row.get::<_, i64>(0),
            )
            .optional()?;
        Ok(exhausted.unwrap_or(0) != 0)
    }

    pub fn mark_healthy(&self, service_id: ServiceId, healthy_since_ms: u64) -> Result<()> {
        self.inner.lock().expect("state store poisoned").execute(
            "INSERT INTO recovery_state(service_id, healthy_since_ms, exhausted, updated_at_ms)
                 VALUES (?1, ?2, 0, ?3)
                 ON CONFLICT(service_id) DO UPDATE SET
                   healthy_since_ms = excluded.healthy_since_ms,
                   updated_at_ms = excluded.updated_at_ms",
            params![
                service_key(service_id),
                i64::try_from(healthy_since_ms).unwrap_or(i64::MAX),
                i64::try_from(now_ms()).unwrap_or(i64::MAX)
            ],
        )?;
        Ok(())
    }

    pub fn reset_recovery_after_stable_health(
        &self,
        service_id: ServiceId,
        now_ms: u64,
    ) -> Result<bool> {
        self.reset_recovery_after_stable_health_for(
            service_id,
            now_ms,
            Duration::from_secs(10 * 60),
        )
    }

    pub fn reset_recovery_after_stable_health_for(
        &self,
        service_id: ServiceId,
        now_ms: u64,
        reset_after: Duration,
    ) -> Result<bool> {
        let healthy_since = self
            .inner
            .lock()
            .expect("state store poisoned")
            .query_row(
                "SELECT healthy_since_ms FROM recovery_state WHERE service_id = ?1",
                params![service_key(service_id)],
                |row| row.get::<_, Option<i64>>(0),
            )
            .optional()?
            .flatten()
            .and_then(|value| u64::try_from(value).ok());
        let Some(healthy_since) = healthy_since else {
            return Ok(false);
        };
        let reset_ms = reset_after.as_millis().min(u64::MAX as u128) as u64;
        if now_ms.saturating_sub(healthy_since) < reset_ms {
            return Ok(false);
        }
        let mut connection = self.inner.lock().expect("state store poisoned");
        let transaction = connection.transaction()?;
        transaction.execute(
            "DELETE FROM recovery_attempt WHERE service_id = ?1",
            params![service_key(service_id)],
        )?;
        transaction.execute(
            "UPDATE recovery_state SET exhausted = 0, healthy_since_ms = NULL, updated_at_ms = ?2
             WHERE service_id = ?1",
            params![
                service_key(service_id),
                i64::try_from(now_ms).unwrap_or(i64::MAX)
            ],
        )?;
        transaction.commit()?;
        drop(connection);
        self.journal.append(&JournalRecord {
            kind: JournalKind::RecoveryReset,
            service_id,
            desired_state: None,
            detail: None,
        })?;
        Ok(true)
    }

    pub fn bootstrap_configuration(
        &self,
        gateway: GatewayConfiguration,
        host_agent: HostAgentConfiguration,
        settings: GlobalSettings,
    ) -> Result<()> {
        let mut connection = self.inner.lock().expect("state store poisoned");
        let transaction = connection.transaction()?;
        let now = now_ms();
        for configuration in [
            ServiceConfiguration::Gateway(gateway),
            ServiceConfiguration::HostAgent(host_agent),
        ] {
            let service_id = configuration.service_id();
            let exists = transaction.query_row(
                "SELECT EXISTS(SELECT 1 FROM service_configuration_pointer WHERE service_id = ?1)",
                params![service_key(service_id)],
                |row| row.get::<_, i64>(0),
            )? != 0;
            if exists {
                continue;
            }
            transaction.execute(
                "INSERT INTO service_configuration_revision(service_id, configuration_json, created_at_ms)
                 VALUES (?1, ?2, ?3)",
                params![
                    service_key(service_id),
                    configuration.to_json()?,
                    i64::try_from(now).unwrap_or(i64::MAX)
                ],
            )?;
            let revision_id = transaction.last_insert_rowid();
            transaction.execute(
                "INSERT INTO service_configuration_pointer(
                    service_id, pending_revision_id, active_revision_id,
                    applied_revision_id, lkg_revision_id, updated_at_ms
                 ) VALUES (?1, NULL, ?2, ?2, ?2, ?3)",
                params![
                    service_key(service_id),
                    revision_id,
                    i64::try_from(now).unwrap_or(i64::MAX)
                ],
            )?;
        }
        transaction.execute(
            "INSERT INTO app_settings(
                id, revision, health_interval_seconds, log_retention_days,
                lan_address, supervisor_login_start, updated_at_ms
             ) VALUES (1, 1, ?1, ?2, ?3, ?4, ?5)
             ON CONFLICT(id) DO NOTHING",
            params![
                i64::from(settings.health_interval_seconds),
                i64::from(settings.log_retention_days),
                settings.lan_address,
                i64::from(settings.supervisor_login_start),
                i64::try_from(now).unwrap_or(i64::MAX),
            ],
        )?;
        transaction.commit()?;
        Ok(())
    }

    pub fn configuration(
        &self,
        service_id: ServiceId,
        service_running: bool,
    ) -> Result<ServiceConfigurationState> {
        if service_id == ServiceId::CodexAppServer {
            bail!("Codex app-server has no independent Service Configuration");
        }
        let connection = self.inner.lock().expect("state store poisoned");
        configuration_from_connection(&connection, service_id, service_running)
    }

    pub fn active_configuration(
        &self,
        service_id: ServiceId,
    ) -> Result<Option<ConfigurationRevision>> {
        let connection = self.inner.lock().expect("state store poisoned");
        let active_revision_id = connection
            .query_row(
                "SELECT active_revision_id FROM service_configuration_pointer WHERE service_id = ?1",
                params![service_key(service_id)],
                |row| row.get::<_, Option<i64>>(0),
            )
            .optional()?
            .flatten();
        revision_from_connection(&connection, service_id, active_revision_id)
    }

    pub fn save_pending_configuration(
        &self,
        configuration: ServiceConfiguration,
        service_running: bool,
    ) -> Result<ServiceConfigurationState> {
        let service_id = configuration.service_id();
        let mut connection = self.inner.lock().expect("state store poisoned");
        let transaction = connection.transaction()?;
        let now = now_ms();
        transaction.execute(
            "INSERT INTO service_configuration_revision(service_id, configuration_json, created_at_ms)
             VALUES (?1, ?2, ?3)",
            params![
                service_key(service_id),
                configuration.to_json()?,
                i64::try_from(now).unwrap_or(i64::MAX)
            ],
        )?;
        let revision_id = transaction.last_insert_rowid();
        let changed = transaction.execute(
            "UPDATE service_configuration_pointer
             SET pending_revision_id = ?2, updated_at_ms = ?3
             WHERE service_id = ?1",
            params![
                service_key(service_id),
                revision_id,
                i64::try_from(now).unwrap_or(i64::MAX)
            ],
        )?;
        if changed != 1 {
            bail!("Service Configuration has not been bootstrapped");
        }
        transaction.commit()?;
        drop(connection);
        self.journal.append(&JournalRecord {
            kind: JournalKind::ConfigurationPending,
            service_id,
            desired_state: None,
            detail: Some(format!(
                "revision {revision_id} saved as Pending Configuration"
            )),
        })?;
        self.configuration(service_id, service_running)
    }

    pub fn begin_configuration_attempt(
        &self,
        service_id: ServiceId,
        attempt_id: &str,
        revision_id: u64,
    ) -> Result<ConfigurationAttempt> {
        let mut connection = self.inner.lock().expect("state store poisoned");
        let transaction = connection.transaction()?;
        let previous_active_revision_id = transaction
            .query_row(
                "SELECT active_revision_id FROM service_configuration_pointer WHERE service_id = ?1",
                params![service_key(service_id)],
                |row| row.get::<_, Option<i64>>(0),
            )
            .optional()?
            .flatten();
        let revision_exists = transaction.query_row(
            "SELECT EXISTS(
                SELECT 1 FROM service_configuration_revision
                WHERE revision_id = ?1 AND service_id = ?2
             )",
            params![
                i64::try_from(revision_id).unwrap_or(i64::MAX),
                service_key(service_id)
            ],
            |row| row.get::<_, i64>(0),
        )? != 0;
        if !revision_exists {
            bail!("configuration revision does not belong to the requested service");
        }
        let now = now_ms();
        transaction.execute(
            "INSERT INTO configuration_attempt(
                id, service_id, revision_id, previous_active_revision_id,
                status, failure_category, message, started_at_ms, finished_at_ms
             ) VALUES (?1, ?2, ?3, ?4, 'awaiting-health', NULL, ?5, ?6, NULL)",
            params![
                attempt_id,
                service_key(service_id),
                i64::try_from(revision_id).unwrap_or(i64::MAX),
                previous_active_revision_id,
                "The complete configuration revision was handed to a new process generation.",
                i64::try_from(now).unwrap_or(i64::MAX),
            ],
        )?;
        transaction.execute(
            "UPDATE service_configuration_pointer
             SET active_revision_id = ?2, updated_at_ms = ?3
             WHERE service_id = ?1",
            params![
                service_key(service_id),
                i64::try_from(revision_id).unwrap_or(i64::MAX),
                i64::try_from(now).unwrap_or(i64::MAX)
            ],
        )?;
        transaction.commit()?;
        drop(connection);
        self.journal.append(&JournalRecord {
            kind: JournalKind::ConfigurationApplyStarted,
            service_id,
            desired_state: None,
            detail: Some(format!(
                "attempt {attempt_id} started for revision {revision_id}"
            )),
        })?;
        self.configuration_attempt(attempt_id)?
            .context("configuration attempt disappeared after creation")
    }

    pub fn mark_configuration_attempt_succeeded(&self, attempt_id: &str) -> Result<()> {
        let mut connection = self.inner.lock().expect("state store poisoned");
        let transaction = connection.transaction()?;
        let attempt = attempt_from_connection_by_id(&transaction, attempt_id)?
            .context("configuration attempt does not exist")?;
        if attempt.status == ConfigurationAttemptStatus::Succeeded {
            return Ok(());
        }
        if attempt.status != ConfigurationAttemptStatus::AwaitingHealth {
            bail!("only an awaiting-health configuration attempt can succeed");
        }
        let attempt_service_key = transaction.query_row(
            "SELECT service_id FROM configuration_attempt WHERE id = ?1",
            params![attempt_id],
            |row| row.get::<_, String>(0),
        )?;
        let attempt_service_id = parse_service_key(&attempt_service_key)?;
        let now = now_ms();
        transaction.execute(
            "UPDATE configuration_attempt
             SET status = 'succeeded', message = ?2, finished_at_ms = ?3
             WHERE id = ?1",
            params![
                attempt_id,
                "The replacement generation reached the healthy threshold.",
                i64::try_from(now).unwrap_or(i64::MAX)
            ],
        )?;
        let revision_id = i64::try_from(attempt.revision_id).unwrap_or(i64::MAX);
        transaction.execute(
            "UPDATE service_configuration_pointer SET
                pending_revision_id = CASE
                    WHEN pending_revision_id = ?2 THEN NULL
                    ELSE pending_revision_id
                END,
                active_revision_id = ?2,
                applied_revision_id = ?2,
                lkg_revision_id = ?2,
                updated_at_ms = ?3
             WHERE service_id = ?1",
            params![
                service_key(attempt_service_id),
                revision_id,
                i64::try_from(now).unwrap_or(i64::MAX)
            ],
        )?;
        transaction.commit()?;
        self.journal.append(&JournalRecord {
            kind: JournalKind::ConfigurationApplied,
            service_id: attempt_service_id,
            desired_state: None,
            detail: Some(format!(
                "attempt {attempt_id} promoted revision {} to Applied and Last Known Good",
                attempt.revision_id
            )),
        })
    }

    pub fn mark_configuration_attempt_failed(
        &self,
        attempt_id: &str,
        failure_category: Option<FailureCategory>,
        message: &str,
        restore_previous_active: bool,
    ) -> Result<()> {
        let mut connection = self.inner.lock().expect("state store poisoned");
        let transaction = connection.transaction()?;
        let attempt = attempt_from_connection_by_id(&transaction, attempt_id)?
            .context("configuration attempt does not exist")?;
        if attempt.status == ConfigurationAttemptStatus::Failed {
            return Ok(());
        }
        if attempt.status != ConfigurationAttemptStatus::AwaitingHealth {
            bail!("only an awaiting-health configuration attempt can fail");
        }
        let (attempt_service_key, previous_active_revision_id) = transaction.query_row(
            "SELECT service_id, previous_active_revision_id FROM configuration_attempt WHERE id = ?1",
            params![attempt_id],
            |row| Ok((row.get::<_, String>(0)?, row.get::<_, Option<i64>>(1)?)),
        )?;
        let attempt_service_id = parse_service_key(&attempt_service_key)?;
        let now = now_ms();
        transaction.execute(
            "UPDATE configuration_attempt
             SET status = 'failed', failure_category = ?2, message = ?3, finished_at_ms = ?4
             WHERE id = ?1",
            params![
                attempt_id,
                failure_category.map(failure_category_key),
                message,
                i64::try_from(now).unwrap_or(i64::MAX)
            ],
        )?;
        if restore_previous_active {
            transaction.execute(
                "UPDATE service_configuration_pointer
                 SET active_revision_id = ?2, updated_at_ms = ?3
                 WHERE service_id = ?1",
                params![
                    service_key(attempt_service_id),
                    previous_active_revision_id,
                    i64::try_from(now).unwrap_or(i64::MAX)
                ],
            )?;
        }
        transaction.commit()?;
        self.journal.append(&JournalRecord {
            kind: JournalKind::ConfigurationFailed,
            service_id: attempt_service_id,
            desired_state: None,
            detail: Some(format!(
                "attempt {attempt_id} failed for revision {}: {message}",
                attempt.revision_id
            )),
        })
    }

    pub fn mark_interrupted_configuration_attempts(&self) -> Result<usize> {
        let mut connection = self.inner.lock().expect("state store poisoned");
        let transaction = connection.transaction()?;
        let now = now_ms();
        let mut statement = transaction.prepare(
            "SELECT id, service_id FROM configuration_attempt
             WHERE status = 'awaiting-health'",
        )?;
        let rows = statement.query_map([], |row| {
            Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
        })?;
        let mut interrupted = Vec::new();
        for row in rows {
            let (id, service_id) = row?;
            interrupted.push((id, parse_service_key(&service_id)?));
        }
        drop(statement);
        for (id, _) in &interrupted {
            transaction.execute(
                "UPDATE configuration_attempt
                 SET status = 'interrupted',
                     message = 'The Service Supervisor restarted before this configuration attempt finished.',
                     finished_at_ms = ?2
                 WHERE id = ?1",
                params![id, i64::try_from(now).unwrap_or(i64::MAX)],
            )?;
        }
        transaction.commit()?;
        drop(connection);
        for (attempt_id, service_id) in &interrupted {
            self.journal.append(&JournalRecord {
                kind: JournalKind::ConfigurationFailed,
                service_id: *service_id,
                desired_state: None,
                detail: Some(format!("attempt {attempt_id} was interrupted")),
            })?;
        }
        Ok(interrupted.len())
    }

    pub fn set_pending_to_last_known_good(
        &self,
        service_id: ServiceId,
    ) -> Result<ConfigurationRevision> {
        let mut connection = self.inner.lock().expect("state store poisoned");
        let transaction = connection.transaction()?;
        let pointers = pointers_from_connection(&transaction, service_id)?;
        let Some(lkg_revision_id) = pointers.lkg_revision_id else {
            bail!("Last Known Good Configuration is unavailable");
        };
        if pointers.active_revision_id == Some(lkg_revision_id) {
            bail!("the active configuration already equals Last Known Good");
        }
        transaction.execute(
            "UPDATE service_configuration_pointer
             SET pending_revision_id = ?2, updated_at_ms = ?3
             WHERE service_id = ?1",
            params![
                service_key(service_id),
                lkg_revision_id,
                i64::try_from(now_ms()).unwrap_or(i64::MAX)
            ],
        )?;
        let revision = revision_from_connection(&transaction, service_id, Some(lkg_revision_id))?
            .context("Last Known Good Configuration revision is missing")?;
        transaction.commit()?;
        self.journal.append(&JournalRecord {
            kind: JournalKind::ConfigurationRollbackPrepared,
            service_id,
            desired_state: None,
            detail: Some(format!(
                "revision {} selected for explicit rollback",
                revision.revision_id
            )),
        })?;
        Ok(revision)
    }

    pub fn global_settings(&self) -> Result<GlobalSettingsState> {
        let connection = self.inner.lock().expect("state store poisoned");
        global_settings_from_connection(&connection)
    }

    pub fn save_global_settings(&self, settings: GlobalSettings) -> Result<GlobalSettingsState> {
        let mut connection = self.inner.lock().expect("state store poisoned");
        let transaction = connection.transaction()?;
        let now = now_ms();
        transaction.execute(
            "INSERT INTO app_settings(
                id, revision, health_interval_seconds, log_retention_days,
                lan_address, supervisor_login_start, updated_at_ms
             ) VALUES (1, 1, ?1, ?2, ?3, ?4, ?5)
             ON CONFLICT(id) DO UPDATE SET
                revision = app_settings.revision + 1,
                health_interval_seconds = excluded.health_interval_seconds,
                log_retention_days = excluded.log_retention_days,
                lan_address = excluded.lan_address,
                supervisor_login_start = excluded.supervisor_login_start,
                updated_at_ms = excluded.updated_at_ms",
            params![
                i64::from(settings.health_interval_seconds),
                i64::from(settings.log_retention_days),
                settings.lan_address,
                i64::from(settings.supervisor_login_start),
                i64::try_from(now).unwrap_or(i64::MAX)
            ],
        )?;
        let state = global_settings_from_connection(&transaction)?;
        transaction.commit()?;
        Ok(state)
    }

    fn configuration_attempt(&self, attempt_id: &str) -> Result<Option<ConfigurationAttempt>> {
        let connection = self.inner.lock().expect("state store poisoned");
        attempt_from_connection_by_id(&connection, attempt_id)
    }
}

#[derive(Debug)]
struct ConfigurationPointers {
    pending_revision_id: Option<i64>,
    active_revision_id: Option<i64>,
    applied_revision_id: Option<i64>,
    lkg_revision_id: Option<i64>,
}

fn configuration_from_connection(
    connection: &Connection,
    service_id: ServiceId,
    service_running: bool,
) -> Result<ServiceConfigurationState> {
    let pointers = pointers_from_connection(connection, service_id)?;
    let pending = revision_from_connection(connection, service_id, pointers.pending_revision_id)?;
    let active = revision_from_connection(connection, service_id, pointers.active_revision_id)?;
    let applied = revision_from_connection(connection, service_id, pointers.applied_revision_id)?;
    let last_known_good =
        revision_from_connection(connection, service_id, pointers.lkg_revision_id)?;
    let restart_required = service_running
        && pointers.pending_revision_id.is_some()
        && pointers.pending_revision_id != pointers.active_revision_id;
    let rollback_available = pointers.lkg_revision_id.is_some()
        && pointers.lkg_revision_id != pointers.active_revision_id;
    let failed_attempt = latest_attempt_from_connection(connection, service_id)?;
    Ok(ServiceConfigurationState {
        service_id,
        pending,
        active,
        applied,
        last_known_good,
        restart_required,
        rollback_available,
        failed_attempt,
    })
}

fn pointers_from_connection(
    connection: &Connection,
    service_id: ServiceId,
) -> Result<ConfigurationPointers> {
    connection
        .query_row(
            "SELECT pending_revision_id, active_revision_id, applied_revision_id, lkg_revision_id
             FROM service_configuration_pointer WHERE service_id = ?1",
            params![service_key(service_id)],
            |row| {
                Ok(ConfigurationPointers {
                    pending_revision_id: row.get(0)?,
                    active_revision_id: row.get(1)?,
                    applied_revision_id: row.get(2)?,
                    lkg_revision_id: row.get(3)?,
                })
            },
        )
        .optional()?
        .context("Service Configuration has not been bootstrapped")
}

fn revision_from_connection(
    connection: &Connection,
    service_id: ServiceId,
    revision_id: Option<i64>,
) -> Result<Option<ConfigurationRevision>> {
    let Some(revision_id) = revision_id else {
        return Ok(None);
    };
    let row = connection
        .query_row(
            "SELECT service_id, revision_id, configuration_json, created_at_ms
             FROM service_configuration_revision WHERE revision_id = ?1",
            params![revision_id],
            |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, i64>(1)?,
                    row.get::<_, String>(2)?,
                    row.get::<_, i64>(3)?,
                ))
            },
        )
        .optional()?
        .context("configuration revision pointer references a missing revision")?;
    if row.0 != service_key(service_id) {
        bail!("configuration revision pointer belongs to a different service");
    }
    Ok(Some(configuration_revision_from_row(
        service_id, row.1, &row.2, row.3,
    )?))
}

fn configuration_revision_from_row(
    service_id: ServiceId,
    revision_id: i64,
    configuration_json: &str,
    created_at_ms: i64,
) -> Result<ConfigurationRevision> {
    let revision_id = u64::try_from(revision_id).context("invalid configuration revision ID")?;
    let (gateway, host_agent) = match service_id {
        ServiceId::Gateway => (
            Some(
                serde_json::from_str::<GatewayConfiguration>(configuration_json)
                    .context("parse Gateway Configuration revision")?,
            ),
            None,
        ),
        ServiceId::HostAgent => (
            None,
            Some(
                serde_json::from_str::<HostAgentConfiguration>(configuration_json)
                    .context("parse Host Agent Configuration revision")?,
            ),
        ),
        ServiceId::CodexAppServer => bail!("Codex app-server has no Service Configuration"),
    };
    Ok(ConfigurationRevision {
        revision_id,
        service_id,
        saved_at: timestamp_from_ms(created_at_ms),
        gateway,
        host_agent,
    })
}

fn latest_attempt_from_connection(
    connection: &Connection,
    service_id: ServiceId,
) -> Result<Option<ConfigurationAttempt>> {
    let attempt_id = connection
        .query_row(
            "SELECT id FROM configuration_attempt
             WHERE service_id = ?1
             ORDER BY started_at_ms DESC, rowid DESC LIMIT 1",
            params![service_key(service_id)],
            |row| row.get::<_, String>(0),
        )
        .optional()?;
    match attempt_id {
        Some(attempt_id) => attempt_from_connection_by_id(connection, &attempt_id),
        None => Ok(None),
    }
}

fn attempt_from_connection_by_id(
    connection: &Connection,
    attempt_id: &str,
) -> Result<Option<ConfigurationAttempt>> {
    let row = connection
        .query_row(
            "SELECT service_id, revision_id, status, failure_category, message,
                    started_at_ms, finished_at_ms
             FROM configuration_attempt WHERE id = ?1",
            params![attempt_id],
            |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, i64>(1)?,
                    row.get::<_, String>(2)?,
                    row.get::<_, Option<String>>(3)?,
                    row.get::<_, String>(4)?,
                    row.get::<_, i64>(5)?,
                    row.get::<_, Option<i64>>(6)?,
                ))
            },
        )
        .optional()?;
    let Some(row) = row else {
        return Ok(None);
    };
    Ok(Some(ConfigurationAttempt {
        id: attempt_id.to_string(),
        revision_id: u64::try_from(row.1).context("invalid configuration attempt revision")?,
        status: parse_attempt_status(&row.2)?,
        failure_category: row.3.as_deref().map(parse_failure_category).transpose()?,
        message: row.4,
        started_at: timestamp_from_ms(row.5),
        finished_at: row.6.map(timestamp_from_ms),
    }))
}

fn global_settings_from_connection(connection: &Connection) -> Result<GlobalSettingsState> {
    let row = connection
        .query_row(
            "SELECT revision, health_interval_seconds, log_retention_days,
                    lan_address, supervisor_login_start, updated_at_ms
             FROM app_settings WHERE id = 1",
            [],
            |row| {
                Ok((
                    row.get::<_, i64>(0)?,
                    row.get::<_, i64>(1)?,
                    row.get::<_, i64>(2)?,
                    row.get::<_, Option<String>>(3)?,
                    row.get::<_, i64>(4)?,
                    row.get::<_, i64>(5)?,
                ))
            },
        )
        .optional()?
        .context("global settings have not been bootstrapped")?;
    Ok(GlobalSettingsState {
        revision: u64::try_from(row.0).context("invalid global settings revision")?,
        updated_at: timestamp_from_ms(row.5),
        settings: GlobalSettings {
            health_interval_seconds: u16::try_from(row.1)
                .context("invalid health interval setting")?,
            log_retention_days: u8::try_from(row.2).context("invalid log retention setting")?,
            lan_address: row.3,
            supervisor_login_start: row.4 != 0,
        },
    })
}

fn parse_attempt_status(value: &str) -> Result<ConfigurationAttemptStatus> {
    match value {
        "awaiting-health" => Ok(ConfigurationAttemptStatus::AwaitingHealth),
        "succeeded" => Ok(ConfigurationAttemptStatus::Succeeded),
        "failed" => Ok(ConfigurationAttemptStatus::Failed),
        "interrupted" => Ok(ConfigurationAttemptStatus::Interrupted),
        other => bail!("unknown configuration attempt status {other}"),
    }
}

fn failure_category_key(value: FailureCategory) -> &'static str {
    match value {
        FailureCategory::GatewayUnreachable => "gateway_unreachable",
        FailureCategory::GatewayInvalidResponse => "gateway_invalid_response",
        FailureCategory::HostAgentInvalidResponse => "host_agent_invalid_response",
        FailureCategory::HostAgentUnreachable => "host_agent_unreachable",
        FailureCategory::HostAgentGatewayDisconnected => "host_agent_gateway_disconnected",
        FailureCategory::CodexCliMissing => "codex_cli_missing",
        FailureCategory::CodexNotAuthenticated => "codex_not_authenticated",
        FailureCategory::AppServerStartFailed => "app_server_start_failed",
        FailureCategory::AppServerCrashed => "app_server_crashed",
        FailureCategory::AppServerIncompatible => "app_server_incompatible",
        FailureCategory::ConfigurationInvalid => "configuration_invalid",
        FailureCategory::InsufficientPrivileges => "insufficient_privileges",
        FailureCategory::UnknownFailure => "unknown_failure",
    }
}

fn parse_failure_category(value: &str) -> Result<FailureCategory> {
    match value {
        "gateway_unreachable" => Ok(FailureCategory::GatewayUnreachable),
        "gateway_invalid_response" => Ok(FailureCategory::GatewayInvalidResponse),
        "host_agent_invalid_response" => Ok(FailureCategory::HostAgentInvalidResponse),
        "host_agent_unreachable" => Ok(FailureCategory::HostAgentUnreachable),
        "host_agent_gateway_disconnected" => Ok(FailureCategory::HostAgentGatewayDisconnected),
        "codex_cli_missing" => Ok(FailureCategory::CodexCliMissing),
        "codex_not_authenticated" => Ok(FailureCategory::CodexNotAuthenticated),
        "app_server_start_failed" => Ok(FailureCategory::AppServerStartFailed),
        "app_server_crashed" => Ok(FailureCategory::AppServerCrashed),
        "app_server_incompatible" => Ok(FailureCategory::AppServerIncompatible),
        "configuration_invalid" => Ok(FailureCategory::ConfigurationInvalid),
        "insufficient_privileges" => Ok(FailureCategory::InsufficientPrivileges),
        "unknown_failure" => Ok(FailureCategory::UnknownFailure),
        other => bail!("unknown failure category {other}"),
    }
}

fn parse_service_key(value: &str) -> Result<ServiceId> {
    match value {
        "gateway" => Ok(ServiceId::Gateway),
        "host-agent" => Ok(ServiceId::HostAgent),
        "codex-app-server" => Ok(ServiceId::CodexAppServer),
        other => bail!("unknown service key {other}"),
    }
}

fn timestamp_from_ms(value: i64) -> String {
    Utc.timestamp_millis_opt(value)
        .single()
        .unwrap_or_else(Utc::now)
        .to_rfc3339_opts(SecondsFormat::Millis, true)
}

fn default_desired(_service_id: ServiceId) -> DesiredState {
    DesiredState::Running
}

fn service_key(service_id: ServiceId) -> &'static str {
    match service_id {
        ServiceId::Gateway => "gateway",
        ServiceId::HostAgent => "host-agent",
        ServiceId::CodexAppServer => "codex-app-server",
    }
}

fn desired_state_key(state: DesiredState) -> &'static str {
    match state {
        DesiredState::Running => "running",
        DesiredState::Stopped => "stopped",
    }
}

fn parse_desired_state(value: &str) -> Result<DesiredState> {
    match value {
        "running" => Ok(DesiredState::Running),
        "stopped" => Ok(DesiredState::Stopped),
        other => anyhow::bail!("unknown desired state {other}"),
    }
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis()
        .min(u64::MAX as u128) as u64
}
