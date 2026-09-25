use miaobb_native_core::infrastructure::separation_preparation::{
    PreparationIdentity, SeparationPreparation,
};

fn identity() -> PreparationIdentity {
    PreparationIdentity {
        provider: "bilibili".into(),
        video_id: "video".into(),
        part_id: "part".into(),
        source_version: "".into(),
        model_hash: "a".repeat(64),
        processing_version: "processing-v1".into(),
    }
}
#[test]
fn durable_admission_detach_and_fenced_crash_recovery() {
    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join("prepare.sqlite");
    let queue = SeparationPreparation::open(&path).unwrap();
    let task = queue.ensure(&identity(), "first", 10, 0).unwrap();
    assert_eq!(queue.ensure(&identity(), "first", 10, 0).unwrap(), task);
    assert_eq!(
        queue.ensure(&identity(), "second", 20, 1).unwrap().id,
        task.id
    );
    let mut different = identity();
    different.part_id = "other".into();
    assert!(queue.ensure(&different, "first", 10, 1).is_err());
    queue.release_request("first").unwrap();
    queue.release_request("second").unwrap();
    let old = queue.claim("old", 2, 1000).unwrap().unwrap();
    assert!(queue.claim("other", 3, 1000).unwrap().is_none());
    drop(queue);
    let queue = SeparationPreparation::open(&path).unwrap();
    let next = queue.claim("new", 1002, 1000).unwrap().unwrap();
    assert_eq!(next.task.id, old.task.id);
    assert!(next.task.generation > old.task.generation);
    assert!(queue.complete(&old, "inference-old", 1003).is_err());
    assert!(queue.heartbeat(&old, 1003, 1000).is_err());
    queue.heartbeat(&next, 1003, 1000).unwrap();
    let ready = queue.complete(&next, "inference-one", 1004).unwrap();
    assert_eq!(ready.state, "ready");
    assert_eq!(ready.inference_task_id.as_deref(), Some("inference-one"));
    drop(queue);
    assert_eq!(
        SeparationPreparation::open(&path)
            .unwrap()
            .get(&task.id)
            .unwrap(),
        ready
    );
}
#[test]
fn pause_cancel_retry_reject_stale_completion_and_revision() {
    let temp = tempfile::tempdir().unwrap();
    let queue = SeparationPreparation::open(&temp.path().join("queue.sqlite")).unwrap();
    let task = queue.ensure(&identity(), "request", 10, 0).unwrap();
    let lease = queue.claim("worker", 1, 1000).unwrap().unwrap();
    assert!(queue.stop(&task.id, false, task.revision).is_err());
    let paused = queue.stop(&task.id, false, lease.task.revision).unwrap();
    assert!(queue.complete(&lease, "inference", 2).is_err());
    assert!(queue.claim("worker", 3, 1000).unwrap().is_none());
    let cancelled = queue.stop(&task.id, true, paused.revision).unwrap();
    queue.resume(&task.id, cancelled.revision, 4).unwrap();
    let next = queue.claim("worker", 5, 1000).unwrap().unwrap();
    let failed = queue.fail(&next, "DOWNLOAD_FAILED", 6).unwrap();
    assert_eq!(failed.state, "failed");
    queue.resume(&task.id, failed.revision, 7).unwrap();
    assert_eq!(
        queue.claim("worker", 8, 1000).unwrap().unwrap().task.id,
        task.id
    );
}
#[test]
fn source_version_and_model_identity_are_isolated_and_old_demands_age() {
    let temp = tempfile::tempdir().unwrap();
    let queue = SeparationPreparation::open(&temp.path().join("queue.sqlite")).unwrap();
    let old = queue.ensure(&identity(), "old", 0, 0).unwrap();
    let mut other = identity();
    other.source_version = "new-source".into();
    let fresh = queue.ensure(&other, "fresh", 100, 120 * 60000).unwrap();
    assert_ne!(fresh.provisional_key, old.provisional_key);
    assert_eq!(
        queue
            .claim("worker", 120 * 60000, 1000)
            .unwrap()
            .unwrap()
            .task
            .id,
        old.id
    );
}

