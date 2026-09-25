use sha2::{Digest, Sha256};
use std::sync::Arc;

use miaobb_native_core::application::separation::{SeparationTaskRepository, TaskError};
use miaobb_native_core::domain::separation::{SeparationIdentity, SeparationState};
use miaobb_native_core::infrastructure::separation_queue::SqliteSeparationQueue;

fn identity(part: &str) -> SeparationIdentity {
    SeparationIdentity {
        provider: "bilibili".into(),
        video_id: "test-video".into(),
        part_id: part.into(),
        content_hash: format!("{:x}", Sha256::digest(part.as_bytes())),
        model_hash: "b".repeat(64),
        processing_version: "pcm-v1/aac-v1".into(),
    }
}

#[test]
fn verified_identical_audio_can_reuse_artifact_across_source_aliases() {
    let first = identity("1");
    let mut alias = first.clone();
    alias.video_id = "another-video".into();
    alias.part_id = "another-part".into();
    assert_eq!(first.artifact_key().unwrap(), alias.artifact_key().unwrap());
    alias.processing_version = "different-resampler".into();
    assert_ne!(first.artifact_key().unwrap(), alias.artifact_key().unwrap());
}

#[test]
fn no_player_requests_deduplicate_and_do_not_mix_parts_or_models() {
    let dir = tempfile::tempdir().unwrap();
    let queue = SqliteSeparationQueue::open(&dir.path().join("queue.db")).unwrap();
    let first = queue.ensure(&identity("1"), "background", 10, 0).unwrap();
    let promoted = queue.ensure(&identity("1"), "ktv", 80, 1).unwrap();
    assert_eq!(first.task_id, promoted.task_id);
    assert_eq!(promoted.priority, 80);
    assert_ne!(
        first.task_id,
        queue
            .ensure(&identity("2"), "part2", 10, 2)
            .unwrap()
            .task_id
    );
    let mut other = identity("1");
    other.model_hash = "c".repeat(64);
    assert_ne!(
        first.task_id,
        queue.ensure(&other, "model2", 10, 3).unwrap().task_id
    );
    assert!(matches!(
        queue.ensure(&other, "ktv", 10, 3),
        Err(TaskError::Conflict)
    ));
    queue.release_request("ktv").unwrap();
    queue.release_request("background").unwrap();
    assert_eq!(
        queue.get(&first.task_id).unwrap().state,
        SeparationState::Queued
    );
}

#[test]
fn process_reopen_recovers_checkpoint_and_fences_previous_worker() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("queue.db");
    let queue = SqliteSeparationQueue::open(&path).unwrap();
    queue.ensure(&identity("1"), "request", 10, 0).unwrap();
    let old = queue.claim("worker", 0, 100).unwrap().unwrap();
    queue.checkpoint(&old, 2, 10).unwrap();
    drop(queue);
    let queue = SqliteSeparationQueue::open(&path).unwrap();
    assert!(queue.claim("other", 99, 100).unwrap().is_none());
    let current = queue.claim("other", 100, 100).unwrap().unwrap();
    assert_eq!(current.task.checkpoint, 2);
    assert!(current.task.generation > old.task.generation);
    assert!(matches!(
        queue.checkpoint(&old, 3, 101),
        Err(TaskError::Conflict)
    ));
    assert!(matches!(
        queue.complete(&old, 101),
        Err(TaskError::Conflict)
    ));
    assert!(matches!(
        queue.heartbeat(&old, 101, 100),
        Err(TaskError::Conflict)
    ));
    queue.checkpoint(&current, 3, 102).unwrap();
    assert_eq!(
        queue.complete(&current, 103).unwrap().state,
        SeparationState::Completed
    );
}

#[test]
fn pause_and_cancel_are_acknowledged_at_boundary_and_survive_crash() {
    let dir = tempfile::tempdir().unwrap();
    let queue = SqliteSeparationQueue::open(&dir.path().join("queue.db")).unwrap();
    queue.ensure(&identity("1"), "r", 10, 0).unwrap();
    let lease = queue.claim("worker", 0, 100).unwrap().unwrap();
    let pending = queue
        .request_stop(&lease.task.task_id, false, lease.task.revision)
        .unwrap();
    assert_eq!(pending.state, SeparationState::Running);
    assert_eq!(pending.stop_requested.as_deref(), Some("pause"));
    assert!(matches!(
        queue.complete(&lease, 1),
        Err(TaskError::Conflict)
    ));
    let paused = queue.checkpoint(&lease, 1, 2).unwrap();
    assert_eq!(paused.state, SeparationState::Paused);
    queue.resume(&paused.task_id, paused.revision, 3).unwrap();
    let second = queue.claim("worker", 3, 100).unwrap().unwrap();
    queue
        .request_stop(&second.task.task_id, true, second.task.revision)
        .unwrap();
    assert!(queue.claim("replacement", 103, 100).unwrap().is_none());
    assert_eq!(
        queue.get(&second.task.task_id).unwrap().state,
        SeparationState::Cancelled
    );
    assert!(matches!(
        queue.checkpoint(&second, 2, 104),
        Err(TaskError::Conflict)
    ));
}

