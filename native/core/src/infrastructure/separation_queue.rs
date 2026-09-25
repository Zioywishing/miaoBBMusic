//! Durable, single-producer queue. A dedicated DB keeps legacy task data untouched.
use std::path::Path;
use std::sync::Mutex;

use rusqlite::{Connection, OptionalExtension, TransactionBehavior, params};
use uuid::Uuid;

use crate::application::separation::{SeparationTaskRepository, TaskError};
use crate::domain::separation::{SeparationIdentity, SeparationState, SeparationTask, WorkerLease};

pub struct SqliteSeparationQueue {
    connection: Mutex<Connection>,
}

fn db(error: rusqlite::Error) -> TaskError {
    TaskError::Storage(error.to_string())
}

impl SqliteSeparationQueue {
    pub fn open(path: &Path) -> Result<Self, TaskError> {
        let connection = Connection::open(path).map_err(db)?;
        connection
            .busy_timeout(std::time::Duration::from_secs(5))
            .map_err(db)?;
        connection
            .execute_batch(
                "PRAGMA journal_mode=WAL; PRAGMA synchronous=FULL; PRAGMA foreign_keys=ON;
            CREATE TABLE IF NOT EXISTS queue_metadata(version INTEGER NOT NULL);
            INSERT INTO queue_metadata SELECT 1 WHERE NOT EXISTS(SELECT 1 FROM queue_metadata);
        ",
            )
            .map_err(db)?;
        let version: i64 = connection
            .query_row("SELECT version FROM queue_metadata", [], |row| row.get(0))
            .map_err(db)?;
        if version != 1 {
            return Err(TaskError::Invalid(
                "unsupported task database version".into(),
            ));
        }
        connection.execute_batch("CREATE TABLE IF NOT EXISTS separation_tasks(
            id TEXT PRIMARY KEY, artifact_key TEXT NOT NULL UNIQUE, identity_json TEXT NOT NULL,
            state TEXT NOT NULL CHECK(state IN ('queued','running','paused','completed','cancelled','failed')),
            priority INTEGER NOT NULL, generation INTEGER NOT NULL DEFAULT 0, revision INTEGER NOT NULL DEFAULT 1,
            checkpoint INTEGER NOT NULL DEFAULT 0, stop_requested TEXT, error TEXT,
            owner TEXT, lease_until INTEGER, queued_at INTEGER NOT NULL);
            CREATE TABLE IF NOT EXISTS separation_requests(id TEXT PRIMARY KEY, task_id TEXT NOT NULL REFERENCES separation_tasks(id));
            CREATE INDEX IF NOT EXISTS separation_ready ON separation_tasks(state,queued_at);
            CREATE TABLE IF NOT EXISTS separation_commands_v1(request_id TEXT PRIMARY KEY, fingerprint TEXT NOT NULL, result_json TEXT NOT NULL);
        ").map_err(db)?;
        super::task_changes::initialize(&connection, "separation_tasks").map_err(db)?;
        Ok(Self {
            connection: Mutex::new(connection),
        })
    }

