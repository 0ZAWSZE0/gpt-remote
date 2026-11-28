use std::collections::HashSet;
use std::fs;
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use anyhow::{Context, Result, bail};
use chrono::{DateTime, SecondsFormat, TimeZone, Utc};
use rusqlite::{Connection, OptionalExtension, Transaction, TransactionBehavior, params};
use serde::Serialize;
use serde_json::Value;

use crate::operations_contract::{
    AuditEntry, AuditEntryPage, AuditOutcome, AuditSeverity, ConfigurationAttempt,
    ConfigurationAttemptStatus, ConfigurationRevision, DesiredState, EventEnvelope, EventSeverity,
    EventType, FailureCategory, GatewayConfiguration, GlobalSettings, GlobalSettingsEffects,
    GlobalSettingsState, HealthState, HostAgentConfiguration, LifecycleState, LogExcerpt,
    LogGapReason, LogPage, LogStream, NetworkReadinessReport, NetworkReadinessState,
    OperationAction, OperationStatus, PROTOCOL_MAJOR, PROTOCOL_VERSION, ServiceConfigurationState,
    ServiceEvent, ServiceEventKind, ServiceEventPage, ServiceId, ServiceOperation, SettingEffect,
    SettingEffectStatus, StackStepStatus, StartupSettingEffect,
};
use crate::redaction::{REDACTION_VERSION, Redactor, redact_text};
use crate::security::{secure_directory, secure_file};

const MAX_LOG_TEXT_BYTES: usize = 16 * 1024;
const MAX_LOG_RETENTION_BYTES: u64 = 2 * 1024 * 1024;
const DEFAULT_LOG_RETENTION_DAYS: u8 = 7;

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

