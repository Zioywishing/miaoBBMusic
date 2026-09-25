use crate::domain::separation::{SeparationIdentity, SeparationTask, WorkerLease};
use thiserror::Error;

#[derive(Debug, Error)]
pub enum TaskError {
    #[error("invalid task request: {0}")]
    Invalid(String),
    #[error("task does not exist")]
    NotFound,
    #[error("task state, revision or worker lease changed")]
    Conflict,
    #[error("task repository failed: {0}")]
    Storage(String),
}

/// Implementations serialize mutations and persist them before returning.
/// No dependency on Host.player, a frontend, or a media element is permitted.
pub trait SeparationTaskRepository: Send + Sync {
    fn ensure(
        &self,
        identity: &SeparationIdentity,
        request_id: &str,
        priority: i32,
        now_ms: i64,
    ) -> Result<SeparationTask, TaskError>;
    fn get(&self, task_id: &str) -> Result<SeparationTask, TaskError>;
    fn release_request(&self, request_id: &str) -> Result<(), TaskError>;
    fn claim(
        &self,
        owner: &str,
        now_ms: i64,
        lease_ms: i64,
    ) -> Result<Option<WorkerLease>, TaskError>;
    fn heartbeat(&self, lease: &WorkerLease, now_ms: i64, lease_ms: i64) -> Result<(), TaskError>;
    /// Read-only cancellation/fencing check; progress without output must not
    /// create checkpoints, journal entries or disk syncs.
    fn check_lease(&self, lease: &WorkerLease, now_ms: i64) -> Result<(), TaskError>;
    fn request_stop(
        &self,
        task_id: &str,
        cancel: bool,
        expected_revision: i64,
    ) -> Result<SeparationTask, TaskError>;
    fn resume(
        &self,
        task_id: &str,
        expected_revision: i64,
        now_ms: i64,
    ) -> Result<SeparationTask, TaskError>;
    fn checkpoint(
        &self,
        lease: &WorkerLease,
        next_sequence: u64,
        now_ms: i64,
    ) -> Result<SeparationTask, TaskError>;
    fn complete(&self, lease: &WorkerLease, now_ms: i64) -> Result<SeparationTask, TaskError>;
    fn fail(
        &self,
        lease: &WorkerLease,
        code: &str,
        now_ms: i64,
    ) -> Result<SeparationTask, TaskError>;
}
