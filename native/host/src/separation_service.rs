//! Source preparation and inference admission without Host player or UI state.
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use miaobb_native_core::application::ports::AudioSeparator;
use miaobb_native_core::application::separation::{SeparationTaskRepository, TaskError};
use miaobb_native_core::domain::separation::SeparationIdentity;
use miaobb_native_core::infrastructure::fragmented_media::atomic_write;
use miaobb_native_core::infrastructure::separation_preparation::{
    PreparationIdentity, PreparationLease, PreparationTask, SeparationPreparation,
};
use miaobb_native_core::infrastructure::separation_queue::SqliteSeparationQueue;
use miaobb_native_core::infrastructure::separation_worker::SeparationWorker;
use sha2::{Digest, Sha256};

use crate::source::SourceAdapter;

pub struct SeparationService {
    root: PathBuf,
    events: std::sync::Mutex<crate::separation_events::SeparationEvents>,
    source: Arc<dyn SourceAdapter>,
    pub preparation: Arc<SeparationPreparation>,
    pub queue: Arc<SqliteSeparationQueue>,
    pub worker: Arc<SeparationWorker>,
    pub scheduler:
        Arc<miaobb_native_core::infrastructure::separation_scheduler::SeparationSchedulerStore>,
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
pub(crate) fn digest(path: &Path) -> Result<String, TaskError> {
    let mut input = std::fs::File::open(path).map_err(storage)?;
    let mut hash = Sha256::new();
    let mut buffer = [0_u8; 65536];
    loop {
        let read = input.read(&mut buffer).map_err(storage)?;
        if read == 0 {
            break;
        }
        hash.update(&buffer[..read]);
    }
    Ok(format!("{:x}", hash.finalize()))
}
impl SeparationService {
    pub fn new(
        root: &Path,
        source: Arc<dyn SourceAdapter>,
        separator: Arc<dyn AudioSeparator>,
        ffmpeg: PathBuf,
    ) -> Result<Arc<Self>, TaskError> {
        std::fs::create_dir_all(root.join("models")).map_err(storage)?;
        let root = std::fs::canonicalize(root).map_err(storage)?;
        let preparation = Arc::new(SeparationPreparation::open(
            &root.join("preparation.sqlite"),
        )?);
        let queue = Arc::new(SqliteSeparationQueue::open(&root.join("inference.sqlite"))?);
        let worker = Arc::new(SeparationWorker::new(
            queue.clone(),
            separator,
            ffmpeg,
            root.join("artifacts"),
        )?);
        let scheduler = Arc::new(miaobb_native_core::infrastructure::separation_scheduler::SeparationSchedulerStore::open(&root.join("scheduler.sqlite"))?);
        Ok(Arc::new(Self {
            events: std::sync::Mutex::new(Default::default()),
            scheduler,
            root,
            source,
            preparation,
            queue,
            worker,
        }))
    }
    pub fn events(
        &self,
        request: miaobb_contracts::playback::EventRequest,
    ) -> Result<miaobb_contracts::playback::EventBatch, TaskError> {
        self.events.lock().map_err(storage)?.read(self, request)
    }
    pub fn disk_usage(&self) -> Result<u64, TaskError> {
        disk_usage_with_hook(&self.root, &mut |_| {}).map_err(storage)
    }