    pub fn changes(&self, after: i64) -> Result<super::task_changes::Changes, TaskError> {
        let connection = self
            .connection
            .lock()
            .map_err(|e| TaskError::Storage(e.to_string()))?;
        super::task_changes::read(&connection, after)
    }
    pub fn has_pending(&self) -> Result<bool, TaskError> {
        let connection = self
            .connection
            .lock()
            .map_err(|_| TaskError::Storage("queue lock poisoned".into()))?;
        connection
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM separation_tasks WHERE state IN ('queued','running'))",
                [],
                |r| r.get(0),
            )
            .map_err(db)
    }
    /// Platform lifetime loss requeues owned work and immediately fences old callbacks.
    pub fn interrupt_owner(&self, owner: &str) -> Result<(), TaskError> {
        let connection = self
            .connection
            .lock()
            .map_err(|_| TaskError::Storage("queue lock poisoned".into()))?;
        connection.execute("UPDATE separation_tasks SET state=CASE stop_requested WHEN 'cancel' THEN 'cancelled' WHEN 'pause' THEN 'paused' ELSE 'queued' END,stop_requested=NULL,owner=NULL,lease_until=NULL,revision=revision+1 WHERE state='running' AND owner=?1",[owner]).map_err(db)?;
        Ok(())
    }

    /// Disk pressure requires remediation. Requeuing after temporary decode files
    /// disappear would immediately restart the same oversized job forever.
    pub fn pause_owner_for_disk_budget(&self, owner: &str) -> Result<(), TaskError> {
        let connection = self
            .connection
            .lock()
            .map_err(|_| TaskError::Storage("queue lock poisoned".into()))?;
        connection.execute("UPDATE separation_tasks SET state=CASE stop_requested WHEN 'cancel' THEN 'cancelled' ELSE 'paused' END,error=CASE stop_requested WHEN 'cancel' THEN NULL ELSE 'DISK_BUDGET_EXHAUSTED' END,stop_requested=NULL,owner=NULL,lease_until=NULL,revision=revision+1 WHERE state='running' AND owner=?1", [owner]).map_err(db)?;
        Ok(())
    }

    /// Command effects and the idempotency receipt commit in the same database transaction.
    pub fn command(
        &self,
        id: &str,
        operation: &str,
        revision: i64,
        request: &str,
        now: i64,
    ) -> Result<SeparationTask, TaskError> {
        if request.is_empty()
            || request.len() > 256
            || revision < 1
            || now < 0
            || !["pause", "cancel", "resume"].contains(&operation)
        {
            return Err(TaskError::Invalid("invalid task command".into()));
        }
        let fingerprint = serde_json::to_string(&(id, operation, revision))
            .map_err(|e| TaskError::Storage(e.to_string()))?;
        let mut connection = self
            .connection
            .lock()
            .map_err(|_| TaskError::Storage("queue lock poisoned".into()))?;
        let tx = connection
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(db)?;
        let previous: Option<(String, String)> = tx
            .query_row(
                "SELECT fingerprint,result_json FROM separation_commands_v1 WHERE request_id=?1",
                [request],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()
            .map_err(db)?;
        if let Some((old, result)) = previous {
            if old != fingerprint {
                return Err(TaskError::Conflict);
            }
            return serde_json::from_str(&result).map_err(|e| TaskError::Storage(e.to_string()));
        }
        let changed = if operation == "resume" {
            tx.execute("UPDATE separation_tasks SET state='queued',error=NULL,stop_requested=NULL,revision=revision+1,queued_at=?1 WHERE id=?2 AND revision=?3 AND state IN ('paused','cancelled','failed')",params![now,id,revision]).map_err(db)?
        } else {
            let terminal = if operation == "cancel" {
                "cancelled"
            } else {
                "paused"
            };
            tx.execute("UPDATE separation_tasks SET state=CASE WHEN state='running' THEN state ELSE ?1 END,stop_requested=CASE WHEN state='running' THEN ?2 ELSE NULL END,revision=revision+1 WHERE id=?3 AND revision=?4 AND state IN ('queued','running','paused') AND (stop_requested IS NULL OR stop_requested!='cancel')",params![terminal,operation,id,revision]).map_err(db)?
        };
        if changed != 1 {
            return Err(TaskError::Conflict);
        }
        let result = Self::read(&tx, id)?;
        tx.execute(
            "INSERT INTO separation_commands_v1 VALUES(?1,?2,?3)",
            params![
                request,
                fingerprint,
                serde_json::to_string(&result).map_err(|e| TaskError::Storage(e.to_string()))?
            ],
        )
        .map_err(db)?;
        tx.commit().map_err(db)?;
        Ok(result)
    }

    pub fn get_by_artifact(&self, key: &str) -> Result<SeparationTask, TaskError> {
        let connection = self
            .connection
            .lock()
            .map_err(|_| TaskError::Storage("queue lock poisoned".into()))?;
        let id: String = connection
            .query_row(
                "SELECT id FROM separation_tasks WHERE artifact_key=?1",
                [key],
                |row| row.get(0),
            )
            .optional()
            .map_err(db)?
            .ok_or(TaskError::NotFound)?;
        Self::read(&connection, &id)
    }

    fn read(connection: &Connection, id: &str) -> Result<SeparationTask, TaskError> {
        let row=connection.query_row("SELECT artifact_key,identity_json,state,priority,generation,revision,checkpoint,stop_requested,error FROM separation_tasks WHERE id=?1",[id],|row| {
            Ok((row.get::<_,String>(0)?,row.get::<_,String>(1)?,row.get::<_,String>(2)?,row.get::<_,i32>(3)?,row.get::<_,i64>(4)?,row.get::<_,i64>(5)?,row.get::<_,i64>(6)?,row.get::<_,Option<String>>(7)?,row.get::<_,Option<String>>(8)?))
        }).optional().map_err(db)?.ok_or(TaskError::NotFound)?;
        Ok(SeparationTask {
            task_id: id.into(),
            artifact_key: row.0,
            identity: serde_json::from_str(&row.1)
                .map_err(|e| TaskError::Storage(e.to_string()))?,
            state: match row.2.as_str() {
                "queued" => SeparationState::Queued,
                "running" => SeparationState::Running,
                "paused" => SeparationState::Paused,
                "completed" => SeparationState::Completed,
                "cancelled" => SeparationState::Cancelled,
                "failed" => SeparationState::Failed,
                _ => return Err(TaskError::Storage("invalid persisted state".into())),
            },
            priority: row.3,
            generation: row.4,
            revision: row.5,
            checkpoint: u64::try_from(row.6)
                .map_err(|_| TaskError::Storage("negative checkpoint".into()))?,
            stop_requested: row.7,
            error: row.8,
        })
    }

    fn finish(
        &self,
        lease: &WorkerLease,
        state: &str,
        error: Option<&str>,
        now_ms: i64,
    ) -> Result<SeparationTask, TaskError> {
        let connection = self
            .connection
            .lock()
            .map_err(|_| TaskError::Storage("queue lock poisoned".into()))?;
        let changed=connection.execute("UPDATE separation_tasks SET state=?1,error=?2,owner=NULL,lease_until=NULL,revision=revision+1 WHERE id=?3 AND generation=?4 AND owner=?5 AND state='running' AND lease_until>?6 AND stop_requested IS NULL",params![state,error,lease.task.task_id,lease.task.generation,lease.owner,now_ms]).map_err(db)?;
        if changed != 1 {
            return Err(TaskError::Conflict);
        }
        Self::read(&connection, &lease.task.task_id)
    }
}