#[test]
fn two_connections_cannot_claim_two_producers() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("queue.db");
    let first = Arc::new(SqliteSeparationQueue::open(&path).unwrap());
    let second = Arc::new(SqliteSeparationQueue::open(&path).unwrap());
    first.ensure(&identity("1"), "r1", 10, 0).unwrap();
    first.ensure(&identity("2"), "r2", 10, 0).unwrap();
    let barrier = Arc::new(std::sync::Barrier::new(2));
    let handles: Vec<_> = [first, second]
        .into_iter()
        .enumerate()
        .map(|(index, queue)| {
            let barrier = barrier.clone();
            std::thread::spawn(move || {
                barrier.wait();
                queue
                    .claim(&format!("worker{index}"), 0, 100)
                    .unwrap()
                    .is_some()
            })
        })
        .collect();
    assert_eq!(
        handles
            .into_iter()
            .filter_map(|handle| handle.join().ok())
            .filter(|claimed| *claimed)
            .count(),
        1
    );
}

#[test]
fn request_replay_is_idempotent_and_checkpoint_cannot_move_backwards() {
    let dir = tempfile::tempdir().unwrap();
    let queue = SqliteSeparationQueue::open(&dir.path().join("queue.db")).unwrap();
    let first = queue.ensure(&identity("1"), "r", 10, 0).unwrap();
    assert_eq!(
        first.revision,
        queue.ensure(&identity("1"), "r", 100, 1).unwrap().revision
    );
    let lease = queue.claim("worker", 1, 100).unwrap().unwrap();
    queue.checkpoint(&lease, 2, 2).unwrap();
    assert!(matches!(
        queue.checkpoint(&lease, 1, 3),
        Err(TaskError::Conflict)
    ));
    assert!(matches!(
        queue.request_stop(&first.task_id, true, first.revision),
        Err(TaskError::Conflict)
    ));
}

#[test]
fn old_background_task_eventually_beats_new_high_priority_task() {
    let dir = tempfile::tempdir().unwrap();
    let queue = SqliteSeparationQueue::open(&dir.path().join("queue.db")).unwrap();
    let old = queue.ensure(&identity("1"), "old", 0, 0).unwrap();
    queue.ensure(&identity("2"), "new", 100, 6_060_000).unwrap();
    assert_eq!(
        queue
            .claim("worker", 6_060_000, 100)
            .unwrap()
            .unwrap()
            .task
            .task_id,
        old.task_id
    );
}

#[test]
fn command_retry_does_not_pause_a_resumed_task_again() {
    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join("queue.sqlite");
    let queue = SqliteSeparationQueue::open(&path).unwrap();
    let task = queue.ensure(&identity("1"), "request", 10, 0).unwrap();
    let paused = queue
        .command(&task.task_id, "pause", task.revision, "pause", 1)
        .unwrap();
    let resumed = queue
        .command(&task.task_id, "resume", paused.revision, "resume", 2)
        .unwrap();
    drop(queue);
    let queue = SqliteSeparationQueue::open(&path).unwrap();
    let receipt = queue
        .command(&task.task_id, "pause", task.revision, "pause", 3)
        .unwrap();
    assert_eq!(receipt.revision, paused.revision);
    assert_eq!(queue.get(&task.task_id).unwrap().revision, resumed.revision);
    assert_eq!(
        queue.get(&task.task_id).unwrap().state,
        SeparationState::Queued
    );
    assert!(
        queue
            .command(&task.task_id, "cancel", task.revision, "pause", 3)
            .is_err()
    );
}