#[test]
fn cancelled_preparation_never_executes_the_admission_callback() {
    let temp = tempfile::tempdir().unwrap();
    let queue = SeparationPreparation::open(&temp.path().join("queue.sqlite")).unwrap();
    queue.ensure(&identity(), "request", 10, 0).unwrap();
    let lease = queue.claim("worker", 1, 1000).unwrap().unwrap();
    queue
        .stop(&lease.task.id, true, lease.task.revision)
        .unwrap();
    assert!(
        queue
            .admit(&lease, 2, || panic!(
                "cancelled source must not enqueue inference"
            ))
            .is_err()
    );
}

#[test]
fn admission_callback_failure_rolls_back_and_success_links_atomically() {
    use miaobb_native_core::application::separation::TaskError;
    let temp = tempfile::tempdir().unwrap();
    let queue = SeparationPreparation::open(&temp.path().join("queue.sqlite")).unwrap();
    queue.ensure(&identity(), "request", 10, 0).unwrap();
    let lease = queue.claim("worker", 1, 1000).unwrap().unwrap();
    assert!(
        queue
            .admit(&lease, 2, || Err(TaskError::Storage(
                "injected commit failure".into()
            )))
            .is_err()
    );
    assert_eq!(queue.get(&lease.task.id).unwrap().state, "running");
    let ready = queue
        .admit(&lease, 3, || Ok("inference-one".into()))
        .unwrap();
    assert_eq!(ready.state, "ready");
    assert_eq!(ready.inference_task_id.as_deref(), Some("inference-one"));
    assert!(
        queue
            .admit(&lease, 4, || panic!("completed admission must not repeat"))
            .is_err()
    );
}

#[test]
fn crash_between_inference_commit_and_preparation_commit_reuses_one_child() {
    use miaobb_native_core::application::separation::{SeparationTaskRepository, TaskError};
    use miaobb_native_core::domain::separation::SeparationIdentity;
    use miaobb_native_core::infrastructure::separation_queue::SqliteSeparationQueue;
    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join("prepare.sqlite");
    let queue = SeparationPreparation::open(&path).unwrap();
    let inference = SqliteSeparationQueue::open(&temp.path().join("inference.sqlite")).unwrap();
    let identity = identity();
    queue.ensure(&identity, "caller", 10, 0).unwrap();
    let lease = queue.claim("old", 1, 1000).unwrap().unwrap();
    let content = SeparationIdentity {
        provider: identity.provider,
        video_id: identity.video_id,
        part_id: identity.part_id,
        content_hash: "b".repeat(64),
        model_hash: identity.model_hash,
        processing_version: identity.processing_version,
    };
    let request = format!("preparation:{}", lease.task.id);
    let mut child = String::new();
    assert!(
        queue
            .admit(&lease, 2, || {
                child = inference.ensure(&content, &request, 10, 2)?.task_id;
                Err(TaskError::Storage(
                    "simulated process loss after child commit".into(),
                ))
            })
            .is_err()
    );
    drop(queue);
    let queue = SeparationPreparation::open(&path).unwrap();
    let recovered = queue.claim("new", 1001, 1000).unwrap().unwrap();
    let ready = queue
        .admit(&recovered, 1002, || {
            inference
                .ensure(&content, &request, 10, 1002)
                .map(|task| task.task_id)
        })
        .unwrap();
    assert_eq!(ready.inference_task_id.as_deref(), Some(child.as_str()));
    assert_eq!(
        inference
            .claim("inference", 1003, 1000)
            .unwrap()
            .unwrap()
            .task
            .task_id,
        child
    );
    assert!(inference.claim("other", 1004, 1000).unwrap().is_none());
}