impl SeparationTaskRepository for SqliteSeparationQueue {
    fn ensure(
        &self,
        identity: &SeparationIdentity,
        request_id: &str,
        priority: i32,
        now_ms: i64,
    ) -> Result<SeparationTask, TaskError> {
        if request_id.is_empty()
            || request_id.len() > 256
            || !(0..=100).contains(&priority)
            || now_ms < 0
        {
            return Err(TaskError::Invalid(
                "invalid request id, priority or time".into(),
            ));
        }
        let key = identity
            .artifact_key()
            .map_err(|e| TaskError::Invalid(e.into()))?;
        let mut connection = self
            .connection
            .lock()
            .map_err(|_| TaskError::Storage("queue lock poisoned".into()))?;
        let tx = connection
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(db)?;
        let existing: Option<String> = tx
            .query_row(
                "SELECT task_id FROM separation_requests WHERE id=?1",
                [request_id],
                |row| row.get(0),
            )
            .optional()
            .map_err(db)?;
        if let Some(id) = existing {
            let task = Self::read(&tx, &id)?;
            if task.artifact_key != key {
                return Err(TaskError::Conflict);
            }
            tx.commit().map_err(db)?;
            return Ok(task);
        }
        let id = Uuid::new_v4().to_string();
        let identity_json =
            serde_json::to_string(identity).map_err(|e| TaskError::Invalid(e.to_string()))?;
        tx.execute("INSERT INTO separation_tasks(id,artifact_key,identity_json,state,priority,queued_at) VALUES(?1,?2,?3,'queued',?4,?5) ON CONFLICT(artifact_key) DO UPDATE SET priority=MAX(priority,excluded.priority),revision=revision+1",params![id,key,identity_json,priority,now_ms]).map_err(db)?;
        let id: String = tx
            .query_row(
                "SELECT id FROM separation_tasks WHERE artifact_key=?1",
                [key],
                |row| row.get(0),
            )
            .map_err(db)?;
        tx.execute(
            "INSERT INTO separation_requests(id,task_id) VALUES(?1,?2)",
            params![request_id, id],
        )
        .map_err(db)?;
        let result = Self::read(&tx, &id)?;
        tx.commit().map_err(db)?;
        Ok(result)
    }

    fn get(&self, task_id: &str) -> Result<SeparationTask, TaskError> {
        let connection = self
            .connection
            .lock()
            .map_err(|_| TaskError::Storage("queue lock poisoned".into()))?;
        Self::read(&connection, task_id)
    }