    pub fn disk_budget_reason(&self) -> Result<Option<&'static str>, TaskError> {
        // Reconcile interrupted cleanup and artifacts produced by older releases
        // before deciding that retained scratch prevents further work.
        for entry in std::fs::read_dir(self.root.join("artifacts")).map_err(storage)? {
            let entry = entry.map_err(storage)?;
            if !entry.file_type().map_err(storage)?.is_dir() {
                continue;
            }
            let key = entry.file_name().to_string_lossy().into_owned();
            match self.queue.get_by_artifact(&key) {
                Ok(task) => self.worker.collect_scratch(&task)?,
                Err(TaskError::NotFound) => {}
                Err(error) => return Err(error),
            }
        }
        // Leave one bounded inference-window allocation for work already in flight.
        Ok((self.disk_usage()?.saturating_add(64 * 1024 * 1024)
            >= self.scheduler.policy()?.disk_budget_bytes)
            .then_some("DISK_BUDGET_EXHAUSTED"))
    }
    /// Model path comes from a Native model catalog, never a frontend path field.
    pub fn ensure(
        &self,
        identity: &PreparationIdentity,
        model: &Path,
        request: &str,
        priority: i32,
    ) -> Result<PreparationTask, TaskError> {
        self.register_model(identity, model)?;
        self.preparation.ensure(identity, request, priority, now())
    }
    pub fn register_model(
        &self,
        identity: &PreparationIdentity,
        model: &Path,
    ) -> Result<(), TaskError> {
        identity.key()?;
        if !identity.processing_version.ends_with(
            miaobb_native_core::infrastructure::separation_worker::OUTPUT_PROCESSING_SUFFIX,
        ) {
            return Err(TaskError::Invalid(
                "unsupported separation processing version".into(),
            ));
        }
        if identity.provider != "bilibili" || !identity.source_version.is_empty() {
            return Err(TaskError::Invalid(
                "unsupported source provider/version".into(),
            ));
        }
        if digest(model)? != identity.model_hash {
            return Err(TaskError::Invalid("model hash mismatch".into()));
        }
        let path = std::fs::canonicalize(model).map_err(storage)?;
        atomic_write(
            &self
                .root
                .join("models")
                .join(format!("{}.json", identity.model_hash)),
            &serde_json::to_vec(&path).map_err(storage)?,
        )
        .map_err(storage)?;
        Ok(())
    }
    pub fn admit_automatic_rules(&self) -> Result<(), TaskError> {
        for rule in self.scheduler.pending_rules()? {
            self.scheduler.admit_rule(&rule, |request| {
                self.preparation
                    .ensure(&rule.identity, request, rule.priority, now())?;
                Ok(())
            })?;
        }
        Ok(())
    }

