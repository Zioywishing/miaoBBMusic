//! Lease-driven separation producer. No player, WebView or UI lifetime dependency.
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use super::fragmented_media::{FragmentedMedia, atomic_write};
use crate::application::ports::{AudioSeparator, SeparationRequest};
use crate::application::separation::{SeparationTaskRepository, TaskError};
use crate::domain::separation::{SeparationIdentity, SeparationState, SeparationTask, WorkerLease};

/// Included in every task identity so existing AAC artifacts cannot be relabeled.
pub const OUTPUT_PROCESSING_SUFFIX: &str = "-44100-stereo-flac16-v3";

fn validate_processing_version(identity: &SeparationIdentity) -> Result<(), TaskError> {
    if !identity
        .processing_version
        .ends_with(OUTPUT_PROCESSING_SUFFIX)
    {
        return Err(TaskError::Invalid(
            "unsupported separation processing version".into(),
        ));
    }
    Ok(())
}

#[derive(Serialize, Deserialize)]
struct Inputs {
    audio: PathBuf,
    model: PathBuf,
}

/// Host owns scheduling policy; each invocation claims at most one durable job.
/// Dropping a player does not call any method on this object. Inputs are staged
/// before queue admission, so a crash cannot expose a job without its inputs.
pub struct SeparationWorker {
    queue: Arc<dyn SeparationTaskRepository>,
    separator: Arc<dyn AudioSeparator>,
    executable: PathBuf,
    root: PathBuf,
    staging: Mutex<()>,
}

fn storage(error: impl std::fmt::Display) -> TaskError {
    TaskError::Storage(error.to_string())
}
fn now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis()
        .min(i64::MAX as u128) as i64
}
fn hash(path: &Path) -> Result<String, TaskError> {
    let mut file = std::fs::File::open(path).map_err(storage)?;
    let mut digest = Sha256::new();
    let mut buffer = [0_u8; 65536];
    loop {
        let count = file.read(&mut buffer).map_err(storage)?;
        if count == 0 {
            break;
        }
        digest.update(&buffer[..count]);
    }
    Ok(format!("{:x}", digest.finalize()))
}

impl SeparationWorker {
    pub fn new(
        queue: Arc<dyn SeparationTaskRepository>,
        separator: Arc<dyn AudioSeparator>,
        executable: PathBuf,
        root: PathBuf,
    ) -> Result<Self, TaskError> {
        std::fs::create_dir_all(&root).map_err(storage)?;
        Ok(Self {
            queue,
            separator,
            executable,
            root: std::fs::canonicalize(root).map_err(storage)?,
            staging: Mutex::new(()),
        })
    }

    pub fn enqueue(
        &self,
        identity: &SeparationIdentity,
        audio: &Path,
        model: &Path,
        request_id: &str,
        priority: i32,
    ) -> Result<SeparationTask, TaskError> {
        self.stage_inputs(identity, audio, model)?;
        self.queue.ensure(identity, request_id, priority, now())
    }

    /// Stage verified inputs without making them eligible for inference.
    pub fn stage_inputs(
        &self,
        identity: &SeparationIdentity,
        audio: &Path,
        model: &Path,
    ) -> Result<(), TaskError> {
        validate_processing_version(identity)?;
        let key = identity
            .artifact_key()
            .map_err(|e| TaskError::Invalid(e.into()))?;
        let _guard = self.staging.lock().map_err(storage)?;
        if hash(audio)? != identity.content_hash || hash(model)? != identity.model_hash {
            return Err(TaskError::Invalid("input identity hash mismatch".into()));
        }
        let directory = self.root.join(key);
        std::fs::create_dir_all(&directory).map_err(storage)?;
        let stored_audio = directory.join("input.audio");
        if !stored_audio.exists() {
            // Large source audio is copied in bounded chunks, then atomically published.
            let temporary = directory.join(format!("{}.pending", uuid::Uuid::new_v4()));
            let mut target = std::fs::File::create(&temporary).map_err(storage)?;
            std::io::copy(
                &mut std::fs::File::open(audio).map_err(storage)?,
                &mut target,
            )
            .map_err(storage)?;
            target.sync_all().map_err(storage)?;
            if hash(&temporary)? != identity.content_hash {
                let _ = std::fs::remove_file(temporary);
                return Err(TaskError::Invalid("input changed during staging".into()));
            }
            std::fs::rename(temporary, &stored_audio).map_err(storage)?;
        }
        if hash(&stored_audio)? != identity.content_hash {
            return Err(TaskError::Invalid("stored input hash mismatch".into()));
        }
        let inputs = Inputs {
            audio: stored_audio,
            model: std::fs::canonicalize(model).map_err(storage)?,
        };
        atomic_write(
            &directory.join("inputs.json"),
            &serde_json::to_vec(&inputs).map_err(storage)?,
        )
        .map_err(storage)?;
        Ok(())
    }

