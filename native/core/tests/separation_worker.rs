use std::path::PathBuf;
use std::sync::Arc;

use async_trait::async_trait;
use miaobb_native_core::application::ports::{
    AudioSeparator, SeparationArtifacts, SeparationError, SeparationObserver, SeparationRequest,
    SeparationUpdate,
};
use miaobb_native_core::application::separation::SeparationTaskRepository;
use miaobb_native_core::domain::separation::{SeparationIdentity, SeparationState};
use miaobb_native_core::infrastructure::fragmented_media::FragmentManifest;
use miaobb_native_core::infrastructure::separation_queue::SqliteSeparationQueue;
use miaobb_native_core::infrastructure::separation_worker::SeparationWorker;
use sha2::{Digest, Sha256};

struct PcmSeparator;
#[async_trait]
impl AudioSeparator for PcmSeparator {
    async fn separate(
        &self,
        request: SeparationRequest,
        observer: Option<SeparationObserver>,
    ) -> Result<SeparationArtifacts, SeparationError> {
        // Deliberately fake inference; exercises a real continuous FLAC process and
        // durable worker lifecycle. Real model accuracy has its own acceptance gate.
        let mut pcm = Vec::new();
        for i in 0..44100 {
            let value = ((i as f64 * std::f64::consts::TAU * 880. / 44100.).sin() * 4000.) as i16;
            pcm.extend(value.to_le_bytes());
            pcm.extend(value.to_le_bytes());
        }
        for index in 0..7 {
            if !observer.as_ref().unwrap()(SeparationUpdate {
                progress_permille: index * 100,
                total_pcm_bytes: Some(7 * 44100 * 4),
                instrumental_pcm: pcm.clone(),
                vocal_pcm: vec![],
            }) {
                return Err(SeparationError::Cancelled);
            }
            tokio::time::sleep(std::time::Duration::from_millis(30)).await;
        }
        Ok(SeparationArtifacts {
            instrumental_path: request.output_dir.join("instrumental.wav"),
            vocal_path: request.output_dir.join("vocal.wav"),
        })
    }
}
fn identity() -> SeparationIdentity {
    SeparationIdentity {
        provider: "test".into(),
        video_id: "video".into(),
        part_id: "part".into(),
        content_hash: format!("{:x}", Sha256::digest(b"audio")),
        model_hash: format!("{:x}", Sha256::digest(b"model")),
        processing_version: "test-flac-v1-44100-stereo-flac16-v3".into(),
    }
}
fn executable() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/media-toolchain/linux/bin/ffmpeg")
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn detached_request_pause_restart_and_complete_without_player() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    std::fs::write(root.join("audio"), b"audio").unwrap();
    std::fs::write(root.join("model"), b"model").unwrap();
    let queue = Arc::new(SqliteSeparationQueue::open(&root.join("queue.sqlite")).unwrap());
    let worker = SeparationWorker::new(
        queue.clone(),
        Arc::new(PcmSeparator),
        executable(),
        root.join("artifacts"),
    )
    .unwrap();
    let task = worker
        .enqueue(
            &identity(),
            &root.join("audio"),
            &root.join("model"),
            "request",
            10,
        )
        .unwrap();
    queue.release_request("request").unwrap();
    let run = worker.run_next("worker-a");
    let stop = async {
        loop {
            let current = queue.get(&task.task_id).unwrap();
            if current.state == SeparationState::Running {
                queue
                    .request_stop(&task.task_id, false, current.revision)
                    .unwrap();
                break;
            }
            tokio::time::sleep(std::time::Duration::from_millis(5)).await;
        }
    };
    let (paused, ()) = tokio::join!(run, stop);
    let paused = paused.unwrap().unwrap();
    assert_eq!(paused.state, SeparationState::Paused);
    let old_directory = worker.generation_directory(&paused).unwrap();
    assert!(
        !FragmentManifest::read(&old_directory.join("instrumental"))
            .unwrap()
            .finalized
    );
    queue.resume(&task.task_id, paused.revision, 0).unwrap();
    drop(worker);
    drop(queue);
    let queue = Arc::new(SqliteSeparationQueue::open(&root.join("queue.sqlite")).unwrap());
    let worker = SeparationWorker::new(
        queue.clone(),
        Arc::new(PcmSeparator),
        executable(),
        root.join("artifacts"),
    )
    .unwrap();
    let completed = worker.run_next("worker-b").await.unwrap().unwrap();
    assert_eq!(completed.state, SeparationState::Completed);
    let directory = worker.generation_directory(&completed).unwrap();
    assert_ne!(directory, old_directory);
    let manifest = FragmentManifest::read(&directory.join("instrumental")).unwrap();
    assert!(manifest.finalized);
    assert_eq!(manifest.timestamp_offset_ticks, 0);
    assert_eq!(manifest.valid_duration_ticks, Some(7 * 44100));
    assert!(manifest.fragments.len() >= 3);
    assert!(worker.run_next("worker-b").await.unwrap().is_none());
    assert!(
        !FragmentManifest::read(&old_directory.join("instrumental"))
            .unwrap()
            .finalized
    );
}

