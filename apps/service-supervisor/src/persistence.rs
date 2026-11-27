use std::collections::HashSet;
use std::fs;
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use anyhow::{Context, Result, bail};
use chrono::{DateTime, SecondsFormat, Utc};
use rusqlite::{Connection, OptionalExtension, Transaction, TransactionBehavior, params};
use serde::Serialize;
use serde_json::Value;

use crate::operations_contract::{
    AuditEntry, AuditEntryPage, AuditOutcome, AuditSeverity, DesiredState, EventEnvelope,
    EventSeverity, EventType, FailureCategory, HealthState, LifecycleState, OperationAction,
    OperationStatus, PROTOCOL_MAJOR, PROTOCOL_VERSION, ServiceEvent, ServiceEventKind,
    ServiceEventPage, ServiceId, ServiceOperation, StackStepStatus,
};
use crate::redaction::{REDACTION_VERSION, redact_text};

pub trait JournalPort: Send + Sync {
    fn append(&self, record: &JournalRecord) -> Result<()>;
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum JournalKind {
    DesiredState,
    RecoveryAttempt,
    RecoveryExhausted,
    RecoveryReset,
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
        event.message = redact_text(&event.message);
        event.operation_id = event.operation_id.map(|value| redact_text(&value));
        event.client_operation_id = event.client_operation_id.map(|value| redact_text(&value));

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
            message: redact_text(&entry.message),
            operation_id: redact_text(&entry.operation_id),
            client_operation_id: redact_text(&entry.client_operation_id),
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

    pub fn replay_stream(&self, after: u64, through: u64) -> Result<StreamReplay> {
        let connection = self.inner.lock().expect("state store poisoned");
        let high_water = current_sequence(&connection)?;
        let as_of_sequence = high_water.min(through);
        let replay_floor_sequence = replay_floor(&connection)?;
        let mut statement = connection.prepare(
            "SELECT sequence, kind, payload_json
             FROM stream_item
             WHERE sequence > ?1 AND sequence <= ?2
               AND kind IN ('service_event', 'audit_entry')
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
        let result = prune_in_transaction(&transaction, now_ms, limits)?;
        transaction.commit()?;
        Ok(result)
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
        "high" => "high",
        "succeeded" => "succeeded",
        "failed" => "failed",
        "inspect" => "inspect",
        "start" => "start",
        "stop" => "stop",
        "restart" => "restart",
        "force-stop" => "force-stop",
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
        other => bail!("unexpected wire enum value {other}"),
    })
}

fn kind_key(kind: &str) -> &'static str {
    match kind {
        "service_event" => "service_event",
        "audit_entry" => "audit_entry",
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