    pub fn generation_directory(&self, task: &SeparationTask) -> Result<PathBuf, TaskError> {
        let key = task
            .identity
            .artifact_key()
            .map_err(|e| TaskError::Invalid(e.into()))?;
        if key != task.artifact_key || task.generation < 1 {
            return Err(TaskError::Invalid("invalid task generation".into()));
        }
        Ok(self
            .root
            .join(key)
            .join(format!("generation-{}", task.generation)))
    }

    /// Published FLAC and input identity remain intact. Only a completed task's
    /// replay windows, or scratch from fenced generations, can be collected.
    pub fn collect_scratch(&self, task: &SeparationTask) -> Result<(), TaskError> {
        let current = self.queue.get(&task.task_id)?;
        if current.generation < 1 {
            return Ok(());
        }
        let directory = self.generation_directory(&current)?;
        let root = directory
            .parent()
            .expect("generation has an artifact parent");
        let completed = current.state == SeparationState::Completed;
        let remove = |path: &Path| -> Result<(), TaskError> {
            match std::fs::remove_dir_all(path) {
                Ok(()) => Ok(()),
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
                Err(error) => Err(storage(error)),
            }
        };
        for entry in std::fs::read_dir(root).map_err(storage)? {
            let entry = entry.map_err(storage)?;
            if !entry.file_type().map_err(storage)?.is_dir() {
                continue;
            }
            let name = entry.file_name();
            let Some(generation) = name
                .to_str()
                .and_then(|s| s.strip_prefix("generation-"))
                .and_then(|s| s.parse::<i64>().ok())
            else {
                continue;
            };
            if generation > 0
                && (generation < current.generation
                    || (completed && generation == current.generation))
            {
                remove(&entry.path().join("stems"))?;
            }
        }
        if completed {
            remove(&root.join("windows"))?;
        }
        Ok(())
    }

    pub async fn run_next(&self, owner: &str) -> Result<Option<SeparationTask>, TaskError> {
        let Some(lease) = self.queue.claim(owner, now(), 30_000)? else {
            return Ok(None);
        };
        self.collect_scratch(&lease.task)?;
        let result = self.produce(&lease).await;
        match result {
            Ok(()) => {
                let completed = self.queue.complete(&lease, now())?;
                self.collect_scratch(&completed)?;
                Ok(Some(completed))
            }
            Err(error) => {
                let task = self.queue.get(&lease.task.task_id)?;
                // A pause, cancellation, expired lease or replacement generation is
                // owned by the repository. Never overwrite it with worker failure.
                if task.state != SeparationState::Running
                    || task.generation != lease.task.generation
                {
                    return Ok(Some(task));
                }
                // A read-only decode cancellation check observes the stop request
                // before any PCM checkpoint can acknowledge it.
                if task.stop_requested.is_some() {
                    return self
                        .queue
                        .checkpoint(&lease, task.checkpoint, now())
                        .map(Some);
                }
                self.queue.fail(&lease, &error.to_string(), now()).map(Some)
            }
        }
    }