pub trait StreamJournal: Send + Sync {
    fn allocate_stream_sequence(&self) -> Result<u64>;
    fn current_stream_sequence(&self) -> Result<u64>;
    fn append_service_event(&self, event: NewServiceEvent) -> Result<ServiceEvent>;
    fn append_audit_entry(&self, entry: AuditEntry) -> Result<AuditEntry>;
    fn append_log_excerpt(&self, excerpt: NewLogExcerpt) -> Result<LogExcerpt>;
    fn log_excerpts_page(&self, query: &LogExcerptQuery) -> Result<LogPage>;
    fn replay_stream(&self, after: u64, through: u64) -> Result<StreamReplay>;
    fn service_events_page(&self, query: &ServiceEventQuery) -> Result<ServiceEventPage>;
    fn audit_entries_page(&self, query: &AuditEntryQuery) -> Result<AuditEntryPage>;
    fn prune_journal_at(&self, now_ms: u64, limits: RetentionLimits) -> Result<PruneResult>;
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct NewServiceEvent {
    pub service_id: ServiceId,
    pub kind: ServiceEventKind,
    pub severity: EventSeverity,
    pub occurred_at_ms: u64,
    pub lifecycle_state: LifecycleState,
    pub health_state: HealthState,
    pub desired_state: DesiredState,
    pub failure_category: Option<FailureCategory>,
    pub operation_id: Option<String>,
    pub client_operation_id: Option<String>,
    pub message: String,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct NewLogExcerpt {
    pub service_id: ServiceId,
    pub stream: LogStream,
    pub occurred_at_ms: u64,
    pub source_generation: String,
    pub source_sequence_start: u64,
    pub source_sequence_end: u64,
    pub text: String,
    pub truncated: bool,
    pub had_invalid_utf8: bool,
    pub gap: bool,
    pub gap_reason: Option<LogGapReason>,
    pub dropped_bytes: Option<u64>,
}

impl NewLogExcerpt {
    #[allow(clippy::too_many_arguments)]
    pub fn from_bytes(
        service_id: ServiceId,
        stream: LogStream,
        source_generation: &str,
        source_sequence_start: u64,
        source_sequence_end: u64,
        bytes: impl Into<Vec<u8>>,
        occurred_at_ms: u64,
        truncated: bool,
        gap: bool,
        gap_reason: Option<LogGapReason>,
        dropped_bytes: Option<u64>,
    ) -> Self {
        let bytes = bytes.into();
        let had_invalid_utf8 = std::str::from_utf8(&bytes).is_err();
        Self {
            service_id,
            stream,
            occurred_at_ms,
            source_generation: source_generation.to_string(),
            source_sequence_start,
            source_sequence_end,
            text: String::from_utf8_lossy(&bytes).into_owned(),
            truncated,
            had_invalid_utf8,
            gap,
            gap_reason,
            dropped_bytes,
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct LogRetentionLimits {
    pub max_age: Duration,
    pub max_bytes: u64,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct LogExcerptQuery {
    pub service_id: ServiceId,
    pub after: u64,
    pub limit: usize,
    pub max_bytes: usize,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ServiceEventQuery {
    pub service_id: ServiceId,
    pub after: u64,
    pub limit: usize,
    pub severity: Option<EventSeverity>,
    pub failure_category: Option<FailureCategory>,
    pub kind: Option<ServiceEventKind>,
    pub operation_id: Option<String>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct AuditEntryQuery {
    pub service_id: ServiceId,
    pub after: u64,
    pub limit: usize,
    pub severity: Option<AuditSeverity>,
    pub outcome: Option<AuditOutcome>,
    pub action: Option<OperationAction>,
    pub operation_id: Option<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct StreamReplay {
    pub items: Vec<EventEnvelope>,
    pub as_of_sequence: u64,
    pub replay_floor_sequence: u64,
    pub replay_gap: bool,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct PruneResult {
    pub service_events_deleted: u64,
    pub audit_entries_deleted: u64,
    pub log_excerpts_deleted: u64,
    pub replay_floor_sequence: u64,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct RetentionLimits {
    pub service_event_age: Duration,
    pub service_event_rows: usize,
    pub audit_age: Duration,
    pub audit_rows: usize,
}

impl RetentionLimits {
    pub fn production() -> Self {
        Self {
            service_event_age: Duration::from_secs(7 * 24 * 60 * 60),
            service_event_rows: 10_000,
            audit_age: Duration::from_secs(90 * 24 * 60 * 60),
            audit_rows: 20_000,
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum NotificationDeliveryState {
    Pending,
    Delivered,
    Failed,
    Unavailable,
    Timeout,
    DeliveryUnknown,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct NotificationRecord {
    pub service_id: ServiceId,
    pub failure_category: FailureCategory,
    pub cooldown_until_ms: u64,
    pub last_trigger_sequence: u64,
    pub last_attempt_sequence: Option<u64>,
    pub last_delivery_state: NotificationDeliveryState,
    pub last_delivery_error: Option<String>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum NotificationReservation {
    Scheduled(NotificationRecord),
    Suppressed(NotificationRecord),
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
        2,
        "CREATE TABLE IF NOT EXISTS stack_operation (
             operation_id TEXT PRIMARY KEY,
             client_operation_id TEXT NOT NULL UNIQUE,
             status TEXT NOT NULL,
             operation_json TEXT NOT NULL,
             created_at_ms INTEGER NOT NULL,
             updated_at_ms INTEGER NOT NULL
         );
         CREATE INDEX IF NOT EXISTS stack_operation_status
             ON stack_operation(status, updated_at_ms);",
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
    (
        4,
        "CREATE TABLE IF NOT EXISTS stream_sequence (
             singleton INTEGER PRIMARY KEY CHECK (singleton = 1),
             next_sequence INTEGER NOT NULL CHECK (next_sequence >= 0)
         );
         INSERT OR IGNORE INTO stream_sequence(singleton, next_sequence) VALUES (1, 0);
         CREATE TABLE IF NOT EXISTS stream_item (
             sequence INTEGER PRIMARY KEY,
             kind TEXT NOT NULL CHECK (kind IN (
                 'observation', 'operation', 'service_event', 'audit_entry',
                 'log_excerpt', 'notification', 'network_readiness'
             )),
             service_id TEXT,
             operation_id TEXT,
             client_operation_id TEXT,
             severity TEXT,
             failure_category TEXT,
             event_kind TEXT,
             occurred_at TEXT NOT NULL,
             occurred_at_ms INTEGER NOT NULL,
             payload_json TEXT NOT NULL,
             payload_bytes INTEGER NOT NULL CHECK (payload_bytes >= 0),
             redaction_version INTEGER NOT NULL,
             retention_class TEXT NOT NULL
         );
         CREATE INDEX IF NOT EXISTS stream_item_kind_service_sequence
             ON stream_item(kind, service_id, sequence);
         CREATE INDEX IF NOT EXISTS stream_item_service_sequence
             ON stream_item(service_id, sequence);
         CREATE INDEX IF NOT EXISTS stream_item_operation_sequence
             ON stream_item(operation_id, sequence);
         CREATE INDEX IF NOT EXISTS stream_item_occurred
             ON stream_item(occurred_at_ms, sequence);
         CREATE TABLE IF NOT EXISTS app_meta (
             key TEXT PRIMARY KEY,
             value TEXT NOT NULL
         );
         INSERT OR IGNORE INTO app_meta(key, value)
             VALUES ('replay_floor_sequence', '0');",
    ),
    (
        5,
        "CREATE TABLE IF NOT EXISTS service_log_retention (
            service_id TEXT PRIMARY KEY,
            pruned_through_sequence INTEGER NOT NULL DEFAULT 0,
            pruned_through_at_ms INTEGER,
            dropped_bytes INTEGER NOT NULL DEFAULT 0
        );
        CREATE INDEX IF NOT EXISTS stream_item_log_service_occurred
            ON stream_item(kind, service_id, occurred_at_ms, sequence);",
    ),
    (
        6,
        "CREATE TABLE IF NOT EXISTS notification_suppression (
            service_id TEXT NOT NULL,
            failure_category TEXT NOT NULL,
            cooldown_until_ms INTEGER NOT NULL,
            last_trigger_sequence INTEGER NOT NULL,
            last_attempt_sequence INTEGER,
            last_delivery_state TEXT NOT NULL CHECK (last_delivery_state IN (
                'pending', 'delivered', 'failed', 'unavailable', 'timeout',
                'delivery_unknown'
            )),
            last_delivery_error TEXT,
            updated_at_ms INTEGER NOT NULL,
            PRIMARY KEY (service_id, failure_category)
        );
        CREATE INDEX IF NOT EXISTS notification_suppression_cooldown
            ON notification_suppression(cooldown_until_ms);",
    ),
    (
        7,
        "ALTER TABLE app_settings
             ADD COLUMN operations_app_login_start INTEGER NOT NULL DEFAULT 0
             CHECK (operations_app_login_start IN (0, 1));
         CREATE TABLE IF NOT EXISTS network_readiness_result (
             id INTEGER PRIMARY KEY AUTOINCREMENT,
             sequence INTEGER NOT NULL UNIQUE REFERENCES stream_item(sequence),
             input_hash TEXT NOT NULL,
             lan_address TEXT NOT NULL,
             gateway_port INTEGER NOT NULL CHECK (gateway_port BETWEEN 1 AND 65535),
             overall TEXT NOT NULL,
             checked_at_ms INTEGER NOT NULL,
             report_json TEXT NOT NULL,
             created_at_ms INTEGER NOT NULL
         );
         CREATE INDEX IF NOT EXISTS network_readiness_result_created
             ON network_readiness_result(created_at_ms DESC);
         CREATE TABLE IF NOT EXISTS network_readiness_latest (
             singleton INTEGER PRIMARY KEY CHECK (singleton = 1),
             result_id INTEGER NOT NULL REFERENCES network_readiness_result(id),
             updated_at_ms INTEGER NOT NULL
         );",
    ),
    (
        8,
        "CREATE TABLE IF NOT EXISTS service_operation (
             operation_id TEXT PRIMARY KEY,
             client_operation_id TEXT NOT NULL UNIQUE,
             service_id TEXT NOT NULL,
             status TEXT NOT NULL,
             operation_json TEXT NOT NULL,
             created_at_ms INTEGER NOT NULL,
             updated_at_ms INTEGER NOT NULL
         );
         CREATE INDEX IF NOT EXISTS service_operation_status
             ON service_operation(status, updated_at_ms);
         CREATE INDEX IF NOT EXISTS service_operation_service
             ON service_operation(service_id, updated_at_ms);",
    ),
];

#[derive(Clone)]
pub struct StateStore {
    inner: Arc<Mutex<Connection>>,
    journal: Arc<dyn JournalPort>,
    redactor: Arc<Mutex<Redactor>>,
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
        secure_directory(directory).with_context(|| {
            format!("secure operations state directory {}", directory.display())
        })?;
        let database = directory.join("supervisor.db");
        let connection = Connection::open(&database).with_context(|| {
            format!("open operations state database in {}", directory.display())
        })?;
        secure_file(&database)
            .with_context(|| format!("secure operations state database {}", database.display()))?;
        Self::from_connection(connection, journal)
    }

    pub fn open_in_memory() -> Result<Self> {
        Self::from_connection(Connection::open_in_memory()?, Arc::new(NoopJournal))
    }

    pub fn reserve_notification(
        &self,
        service_id: ServiceId,
        failure_category: FailureCategory,
        now_ms: u64,
        cooldown: Duration,
    ) -> Result<NotificationReservation> {
        let now_i64 = to_i64(now_ms);
        let mut connection = self.inner.lock().expect("state store poisoned");
        let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let existing = transaction
            .query_row(
                "SELECT cooldown_until_ms, last_trigger_sequence, last_attempt_sequence,
                        last_delivery_state, last_delivery_error
                 FROM notification_suppression
                 WHERE service_id = ?1 AND failure_category = ?2",
                params![
                    service_key(service_id),
                    failure_category_key(failure_category)
                ],
                |row| {
                    Ok((
                        row.get::<_, i64>(0)?,
                        row.get::<_, i64>(1)?,
                        row.get::<_, Option<i64>>(2)?,
                        row.get::<_, String>(3)?,
                        row.get::<_, Option<String>>(4)?,
                    ))
                },
            )
            .optional()?;
        if let Some((cooldown_until_ms, last_trigger_sequence, last_attempt_sequence, state, error)) =
            existing
            && cooldown_until_ms > now_i64
        {
            return Ok(NotificationReservation::Suppressed(NotificationRecord {
                service_id,
                failure_category,
                cooldown_until_ms: u64::try_from(cooldown_until_ms).unwrap_or(0),
                last_trigger_sequence: u64::try_from(last_trigger_sequence).unwrap_or(0),
                last_attempt_sequence: last_attempt_sequence
                    .and_then(|value| u64::try_from(value).ok()),
                last_delivery_state: parse_notification_delivery_state(&state)?,
                last_delivery_error: error,
            }));
        }

        let sequence = current_sequence(&transaction)?;
        let cooldown_until_ms = now_ms.saturating_add(cooldown.as_millis() as u64);
        transaction.execute(
            "INSERT INTO notification_suppression(
                 service_id, failure_category, cooldown_until_ms, last_trigger_sequence,
                 last_attempt_sequence, last_delivery_state, last_delivery_error, updated_at_ms
             ) VALUES (?1, ?2, ?3, ?4, ?5, 'pending', NULL, ?6)
             ON CONFLICT(service_id, failure_category) DO UPDATE SET
                 cooldown_until_ms = excluded.cooldown_until_ms,
                 last_trigger_sequence = excluded.last_trigger_sequence,
                 last_attempt_sequence = excluded.last_attempt_sequence,
                 last_delivery_state = 'pending',
                 last_delivery_error = NULL,
                 updated_at_ms = excluded.updated_at_ms",
            params![
                service_key(service_id),
                failure_category_key(failure_category),
                to_i64(cooldown_until_ms),
                to_i64(sequence),
                to_i64(sequence),
                now_i64
            ],
        )?;
        transaction.commit()?;
        Ok(NotificationReservation::Scheduled(NotificationRecord {
            service_id,
            failure_category,
            cooldown_until_ms,
            last_trigger_sequence: sequence,
            last_attempt_sequence: Some(sequence),
            last_delivery_state: NotificationDeliveryState::Pending,
            last_delivery_error: None,
        }))
    }

    pub fn complete_notification(
        &self,
        service_id: ServiceId,
        failure_category: FailureCategory,
        state: NotificationDeliveryState,
        error: Option<&str>,
        now_ms: u64,
    ) -> Result<()> {
        let mut connection = self.inner.lock().expect("state store poisoned");
        let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let sequence = current_sequence(&transaction)?;
        let changed = transaction.execute(
            "UPDATE notification_suppression
             SET last_attempt_sequence = ?3,
                 last_delivery_state = ?4,
                 last_delivery_error = ?5,
                 updated_at_ms = ?6
             WHERE service_id = ?1 AND failure_category = ?2",
            params![
                service_key(service_id),
                failure_category_key(failure_category),
                to_i64(sequence),
                notification_delivery_state_key(state),
                error.map(redact_text),
                to_i64(now_ms)
            ],
        )?;
        if changed == 0 {
            bail!("notification suppression reservation does not exist");
        }
        transaction.commit()?;
        Ok(())
    }

    pub fn clear_notification_suppressions(&self, service_id: ServiceId) -> Result<usize> {
        self.inner
            .lock()
            .expect("state store poisoned")
            .execute(
                "DELETE FROM notification_suppression WHERE service_id = ?1",
                params![service_key(service_id)],
            )
            .map_err(Into::into)
    }

    pub fn notification_suppression(
        &self,
        service_id: ServiceId,
        failure_category: FailureCategory,
    ) -> Result<Option<NotificationRecord>> {
        let connection = self.inner.lock().expect("state store poisoned");
        connection
            .query_row(
                "SELECT cooldown_until_ms, last_trigger_sequence, last_attempt_sequence,
                        last_delivery_state, last_delivery_error
                 FROM notification_suppression
                 WHERE service_id = ?1 AND failure_category = ?2",
                params![
                    service_key(service_id),
                    failure_category_key(failure_category)
                ],
                |row| {
                    Ok((
                        row.get::<_, i64>(0)?,
                        row.get::<_, i64>(1)?,
                        row.get::<_, Option<i64>>(2)?,
                        row.get::<_, String>(3)?,
                        row.get::<_, Option<String>>(4)?,
                    ))
                },
            )
            .optional()?
            .map(|(cooldown_until_ms, trigger, attempt, state, error)| {
                Ok(NotificationRecord {
                    service_id,
                    failure_category,
                    cooldown_until_ms: u64::try_from(cooldown_until_ms).unwrap_or(0),
                    last_trigger_sequence: u64::try_from(trigger).unwrap_or(0),
                    last_attempt_sequence: attempt.and_then(|value| u64::try_from(value).ok()),
                    last_delivery_state: parse_notification_delivery_state(&state)?,
                    last_delivery_error: error,
                })
            })
            .transpose()
    }

    pub fn mark_interrupted_notifications_unknown(&self, now_ms: u64) -> Result<usize> {
        self.inner.lock().expect("state store poisoned").execute(
            "UPDATE notification_suppression
             SET last_delivery_state = 'delivery_unknown',
                 last_delivery_error = 'The Service Supervisor restarted before toast delivery was confirmed.',
                 updated_at_ms = ?1
             WHERE last_delivery_state = 'pending'",
            params![to_i64(now_ms)],
        ).map_err(Into::into)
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
        let applied = {
            let mut statement = connection.prepare("SELECT version FROM schema_migrations")?;
            statement
                .query_map([], |row| row.get::<_, i64>(0))?
                .collect::<rusqlite::Result<HashSet<_>>>()?
        };
        let known = MIGRATIONS
            .iter()
            .map(|(version, _)| *version)
            .collect::<HashSet<_>>();
        if let Some(unknown) = applied
            .iter()
            .filter(|version| !known.contains(version))
            .max()
        {
            bail!("operations state database uses unknown future migration {unknown}");
        }
        for (version, sql) in MIGRATIONS {
            if applied.contains(version) {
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
        let highest = MIGRATIONS
            .iter()
            .map(|(version, _)| *version)
            .max()
            .unwrap_or(0);
        connection.pragma_update(None, "user_version", highest)?;
        Ok(Self {
            inner: Arc::new(Mutex::new(connection)),
            journal,
            redactor: Arc::new(Mutex::new(Redactor::default())),
        })
    }

    pub fn register_redaction_secrets<I, S>(&self, secrets: I)
    where
        I: IntoIterator<Item = S>,
        S: Into<String>,
    {
        self.redactor
            .lock()
            .expect("redactor poisoned")
            .register(secrets);
    }

    pub fn redact_sensitive_text(&self, input: &str) -> String {
        self.redactor
            .lock()
            .expect("redactor poisoned")
            .redact(input)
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

    pub fn upsert_stack_operation(&self, operation: &ServiceOperation) -> Result<()> {
        if !matches!(
            operation.action,
            OperationAction::StartAll | OperationAction::StopAll
        ) || operation.service_id.is_some()
        {
            anyhow::bail!("stack_operation rows require a stack action with no service ID");
        }
        if operation.stack.is_none() {
            anyhow::bail!("stack_operation rows require an ordered stack view");
        }
        let operation_json = serde_json::to_string(operation)?;
        self.inner.lock().expect("state store poisoned").execute(
            "INSERT INTO stack_operation(
                 operation_id, client_operation_id, status, operation_json,
                 created_at_ms, updated_at_ms
             ) VALUES (?1, ?2, ?3, ?4, ?5, ?6)
             ON CONFLICT(operation_id) DO UPDATE SET
               client_operation_id = excluded.client_operation_id,
               status = excluded.status,
               operation_json = excluded.operation_json,
               updated_at_ms = excluded.updated_at_ms",
            params![
                operation.id,
                operation.client_operation_id,
                operation_status_key(operation.status),
                operation_json,
                i64::try_from(now_ms()).unwrap_or(i64::MAX),
                i64::try_from(now_ms()).unwrap_or(i64::MAX),
            ],
        )?;
        Ok(())
    }

    pub fn stack_operations(&self) -> Result<Vec<ServiceOperation>> {
        let connection = self.inner.lock().expect("state store poisoned");
        let mut statement = connection.prepare(
            "SELECT operation_json FROM stack_operation
             ORDER BY created_at_ms ASC, operation_id ASC",
        )?;
        let rows = statement.query_map([], |row| row.get::<_, String>(0))?;
        let mut operations = Vec::new();
        for row in rows {
            operations.push(serde_json::from_str::<ServiceOperation>(&row?)?);
        }
        Ok(operations)
    }

    pub fn stack_operation_for_client(
        &self,
        client_operation_id: &str,
    ) -> Result<Option<ServiceOperation>> {
        let value = self
            .inner
            .lock()
            .expect("state store poisoned")
            .query_row(
                "SELECT operation_json FROM stack_operation WHERE client_operation_id = ?1",
                params![client_operation_id],
                |row| row.get::<_, String>(0),
            )
            .optional()?;
        value
            .map(|json| serde_json::from_str::<ServiceOperation>(&json).map_err(Into::into))
            .transpose()
    }

    pub fn fail_interrupted_stack_operations(&self) -> Result<Vec<ServiceOperation>> {
        let mut interrupted = Vec::new();
        for mut operation in self.stack_operations()? {
            if !matches!(
                operation.status,
                OperationStatus::Queued
                    | OperationStatus::Running
                    | OperationStatus::WaitingForUserChoice
            ) {
                continue;
            }
            let now = iso_timestamp(now_ms());
            operation.status = OperationStatus::Failed;
            operation.progress = 1.0;
            operation.message =
                Some("Supervisor restarted before the Stack Operation completed.".to_string());
            operation.updated_at = now.clone();
            if let Some(stack) = operation.stack.as_mut() {
                stack.current_step_id = None;
                stack.choice = None;
                for step in &mut stack.steps {
                    match step.status {
                        StackStepStatus::Running => {
                            step.status = StackStepStatus::Failed;
                            step.reason_code = Some("supervisor_restarted".to_string());
                            step.message = Some(
                                "The step was interrupted when the Supervisor restarted."
                                    .to_string(),
                            );
                            step.finished_at = Some(now.clone());
                        }
                        StackStepStatus::Pending => {
                            step.status = StackStepStatus::Skipped;
                            step.reason_code = Some("supervisor_restarted".to_string());
                            step.message = Some(
                                "The step was not resumed after the Supervisor restart."
                                    .to_string(),
                            );
                            step.finished_at = Some(now.clone());
                        }
                        _ => {}
                    }
                }
            }
            self.upsert_stack_operation(&operation)?;
            interrupted.push(operation);
        }
        Ok(interrupted)
    }

    pub fn upsert_service_operation(&self, operation: &ServiceOperation) -> Result<()> {
        if operation.service_id.is_none()
            || matches!(
                operation.action,
                OperationAction::StartAll | OperationAction::StopAll
            )
            || operation.stack.is_some()
        {
            anyhow::bail!(
                "service_operation rows require a single-service action without a stack view"
            );
        }
        let operation_json = serde_json::to_string(operation)?;
        self.inner.lock().expect("state store poisoned").execute(
            "INSERT INTO service_operation(
                 operation_id, client_operation_id, service_id, status,
                 operation_json, created_at_ms, updated_at_ms
             ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)
             ON CONFLICT(operation_id) DO UPDATE SET
               client_operation_id = excluded.client_operation_id,
               service_id = excluded.service_id,
               status = excluded.status,
               operation_json = excluded.operation_json,
               updated_at_ms = excluded.updated_at_ms",
            params![
                operation.id,
                operation.client_operation_id,
                service_key(
                    operation
                        .service_id
                        .expect("validated single-service operation")
                ),
                operation_status_key(operation.status),
                operation_json,
                i64::try_from(now_ms()).unwrap_or(i64::MAX),
                i64::try_from(now_ms()).unwrap_or(i64::MAX),
            ],
        )?;
        Ok(())
    }

    pub fn service_operations(&self) -> Result<Vec<ServiceOperation>> {
        let connection = self.inner.lock().expect("state store poisoned");
        let mut statement = connection.prepare(
            "SELECT operation_json FROM service_operation
             ORDER BY created_at_ms ASC, operation_id ASC",
        )?;
        let rows = statement.query_map([], |row| row.get::<_, String>(0))?;
        let mut operations = Vec::new();
        for row in rows {
            operations.push(serde_json::from_str::<ServiceOperation>(&row?)?);
        }
        Ok(operations)
    }

    pub fn service_operation_for_client(
        &self,
        client_operation_id: &str,
    ) -> Result<Option<ServiceOperation>> {
        let value = self
            .inner
            .lock()
            .expect("state store poisoned")
            .query_row(
                "SELECT operation_json FROM service_operation WHERE client_operation_id = ?1",
                params![client_operation_id],
                |row| row.get::<_, String>(0),
            )
            .optional()?;
        value
            .map(|json| serde_json::from_str::<ServiceOperation>(&json).map_err(Into::into))
            .transpose()
    }

    pub fn service_operation(&self, operation_id: &str) -> Result<Option<ServiceOperation>> {
        let value = self
            .inner
            .lock()
            .expect("state store poisoned")
            .query_row(
                "SELECT operation_json FROM service_operation WHERE operation_id = ?1",
                params![operation_id],
                |row| row.get::<_, String>(0),
            )
            .optional()?;
        value
            .map(|json| serde_json::from_str::<ServiceOperation>(&json).map_err(Into::into))
            .transpose()
    }

    pub fn fail_interrupted_service_operations(&self) -> Result<Vec<ServiceOperation>> {
        let mut interrupted = Vec::new();
        for mut operation in self.service_operations()? {
            if !matches!(
                operation.status,
                OperationStatus::Queued | OperationStatus::Running
            ) {
                continue;
            }
            operation.status = OperationStatus::Failed;
            operation.progress = 1.0;
            operation.message =
                Some("Supervisor restarted before the Service Operation completed.".to_string());
            operation.updated_at = iso_timestamp(now_ms());
            self.upsert_service_operation(&operation)?;
            interrupted.push(operation);
        }
        Ok(interrupted)
    }

    pub fn allocate_stream_sequence(&self) -> Result<u64> {
        let mut connection = self.inner.lock().expect("state store poisoned");
        let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let sequence = allocate_sequence(&transaction)?;
        transaction.commit()?;
        Ok(sequence)
    }

    pub fn current_stream_sequence(&self) -> Result<u64> {
        current_sequence(&self.inner.lock().expect("state store poisoned"))
    }

    pub fn append_service_event(&self, event: NewServiceEvent) -> Result<ServiceEvent> {
        let occurred_at_ms = event.occurred_at_ms;
        let occurred_at = iso_timestamp(occurred_at_ms);
        let mut event = ServiceEvent {
            event_id: 0,
            service_id: event.service_id,
            kind: event.kind,
            severity: event.severity,
            occurred_at,
            lifecycle_state: event.lifecycle_state,
            health_state: event.health_state,
            desired_state: event.desired_state,
            failure_category: event.failure_category,
            operation_id: event.operation_id,
            client_operation_id: event.client_operation_id,
            message: event.message,
        };
        event.message = self.redact_sensitive_text(&event.message);
        event.operation_id = event
            .operation_id
            .map(|value| self.redact_sensitive_text(&value));
        event.client_operation_id = event
            .client_operation_id
            .map(|value| self.redact_sensitive_text(&value));

        let mut connection = self.inner.lock().expect("state store poisoned");
        let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let sequence = allocate_sequence(&transaction)?;
        event.event_id = sequence;
        insert_stream_item(
            &transaction,
            sequence,
            "service_event",
            Some(event.service_id),
            event.operation_id.as_deref(),
            event.client_operation_id.as_deref(),
            Some(wire_value(event.severity)?),
            event.failure_category.map(wire_value).transpose()?,
            Some(wire_value(event.kind)?),
            &event.occurred_at,
            occurred_at_ms,
            &event,
            "service_event",
        )?;
        prune_in_transaction(&transaction, now_ms(), RetentionLimits::production())?;
        transaction.commit()?;
        Ok(event)
    }

    pub fn append_audit_entry(&self, entry: AuditEntry) -> Result<AuditEntry> {
        let occurred_at_ms = DateTime::parse_from_rfc3339(&entry.occurred_at)
            .with_context(|| format!("parse Audit Entry timestamp {}", entry.occurred_at))?
            .timestamp_millis()
            .max(0) as u64;
        let mut entry = AuditEntry {
            message: self.redact_sensitive_text(&entry.message),
            operation_id: self.redact_sensitive_text(&entry.operation_id),
            client_operation_id: self.redact_sensitive_text(&entry.client_operation_id),
            ..entry
        };
        let mut connection = self.inner.lock().expect("state store poisoned");
        let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let sequence = allocate_sequence(&transaction)?;
        entry.sequence = sequence;
        insert_stream_item(
            &transaction,
            sequence,
            "audit_entry",
            Some(entry.service_id),
            Some(&entry.operation_id),
            Some(&entry.client_operation_id),
            Some(wire_value(entry.severity)?),
            None,
            None,
            &entry.occurred_at,
            occurred_at_ms,
            &entry,
            "audit_entry",
        )?;
        prune_in_transaction(&transaction, now_ms(), RetentionLimits::production())?;
        transaction.commit()?;
        Ok(entry)
    }

    pub fn append_log_excerpt(&self, excerpt: NewLogExcerpt) -> Result<LogExcerpt> {
        let limits = {
            let connection = self.inner.lock().expect("state store poisoned");
            log_retention_limits_from_connection(&connection)?
        };
        self.append_log_excerpt_with_limits(excerpt, limits)
    }

    pub fn append_log_excerpt_with_limits(
        &self,
        excerpt: NewLogExcerpt,
        limits: LogRetentionLimits,
    ) -> Result<LogExcerpt> {
        self.append_log_excerpt_with_limits_at(excerpt, limits, now_ms())
    }

    pub fn append_log_excerpt_with_limits_at(
        &self,
        excerpt: NewLogExcerpt,
        limits: LogRetentionLimits,
        retention_now_ms: u64,
    ) -> Result<LogExcerpt> {
        let normalized = excerpt.text.replace("\r\n", "\n").replace('\r', "\n");
        let mut candidate = LogExcerpt {
            sequence: 0,
            service_id: excerpt.service_id,
            stream: excerpt.stream,
            occurred_at: iso_timestamp(excerpt.occurred_at_ms),
            source_generation: excerpt.source_generation,
            source_sequence_start: excerpt.source_sequence_start,
            source_sequence_end: excerpt.source_sequence_end,
            text: self.redact_sensitive_text(&normalized),
            truncated: excerpt.truncated,
            had_invalid_utf8: excerpt.had_invalid_utf8,
            redaction_version: u64::try_from(REDACTION_VERSION).unwrap_or(1),
            gap: excerpt.gap,
            gap_reason: excerpt.gap_reason,
            dropped_bytes: excerpt.dropped_bytes,
        };
        if candidate.text.len() > MAX_LOG_TEXT_BYTES {
            candidate.text = truncate_utf8(&candidate.text, MAX_LOG_TEXT_BYTES);
            candidate.truncated = true;
        }

        let mut connection = self.inner.lock().expect("state store poisoned");
        let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let sequence = allocate_sequence(&transaction)?;
        candidate.sequence = sequence;
        insert_stream_item(
            &transaction,
            sequence,
            "log_excerpt",
            Some(candidate.service_id),
            None,
            None,
            None,
            None,
            Some(wire_value(candidate.stream)?),
            &candidate.occurred_at,
            excerpt.occurred_at_ms,
            &candidate,
            "log_excerpt",
        )?;
        prune_logs_for_service_in_transaction(
            &transaction,
            service_key(candidate.service_id),
            retention_now_ms,
            limits,
        )?;
        transaction.commit()?;
        Ok(candidate)
    }

    pub fn log_excerpts_page(&self, query: &LogExcerptQuery) -> Result<LogPage> {
        let connection = self.inner.lock().expect("state store poisoned");
        let high_water = current_sequence(&connection)?;
        let pruned_through_sequence = log_pruned_through(&connection, query.service_id)?;
        let oldest_retained_sequence = connection
            .query_row(
                "SELECT MIN(sequence) FROM stream_item
                 WHERE kind = 'log_excerpt' AND service_id = ?1",
                params![service_key(query.service_id)],
                |row| row.get::<_, Option<i64>>(0),
            )?
            .and_then(|value| u64::try_from(value).ok());
        let retention_days = log_retention_days_from_connection(&connection)?;
        let mut statement = connection.prepare(
            "SELECT payload_json FROM stream_item
             WHERE kind = 'log_excerpt' AND service_id = ?1 AND sequence > ?2
             ORDER BY sequence ASC",
        )?;
        let rows = statement.query_map(
            params![service_key(query.service_id), to_i64(query.after)],
            |row| row.get::<_, String>(0),
        )?;
        let mut items = Vec::new();
        let mut payload_bytes = 0_usize;
        let mut has_more = false;
        for row in rows {
            let excerpt: LogExcerpt = serde_json::from_str(&row?)?;
            if items.len() >= query.limit.max(1) {
                has_more = true;
                break;
            }
            let serialized_bytes = serde_json::to_string(&excerpt)?.len();
            if payload_bytes.saturating_add(serialized_bytes) > query.max_bytes.max(1) {
                has_more = true;
                break;
            }
            payload_bytes = payload_bytes.saturating_add(serialized_bytes);
            items.push(excerpt);
        }
        Ok(LogPage {
            items,
            high_water_sequence: high_water,
            oldest_retained_sequence,
            pruned_through_sequence,
            gap: query.after < pruned_through_sequence || query.after > high_water,
            has_more,
            retention_days,
            retention_bytes: MAX_LOG_RETENTION_BYTES,
        })
    }

    pub fn replay_stream(&self, after: u64, through: u64) -> Result<StreamReplay> {
        let connection = self.inner.lock().expect("state store poisoned");
        let high_water = current_sequence(&connection)?;
        let as_of_sequence = high_water.min(through);
        let replay_floor_sequence = replay_floor(&connection)?;
        let mut statement = connection.prepare(
            "SELECT sequence, kind, payload_json
             FROM stream_item
             WHERE sequence > ?1 AND sequence <= ?2
               AND kind IN ('service_event', 'audit_entry', 'log_excerpt')
             ORDER BY sequence ASC",
        )?;
        let rows = statement.query_map(params![to_i64(after), to_i64(as_of_sequence)], |row| {
            Ok((
                row.get::<_, i64>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, String>(2)?,
            ))
        })?;
        let mut items = Vec::new();
        for row in rows {
            let (sequence, kind, payload_json) = row?;
            let payload: Value = serde_json::from_str(&payload_json).with_context(|| {
                format!("parse persisted stream payload at sequence {sequence}")
            })?;
            let event_type = match kind.as_str() {
                "service_event" => EventType::ServiceEvent,
                "audit_entry" => EventType::AuditEntry,
                "log_excerpt" => EventType::LogExcerpt,
                _ => continue,
            };
            items.push(EventEnvelope {
                protocol_version: PROTOCOL_VERSION.to_string(),
                protocol_major: PROTOCOL_MAJOR,
                sequence: u64::try_from(sequence).unwrap_or(0),
                event_type,
                payload,
            });
        }
        Ok(StreamReplay {
            items,
            as_of_sequence,
            replay_floor_sequence,
            replay_gap: after < replay_floor_sequence || after > as_of_sequence,
        })
    }

    pub fn service_events_page(&self, query: &ServiceEventQuery) -> Result<ServiceEventPage> {
        let connection = self.inner.lock().expect("state store poisoned");
        let as_of_sequence = current_sequence(&connection)?;
        let replay_floor_sequence = replay_floor(&connection)?;
        let mut statement = connection.prepare(
            "SELECT payload_json FROM stream_item
             WHERE kind = 'service_event' AND service_id = ?1 AND sequence > ?2
             ORDER BY sequence ASC",
        )?;
        let rows = statement.query_map(
            params![service_key(query.service_id), to_i64(query.after)],
            |row| row.get::<_, String>(0),
        )?;
        let mut events = Vec::new();
        for row in rows {
            let event: ServiceEvent = serde_json::from_str(&row?)?;
            if query.severity.is_some_and(|value| value != event.severity)
                || query
                    .failure_category
                    .is_some_and(|value| Some(value) != event.failure_category)
                || query.kind.is_some_and(|value| value != event.kind)
                || query
                    .operation_id
                    .as_ref()
                    .is_some_and(|value| event.operation_id.as_ref() != Some(value))
            {
                continue;
            }
            events.push(event);
            if events.len() > query.limit.max(1) {
                break;
            }
        }
        let has_more = events.len() > query.limit.max(1);
        if has_more {
            events.truncate(query.limit.max(1));
        }
        let next_cursor = has_more
            .then(|| events.last().map(|event| event.event_id))
            .flatten();
        Ok(ServiceEventPage {
            items: events,
            next_cursor,
            as_of_sequence,
            replay_floor_sequence,
            replay_gap: query.after < replay_floor_sequence || query.after > as_of_sequence,
        })
    }

    pub fn audit_entries_page(&self, query: &AuditEntryQuery) -> Result<AuditEntryPage> {
        let connection = self.inner.lock().expect("state store poisoned");
        let as_of_sequence = current_sequence(&connection)?;
        let replay_floor_sequence = replay_floor(&connection)?;
        let mut statement = connection.prepare(
            "SELECT payload_json FROM stream_item
             WHERE kind = 'audit_entry' AND service_id = ?1 AND sequence > ?2
             ORDER BY sequence ASC",
        )?;
        let rows = statement.query_map(
            params![service_key(query.service_id), to_i64(query.after)],
            |row| row.get::<_, String>(0),
        )?;
        let mut entries = Vec::new();
        for row in rows {
            let entry: AuditEntry = serde_json::from_str(&row?)?;
            if query.severity.is_some_and(|value| value != entry.severity)
                || query.outcome.is_some_and(|value| value != entry.outcome)
                || query.action.is_some_and(|value| value != entry.action)
                || query
                    .operation_id
                    .as_ref()
                    .is_some_and(|value| value != &entry.operation_id)
            {
                continue;
            }
            entries.push(entry);
            if entries.len() > query.limit.max(1) {
                break;
            }
        }
        let has_more = entries.len() > query.limit.max(1);
        if has_more {
            entries.truncate(query.limit.max(1));
        }
        let next_cursor = has_more
            .then(|| entries.last().map(|entry| entry.sequence))
            .flatten();
        Ok(AuditEntryPage {
            items: entries,
            next_cursor,
            as_of_sequence,
            replay_floor_sequence,
            replay_gap: query.after < replay_floor_sequence || query.after > as_of_sequence,
        })
    }

    pub fn prune_journal_at(&self, now_ms: u64, limits: RetentionLimits) -> Result<PruneResult> {
        let mut connection = self.inner.lock().expect("state store poisoned");
        let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let mut result = prune_in_transaction(&transaction, now_ms, limits)?;
        result.log_excerpts_deleted = prune_all_logs_in_transaction(&transaction, now_ms)?;
        transaction.commit()?;
        Ok(result)
    }
    pub fn append_network_readiness(
        &self,
        report: &NetworkReadinessReport,
        input_hash: &str,
    ) -> Result<NetworkReadinessState> {
        let checked_at_ms = DateTime::parse_from_rfc3339(&report.checked_at)
            .with_context(|| format!("parse Network Readiness timestamp {}", report.checked_at))?
            .timestamp_millis()
            .max(0) as u64;
        let report_json = serde_json::to_string(report)?;
        let mut connection = self.inner.lock().expect("state store poisoned");
        let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let sequence = allocate_sequence(&transaction)?;
        insert_stream_item(
            &transaction,
            sequence,
            "network_readiness",
            Some(ServiceId::Gateway),
            None,
            None,
            Some(wire_value(report.overall)?),
            None,
            None,
            &report.checked_at,
            checked_at_ms,
            report,
            "network_readiness",
        )?;
        let now = now_ms();
        transaction.execute(
            "INSERT INTO network_readiness_result(
                sequence, input_hash, lan_address, gateway_port, overall,
                checked_at_ms, report_json, created_at_ms
             ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
            params![
                to_i64(sequence),
                input_hash,
                report.input.lan_address,
                i64::from(report.input.gateway_port),
                wire_value(report.overall)?,
                to_i64(checked_at_ms),
                report_json,
                to_i64(now),
            ],
        )?;
        let result_id = transaction.last_insert_rowid();
        transaction.execute(
            "INSERT INTO network_readiness_latest(singleton, result_id, updated_at_ms)
             VALUES (1, ?1, ?2)
             ON CONFLICT(singleton) DO UPDATE SET
                result_id = excluded.result_id,
                updated_at_ms = excluded.updated_at_ms",
            params![result_id, to_i64(now)],
        )?;
        transaction.commit()?;
        Ok(NetworkReadinessState {
            result: Some(report.clone()),
            sequence: Some(sequence),
            input_hash: Some(input_hash.to_string()),
            stale: false,
        })
    }

    pub fn latest_network_readiness(
        &self,
        current_input_hash: &str,
    ) -> Result<NetworkReadinessState> {
        let connection = self.inner.lock().expect("state store poisoned");
        let row = connection
            .query_row(
                "SELECT result.sequence, result.input_hash, result.report_json
                 FROM network_readiness_latest AS latest
                 JOIN network_readiness_result AS result ON result.id = latest.result_id
                 WHERE latest.singleton = 1",
                [],
                |row| {
                    Ok((
                        row.get::<_, i64>(0)?,
                        row.get::<_, String>(1)?,
                        row.get::<_, String>(2)?,
                    ))
                },
            )
            .optional()?;
        let Some((sequence, input_hash, report_json)) = row else {
            return Ok(NetworkReadinessState {
                result: None,
                sequence: None,
                input_hash: None,
                stale: false,
            });
        };
        let report = serde_json::from_str::<NetworkReadinessReport>(&report_json)
            .context("decode persisted Network Readiness report")?;
        Ok(NetworkReadinessState {
            result: Some(report),
            sequence: Some(u64::try_from(sequence).context("invalid readiness sequence")?),
            input_hash: Some(input_hash.clone()),
            stale: input_hash != current_input_hash,
        })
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
                lan_address, supervisor_login_start, operations_app_login_start,
                updated_at_ms
             ) VALUES (1, 1, ?1, ?2, ?3, ?4, ?5, ?6)
             ON CONFLICT(id) DO NOTHING",
            params![
                i64::from(settings.health_interval_seconds),
                i64::from(settings.log_retention_days),
                settings.lan_address,
                i64::from(settings.supervisor_login_start),
                i64::from(settings.operations_app_login_start),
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
                lan_address, supervisor_login_start, operations_app_login_start,
                updated_at_ms
             ) VALUES (1, 1, ?1, ?2, ?3, ?4, ?5, ?6)
             ON CONFLICT(id) DO UPDATE SET
                revision = app_settings.revision + 1,
                health_interval_seconds = excluded.health_interval_seconds,
                log_retention_days = excluded.log_retention_days,
                lan_address = excluded.lan_address,
                supervisor_login_start = excluded.supervisor_login_start,
               operations_app_login_start = excluded.operations_app_login_start,
                updated_at_ms = excluded.updated_at_ms",
            params![
                i64::from(settings.health_interval_seconds),
                i64::from(settings.log_retention_days),
                settings.lan_address,
                i64::from(settings.supervisor_login_start),
                i64::from(settings.operations_app_login_start),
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

impl StreamJournal for StateStore {
    fn allocate_stream_sequence(&self) -> Result<u64> {
        StateStore::allocate_stream_sequence(self)
    }

    fn current_stream_sequence(&self) -> Result<u64> {
        StateStore::current_stream_sequence(self)
    }

    fn append_service_event(&self, event: NewServiceEvent) -> Result<ServiceEvent> {
        StateStore::append_service_event(self, event)
    }

    fn append_audit_entry(&self, entry: AuditEntry) -> Result<AuditEntry> {
        StateStore::append_audit_entry(self, entry)
    }

    fn append_log_excerpt(&self, excerpt: NewLogExcerpt) -> Result<LogExcerpt> {
        StateStore::append_log_excerpt(self, excerpt)
    }

    fn log_excerpts_page(&self, query: &LogExcerptQuery) -> Result<LogPage> {
        StateStore::log_excerpts_page(self, query)
    }

    fn replay_stream(&self, after: u64, through: u64) -> Result<StreamReplay> {
        StateStore::replay_stream(self, after, through)
    }

    fn service_events_page(&self, query: &ServiceEventQuery) -> Result<ServiceEventPage> {
        StateStore::service_events_page(self, query)
    }

    fn audit_entries_page(&self, query: &AuditEntryQuery) -> Result<AuditEntryPage> {
        StateStore::audit_entries_page(self, query)
    }

    fn prune_journal_at(&self, now_ms: u64, limits: RetentionLimits) -> Result<PruneResult> {
        StateStore::prune_journal_at(self, now_ms, limits)
    }
}

fn allocate_sequence(transaction: &Transaction<'_>) -> Result<u64> {
    transaction.execute(
        "UPDATE stream_sequence SET next_sequence = next_sequence + 1 WHERE singleton = 1",
        [],
    )?;
    let sequence = transaction.query_row(
        "SELECT next_sequence FROM stream_sequence WHERE singleton = 1",
        [],
        |row| row.get::<_, i64>(0),
    )?;
    Ok(u64::try_from(sequence).unwrap_or(0))
}

fn current_sequence(connection: &Connection) -> Result<u64> {
    let sequence = connection.query_row(
        "SELECT next_sequence FROM stream_sequence WHERE singleton = 1",
        [],
        |row| row.get::<_, i64>(0),
    )?;
    Ok(u64::try_from(sequence).unwrap_or(0))
}

fn replay_floor(connection: &Connection) -> Result<u64> {
    let value = connection
        .query_row(
            "SELECT value FROM app_meta WHERE key = 'replay_floor_sequence'",
            [],
            |row| row.get::<_, String>(0),
        )
        .optional()?;
    Ok(value
        .and_then(|value| value.parse::<u64>().ok())
        .unwrap_or(0))
}

#[allow(clippy::too_many_arguments)]
fn insert_stream_item<T: Serialize>(
    transaction: &Transaction<'_>,
    sequence: u64,
    kind: &str,
    service_id: Option<ServiceId>,
    operation_id: Option<&str>,
    client_operation_id: Option<&str>,
    severity: Option<&str>,
    failure_category: Option<&str>,
    event_kind: Option<&str>,
    occurred_at: &str,
    occurred_at_ms: u64,
    payload: &T,
    retention_class: &str,
) -> Result<()> {
    let payload_json = serde_json::to_string(payload)?;
    transaction.execute(
        "INSERT INTO stream_item(
             sequence, kind, service_id, operation_id, client_operation_id,
             severity, failure_category, event_kind, occurred_at, occurred_at_ms,
             payload_json, payload_bytes, redaction_version, retention_class
         ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14)",
        params![
            to_i64(sequence),
            kind,
            service_id.map(service_key),
            operation_id,
            client_operation_id,
            severity,
            failure_category,
            event_kind,
            occurred_at,
            to_i64(occurred_at_ms),
            payload_json,
            i64::try_from(payload_json.len()).unwrap_or(i64::MAX),
            REDACTION_VERSION,
            retention_class,
        ],
    )?;
    Ok(())
}

fn log_retention_days_from_connection(connection: &Connection) -> Result<u8> {
    let value = connection
        .query_row(
            "SELECT log_retention_days FROM app_settings WHERE id = 1",
            [],
            |row| row.get::<_, i64>(0),
        )
        .optional()?;
    Ok(value
        .and_then(|value| u8::try_from(value).ok())
        .filter(|value| (1..=7).contains(value))
        .unwrap_or(DEFAULT_LOG_RETENTION_DAYS))
}

fn log_retention_limits_from_connection(connection: &Connection) -> Result<LogRetentionLimits> {
    let days = u64::from(log_retention_days_from_connection(connection)?);
    Ok(LogRetentionLimits {
        max_age: Duration::from_secs(days * 24 * 60 * 60),
        max_bytes: MAX_LOG_RETENTION_BYTES,
    })
}

fn log_pruned_through(connection: &Connection, service_id: ServiceId) -> Result<u64> {
    let value = connection
        .query_row(
            "SELECT pruned_through_sequence FROM service_log_retention WHERE service_id = ?1",
            params![service_key(service_id)],
            |row| row.get::<_, i64>(0),
        )
        .optional()?;
    Ok(value
        .and_then(|value| u64::try_from(value).ok())
        .unwrap_or(0))
}

pub(crate) fn truncate_utf8(value: &str, maximum_bytes: usize) -> String {
    if value.len() <= maximum_bytes {
        return value.to_string();
    }
    let mut end = maximum_bytes;
    while end > 0 && !value.is_char_boundary(end) {
        end -= 1;
    }
    value[..end].to_string()
}

fn prune_logs_for_service_in_transaction(
    transaction: &Transaction<'_>,
    service_key_value: &str,
    now_ms: u64,
    limits: LogRetentionLimits,
) -> Result<u64> {
    let cutoff = now_ms.saturating_sub(limits.max_age.as_millis().min(u64::MAX as u128) as u64);
    let mut deleted = Vec::<(u64, u64)>::new();
    {
        let mut statement = transaction.prepare(
            "DELETE FROM stream_item
             WHERE kind = 'log_excerpt' AND service_id = ?1 AND occurred_at_ms < ?2
             RETURNING sequence, payload_bytes",
        )?;
        let rows = statement.query_map(params![service_key_value, to_i64(cutoff)], |row| {
            Ok((
                u64::try_from(row.get::<_, i64>(0)?).unwrap_or(0),
                u64::try_from(row.get::<_, i64>(1)?).unwrap_or(0),
            ))
        })?;
        for row in rows {
            deleted.push(row?);
        }
    }

    let mut total_bytes = {
        let value = transaction.query_row(
            "SELECT COALESCE(SUM(payload_bytes), 0) FROM stream_item
             WHERE kind = 'log_excerpt' AND service_id = ?1",
            params![service_key_value],
            |row| row.get::<_, i64>(0),
        )?;
        u64::try_from(value).unwrap_or(0)
    };
    while total_bytes > limits.max_bytes {
        let oldest = transaction
            .query_row(
                "SELECT sequence, payload_bytes FROM stream_item
                 WHERE kind = 'log_excerpt' AND service_id = ?1
                 ORDER BY sequence ASC LIMIT 1",
                params![service_key_value],
                |row| Ok((row.get::<_, i64>(0)?, row.get::<_, i64>(1)?)),
            )
            .optional()?;
        let Some((sequence, bytes)) = oldest else {
            break;
        };
        transaction.execute(
            "DELETE FROM stream_item WHERE sequence = ?1",
            params![sequence],
        )?;
        let sequence = u64::try_from(sequence).unwrap_or(0);
        let bytes = u64::try_from(bytes).unwrap_or(0);
        total_bytes = total_bytes.saturating_sub(bytes);
        deleted.push((sequence, bytes));
    }

    if deleted.is_empty() {
        return Ok(0);
    }
    let highest = deleted
        .iter()
        .map(|(sequence, _)| *sequence)
        .max()
        .unwrap_or(0);
    let dropped = deleted.iter().map(|(_, bytes)| *bytes).sum::<u64>();
    transaction.execute(
        "INSERT INTO service_log_retention(
             service_id, pruned_through_sequence, pruned_through_at_ms, dropped_bytes
         ) VALUES (?1, ?2, ?3, ?4)
         ON CONFLICT(service_id) DO UPDATE SET
             pruned_through_sequence = MAX(pruned_through_sequence, excluded.pruned_through_sequence),
             pruned_through_at_ms = excluded.pruned_through_at_ms,
             dropped_bytes = dropped_bytes + excluded.dropped_bytes",
        params![
            service_key_value,
            to_i64(highest),
            to_i64(now_ms),
            i64::try_from(dropped).unwrap_or(i64::MAX)
        ],
    )?;
    let current_floor = replay_floor_transaction(transaction)?;
    if highest > current_floor {
        transaction.execute(
            "INSERT INTO app_meta(key, value) VALUES ('replay_floor_sequence', ?1)
             ON CONFLICT(key) DO UPDATE SET value = excluded.value",
            params![highest.to_string()],
        )?;
    }
    Ok(deleted.len() as u64)
}

fn prune_all_logs_in_transaction(transaction: &Transaction<'_>, now_ms: u64) -> Result<u64> {
    let limits = log_retention_limits_from_connection(transaction)?;
    let mut service_ids = Vec::new();
    {
        let mut statement = transaction.prepare(
            "SELECT DISTINCT service_id FROM stream_item
             WHERE kind = 'log_excerpt' AND service_id IS NOT NULL",
        )?;
        let rows = statement.query_map([], |row| row.get::<_, String>(0))?;
        for row in rows {
            service_ids.push(row?);
        }
    }
    let mut deleted = 0_u64;
    for service_id in service_ids {
        deleted = deleted.saturating_add(prune_logs_for_service_in_transaction(
            transaction,
            &service_id,
            now_ms,
            limits,
        )?);
    }
    Ok(deleted)
}

fn prune_in_transaction(
    transaction: &Transaction<'_>,
    now_ms: u64,
    limits: RetentionLimits,
) -> Result<PruneResult> {
    let mut deleted = Vec::new();
    deleted.extend(prune_kind(
        transaction,
        "service_event",
        now_ms,
        limits.service_event_age,
        limits.service_event_rows,
    )?);
    deleted.extend(prune_kind(
        transaction,
        "audit_entry",
        now_ms,
        limits.audit_age,
        limits.audit_rows,
    )?);
    let service_events_deleted = deleted
        .iter()
        .filter(|(kind, _)| *kind == "service_event")
        .count() as u64;
    let audit_entries_deleted = deleted
        .iter()
        .filter(|(kind, _)| *kind == "audit_entry")
        .count() as u64;
    let highest_deleted = deleted
        .iter()
        .map(|(_, sequence)| *sequence)
        .max()
        .unwrap_or(0);
    let current_floor = replay_floor_transaction(transaction)?;
    let replay_floor_sequence = current_floor.max(highest_deleted);
    if replay_floor_sequence > current_floor {
        transaction.execute(
            "INSERT INTO app_meta(key, value) VALUES ('replay_floor_sequence', ?1)
             ON CONFLICT(key) DO UPDATE SET value = excluded.value",
            params![replay_floor_sequence.to_string()],
        )?;
    }
    Ok(PruneResult {
        service_events_deleted,
        audit_entries_deleted,
        log_excerpts_deleted: 0,
        replay_floor_sequence,
    })
}

fn prune_kind(
    transaction: &Transaction<'_>,
    kind: &str,
    now_ms: u64,
    age: Duration,
    maximum_rows: usize,
) -> Result<Vec<(&'static str, u64)>> {
    let cutoff = now_ms.saturating_sub(age.as_millis().min(u64::MAX as u128) as u64);
    let mut deleted = Vec::new();
    {
        let mut statement = transaction.prepare(
            "DELETE FROM stream_item
             WHERE kind = ?1 AND occurred_at_ms < ?2
             RETURNING sequence",
        )?;
        let rows =
            statement.query_map(params![kind, to_i64(cutoff)], |row| row.get::<_, i64>(0))?;
        for row in rows {
            deleted.push((kind_key(kind), u64::try_from(row?).unwrap_or(0)));
        }
    }
    let remaining = transaction.query_row(
        "SELECT COUNT(*) FROM stream_item WHERE kind = ?1",
        params![kind],
        |row| row.get::<_, i64>(0),
    )?;
    let excess = usize::try_from(remaining)
        .unwrap_or(usize::MAX)
        .saturating_sub(maximum_rows);
    if excess > 0 {
        let mut statement = transaction.prepare(
            "DELETE FROM stream_item
             WHERE sequence IN (
                 SELECT sequence FROM stream_item
                 WHERE kind = ?1
                 ORDER BY sequence ASC
                 LIMIT ?2
             )
             RETURNING sequence",
        )?;
        let rows = statement.query_map(
            params![kind, i64::try_from(excess).unwrap_or(i64::MAX)],
            |row| row.get::<_, i64>(0),
        )?;
        for row in rows {
            deleted.push((kind_key(kind), u64::try_from(row?).unwrap_or(0)));
        }
    }
    Ok(deleted)
}

fn replay_floor_transaction(transaction: &Transaction<'_>) -> Result<u64> {
    let value = transaction
        .query_row(
            "SELECT value FROM app_meta WHERE key = 'replay_floor_sequence'",
            [],
            |row| row.get::<_, String>(0),
        )
        .optional()?;
    Ok(value
        .and_then(|value| value.parse::<u64>().ok())
        .unwrap_or(0))
}

fn operation_status_key(status: OperationStatus) -> &'static str {
    match status {
        OperationStatus::Queued => "queued",
        OperationStatus::Running => "running",
        OperationStatus::WaitingForUserChoice => "waiting-for-user-choice",
        OperationStatus::Succeeded => "succeeded",
        OperationStatus::Failed => "failed",
        OperationStatus::Cancelled => "cancelled",
        OperationStatus::StopTimedOut => "stop-timed-out",
    }
}

fn wire_value<T: Serialize>(value: T) -> Result<&'static str> {
    let serialized = serde_json::to_value(value)?;
    let value = serialized
        .as_str()
        .context("expected enum value to serialize as a string")?;
    Ok(match value {
        "info" => "info",
        "warning" => "warning",
        "error" => "error",
        "lifecycle" => "lifecycle",
        "health" => "health",
        "process" => "process",
        "stdout" => "stdout",
        "stderr" => "stderr",
        "high" => "high",
        "succeeded" => "succeeded",
        "failed" => "failed",
        "inspect" => "inspect",
        "start" => "start",
        "stop" => "stop",
        "restart" => "restart",
        "force-stop" => "force-stop",
        "rollback" => "rollback",
        "start-all" => "start-all",
        "stop-all" => "stop-all",
        "gateway_unreachable" => "gateway_unreachable",
        "gateway_invalid_response" => "gateway_invalid_response",
        "host_agent_unreachable" => "host_agent_unreachable",
        "host_agent_invalid_response" => "host_agent_invalid_response",
        "host_agent_gateway_disconnected" => "host_agent_gateway_disconnected",
        "codex_cli_missing" => "codex_cli_missing",
        "codex_not_authenticated" => "codex_not_authenticated",
        "app_server_start_failed" => "app_server_start_failed",
        "app_server_crashed" => "app_server_crashed",
        "app_server_incompatible" => "app_server_incompatible",
        "configuration_invalid" => "configuration_invalid",
        "insufficient_privileges" => "insufficient_privileges",
        "unknown_failure" => "unknown_failure",
        "pass" => "pass",
        "partial" => "partial",
        "fail" => "fail",
        other => bail!("unexpected wire enum value {other}"),
    })
}

fn kind_key(kind: &str) -> &'static str {
    match kind {
        "service_event" => "service_event",
        "audit_entry" => "audit_entry",
        "log_excerpt" => "log_excerpt",
        _ => "other",
    }
}

fn iso_timestamp(timestamp_ms: u64) -> String {
    DateTime::from_timestamp_millis(i64::try_from(timestamp_ms).unwrap_or(i64::MAX))
        .unwrap_or_else(Utc::now)
        .to_rfc3339_opts(SecondsFormat::Millis, true)
}

fn to_i64(value: u64) -> i64 {
    i64::try_from(value).unwrap_or(i64::MAX)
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
    let latest_attempt = latest_attempt_from_connection(connection, service_id)?;
    let failed_attempt = latest_attempt.filter(|attempt| {
        matches!(
            attempt.status,
            ConfigurationAttemptStatus::Failed | ConfigurationAttemptStatus::Interrupted
        )
    });
    let restart_required = service_running
        && pointers.pending_revision_id.is_some()
        && pointers.pending_revision_id != pointers.active_revision_id;
    let rollback_available = failed_attempt.is_some()
        && pointers.lkg_revision_id.is_some()
        && pointers.lkg_revision_id != pointers.active_revision_id;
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
                    lan_address, supervisor_login_start, operations_app_login_start,
                    updated_at_ms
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
                    row.get::<_, i64>(6)?,
                ))
            },
        )
        .optional()?
        .context("global settings have not been bootstrapped")?;
    let settings = GlobalSettings {
        health_interval_seconds: u16::try_from(row.1).context("invalid health interval setting")?,
        log_retention_days: u8::try_from(row.2).context("invalid log retention setting")?,
        lan_address: row.3,
        supervisor_login_start: row.4 != 0,
        operations_app_login_start: row.5 != 0,
    };
    Ok(GlobalSettingsState {
        revision: u64::try_from(row.0).context("invalid global settings revision")?,
        updated_at: timestamp_from_ms(row.6),
        effects: settings_effects(&settings),
        settings,
    })
}

fn settings_effects(settings: &GlobalSettings) -> GlobalSettingsEffects {
    GlobalSettingsEffects {
        health_interval: SettingEffect {
            status: SettingEffectStatus::Applied,
            message: format!(
                "Health probes use {} seconds after the next scheduling wake-up.",
                settings.health_interval_seconds
            ),
        },
        log_retention: SettingEffect {
            status: SettingEffectStatus::Applied,
            message: format!(
                "Redacted Log Excerpts are retained for {} days and pruned on every append plus the hourly retention sweep.",
                settings.log_retention_days
            ),
        },
        supervisor_login_start: StartupSettingEffect {
            requested: settings.supervisor_login_start,
            observed: None,
            status: SettingEffectStatus::Unsupported,
            message: "Task Scheduler trigger evidence is provided by the running Supervisor settings service.".to_string(),
        },
        operations_app_login_start: StartupSettingEffect {
            requested: settings.operations_app_login_start,
            observed: None,
            status: SettingEffectStatus::Unsupported,
            message: "Task Scheduler trigger evidence is provided by the running Supervisor settings service.".to_string(),
        },
    }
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

fn notification_delivery_state_key(state: NotificationDeliveryState) -> &'static str {
    match state {
        NotificationDeliveryState::Pending => "pending",
        NotificationDeliveryState::Delivered => "delivered",
        NotificationDeliveryState::Failed => "failed",
        NotificationDeliveryState::Unavailable => "unavailable",
        NotificationDeliveryState::Timeout => "timeout",
        NotificationDeliveryState::DeliveryUnknown => "delivery_unknown",
    }
}

fn parse_notification_delivery_state(value: &str) -> Result<NotificationDeliveryState> {
    match value {
        "pending" => Ok(NotificationDeliveryState::Pending),
        "delivered" => Ok(NotificationDeliveryState::Delivered),
        "failed" => Ok(NotificationDeliveryState::Failed),
        "unavailable" => Ok(NotificationDeliveryState::Unavailable),
        "timeout" => Ok(NotificationDeliveryState::Timeout),
        "delivery_unknown" => Ok(NotificationDeliveryState::DeliveryUnknown),
        other => bail!("unknown notification delivery state {other}"),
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
        other => bail!("unknown desired state {other}"),
    }
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis()
        .min(u64::MAX as u128) as u64
}