#[test]
fn command_replay_recovers_after_child_commit_before_parent_receipt() {
    use miaobb_native_core::application::separation::{SeparationTaskRepository, TaskError};
    use miaobb_native_core::domain::separation::{SeparationIdentity, SeparationState};
    use miaobb_native_core::infrastructure::separation_queue::SqliteSeparationQueue;
    let temp = tempfile::tempdir().unwrap();
    let preparation = SeparationPreparation::open(&temp.path().join("prepare.sqlite")).unwrap();
    let child = SqliteSeparationQueue::open(&temp.path().join("child.sqlite")).unwrap();
    let source = identity();
    let task = preparation.ensure(&source, "request", 10, 0).unwrap();
    let lease = preparation.claim("prepare", 0, 1000).unwrap().unwrap();
    let inference = child
        .ensure(
            &SeparationIdentity {
                provider: source.provider,
                video_id: source.video_id,
                part_id: source.part_id,
                content_hash: "c".repeat(64),
                model_hash: source.model_hash,
                processing_version: source.processing_version,
            },
            "child",
            10,
            0,
        )
        .unwrap();
    let ready = preparation.complete(&lease, &inference.task_id, 1).unwrap();
    let revision = ready.revision + inference.revision;
    let first = preparation.command(&task.id, "pause", revision, "pause-request", 2, |p| {
        child.command(
            p.inference_task_id.as_ref().unwrap(),
            "pause",
            revision - p.revision,
            "child-pause",
            2,
        )?;
        Err(TaskError::Storage(
            "injected crash after child commit".into(),
        ))
    });
    assert!(first.is_err());
    let paused = child.get(&inference.task_id).unwrap();
    assert_eq!(paused.state, SeparationState::Paused);
    preparation
        .command(&task.id, "pause", revision, "pause-request", 3, |p| {
            child.command(
                p.inference_task_id.as_ref().unwrap(),
                "pause",
                revision - p.revision,
                "child-pause",
                3,
            )?;
            Ok(())
        })
        .unwrap();
    assert_eq!(
        child.get(&inference.task_id).unwrap().revision,
        paused.revision
    );
    preparation
        .command(&task.id, "pause", revision, "pause-request", 4, |_| {
            panic!("receipt must bypass child mutation")
        })
        .unwrap();
    assert!(
        preparation
            .command(&task.id, "cancel", revision, "pause-request", 4, |_| Ok(()))
            .is_err()
    );
}

#[test]
fn preparation_commands_persist_receipts_and_reject_conflicting_reuse() {
    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join("prepare.sqlite");
    let queue = SeparationPreparation::open(&path).unwrap();
    let task = queue.ensure(&identity(), "request", 10, 0).unwrap();
    let paused = queue
        .command(&task.id, "pause", task.revision, "pause", 1, |_| panic!())
        .unwrap();
    assert_eq!(paused.state, "paused");
    drop(queue);
    let queue = SeparationPreparation::open(&path).unwrap();
    assert_eq!(
        queue
            .command(&task.id, "pause", task.revision, "pause", 2, |_| panic!())
            .unwrap(),
        paused
    );
    assert!(
        queue
            .command(&task.id, "cancel", task.revision, "pause", 2, |_| panic!())
            .is_err()
    );
    let resumed = queue
        .command(
            &task.id,
            "resume",
            paused.revision,
            "resume",
            2,
            |_| panic!(),
        )
        .unwrap();
    assert_eq!(resumed.state, "queued");
    assert!(
        queue
            .command(
                &task.id,
                "cancel",
                paused.revision,
                "stale",
                2,
                |_| panic!()
            )
            .is_err()
    );
}

#[test]
fn disk_pressure_does_not_requeue_after_temporary_files_disappear() {
    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join("prepare.sqlite");
    let queue = SeparationPreparation::open(&path).unwrap();
    let task = queue.ensure(&identity(), "disk-first", 10, 0).unwrap();
    let old = queue.claim("owner", 1, 30000).unwrap().unwrap();
    queue.pause_owner_for_disk_budget("owner").unwrap();
    assert!(queue.heartbeat(&old, 2, 30000).is_err());
    drop(queue);
    let queue = SeparationPreparation::open(&path).unwrap();
    let paused = queue.get(&task.id).unwrap();
    assert_eq!(paused.state, "paused");
    assert_eq!(paused.error.as_deref(), Some("DISK_BUDGET_EXHAUSTED"));
    queue
        .ensure(&identity(), "automatic-repeat", 10, 40000)
        .unwrap();
    assert!(queue.claim("next", 40001, 30000).unwrap().is_none());
}
