//! Durable source-to-content admission, before a verified content hash exists.
//! Its lease is independent of both playback consumers and the inference worker lease.
use std::path::Path;
use std::sync::{Mutex, MutexGuard};

use rusqlite::{Connection, OptionalExtension, TransactionBehavior, params};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use uuid::Uuid;

use crate::application::separation::TaskError;

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct PreparationIdentity {
    pub provider: String,
    pub video_id: String,
    pub part_id: String,
    pub source_version: String,
    pub model_hash: String,
    pub processing_version: String,
}
impl PreparationIdentity {
    pub fn key(&self) -> Result<String, TaskError> {
        if [
            &self.provider,
            &self.video_id,
            &self.part_id,
            &self.processing_version,
        ]
        .iter()
        .any(|s| s.trim().is_empty() || s.len() > 512)
            || self.source_version.len() > 512
            || self.model_hash.len() != 64
            || !self
                .model_hash
                .bytes()
                .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
        {
            return Err(TaskError::Invalid("invalid preparation identity".into()));
        }
        Ok(format!(
            "{:x}",
            Sha256::digest(serde_json::to_vec(self).map_err(storage)?)
        ))
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct PreparationTask {
    pub id: String,
    pub provisional_key: String,
    pub identity: PreparationIdentity,
    pub state: String,
    pub revision: i64,
    pub generation: i64,
    pub priority: i32,
    pub inference_task_id: Option<String>,
    pub error: Option<String>,
}
#[derive(Clone, Debug)]
pub struct PreparationLease {
    pub task: PreparationTask,
    pub owner: String,
}
pub struct SeparationPreparation {
    connection: Mutex<Connection>,
}
fn storage(error: impl std::fmt::Display) -> TaskError {
    TaskError::Storage(error.to_string())
}
impl SeparationPreparation {
    pub fn open(path: &Path) -> Result<Self, TaskError> {
        let connection = Connection::open(path).map_err(storage)?;
        connection
            .busy_timeout(std::time::Duration::from_secs(5))
            .map_err(storage)?;
        connection.execute_batch("PRAGMA journal_mode=WAL; PRAGMA synchronous=FULL; PRAGMA foreign_keys=ON;
            CREATE TABLE IF NOT EXISTS preparation_v1(
                id TEXT PRIMARY KEY, provisional_key TEXT NOT NULL UNIQUE, identity_json TEXT NOT NULL,
                state TEXT NOT NULL CHECK(state IN ('queued','running','paused','ready','failed','cancelled')),
                revision INTEGER NOT NULL DEFAULT 1, generation INTEGER NOT NULL DEFAULT 0,
                priority INTEGER NOT NULL, queued_at INTEGER NOT NULL, owner TEXT, lease_until INTEGER,
                inference_task_id TEXT, error TEXT);
            CREATE TABLE IF NOT EXISTS preparation_requests_v1(id TEXT PRIMARY KEY, task_id TEXT NOT NULL REFERENCES preparation_v1(id));
            CREATE INDEX IF NOT EXISTS preparation_ready_v1 ON preparation_v1(state,queued_at);
            CREATE TABLE IF NOT EXISTS preparation_commands_v1(request_id TEXT PRIMARY KEY, fingerprint TEXT NOT NULL);").map_err(storage)?;
        super::task_changes::initialize(&connection, "preparation_v1").map_err(storage)?;
        Ok(Self {
            connection: Mutex::new(connection),
        })
    }
    fn lock(&self) -> Result<MutexGuard<'_, Connection>, TaskError> {
        self.connection.lock().map_err(storage)
    }
    fn read(db: &Connection, id: &str) -> Result<PreparationTask, TaskError> {
        let row = db.query_row("SELECT provisional_key,identity_json,state,revision,generation,priority,inference_task_id,error FROM preparation_v1 WHERE id=?1", [id], |r| Ok((r.get::<_,String>(0)?,r.get::<_,String>(1)?,r.get::<_,String>(2)?,r.get(3)?,r.get(4)?,r.get(5)?,r.get(6)?,r.get(7)?))).optional().map_err(storage)?.ok_or(TaskError::NotFound)?;
        Ok(PreparationTask {
            id: id.into(),
            provisional_key: row.0,
            identity: serde_json::from_str(&row.1).map_err(storage)?,
            state: row.2,
            revision: row.3,
            generation: row.4,
            priority: row.5,
            inference_task_id: row.6,
            error: row.7,
        })
    }
    pub fn changes(&self, after: i64) -> Result<super::task_changes::Changes, TaskError> {
        let connection = self
            .connection
            .lock()
            .map_err(|e| TaskError::Storage(e.to_string()))?;
        super::task_changes::read(&connection, after)
    }
    pub fn list_ids(&self, after: &str, limit: u32) -> Result<Vec<String>, TaskError> {
        let db = self.lock()?;
        let mut stmt = db
            .prepare("SELECT id FROM preparation_v1 WHERE id>?1 ORDER BY id LIMIT ?2")
            .map_err(storage)?;
        stmt.query_map(params![after, limit.min(101)], |r| r.get(0))
            .map_err(storage)?
            .collect::<Result<Vec<_>, _>>()
            .map_err(storage)
    }
    pub fn parents_of(&self, child: &str) -> Result<Vec<String>, TaskError> {
        let db = self.lock()?;
        let mut stmt = db
            .prepare(
                "SELECT id FROM preparation_v1 WHERE inference_task_id=?1 ORDER BY id LIMIT 1024",
            )
            .map_err(storage)?;
        stmt.query_map([child], |r| r.get(0))
            .map_err(storage)?
            .collect::<Result<Vec<_>, _>>()
            .map_err(storage)
    }
    pub fn has_pending(&self) -> Result<bool, TaskError> {
        self.lock()?
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM preparation_v1 WHERE state IN ('queued','running'))",
                [],
                |r| r.get(0),
            )
            .map_err(storage)
    }
    pub fn interrupt_owner(&self, owner: &str) -> Result<(), TaskError> {
        self.lock()?.execute("UPDATE preparation_v1 SET state='queued',owner=NULL,lease_until=NULL,revision=revision+1 WHERE state='running' AND owner=?1",[owner]).map_err(storage)?;
        Ok(())
    }