    async fn produce(&self, lease: &WorkerLease) -> Result<(), TaskError> {
        validate_processing_version(&lease.task.identity)?;
        let directory = self.generation_directory(&lease.task)?;
        let inputs: Inputs = serde_json::from_slice(
            &std::fs::read(self.root.join(&lease.task.artifact_key).join("inputs.json"))
                .map_err(storage)?,
        )
        .map_err(storage)?;
        if hash(&inputs.audio)? != lease.task.identity.content_hash
            || hash(&inputs.model)? != lease.task.identity.model_hash
        {
            return Err(TaskError::Invalid("worker input hash mismatch".into()));
        }
        std::fs::create_dir(&directory).map_err(storage)?;
        let mut command = Command::new(&self.executable);
        command.args([
            "-hide_banner",
            "-loglevel",
            "error",
            "-f",
            "s16le",
            "-ar",
            "44100",
            "-ac",
            "2",
            "-i",
            "pipe:0",
            "-c:a",
            "flac",
            "-strict",
            "-2",
            "-movflags",
            "+empty_moov+default_base_moof",
            "-frag_duration",
            "2000000",
            "-flush_packets",
            "1",
            "-f",
            "mp4",
            "pipe:1",
        ]);
        let encoder = Arc::new(Mutex::new(Some(
            // Lossless FLAC has no encoder priming; PCM frame zero is source time zero.
            FragmentedMedia::spawn_aligned(command, &directory.join("instrumental"), 0)
                .map_err(storage)?,
        )));
        let callback_encoder = encoder.clone();
        let queue = self.queue.clone();
        let callback_lease = lease.clone();
        let observer = Arc::new(move |update: crate::application::ports::SeparationUpdate| {
            if update.total_pcm_bytes.is_none()
                && update.instrumental_pcm.is_empty()
                && update.vocal_pcm.is_empty()
            {
                return queue.check_lease(&callback_lease, now()).is_ok();
            }
            let Ok(mut locked) = callback_encoder.lock() else {
                return false;
            };
            let Some(process) = locked.as_mut() else {
                return false;
            };
            let result = (|| -> Result<(), TaskError> {
                if let Some(bytes) = update.total_pcm_bytes {
                    if bytes % 4 != 0 {
                        return Err(TaskError::Invalid("unaligned stereo PCM length".into()));
                    }
                    process.set_valid_duration(bytes / 4).map_err(storage)?;
                }
                let published = process.snapshot().map_err(storage)?.fragments.len() as u64;
                // Recovery replays verified completed inference windows into a fresh
                // encoding generation; committed media is never appended in place.
                let task = queue.checkpoint(
                    &callback_lease,
                    published.max(callback_lease.task.checkpoint),
                    now(),
                )?;
                if task.state != SeparationState::Running {
                    return Err(TaskError::Conflict);
                }
                process
                    .input
                    .as_mut()
                    .ok_or_else(|| TaskError::Invalid("closed encoder".into()))?
                    .write_all(&update.instrumental_pcm)
                    .map_err(storage)?;
                Ok(())
            })();
            result.is_ok()
        });
        let request = SeparationRequest {
            checkpoint: Some(crate::application::ports::SeparationCheckpoint {
                directory: self.root.join(&lease.task.artifact_key).join("windows"),
                identity: lease.task.artifact_key.clone(),
            }),
            input_audio: inputs.audio,
            model_path: inputs.model,
            output_dir: directory.join("stems"),
        };
        let inference = self.separator.separate_streaming(request, observer);
        tokio::pin!(inference);
        let mut heartbeat = tokio::time::interval(Duration::from_secs(5));
        loop {
            tokio::select! {
                result = &mut inference => { result.map_err(storage)?; break; }
                _ = heartbeat.tick() => {
                    if let Err(error) = self.queue.heartbeat(lease, now(), 30_000) {
                        // Dropping the join future does not stop blocking inference.
                        // Its observer sees fencing and exits at the next safe boundary.
                        let _ = (&mut inference).await;
                        return Err(error);
                    }
                }
            }
        }
        let process = encoder
            .lock()
            .map_err(storage)?
            .take()
            .ok_or_else(|| TaskError::Invalid("missing encoder".into()))?;
        // Waiting for encoder drain must not block the async scheduler or heartbeat.
        let finish = tokio::task::spawn_blocking(move || process.finish());
        tokio::pin!(finish);
        let manifest = loop {
            tokio::select! {
                result = &mut finish => { break result.map_err(storage)?.map_err(storage)?; }
                _ = heartbeat.tick() => {
                    if let Err(error) = self.queue.heartbeat(lease, now(), 30_000) {
                        let _ = (&mut finish).await;
                        return Err(error);
                    }
                }
            }
        };
        let state = self.queue.checkpoint(
            lease,
            (manifest.fragments.len() as u64).max(lease.task.checkpoint),
            now(),
        )?;
        if state.state != SeparationState::Running {
            return Err(TaskError::Conflict);
        }
        Ok(())
    }
}