#[tokio::test]
async fn changed_model_and_wrong_input_hash_never_complete() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    std::fs::write(root.join("audio"), b"audio").unwrap();
    std::fs::write(root.join("model"), b"model").unwrap();
    let queue = Arc::new(SqliteSeparationQueue::open(&root.join("queue.sqlite")).unwrap());
    let worker = SeparationWorker::new(
        queue,
        Arc::new(PcmSeparator),
        executable(),
        root.join("artifacts"),
    )
    .unwrap();
    assert!(
        worker
            .enqueue(
                &identity(),
                &root.join("model"),
                &root.join("model"),
                "bad",
                0
            )
            .is_err()
    );
    worker
        .enqueue(
            &identity(),
            &root.join("audio"),
            &root.join("model"),
            "valid",
            0,
        )
        .unwrap();
    std::fs::write(root.join("model"), b"changed").unwrap();
    let task = worker.run_next("worker").await.unwrap().unwrap();
    assert_eq!(task.state, SeparationState::Failed);
    assert!(task.error.unwrap().contains("hash mismatch"));
}

struct CancelDuringDecode(Arc<SqliteSeparationQueue>);
#[async_trait]
impl AudioSeparator for CancelDuringDecode {
    async fn separate(
        &self,
        _: SeparationRequest,
        observer: Option<SeparationObserver>,
    ) -> Result<SeparationArtifacts, SeparationError> {
        let task = self
            .0
            .get_by_artifact(&identity().artifact_key().unwrap())
            .unwrap();
        self.0
            .request_stop(&task.task_id, true, task.revision)
            .unwrap();
        assert!(!observer.unwrap()(SeparationUpdate {
            progress_permille: 0,
            total_pcm_bytes: None,
            instrumental_pcm: vec![],
            vocal_pcm: vec![]
        }));
        Err(SeparationError::Cancelled)
    }
}
#[tokio::test]
async fn cancel_during_decode_is_acknowledged_without_waiting_for_lease_expiry() {
    let root = tempfile::tempdir().unwrap();
    std::fs::write(root.path().join("audio"), b"audio").unwrap();
    std::fs::write(root.path().join("model"), b"model").unwrap();
    let queue = Arc::new(SqliteSeparationQueue::open(&root.path().join("queue.sqlite")).unwrap());
    let worker = SeparationWorker::new(
        queue.clone(),
        Arc::new(CancelDuringDecode(queue)),
        executable(),
        root.path().join("artifacts"),
    )
    .unwrap();
    worker
        .enqueue(
            &identity(),
            &root.path().join("audio"),
            &root.path().join("model"),
            "cancel-decoding",
            10,
        )
        .unwrap();
    let result = worker.run_next("owner").await.unwrap().unwrap();
    assert_eq!(result.state, SeparationState::Cancelled);
    assert_eq!(result.checkpoint, 0);
}

#[test]
fn scratch_collection_preserves_live_windows_and_all_published_generations() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    std::fs::write(root.join("audio"), b"audio").unwrap();
    std::fs::write(root.join("model"), b"model").unwrap();
    let queue = Arc::new(SqliteSeparationQueue::open(&root.join("queue.sqlite")).unwrap());
    let worker = SeparationWorker::new(
        queue.clone(),
        Arc::new(PcmSeparator),
        executable(),
        root.join("artifacts"),
    )
    .unwrap();
    let task = worker
        .enqueue(
            &identity(),
            &root.join("audio"),
            &root.join("model"),
            "scratch",
            50,
        )
        .unwrap();
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_millis() as i64;
    let first = queue.claim("first", now, 1000).unwrap().unwrap();
    let one = worker.generation_directory(&first.task).unwrap();
    let windows = one.parent().unwrap().join("windows");
    for path in [one.join("stems"), one.join("instrumental"), windows.clone()] {
        std::fs::create_dir_all(&path).unwrap();
        std::fs::write(path.join("data"), b"retained").unwrap();
    }
    worker.collect_scratch(&task).unwrap();
    assert!(one.join("stems/data").exists());
    assert!(windows.join("data").exists());
    // A genuinely expired old lease is fenced by the new generation.
    let second = queue.claim("second", now + 1001, 1000).unwrap().unwrap();
    assert!(second.task.generation > first.task.generation);
    let two = worker.generation_directory(&second.task).unwrap();
    for path in [two.join("stems"), two.join("instrumental")] {
        std::fs::create_dir_all(&path).unwrap();
        std::fs::write(path.join("data"), b"retained").unwrap();
    }
    worker.collect_scratch(&first.task).unwrap();
    assert!(!one.join("stems").exists());
    assert!(two.join("stems/data").exists());
    assert!(windows.join("data").exists());
    assert!(one.join("instrumental/data").exists());
    queue.complete(&second, now + 1002).unwrap();
    worker.collect_scratch(&task).unwrap();
    worker.collect_scratch(&task).unwrap();
    assert!(!windows.exists());
    assert!(!two.join("stems").exists());
    for path in [
        one.join("instrumental/data"),
        two.join("instrumental/data"),
        two.parent().unwrap().join("input.audio"),
    ] {
        assert!(
            path.exists(),
            "published output and verified input remain: {}",
            path.display()
        );
    }
}