    pub fn pause_owner_for_disk_budget(&self, owner: &str) -> Result<(), TaskError> {
        self.lock()?.execute("UPDATE preparation_v1 SET state='paused',error='DISK_BUDGET_EXHAUSTED',owner=NULL,lease_until=NULL,revision=revision+1 WHERE state='running' AND owner=?1", [owner]).map_err(storage)?;
        Ok(())
    }

    pub fn get(&self, id: &str) -> Result<PreparationTask, TaskError> {
        Self::read(&*self.lock()?, id)
    }
    pub fn ensure(
        &self,
        identity: &PreparationIdentity,
        request: &str,
        priority: i32,
        now: i64,
    ) -> Result<PreparationTask, TaskError> {
        let key = identity.key()?;
        if request.is_empty() || request.len() > 256 || !(0..=100).contains(&priority) || now < 0 {
            return Err(TaskError::Invalid("invalid admission".into()));
        }
        let mut db = self.lock()?;
        let tx = db
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(storage)?;
        if let Some(id) = tx
            .query_row(
                "SELECT task_id FROM preparation_requests_v1 WHERE id=?1",
                [request],
                |r| r.get::<_, String>(0),
            )
            .optional()
            .map_err(storage)?
        {
            let task = Self::read(&tx, &id)?;
            if task.provisional_key != key {
                return Err(TaskError::Conflict);
            }
            return Ok(task);
        }
        tx.execute("INSERT INTO preparation_v1(id,provisional_key,identity_json,state,priority,queued_at) VALUES(?1,?2,?3,'queued',?4,?5) ON CONFLICT(provisional_key) DO UPDATE SET priority=MAX(priority,excluded.priority),revision=revision+1", params![Uuid::new_v4().to_string(),key,serde_json::to_string(identity).map_err(storage)?,priority,now]).map_err(storage)?;
        let id: String = tx
            .query_row(
                "SELECT id FROM preparation_v1 WHERE provisional_key=?1",
                [&key],
                |r| r.get(0),
            )
            .map_err(storage)?;
        tx.execute(
            "INSERT INTO preparation_requests_v1(id,task_id) VALUES(?1,?2)",
            params![request, id],
        )
        .map_err(storage)?;
        let task = Self::read(&tx, &id)?;
        tx.commit().map_err(storage)?;
        Ok(task)
    }
    /// Detaching a caller never cancels preparation or inference.
    pub fn release_request(&self, request: &str) -> Result<(), TaskError> {
        self.lock()?
            .execute("DELETE FROM preparation_requests_v1 WHERE id=?1", [request])
            .map_err(storage)?;
        Ok(())
    }
    pub fn claim(
        &self,
        owner: &str,
        now: i64,
        ttl: i64,
    ) -> Result<Option<PreparationLease>, TaskError> {
        if owner.is_empty()
            || owner.len() > 256
            || now < 0
            || !(1000..=300_000).contains(&ttl)
            || now.checked_add(ttl).is_none()
        {
            return Err(TaskError::Invalid("invalid preparation lease".into()));
        }
        let mut db = self.lock()?;
        let tx = db
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(storage)?;
        tx.execute("UPDATE preparation_v1 SET state='queued',owner=NULL,lease_until=NULL,revision=revision+1 WHERE state='running' AND lease_until<=?1",[now]).map_err(storage)?;
        // One preparation per runtime, with aging to avoid starving background demand.
        let running: i64 = tx
            .query_row(
                "SELECT COUNT(*) FROM preparation_v1 WHERE state='running'",
                [],
                |r| r.get(0),
            )
            .map_err(storage)?;
        if running > 0 {
            tx.commit().map_err(storage)?;
            return Ok(None);
        }
        let id:Option<String>=tx.query_row("SELECT id FROM preparation_v1 WHERE state='queued' ORDER BY priority+MAX(0,(?1-queued_at)/60000) DESC,queued_at,id LIMIT 1",[now],|r|r.get(0)).optional().map_err(storage)?;
        let Some(id) = id else {
            tx.commit().map_err(storage)?;
            return Ok(None);
        };
        tx.execute("UPDATE preparation_v1 SET state='running',owner=?1,lease_until=?2,generation=generation+1,revision=revision+1,error=NULL WHERE id=?3",params![owner,now+ttl,id]).map_err(storage)?;
        let task = Self::read(&tx, &id)?;
        tx.commit().map_err(storage)?;
        Ok(Some(PreparationLease {
            task,
            owner: owner.into(),
        }))
    }
    pub fn heartbeat(&self, lease: &PreparationLease, now: i64, ttl: i64) -> Result<(), TaskError> {
        if now < 0 || !(1000..=300_000).contains(&ttl) || now.checked_add(ttl).is_none() {
            return Err(TaskError::Invalid("invalid preparation heartbeat".into()));
        }
        let changed=self.lock()?.execute("UPDATE preparation_v1 SET lease_until=?1 WHERE id=?2 AND generation=?3 AND owner=?4 AND state='running' AND lease_until>?5",params![now+ttl,lease.task.id,lease.task.generation,lease.owner,now]).map_err(storage)?;
        if changed != 1 {
            return Err(TaskError::Conflict);
        }
        Ok(())
    }
    /// Call inference enqueue with a stable request ID BEFORE this commit. A crash
    /// between the two commits repeats enqueue idempotently after lease recovery.
    pub fn admit(
        &self,
        lease: &PreparationLease,
        now: i64,
        enqueue: impl FnOnce() -> Result<String, TaskError>,
    ) -> Result<PreparationTask, TaskError> {
        let mut db = self.lock()?;
        let tx = db
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(storage)?;
        let current: bool = tx.query_row(
            "SELECT EXISTS(SELECT 1 FROM preparation_v1 WHERE id=?1 AND generation=?2 AND owner=?3 AND state='running' AND lease_until>?4)",
            params![lease.task.id, lease.task.generation, lease.owner, now], |row| row.get(0),
        ).map_err(storage)?;
        if !current {
            return Err(TaskError::Conflict);
        }
        // Only the short durable inference-queue commit runs under this fence.
        // Hashing and file staging must happen before entering this transaction.
        let inference_id = enqueue()?;
        if inference_id.is_empty() || inference_id.len() > 256 {
            return Err(TaskError::Invalid("invalid inference task id".into()));
        }
        tx.execute("UPDATE preparation_v1 SET state='ready',inference_task_id=?1,owner=NULL,lease_until=NULL,revision=revision+1 WHERE id=?2", params![inference_id,lease.task.id]).map_err(storage)?;
        let task = Self::read(&tx, &lease.task.id)?;
        tx.commit().map_err(storage)?;
        Ok(task)
    }