    fn release_request(&self, request_id: &str) -> Result<(), TaskError> {
        self.connection
            .lock()
            .map_err(|_| TaskError::Storage("queue lock poisoned".into()))?
            .execute("DELETE FROM separation_requests WHERE id=?1", [request_id])
            .map_err(db)?;
        Ok(())
    }

    fn claim(
        &self,
        owner: &str,
        now_ms: i64,
        lease_ms: i64,
    ) -> Result<Option<WorkerLease>, TaskError> {
        if owner.is_empty() || now_ms < 0 || !(1..=300_000).contains(&lease_ms) {
            return Err(TaskError::Invalid("invalid worker lease".into()));
        }
        let until = now_ms
            .checked_add(lease_ms)
            .ok_or_else(|| TaskError::Invalid("lease overflow".into()))?;
        let mut connection = self
            .connection
            .lock()
            .map_err(|_| TaskError::Storage("queue lock poisoned".into()))?;
        let tx = connection
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(db)?;
        // Pending stop survives process death; requeue only work with no stop intent.
        tx.execute("UPDATE separation_tasks SET state=CASE stop_requested WHEN 'cancel' THEN 'cancelled' WHEN 'pause' THEN 'paused' ELSE 'queued' END,stop_requested=NULL,owner=NULL,lease_until=NULL,generation=generation+1,revision=revision+1 WHERE state='running' AND lease_until<=?1",[now_ms]).map_err(db)?;
        let running: bool = tx
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM separation_tasks WHERE state='running')",
                [],
                |row| row.get(0),
            )
            .map_err(db)?;
        if running {
            tx.commit().map_err(db)?;
            return Ok(None);
        }
        let id:Option<String>=tx.query_row("SELECT id FROM separation_tasks WHERE state='queued' ORDER BY (priority + MAX(0, (?1-queued_at)/60000)) DESC,queued_at,id LIMIT 1",[now_ms],|row|row.get(0)).optional().map_err(db)?;
        let Some(id) = id else {
            tx.commit().map_err(db)?;
            return Ok(None);
        };
        tx.execute("UPDATE separation_tasks SET state='running',owner=?1,lease_until=?2,generation=generation+1,revision=revision+1 WHERE id=?3",params![owner,until,id]).map_err(db)?;
        let task = Self::read(&tx, &id)?;
        tx.commit().map_err(db)?;
        Ok(Some(WorkerLease {
            task,
            owner: owner.into(),
            expires_at_ms: until,
        }))
    }

    fn check_lease(&self, lease: &WorkerLease, now_ms: i64) -> Result<(), TaskError> {
        if now_ms < 0 {
            return Err(TaskError::Invalid("invalid lease time".into()));
        }
        let connection = self
            .connection
            .lock()
            .map_err(|_| TaskError::Storage("queue lock poisoned".into()))?;
        let valid: bool = connection.query_row("SELECT EXISTS(SELECT 1 FROM separation_tasks WHERE id=?1 AND generation=?2 AND owner=?3 AND state='running' AND lease_until>?4 AND stop_requested IS NULL)", params![lease.task.task_id, lease.task.generation, lease.owner, now_ms], |row| row.get(0)).map_err(db)?;
        if valid {
            Ok(())
        } else {
            Err(TaskError::Conflict)
        }
    }

    fn heartbeat(&self, lease: &WorkerLease, now_ms: i64, lease_ms: i64) -> Result<(), TaskError> {
        if now_ms < 0 || !(1..=300_000).contains(&lease_ms) {
            return Err(TaskError::Invalid("invalid lease time".into()));
        }
        let until = now_ms
            .checked_add(lease_ms)
            .ok_or_else(|| TaskError::Invalid("lease overflow".into()))?;
        let changed=self.connection.lock().map_err(|_|TaskError::Storage("queue lock poisoned".into()))?.execute("UPDATE separation_tasks SET lease_until=MAX(lease_until,?1) WHERE id=?2 AND generation=?3 AND owner=?4 AND state='running' AND lease_until>?5",params![until,lease.task.task_id,lease.task.generation,lease.owner,now_ms]).map_err(db)?;
        if changed == 1 {
            Ok(())
        } else {
            Err(TaskError::Conflict)
        }
    }

    fn request_stop(
        &self,
        task_id: &str,
        cancel: bool,
        expected_revision: i64,
    ) -> Result<SeparationTask, TaskError> {
        let connection = self
            .connection
            .lock()
            .map_err(|_| TaskError::Storage("queue lock poisoned".into()))?;
        let requested = if cancel { "cancel" } else { "pause" };
        let terminal = if cancel { "cancelled" } else { "paused" };
        let changed=connection.execute("UPDATE separation_tasks SET state=CASE WHEN state='running' THEN state ELSE ?1 END,stop_requested=CASE WHEN state='running' THEN ?2 ELSE NULL END,revision=revision+1 WHERE id=?3 AND revision=?4 AND state IN ('queued','running','paused') AND (stop_requested IS NULL OR stop_requested!='cancel')",params![terminal,requested,task_id,expected_revision]).map_err(db)?;
        if changed != 1 {
            return Err(TaskError::Conflict);
        }
        Self::read(&connection, task_id)
    }

    fn resume(
        &self,
        task_id: &str,
        expected_revision: i64,
        now_ms: i64,
    ) -> Result<SeparationTask, TaskError> {
        if now_ms < 0 {
            return Err(TaskError::Invalid("invalid time".into()));
        }
        let connection = self
            .connection
            .lock()
            .map_err(|_| TaskError::Storage("queue lock poisoned".into()))?;
        let changed=connection.execute("UPDATE separation_tasks SET state='queued',error=NULL,stop_requested=NULL,revision=revision+1,queued_at=?1 WHERE id=?2 AND revision=?3 AND state IN ('paused','cancelled','failed')",params![now_ms,task_id,expected_revision]).map_err(db)?;
        if changed != 1 {
            return Err(TaskError::Conflict);
        }
        Self::read(&connection, task_id)
    }

    fn checkpoint(
        &self,
        lease: &WorkerLease,
        next_sequence: u64,
        now_ms: i64,
    ) -> Result<SeparationTask, TaskError> {
        let sequence = i64::try_from(next_sequence)
            .map_err(|_| TaskError::Invalid("checkpoint overflow".into()))?;
        let mut connection = self
            .connection
            .lock()
            .map_err(|_| TaskError::Storage("queue lock poisoned".into()))?;
        let tx = connection
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(db)?;
        // Compare aged priorities atomically at a completed inference boundary. User
        // pause/cancel takes precedence; preempted tasks retain their original queue age.
        let preempt: bool = tx.query_row(
            "SELECT EXISTS(SELECT 1 FROM separation_tasks waiting WHERE waiting.state='queued' AND              waiting.priority+MAX(0,(?1-waiting.queued_at)/60000) >              (SELECT priority+MAX(0,(?1-queued_at)/60000) FROM separation_tasks WHERE id=?2))",
            params![now_ms,lease.task.task_id], |r| r.get(0)).map_err(db)?;
        let changed=tx.execute("UPDATE separation_tasks SET checkpoint=?1,state=CASE stop_requested WHEN 'cancel' THEN 'cancelled' WHEN 'pause' THEN 'paused' ELSE CASE WHEN ?6 THEN 'queued' ELSE state END END,owner=CASE WHEN stop_requested IS NULL AND NOT ?6 THEN owner ELSE NULL END,lease_until=CASE WHEN stop_requested IS NULL AND NOT ?6 THEN lease_until ELSE NULL END,stop_requested=NULL,revision=revision+1 WHERE id=?2 AND generation=?3 AND owner=?4 AND state='running' AND lease_until>?5 AND checkpoint<=?1",params![sequence,lease.task.task_id,lease.task.generation,lease.owner,now_ms,preempt]).map_err(db)?;
        if changed != 1 {
            return Err(TaskError::Conflict);
        }
        let task = Self::read(&tx, &lease.task.task_id)?;
        tx.commit().map_err(db)?;
        Ok(task)
    }

    fn complete(&self, lease: &WorkerLease, now_ms: i64) -> Result<SeparationTask, TaskError> {
        self.finish(lease, "completed", None, now_ms)
    }
    fn fail(
        &self,
        lease: &WorkerLease,
        code: &str,
        now_ms: i64,
    ) -> Result<SeparationTask, TaskError> {
        if code.is_empty() {
            return Err(TaskError::Invalid("missing error code".into()));
        }
        self.finish(lease, "failed", Some(code), now_ms)
    }
}