    /// Platform scheduler owns invocation/permission. This service never uses a JS timer.
    pub async fn prepare_next(
        self: &Arc<Self>,
        owner: &str,
    ) -> Result<Option<PreparationTask>, TaskError> {
        let Some(lease) = self.preparation.claim(owner, now(), 30_000)? else {
            return Ok(None);
        };
        let operation = self.prepare(&lease);
        tokio::pin!(operation);
        let mut heartbeat = tokio::time::interval(Duration::from_secs(5));
        let result = loop {
            tokio::select! {
                value=&mut operation=>break value,
                _=heartbeat.tick()=>if let Err(error)=self.preparation.heartbeat(&lease,now(),30_000){break Err(error)},
            }
        };
        match result {
            Ok(_) => self.preparation.get(&lease.task.id).map(Some),
            Err(_) => {
                let task = self.preparation.get(&lease.task.id)?;
                if task.state != "running" || task.generation != lease.task.generation {
                    return Ok(Some(task));
                }
                self.preparation
                    .fail(&lease, "PREPARATION_FAILED", now())
                    .map(Some)
            }
        }
    }
    async fn prepare(self: &Arc<Self>, lease: &PreparationLease) -> Result<String, TaskError> {
        let directory = self
            .root
            .join("downloads")
            .join(&lease.task.id)
            .join(lease.task.generation.to_string());
        tokio::fs::create_dir_all(&directory)
            .await
            .map_err(storage)?;
        let path = directory.join("source.audio");
        let queue = self.preparation.clone();
        let id = lease.task.id.clone();
        let generation = lease.task.generation;
        let observer = Arc::new(move |_: u64, _: Option<u64>| {
            queue
                .get(&id)
                .is_ok_and(|task| task.state == "running" && task.generation == generation)
        });
        let source = &lease.task.identity;
        // No signed URL is persisted. Each attempt resolves through the source adapter.
        let downloaded = self
            .source
            .download_audio_to(&source.video_id, &source.part_id, &path, Some(observer))
            .await;
        if downloaded.is_err() {
            let _ = tokio::fs::remove_file(&path).await;
            return Err(TaskError::Storage("DOWNLOAD_FAILED".into()));
        }
        let model: PathBuf = serde_json::from_slice(
            &tokio::fs::read(
                self.root
                    .join("models")
                    .join(format!("{}.json", source.model_hash)),
            )
            .await
            .map_err(storage)?,
        )
        .map_err(storage)?;
        let worker = self.worker.clone();
        let preparation = self.preparation.clone();
        let queue = self.queue.clone();
        let lease = lease.clone();
        let source = source.clone();
        let input = path.clone();
        let request = format!("preparation:{}", lease.task.id);
        let priority = lease.task.priority;
        let result = tokio::task::spawn_blocking(move || {
            let identity = SeparationIdentity {
                provider: source.provider,
                video_id: source.video_id,
                part_id: source.part_id,
                content_hash: digest(&input)?,
                model_hash: source.model_hash,
                processing_version: source.processing_version,
            };
            worker.stage_inputs(&identity, &input, &model)?;
            preparation
                .admit(&lease, now(), || {
                    queue
                        .ensure(&identity, &request, priority, now())
                        .map(|task| task.task_id)
                })
                .map(|task| task.id)
        })
        .await
        .map_err(storage)?;
        let _ = tokio::fs::remove_file(path).await;
        result
    }
    pub fn command(
        &self,
        id: &str,
        operation: &str,
        revision: u64,
        request: &str,
    ) -> Result<miaobb_contracts::playback::SeparationTaskSnapshot, TaskError> {
        let revision =
            i64::try_from(revision).map_err(|_| TaskError::Invalid("revision overflow".into()))?;
        let child_request = format!(
            "{:x}",
            Sha256::digest(serde_json::to_vec(&(id, request)).map_err(storage)?)
        );
        self.preparation
            .command(id, operation, revision, request, now(), |preparation| {
                let child_revision = revision
                    .checked_sub(preparation.revision)
                    .ok_or(TaskError::Conflict)?;
                if child_revision < 1 {
                    return Err(TaskError::Conflict);
                }
                self.queue.command(
                    preparation
                        .inference_task_id
                        .as_ref()
                        .ok_or(TaskError::Conflict)?,
                    operation,
                    child_revision,
                    &child_request,
                    now(),
                )?;
                Ok(())
            })?;
        self.snapshot(id)
    }

    /// A stable preparation ID spans download and inference; revisions never reset
    /// when the verified content identity becomes available.
    pub fn snapshot(
        &self,
        id: &str,
    ) -> Result<miaobb_contracts::playback::SeparationTaskSnapshot, TaskError> {
        use miaobb_contracts::playback::{SeparationTaskSnapshot, SourceKey};
        let preparation = self.preparation.get(id)?;
        let child = preparation
            .inference_task_id
            .as_ref()
            .map(|id| self.queue.get(id))
            .transpose()?;
        let revision = preparation
            .revision
            .checked_add(child.as_ref().map_or(0, |t| t.revision))
            .ok_or_else(|| TaskError::Storage("task revision overflow".into()))?;
        let state = if let Some(task) = &child {
            serde_json::to_value(task.state)
                .map_err(storage)?
                .as_str()
                .ok_or_else(|| TaskError::Storage("invalid task state".into()))?
                .to_owned()
        } else {
            preparation.state.clone()
        };
        Ok(SeparationTaskSnapshot {
            task_id: preparation.id,
            source: Some(SourceKey {
                provider: preparation.identity.provider,
                video_id: preparation.identity.video_id,
                part_id: preparation.identity.part_id,
                source_version: preparation.identity.source_version,
            }),
            artifact_key: child.as_ref().map(|t| t.artifact_key.clone()),
            provisional_key: preparation.provisional_key,
            model_hash: preparation.identity.model_hash,
            processing_version: preparation.identity.processing_version,
            state,
            phase: if child.is_some() {
                "inference"
            } else {
                "preparation"
            }
            .into(),
            revision: revision as u64,
            generation: child.as_ref().map_or(0, |t| t.generation) as u64,
            checkpoint: child.as_ref().map_or(0, |t| t.checkpoint),
            error: child
                .as_ref()
                .and_then(|t| t.error.clone())
                .or(preparation.error),
        })
    }