    pub fn complete(
        &self,
        lease: &PreparationLease,
        inference_id: &str,
        now: i64,
    ) -> Result<PreparationTask, TaskError> {
        if inference_id.is_empty() || inference_id.len() > 256 {
            return Err(TaskError::Invalid("invalid inference task id".into()));
        }
        self.finish(lease, Some(inference_id), None, now)
    }
    pub fn fail(
        &self,
        lease: &PreparationLease,
        error: &str,
        now: i64,
    ) -> Result<PreparationTask, TaskError> {
        if error.is_empty() || error.len() > 512 {
            return Err(TaskError::Invalid("invalid preparation error code".into()));
        }
        self.finish(lease, None, Some(error), now)
    }
    fn finish(
        &self,
        lease: &PreparationLease,
        inference_id: Option<&str>,
        error: Option<&str>,
        now: i64,
    ) -> Result<PreparationTask, TaskError> {
        let db = self.lock()?;
        let changed=db.execute("UPDATE preparation_v1 SET state=?1,inference_task_id=?2,error=?3,owner=NULL,lease_until=NULL,revision=revision+1 WHERE id=?4 AND generation=?5 AND owner=?6 AND state='running' AND lease_until>?7",params![if error.is_some(){"failed"}else{"ready"},inference_id,error,lease.task.id,lease.task.generation,lease.owner,now]).map_err(storage)?;
        if changed != 1 {
            return Err(TaskError::Conflict);
        }
        Self::read(&db, &lease.task.id)
    }
    /// Serialize commands against preparation admission. The child callback must itself
    /// commit an idempotency receipt, allowing replay after a cross-database crash.
    pub fn command(
        &self,
        id: &str,
        operation: &str,
        revision: i64,
        request: &str,
        now: i64,
        child: impl FnOnce(&PreparationTask) -> Result<(), TaskError>,
    ) -> Result<PreparationTask, TaskError> {
        if request.is_empty()
            || request.len() > 256
            || revision < 1
            || now < 0
            || !["pause", "cancel", "resume"].contains(&operation)
        {
            return Err(TaskError::Invalid("invalid preparation command".into()));
        }
        let fingerprint = serde_json::to_string(&(id, operation, revision)).map_err(storage)?;
        let mut db = self.lock()?;
        let tx = db
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(storage)?;
        let previous: Option<String> = tx
            .query_row(
                "SELECT fingerprint FROM preparation_commands_v1 WHERE request_id=?1",
                [request],
                |r| r.get(0),
            )
            .optional()
            .map_err(storage)?;
        if let Some(old) = previous {
            if old != fingerprint {
                return Err(TaskError::Conflict);
            }
            return Self::read(&tx, id);
        }
        let task = Self::read(&tx, id)?;
        if task.inference_task_id.is_some() {
            child(&task)?;
        } else {
            if task.revision != revision {
                return Err(TaskError::Conflict);
            }
            let changed = if operation == "resume" {
                tx.execute("UPDATE preparation_v1 SET state='queued',error=NULL,queued_at=?1,revision=revision+1 WHERE id=?2 AND revision=?3 AND state IN ('paused','failed','cancelled')",params![now,id,revision]).map_err(storage)?
            } else {
                tx.execute("UPDATE preparation_v1 SET state=?1,owner=NULL,lease_until=NULL,revision=revision+1 WHERE id=?2 AND revision=?3 AND state IN ('queued','running','paused')",params![if operation=="cancel"{"cancelled"}else{"paused"},id,revision]).map_err(storage)?
            };
            if changed != 1 {
                return Err(TaskError::Conflict);
            }
        }
        tx.execute(
            "INSERT INTO preparation_commands_v1 VALUES(?1,?2)",
            params![request, fingerprint],
        )
        .map_err(storage)?;
        let result = Self::read(&tx, id)?;
        tx.commit().map_err(storage)?;
        Ok(result)
    }

    pub fn stop(
        &self,
        id: &str,
        cancel: bool,
        revision: i64,
    ) -> Result<PreparationTask, TaskError> {
        let db = self.lock()?;
        let changed=db.execute("UPDATE preparation_v1 SET state=?1,owner=NULL,lease_until=NULL,revision=revision+1 WHERE id=?2 AND revision=?3 AND state IN ('queued','running','paused')",params![if cancel{"cancelled"}else{"paused"},id,revision]).map_err(storage)?;
        if changed != 1 {
            return Err(TaskError::Conflict);
        }
        Self::read(&db, id)
    }
    pub fn resume(&self, id: &str, revision: i64, now: i64) -> Result<PreparationTask, TaskError> {
        if now < 0 {
            return Err(TaskError::Invalid("invalid resume time".into()));
        }
        let db = self.lock()?;
        let changed=db.execute("UPDATE preparation_v1 SET state='queued',error=NULL,queued_at=?1,revision=revision+1 WHERE id=?2 AND revision=?3 AND state IN ('paused','failed','cancelled')",params![now,id,revision]).map_err(storage)?;
        if changed != 1 {
            return Err(TaskError::Conflict);
        }
        Self::read(&db, id)
    }
}
