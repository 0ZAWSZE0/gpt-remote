use std::fs;
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use anyhow::{Context, Result};
use rusqlite::{Connection, OptionalExtension, params};

use crate::operations_contract::{
    DesiredState, OperationAction, OperationStatus, ServiceId, ServiceOperation, StackStepStatus,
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
        let current_version = connection.query_row(
            "SELECT COALESCE(MAX(version), 0) FROM schema_migrations",
            [],
            |row| row.get::<_, i64>(0),
        )?;
        for (version, sql) in MIGRATIONS {
            if *version <= current_version {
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
            let now = timestamp();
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

fn timestamp() -> String {
    chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Millis, true)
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