    pub fn inference_task(
        &self,
        preparation_id: &str,
    ) -> Result<Option<miaobb_native_core::domain::separation::SeparationTask>, TaskError> {
        self.preparation
            .get(preparation_id)?
            .inference_task_id
            .map(|id| self.queue.get(&id))
            .transpose()
    }
}

// The hook lets tests place an atomic publication between enumeration and stat.
// Production supplies a no-op; all accounting uses actual filesystem metadata.
fn disk_usage_with_hook(path: &Path, before_stat: &mut impl FnMut(&Path)) -> std::io::Result<u64> {
    use std::io::ErrorKind;
    let mut bytes = 0_u64;
    // Failure to open the requested root is still a storage failure. Only a
    // disappeared child from an already-open directory is normal concurrent work.
    for entry in std::fs::read_dir(path)? {
        let entry = match entry {
            Ok(entry) => entry,
            Err(error) if error.kind() == ErrorKind::NotFound => continue,
            Err(error) => return Err(error),
        };
        let kind = match entry.file_type() {
            Ok(kind) => kind,
            Err(error) if error.kind() == ErrorKind::NotFound => continue,
            Err(error) => return Err(error),
        };
        before_stat(&entry.path());
        let result = if kind.is_dir() {
            disk_usage_with_hook(&entry.path(), before_stat)
        } else if kind.is_file() {
            entry.metadata().map(|metadata| metadata.len())
        } else {
            Ok(0)
        };
        match result {
            Ok(size) => bytes = bytes.saturating_add(size),
            Err(error) if error.kind() == ErrorKind::NotFound => continue,
            Err(error) => return Err(error),
        }
    }
    Ok(bytes)
}

#[cfg(test)]
mod disk_accounting_tests {
    use super::*;

    #[test]
    fn atomic_publication_during_budget_scan_is_not_storage_failure() {
        let root = tempfile::tempdir().unwrap();
        std::fs::write(root.path().join("stable"), [0; 1024]).unwrap();
        std::fs::write(root.path().join("window.pending"), [0; 32]).unwrap();
        let mut renamed = false;
        let bytes = disk_usage_with_hook(root.path(), &mut |path| {
            if path.file_name().unwrap() == "window.pending" {
                std::fs::rename(path, path.with_file_name("window.json")).unwrap();
                renamed = true;
            }
        })
        .expect("normal atomic publication must not interrupt the owner");
        assert!(renamed);
        assert!((1024..=1056).contains(&bytes));
        assert_eq!(
            disk_usage_with_hook(root.path(), &mut |_| {}).unwrap(),
            1056
        );
    }

    #[test]
    fn concurrent_child_cleanup_does_not_hide_a_real_root_error() {
        let root = tempfile::tempdir().unwrap();
        let child = root.path().join("obsolete-generation");
        std::fs::create_dir(&child).unwrap();
        std::fs::write(child.join("old"), [0; 32]).unwrap();
        std::fs::write(root.path().join("active"), [0; 1024]).unwrap();
        let bytes = disk_usage_with_hook(root.path(), &mut |path| {
            if path == child {
                std::fs::remove_dir_all(path).unwrap();
            }
        })
        .unwrap();
        assert_eq!(bytes, 1024);
    }

    #[test]
    fn missing_accounting_root_is_still_an_error() {
        let root = tempfile::tempdir().unwrap();
        assert!(disk_usage_with_hook(&root.path().join("missing"), &mut |_| {}).is_err());
    }
}