#[test]
fn higher_priority_preempts_only_at_checkpoint_and_fences_the_previous_worker() {
    let dir = tempfile::tempdir().unwrap();
    let queue = SqliteSeparationQueue::open(&dir.path().join("queue.db")).unwrap();
    let low = queue.ensure(&identity("low"), "automatic", 20, 0).unwrap();
    let lease = queue.claim("worker", 0, 30000).unwrap().unwrap();
    let high = queue
        .ensure(&identity("high"), "foreground", 80, 1)
        .unwrap();
    assert_eq!(
        queue.get(&low.task_id).unwrap().state,
        SeparationState::Running
    );
    assert!(queue.claim("another-worker", 2, 30000).unwrap().is_none());
    let interrupted = queue.checkpoint(&lease, 2, 3).unwrap();
    assert_eq!(interrupted.state, SeparationState::Queued);
    assert_eq!(interrupted.checkpoint, 2);
    assert!(matches!(
        queue.checkpoint(&lease, 3, 4),
        Err(TaskError::Conflict)
    ));
    let next = queue.claim("worker", 5, 30000).unwrap().unwrap();
    assert_eq!(next.task.task_id, high.task_id);
    queue.complete(&next, 6).unwrap();
    assert_eq!(
        queue
            .claim("worker", 7, 30000)
            .unwrap()
            .unwrap()
            .task
            .task_id,
        low.task_id
    );
}

#[test]
fn aged_background_task_is_not_repeatedly_preempted_by_new_foreground_work() {
    let dir = tempfile::tempdir().unwrap();
    let queue = SqliteSeparationQueue::open(&dir.path().join("queue.db")).unwrap();
    queue.ensure(&identity("old"), "old", 20, 0).unwrap();
    let now = 61 * 60000;
    let old = queue.claim("worker", now, 30000).unwrap().unwrap();
    queue.ensure(&identity("new"), "new", 80, now).unwrap();
    assert_eq!(
        queue.checkpoint(&old, 1, now + 1).unwrap().state,
        SeparationState::Running
    );
}

#[test]
fn disk_pressure_pauses_durably_fences_old_work_and_preserves_cancel() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("queue.db");
    let queue = SqliteSeparationQueue::open(&path).unwrap();
    let first = queue
        .ensure(&identity("disk"), "disk-first", 10, 0)
        .unwrap();
    let old = queue.claim("owner", 1, 30000).unwrap().unwrap();
    queue.checkpoint(&old, 3, 2).unwrap();
    queue.pause_owner_for_disk_budget("other-owner").unwrap();
    assert_eq!(
        queue.get(&first.task_id).unwrap().state,
        SeparationState::Running
    );
    queue.pause_owner_for_disk_budget("owner").unwrap();
    assert!(queue.checkpoint(&old, 4, 3).is_err());
    drop(queue);
    let queue = SqliteSeparationQueue::open(&path).unwrap();
    let paused = queue.get(&first.task_id).unwrap();
    assert_eq!(paused.state, SeparationState::Paused);
    assert_eq!(paused.error.as_deref(), Some("DISK_BUDGET_EXHAUSTED"));
    assert_eq!(paused.checkpoint, 3);
    assert!(queue.claim("replacement", 40000, 30000).unwrap().is_none());
    queue
        .ensure(&identity("disk"), "background-repeat", 10, 40001)
        .unwrap();
    assert!(queue.claim("replacement", 40002, 30000).unwrap().is_none());
    let paused = queue.get(&first.task_id).unwrap();
    queue
        .resume(&first.task_id, paused.revision, 40003)
        .unwrap();
    let resumed = queue.claim("replacement", 40004, 30000).unwrap().unwrap();
    assert_eq!(resumed.task.checkpoint, 3);
    queue
        .request_stop(&first.task_id, true, resumed.task.revision)
        .unwrap();
    queue.pause_owner_for_disk_budget("replacement").unwrap();
    assert_eq!(
        queue.get(&first.task_id).unwrap().state,
        SeparationState::Cancelled
    );
}

#[test]
fn cancellation_checks_do_not_publish_progress_and_reject_expired_or_stopped_owners() {
    let dir = tempfile::tempdir().unwrap();
    let queue = SqliteSeparationQueue::open(&dir.path().join("queue.db")).unwrap();
    queue
        .ensure(&identity("read-only"), "first", 10, 0)
        .unwrap();
    let lease = queue.claim("owner", 1, 30000).unwrap().unwrap();
    let revision = queue.get(&lease.task.task_id).unwrap().revision;
    for now in 2..1002 {
        queue.check_lease(&lease, now).unwrap();
    }
    assert_eq!(queue.get(&lease.task.task_id).unwrap().revision, revision);
    assert!(queue.check_lease(&lease, 30001).is_err());
    let mut wrong = lease.clone();
    wrong.owner = "other".into();
    assert!(queue.check_lease(&wrong, 1002).is_err());
    queue
        .request_stop(&lease.task.task_id, true, revision)
        .unwrap();
    assert!(queue.check_lease(&lease, 1003).is_err());
}
