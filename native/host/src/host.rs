use std::collections::{HashMap, HashSet};
use std::io::Read;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use miaobb_contracts::generated::{HybridErrorDto, HybridRequestEnvelope, HybridResponseEnvelope};
use miaobb_native_core::application::ports::AudioSeparator;
use miaobb_native_core::domain::catalog::{VideoDetail, VideoSummary};
use miaobb_native_core::infrastructure::cache::NativeFileCache;
use miaobb_native_core::infrastructure::media_gateway::NativeMediaGateway;
use miaobb_native_core::infrastructure::storage::sqlite::{
    AppSettings, SqliteUserDataStore, StoredFavoriteVideo,
};
use miaobb_native_core::infrastructure::uvr::{MdxNetSeparator, UvrProcessSeparator};
use qrcode::QrCode;
use qrcode::render::svg;
use serde::Deserialize;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use thiserror::Error;
use tokio::io::AsyncWriteExt;
use uuid::Uuid;

use crate::source::{BilibiliSource, LoginState, SourceAdapter, SourceError, SourceUser};

fn lock_runtime_directory(file: &std::fs::File) -> Result<(), HostError> {
    // Rust 1.91's std file locks explicitly exclude Android. Bionic supports
    // flock, with the same open-file lifetime semantics used on Linux.
    #[cfg(target_os = "android")]
    let result = {
        use std::os::fd::AsRawFd;
        // SAFETY: the live File owns this descriptor for the entire call.
        if unsafe { libc::flock(file.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) } == 0 {
            Ok(())
        } else {
            Err(std::io::Error::last_os_error())
        }
    };
    #[cfg(not(target_os = "android"))]
    let result = file.try_lock().map_err(std::io::Error::from);
    result.map_err(|error| {
        HostError::Storage(if error.kind() == std::io::ErrorKind::WouldBlock {
            "DATA_DIRECTORY_IN_USE".into()
        } else {
            format!("DATA_DIRECTORY_LOCK_FAILED: {error}")
        })
    })
}

#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct HostConfig {
    pub platform: String,
    pub data_dir: PathBuf,
    pub uvr_executable: Option<PathBuf>,
    pub uvr_model: Option<PathBuf>,
    #[serde(default)]
    pub media_executable: Option<PathBuf>,
    #[serde(default)]
    pub source_mode: Option<String>,
}

#[derive(Debug, Error)]
pub enum HostError {
    #[error("invalid hybrid request: {0}")]
    InvalidRequest(#[from] serde_json::Error),
    #[error(transparent)]
    Source(#[from] SourceError),
    #[error("native storage failed: {0}")]
    Storage(String),
    #[error("native media failed: {0}")]
    Media(String),
    #[error("artifact has no published generation yet")]
    ArtifactNotReady,
    #[error("task revision changed")]
    TaskConflict,
    #[error("favorite operation failed: {0}")]
    Favorite(String),
    #[error("a QR login has not been started")]
    LoginNotStarted,
    #[error("the video or part is not loaded")]
    VideoNotLoaded,
    #[error("the player is not ready")]
    PlayerNotReady,
    #[error("the UVR runtime and model are not installed")]
    ModelNotInstalled,
    #[error("the requested UVR model does not exist")]
    ModelNotFound,
    #[error("the UVR model download failed: {0}")]
    ModelDownload(String),
    #[error("the requested method is not supported")]
    MethodNotFound,
    #[error("a native task is still running")]
    TaskRunning,
    #[error("invalid request payload")]
    InvalidPayload,
}

struct HostState {
    auth: Option<SourceUser>,
    qr_key: Option<String>,
    revision: u64,
    videos: HashMap<String, VideoDetail>,
    task_sequence: u64,
    active_model_id: Option<String>,
    tasks: HashMap<String, TaskState>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ModelFileState {
    Missing,
    Valid,
    Corrupt,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct ModelFingerprint {
    model_size: u64,
    model_modified: std::time::SystemTime,
    license_size: u64,
    license_modified: std::time::SystemTime,
}

#[derive(Clone, Debug)]
struct ModelIntegrityEntry {
    fingerprint: ModelFingerprint,
    state: ModelFileState,
}

#[derive(Clone)]
struct TaskState {
    id: String,
    kind: String,
    target_id: String,
    status: String,
    progress_permille: u32,
    phase: String,
    playable: bool,
    error_code: Option<String>,
    cancel: Arc<AtomicBool>,
}

impl TaskState {
    fn dto(&self) -> Value {
        json!({
            "id": self.id,
            "kind": self.kind,
            "status": self.status,
            "progressPermille": self.progress_permille,
            "phase": self.phase,
            "playable": self.playable,
            "errorCode": self.error_code,
        })
    }
}

pub struct NativeHost {
    separation_runner: Option<crate::separation_runner::SeparationRunner>,
    separation_artifacts: Option<crate::artifact_service::SeparationArtifactService>,
    separation_service: Option<Arc<crate::separation_service::SeparationService>>,
    media_resources: Option<Arc<crate::media_service::MediaResourceService>>,
    config: HostConfig,
    source: Arc<dyn SourceAdapter>,
    store: Mutex<SqliteUserDataStore>,
    cache: Arc<NativeFileCache>,
    gateway: Arc<NativeMediaGateway>,
    separator: Option<Arc<dyn AudioSeparator>>,
    model_integrity: Arc<Mutex<HashMap<String, ModelIntegrityEntry>>>,
    state: Arc<Mutex<HostState>>,
    _directory_lock: std::fs::File,
}

impl NativeHost {
    pub async fn new(config: HostConfig) -> Result<Arc<Self>, HostError> {
        let db_path = config.data_dir.join("user-data.sqlite3");
        let store = SqliteUserDataStore::open(&db_path)
            .map_err(|error| HostError::Storage(error.to_string()))?;
        let session = store
            .load_session()
            .map_err(|error| HostError::Storage(error.to_string()))?;
        #[cfg(feature = "test-fixtures")]
        let fixture_mode = config.source_mode.as_deref() == Some("fixture");
        #[cfg(not(feature = "test-fixtures"))]
        let fixture_mode = false;
        #[cfg(not(feature = "test-fixtures"))]
        if config
            .source_mode
            .as_deref()
            .is_some_and(|mode| mode != "bilibili")
        {
            return Err(HostError::InvalidPayload);
        }
        let source: Arc<dyn SourceAdapter> = if fixture_mode {
            #[cfg(feature = "test-fixtures")]
            {
                crate::fixture::source()
            }
            #[cfg(not(feature = "test-fixtures"))]
            {
                unreachable!()
            }
        } else {
            Arc::new(BilibiliSource::new(session.as_deref())?)
        };
        let separator: Option<Arc<dyn AudioSeparator>> = if fixture_mode {
            #[cfg(feature = "test-fixtures")]
            {
                let model = config.data_dir.join("fixture-model.onnx");
                std::fs::write(&model, b"fixture-model")
                    .map_err(|error| HostError::Storage(error.to_string()))?;
                Some(crate::fixture::separator(&config.platform))
            }
            #[cfg(not(feature = "test-fixtures"))]
            unreachable!()
        } else if let Some(executable) = config.uvr_executable.as_deref() {
            Some(Arc::new(UvrProcessSeparator::new(executable)))
        } else {
            Some(Arc::new(MdxNetSeparator::new()))
        };
        let config = if fixture_mode {
            #[cfg(feature = "test-fixtures")]
            {
                HostConfig {
                    uvr_model: Some(config.data_dir.join("fixture-model.onnx")),
                    ..config
                }
            }
            #[cfg(not(feature = "test-fixtures"))]
            unreachable!()
        } else {
            config
        };
        let host = Self::with_parts(config, store, source, separator).await?;
        if host.config.platform == "desktop" {
            host.start_separation_runner();
        }
        Ok(host)
    }

    pub async fn with_parts(
        config: HostConfig,
        store: SqliteUserDataStore,
        source: Arc<dyn SourceAdapter>,
        separator: Option<Arc<dyn AudioSeparator>>,
    ) -> Result<Arc<Self>, HostError> {
        std::fs::create_dir_all(&config.data_dir)
            .map_err(|error| HostError::Storage(error.to_string()))?;
        let directory_lock = std::fs::OpenOptions::new()
            .create(true)
            .truncate(false)
            .read(true)
            .write(true)
            .open(config.data_dir.join(".runtime.lock"))
            .map_err(|error| HostError::Storage(error.to_string()))?;
        lock_runtime_directory(&directory_lock)?;
        // Resource leases are process-local. After exclusive ownership is obtained,
        // previous runtime resources cannot have a live gateway consumer.
        let abandoned = config.data_dir.join("media-resources-v1");
        if abandoned.exists() {
            if std::fs::symlink_metadata(&abandoned)
                .map_err(|e| HostError::Storage(e.to_string()))?
                .file_type()
                .is_symlink()
            {
                return Err(HostError::Storage("invalid resource directory".into()));
            }
            for entry in
                std::fs::read_dir(&abandoned).map_err(|e| HostError::Storage(e.to_string()))?
            {
                let entry = entry.map_err(|e| HostError::Storage(e.to_string()))?;
                if entry
                    .file_type()
                    .map_err(|e| HostError::Storage(e.to_string()))?
                    .is_dir()
                    && uuid::Uuid::parse_str(&entry.file_name().to_string_lossy()).is_ok()
                {
                    std::fs::remove_dir_all(entry.path())
                        .map_err(|e| HostError::Storage(e.to_string()))?;
                }
            }
        }
        let cache = Arc::new(
            NativeFileCache::new(&config.data_dir.join("cache"))
                .map_err(|error| HostError::Storage(error.to_string()))?,
        );
        let gateway = Arc::new(
            NativeMediaGateway::bind_local()
                .await
                .map_err(|error| HostError::Media(error.to_string()))?,
        );
        let server = gateway.clone();
        tokio::spawn(async move {
            let _ = server.serve().await;
        });
        let auth = source.current_user().await.unwrap_or(None).map(|mut user| {
            user.avatar_url = gateway
                .register_remote(&user.avatar_url, "image/jpeg", source.session().as_deref())
                .unwrap_or_default();
            user
        });
        let active_model_id = if separator.is_none() {
            None
        } else if config.uvr_model.as_ref().is_some_and(|path| path.is_file()) {
            Some("uvr-main".into())
        } else {
            active_builtin_model(&config)
        };
        // Model inference initialization belongs to separation, never Host/media startup.
        let media_resources = config
            .media_executable
            .as_ref()
            .map(|executable| {
                crate::media_service::MediaResourceService::new(
                    &config.data_dir.join("media-resources-v1"),
                    executable,
                    gateway.clone(),
                )
            })
            .transpose()
            .map_err(|error| HostError::Media(error.to_string()))?;
        let separation_service = match (&config.media_executable, &separator) {
            (Some(executable), Some(separator)) => Some(
                crate::separation_service::SeparationService::new(
                    &config.data_dir.join("separation-v2"),
                    source.clone(),
                    separator.clone(),
                    executable.clone(),
                )
                .map_err(|error| HostError::Storage(error.to_string()))?,
            ),
            _ => None,
        };
        let separation_artifacts = separation_service
            .as_ref()
            .map(|service| {
                crate::artifact_service::SeparationArtifactService::new(
                    service.clone(),
                    &config.data_dir.join("separation-v2/artifacts"),
                    gateway.clone(),
                )
            })
            .transpose()
            .map_err(|e| HostError::Media(e.to_string()))?;
        let separation_runner = separation_service
            .as_ref()
            .map(|service| crate::separation_runner::SeparationRunner::new(service.clone()));
        Ok(Arc::new(Self {
            _directory_lock: directory_lock,
            separation_runner,
            separation_artifacts,
            separation_service,
            media_resources,
            config,
            source,
            store: Mutex::new(store),
            cache,
            gateway,
            separator,
            model_integrity: Arc::new(Mutex::new(HashMap::new())),
            state: Arc::new(Mutex::new(HostState {
                auth,
                qr_key: None,
                revision: 1,
                videos: HashMap::new(),
                task_sequence: 0,
                active_model_id,
                tasks: HashMap::new(),
            })),
        }))
    }

    pub fn set_separation_conditions(&self, charging: bool, unmetered: bool, idle: bool) {
        if let Some(runner) = &self.separation_runner {
            runner.set_conditions(charging, unmetered, idle);
        }
    }

    pub fn start_separation_runner(&self) -> bool {
        if let Some(runner) = &self.separation_runner {
            runner.start();
            true
        } else {
            false
        }
    }
    pub fn stop_separation_runner(&self) {
        if let Some(runner) = &self.separation_runner {
            runner.stop();
        }
    }
    pub fn separation_runner_busy(&self) -> bool {
        self.separation_runner
            .as_ref()
            .is_some_and(|runner| runner.is_busy())
    }

    pub async fn handle_envelope_json(&self, request_json: &str) -> String {
        let parsed = serde_json::from_str::<HybridRequestEnvelope>(request_json);
        let request = match parsed {
            Ok(request) => request,
            Err(error) => {
                return serde_json::to_string(&HybridResponseEnvelope {
                    request_id: String::new(),
                    result_json: None,
                    error: Some(error_dto(&HostError::InvalidRequest(error))),
                    protocol_version: 1,
                })
                .expect("response envelope serialization");
            }
        };
        let payload = serde_json::from_str::<Value>(&request.payload_json)
            .map_err(HostError::InvalidRequest)
            .and_then(|payload| {
                if matches!(request.protocol_version, 1 | 2) {
                    Ok(payload)
                } else {
                    Err(HostError::InvalidPayload)
                }
            });
        let result = match payload {
            Ok(payload) if request.protocol_version == 2 => {
                self.dispatch_playback_v2(&request.method, payload).await
            }
            Ok(payload) => self.dispatch(&request.method, payload).await,
            Err(error) => Err(error),
        };
        let response = match result {
            Ok(result) => HybridResponseEnvelope {
                request_id: request.request_id,
                result_json: Some(result.to_string()),
                error: None,
                protocol_version: if request.protocol_version == 2 { 2 } else { 1 },
            },
            Err(error) => HybridResponseEnvelope {
                request_id: request.request_id,
                result_json: None,
                error: Some(error_dto(&error)),
                protocol_version: if request.protocol_version == 2 { 2 } else { 1 },
            },
        };
        serde_json::to_string(&response).expect("response envelope serialization")
    }

    async fn dispatch_playback_v2(&self, method: &str, payload: Value) -> Result<Value, HostError> {
        use miaobb_contracts::playback::{MediaResolveRequest, ResourceRequest};
        if method == "system.handshake" {
            let mut capabilities = Vec::new();
            if self.media_resources.is_some() {
                capabilities.push("segmented-original-v1");
            }
            if self.separation_service.is_some() {
                capabilities.extend([
                    "separation-tasks-v1",
                    "artifact-leases-v1",
                    "scheduler-v1",
                    "task-events-v1",
                ]);
            }
            return Ok(
                json!({"selectedProtocolVersion":2,"platform":self.config.platform,"capabilities":capabilities}),
            );
        }
        if method.starts_with("artifact.") {
            use miaobb_contracts::playback::{ArtifactRequest, LeaseRequest};
            let artifacts = self
                .separation_artifacts
                .as_ref()
                .ok_or_else(|| HostError::Media("SEPARATION_SERVICE_UNAVAILABLE".into()))?;
            return match method {
                "artifact.acquire" => {
                    let request: ArtifactRequest = serde_json::from_value(payload)?;
                    Ok(serde_json::to_value(
                        artifacts.acquire(&request.artifact_key).map_err(|e| {
                            if e.kind() == std::io::ErrorKind::WouldBlock {
                                HostError::ArtifactNotReady
                            } else {
                                HostError::Media(e.to_string())
                            }
                        })?,
                    )?)
                }
                "artifact.get" => {
                    let request: LeaseRequest = serde_json::from_value(payload)?;
                    Ok(serde_json::to_value(
                        artifacts
                            .get(&request.lease_id)
                            .map_err(|e| HostError::Media(e.to_string()))?,
                    )?)
                }
                "artifact.release" => {
                    let request: LeaseRequest = serde_json::from_value(payload)?;
                    Ok(json!({"released":artifacts.release(&request.lease_id)}))
                }
                _ => Err(HostError::MethodNotFound),
            };
        }
        if method.starts_with("separation.")
            || method.starts_with("scheduler.")
            || method == "events.get"
        {
            return self.dispatch_separation_v2(method, payload).await;
        }
        let resources = self
            .media_resources
            .as_ref()
            .ok_or_else(|| HostError::Media("MEDIA_TOOLCHAIN_UNAVAILABLE".into()))?;
        match method {
            "media.resolve" => {
                let request: MediaResolveRequest = serde_json::from_value(payload)?;
                let source = request.source.ok_or(HostError::InvalidPayload)?;
                if source.provider != "bilibili"
                    || !source.source_version.is_empty()
                    || source.video_id.is_empty()
                    || source.part_id.is_empty()
                {
                    return Err(HostError::InvalidPayload);
                }
                let streams = self
                    .source
                    .playback_sources(&source.video_id, &source.part_id, request.quality)
                    .await?;
                let snapshot = resources
                    .resolve(streams)
                    .await
                    .map_err(|error| HostError::Media(error.to_string()))?;
                Ok(serde_json::to_value(snapshot.into_contract())?)
            }
            "media.get" => {
                let request: ResourceRequest = serde_json::from_value(payload)?;
                let snapshot = resources
                    .snapshot(&request.resource_id)
                    .map_err(|error| HostError::Media(error.to_string()))?;
                Ok(serde_json::to_value(snapshot.into_contract())?)
            }
            "media.release" => {
                let request: ResourceRequest = serde_json::from_value(payload)?;
                Ok(json!({"released":resources.release(&request.resource_id)}))
            }
            _ => Err(HostError::MethodNotFound),
        }
    }

    async fn dispatch_separation_v2(
        &self,
        method: &str,
        payload: Value,
    ) -> Result<Value, HostError> {
        use miaobb_contracts::playback::{
            SeparationEnsureRequest, SeparationReleaseRequest, SeparationTaskRequest,
        };
        use miaobb_native_core::infrastructure::separation_preparation::PreparationIdentity;
        let service = self
            .separation_service
            .as_ref()
            .ok_or_else(|| HostError::Media("SEPARATION_SERVICE_UNAVAILABLE".into()))?
            .clone();
        let task_error = |error: miaobb_native_core::application::separation::TaskError| {
            use miaobb_native_core::application::separation::TaskError;
            match error {
                TaskError::Conflict => HostError::TaskConflict,
                TaskError::Invalid(_) => HostError::InvalidPayload,
                TaskError::Storage(detail) => HostError::Storage(detail),
                TaskError::NotFound => HostError::InvalidPayload,
            }
        };
        match method {
            "events.get" => Ok(serde_json::to_value(
                service
                    .events(serde_json::from_value(payload)?)
                    .map_err(task_error)?,
            )?),
            "separation.list" => {
                let request: miaobb_contracts::playback::SeparationListRequest =
                    serde_json::from_value(payload)?;
                if request.after_id.len() > 128 {
                    return Err(HostError::InvalidPayload);
                }
                let limit = if request.limit == 0 {
                    50
                } else {
                    request.limit.min(100)
                };
                let mut ids = service
                    .preparation
                    .list_ids(&request.after_id, limit + 1)
                    .map_err(task_error)?;
                let next_after_id = if ids.len() > limit as usize {
                    ids.truncate(limit as usize);
                    ids.last().cloned()
                } else {
                    None
                };
                let tasks = ids
                    .iter()
                    .map(|id| service.snapshot(id))
                    .collect::<Result<Vec<_>, _>>()
                    .map_err(task_error)?;
                Ok(serde_json::to_value(
                    miaobb_contracts::playback::SeparationTaskList {
                        tasks,
                        next_after_id,
                    },
                )?)
            }
            "scheduler.get" | "scheduler.update" => {
                let policy = if method == "scheduler.update" {
                    service
                        .scheduler
                        .update_policy(serde_json::from_value(payload)?)
                        .map_err(task_error)?
                } else {
                    service.scheduler.policy().map_err(task_error)?
                };
                let policy = serde_json::from_value(serde_json::to_value(policy)?)?;
                let now = std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map_err(|e| HostError::Storage(e.to_string()))?
                    .as_millis() as i64;
                Ok(serde_json::to_value(
                    miaobb_contracts::playback::SchedulerStatus {
                        policy: Some(policy),
                        blocked_reason: service.scheduler.reason().map_err(task_error)?,
                        spent_millis_today: service.scheduler.charge(now, 0).map_err(task_error)?,
                    },
                )?)
            }
            "scheduler.rules" => Ok(serde_json::to_value(
                miaobb_contracts::playback::AutomaticSeparationRules {
                    rules: service
                        .scheduler
                        .rules()
                        .map_err(task_error)?
                        .into_iter()
                        .map(automatic_rule_contract)
                        .collect(),
                },
            )?),
            "separation.configuration" => {
                if self.config.uvr_executable.is_some() {
                    return Err(HostError::InvalidPayload);
                }
                let model_id = self
                    .state
                    .lock()
                    .expect("state lock poisoned")
                    .active_model_id
                    .clone()
                    .ok_or(HostError::ModelNotInstalled)?;
                let model_hash = if let Some(model) = builtin_model(&model_id) {
                    if self.builtin_model_file_state(model) != ModelFileState::Valid {
                        return Err(HostError::ModelNotInstalled);
                    }
                    model.sha256.to_owned()
                } else {
                    let path =
                        model_path(&self.config, &model_id).ok_or(HostError::ModelNotInstalled)?;
                    tokio::task::spawn_blocking(move || crate::separation_service::digest(&path))
                        .await
                        .map_err(|e| HostError::Storage(e.to_string()))?
                        .map_err(task_error)?
                };
                Ok(serde_json::to_value(miaobb_contracts::playback::SeparationConfiguration {
                    model_id, model_hash,
                    processing_version: format!("{}{}", miaobb_native_core::infrastructure::uvr::MDX_INFERENCE_VERSION,
                        miaobb_native_core::infrastructure::separation_worker::OUTPUT_PROCESSING_SUFFIX),
                })?)
            }
            "separation.ensure" | "scheduler.putRule" => {
                let rule: Option<miaobb_contracts::playback::AutomaticSeparationRule> =
                    if method == "scheduler.putRule" {
                        Some(serde_json::from_value(payload.clone())?)
                    } else {
                        None
                    };
                let request: SeparationEnsureRequest = if let Some(rule) = &rule {
                    SeparationEnsureRequest {
                        source: rule.source.clone(),
                        model_hash: rule.model_hash.clone(),
                        processing_version: rule.processing_version.clone(),
                        request_id: String::new(),
                        priority: rule.priority,
                    }
                } else {
                    serde_json::from_value(payload)?
                };
                let source = request.source.ok_or(HostError::InvalidPayload)?;
                let expected_version = format!(
                    "{}{}",
                    miaobb_native_core::infrastructure::uvr::MDX_INFERENCE_VERSION,
                    miaobb_native_core::infrastructure::separation_worker::OUTPUT_PROCESSING_SUFFIX
                );
                if request.processing_version != expected_version
                    || self.config.uvr_executable.is_some()
                {
                    return Err(HostError::InvalidPayload);
                }
                // Resolve only a Native-installed model; no player lookup or frontend path.
                let model = if let Some(path) = &self.config.uvr_model {
                    path.clone()
                } else {
                    let specification = BUILTIN_MODELS
                        .iter()
                        .find(|model| model.sha256 == request.model_hash)
                        .ok_or(HostError::ModelNotInstalled)?;
                    if self.builtin_model_file_state(specification) != ModelFileState::Valid {
                        return Err(HostError::ModelNotInstalled);
                    }
                    builtin_model_path(&self.config, specification)
                };
                let identity = PreparationIdentity {
                    provider: source.provider,
                    video_id: source.video_id,
                    part_id: source.part_id,
                    source_version: source.source_version,
                    model_hash: request.model_hash,
                    processing_version: request.processing_version,
                };
                if let Some(rule) = rule {
                    let saved = tokio::task::spawn_blocking(move || {
                        service.register_model(&identity, &model)?;
                        service.scheduler.put_rule(miaobb_native_core::infrastructure::separation_scheduler::AutomaticRule {
                            id: rule.id, revision: rule.revision, enabled: rule.enabled, identity, priority: rule.priority
                        })
                    }).await.map_err(|e| HostError::Storage(e.to_string()))?.map_err(task_error)?;
                    return Ok(serde_json::to_value(automatic_rule_contract(saved))?);
                }
                let queued = tokio::task::spawn_blocking(move || {
                    let task =
                        service.ensure(&identity, &model, &request.request_id, request.priority)?;
                    service.snapshot(&task.id)
                })
                .await
                .map_err(|e| HostError::Storage(e.to_string()))?
                .map_err(task_error)?;
                Ok(serde_json::to_value(queued)?)
            }
            "separation.pause" | "separation.cancel" | "separation.resume" => {
                let request: miaobb_contracts::playback::SeparationCommand =
                    serde_json::from_value(payload)?;
                let operation = method
                    .strip_prefix("separation.")
                    .ok_or(HostError::MethodNotFound)?;
                Ok(serde_json::to_value(
                    service
                        .command(
                            &request.task_id,
                            operation,
                            request.expected_revision,
                            &request.request_id,
                        )
                        .map_err(task_error)?,
                )?)
            }
            "separation.get" => {
                let request: SeparationTaskRequest = serde_json::from_value(payload)?;
                Ok(serde_json::to_value(
                    service.snapshot(&request.task_id).map_err(task_error)?,
                )?)
            }
            "separation.releaseRequest" => {
                let request: SeparationReleaseRequest = serde_json::from_value(payload)?;
                service
                    .preparation
                    .release_request(&request.request_id)
                    .map_err(task_error)?;
                Ok(json!({"released":true}))
            }
            _ => Err(HostError::MethodNotFound),
        }
    }

    pub async fn dispatch(&self, method: &str, payload: Value) -> Result<Value, HostError> {
        match method {
            "system.handshake" => Ok(json!({
                "selectedProtocolVersion": 1,
                "platform": self.config.platform,
                "capabilities": ["auth", "search", "favorites", "models", "settings"],
            })),
            "app.getBootstrapSnapshot" => self.bootstrap(),
            "auth.startQrLogin" => self.start_login().await,
            "auth.pollQrLogin" => self.poll_login().await,
            "auth.logout" => self.logout(),
            "search.videos" => self.search(&payload).await,
            "video.getDetail" => self.detail(&payload).await,
            "favorite.createFolder" => self.create_folder(&payload),
            "favorite.addVideo" => self.favorite_video(&payload, true).await,
            "favorite.removeVideo" => self.favorite_video(&payload, false).await,
            "favorite.renameNode" => self.rename_folder(&payload),
            "favorite.deleteNode" => self.delete_folder(&payload),
            "model.install" => self.install_model(&payload),
            "model.remove" => self.remove_model(&payload),
            "settings.update" => self.update_settings(&payload),
            "cache.clear" => self.clear_cache(),
            _ => Err(HostError::MethodNotFound),
        }
    }

    fn bootstrap(&self) -> Result<Value, HostError> {
        let model_file_states = BUILTIN_MODELS
            .iter()
            .map(|model| (model.id, self.builtin_model_file_state(model)))
            .collect::<HashMap<_, _>>();
        let store = self.store.lock().expect("storage lock poisoned");
        let favorites = store
            .load_favorites()
            .map_err(|error| HostError::Storage(error.to_string()))?;
        let settings = store
            .load_settings()
            .map_err(|error| HostError::Storage(error.to_string()))?;
        let favorite_videos = store
            .load_favorite_videos()
            .map_err(|error| HostError::Storage(error.to_string()))?
            .iter()
            .map(|video| self.favorite_video_dto(video))
            .collect::<Result<Vec<_>, _>>()?;
        let media_cache_bytes = self
            .cache
            .size_bytes()
            .map_err(|error| HostError::Storage(error.to_string()))?;
        let media_cache_bytes =
            media_cache_bytes + directory_size(&self.config.data_dir.join("media-resources-v1"))?;
        let separation_bytes = directory_size(&self.config.data_dir.join("separation"))?
            + directory_size(&self.config.data_dir.join("separation-v2"))?;
        let model_bytes = directory_size(&self.config.data_dir.join("models"))?;
        let inference_runtime = self
            .separator
            .as_ref()
            .map(|separator| separator.inference_runtime())
            .unwrap_or_else(|| {
                miaobb_native_core::application::ports::InferenceRuntime::cpu("CPU", None)
            });
        let mut state = self.state.lock().expect("state lock poisoned");
        if state
            .active_model_id
            .as_deref()
            .and_then(builtin_model)
            .is_some_and(|model| model_file_states.get(model.id) != Some(&ModelFileState::Valid))
        {
            state.active_model_id = None;
            remove_active_model_marker(&self.config)?;
            bump(&mut state);
        }
        let tasks = state.tasks.values().map(TaskState::dto).collect::<Vec<_>>();
        Ok(json!({
            "platform": self.config.platform,
            "auth": auth_dto(state.auth.as_ref(), state.qr_key.is_some()),
            "favorites": favorite_dto(favorites.root()),
            "favoriteVideos": favorite_videos,
            "models": model_dtos(state.active_model_id.as_deref(), &self.config, state.tasks.values(), &model_file_states),
            "settings": settings_dto(&settings),
            "tasks": tasks,
            "player": Value::Null,
            "revision": state.revision.to_string(),
            "storage": {
                "mediaCacheBytes": media_cache_bytes,
                "separationBytes": separation_bytes,
                "modelBytes": model_bytes,
                "totalBytes": media_cache_bytes + separation_bytes + model_bytes,
            },
            "inferenceRuntime": {
                "deviceKind": inference_runtime.device_kind,
                "provider": inference_runtime.provider,
                "accelerated": inference_runtime.accelerated,
                "fallbackReason": inference_runtime.fallback_reason,
            },
        }))
    }

    async fn start_login(&self) -> Result<Value, HostError> {
        let login = self.source.start_login().await?;
        let code = QrCode::new(login.url.as_bytes())
            .map_err(|error| HostError::Media(error.to_string()))?;
        let svg = code.render::<svg::Color>().min_dimensions(320, 320).build();
        let url = self
            .gateway
            .register_bytes(svg.into_bytes(), "image/svg+xml")
            .map_err(|error| HostError::Media(error.to_string()))?;
        let mut state = self.state.lock().expect("state lock poisoned");
        state.qr_key = Some(login.key);
        bump(&mut state);
        Ok(json!({ "qrResourceId": url, "expiresAtMs": now_ms() + 180_000 }))
    }

    async fn poll_login(&self) -> Result<Value, HostError> {
        let key = self
            .state
            .lock()
            .expect("state lock poisoned")
            .qr_key
            .clone()
            .ok_or(HostError::LoginNotStarted)?;
        let login = self.source.poll_login(&key).await?;
        let mut state = self.state.lock().expect("state lock poisoned");
        match login {
            LoginState::Waiting | LoginState::Scanned => Ok(auth_dto(None, true)),
            LoginState::Expired => {
                state.qr_key = None;
                bump(&mut state);
                Ok(json!({ "status": "expired", "user": null }))
            }
            LoginState::Authenticated(mut user) => {
                user.avatar_url = self
                    .gateway
                    .register_remote(
                        &user.avatar_url,
                        "image/jpeg",
                        self.source.session().as_deref(),
                    )
                    .map_err(|error| HostError::Media(error.to_string()))?;
                state.auth = Some(user);
                state.qr_key = None;
                bump(&mut state);
                if let Some(session) = self.source.session() {
                    self.store
                        .lock()
                        .expect("storage lock poisoned")
                        .save_session(&session)
                        .map_err(|error| HostError::Storage(error.to_string()))?;
                }
                Ok(auth_dto(state.auth.as_ref(), false))
            }
        }
    }

    fn logout(&self) -> Result<Value, HostError> {
        self.source.logout();
        self.store
            .lock()
            .expect("storage lock poisoned")
            .clear_session()
            .map_err(|error| HostError::Storage(error.to_string()))?;
        let mut state = self.state.lock().expect("state lock poisoned");
        state.auth = None;
        state.qr_key = None;
        bump(&mut state);
        Ok(auth_dto(None, false))
    }

    async fn search(&self, payload: &Value) -> Result<Value, HostError> {
        let query = string_field(payload, "query")?;
        if query.trim().is_empty() {
            return Err(HostError::InvalidPayload);
        }
        let page = cursor_page(payload.get("cursor").and_then(Value::as_str).unwrap_or(""));
        let result = self.source.search(query, page).await?;
        let items = result
            .items
            .iter()
            .map(|item| self.video_summary_dto(item))
            .collect::<Result<Vec<_>, _>>()?;
        let next = if result.has_more {
            format!("page-{}", page + 1)
        } else {
            String::new()
        };
        Ok(json!({ "items": items, "nextCursor": next, "total": result.total }))
    }

    async fn detail(&self, payload: &Value) -> Result<Value, HostError> {
        let video_id = string_field(payload, "videoId")?;
        let detail = self.source.detail(video_id).await?;
        let dto = self.video_detail_dto(&detail)?;
        self.state
            .lock()
            .expect("state lock poisoned")
            .videos
            .insert(video_id.to_owned(), detail);
        Ok(dto)
    }

    fn video_summary_dto(&self, video: &VideoSummary) -> Result<Value, HostError> {
        let cover = self
            .gateway
            .register_remote(
                &video.cover_url,
                "image/jpeg",
                self.source.session().as_deref(),
            )
            .map_err(|error| HostError::Media(error.to_string()))?;
        Ok(json!({
            "id": video.bvid,
            "bvid": video.bvid,
            "title": video.title,
            "creator": video.creator,
            "durationMs": video.duration_ms,
            "playCount": video.play_count,
            "coverResourceId": cover,
            "tone": "blue",
        }))
    }

    fn video_detail_dto(&self, detail: &VideoDetail) -> Result<Value, HostError> {
        let mut summary = self.video_summary_dto(&detail.summary)?;
        let object = summary.as_object_mut().expect("summary is an object");
        object.insert("description".into(), json!(detail.description));
        object.insert(
            "parts".into(),
            json!(
                detail
                    .parts
                    .iter()
                    .map(|part| json!({
                        "id": part.cid.to_string(),
                        "title": part.title,
                        "durationMs": part.duration_ms,
                    }))
                    .collect::<Vec<_>>()
            ),
        );
        Ok(summary)
    }

    fn favorite_video_dto(&self, video: &StoredFavoriteVideo) -> Result<Value, HostError> {
        let cover = self
            .gateway
            .register_remote(
                &video.cover_url,
                "image/jpeg",
                self.source.session().as_deref(),
            )
            .map_err(|error| HostError::Media(error.to_string()))?;
        Ok(json!({
            "id": video.id,
            "bvid": video.bvid,
            "title": video.title,
            "creator": video.creator,
            "durationMs": video.duration_ms,
            "coverResourceId": cover,
        }))
    }

    fn create_folder(&self, payload: &Value) -> Result<Value, HostError> {
        let parent = string_field(payload, "parentId")?;
        let name = string_field(payload, "name")?;
        let store = self.store.lock().expect("storage lock poisoned");
        let mut tree = store
            .load_favorites()
            .map_err(|error| HostError::Storage(error.to_string()))?;
        let node_id = tree
            .create_folder(parent, name)
            .map_err(|error| HostError::Favorite(error.to_string()))?;
        store
            .save_favorites(&tree)
            .map_err(|error| HostError::Storage(error.to_string()))?;
        Ok(json!({ "nodeId": node_id, "revision": self.next_revision() }))
    }

    async fn favorite_video(&self, payload: &Value, add: bool) -> Result<Value, HostError> {
        let folder = string_field(payload, "folderId")?;
        let video = string_field(payload, "videoId")?;
        let detail = if add {
            let cached = self
                .state
                .lock()
                .expect("state lock poisoned")
                .videos
                .get(video)
                .cloned();
            Some(match cached {
                Some(detail) => detail,
                None => self.source.detail(video).await?,
            })
        } else {
            None
        };
        if let Some(detail) = detail.as_ref() {
            self.state
                .lock()
                .expect("state lock poisoned")
                .videos
                .insert(video.into(), detail.clone());
        }
        let mut store = self.store.lock().expect("storage lock poisoned");
        let mut tree = store
            .load_favorites()
            .map_err(|error| HostError::Storage(error.to_string()))?;
        let mut videos = store
            .load_favorite_videos()
            .map_err(|error| HostError::Storage(error.to_string()))?;
        let result = if add {
            tree.add_video(folder, video)
        } else {
            tree.remove_video(folder, video)
        };
        result.map_err(|error| HostError::Favorite(error.to_string()))?;
        if let Some(detail) = detail {
            videos.retain(|item| item.id != video);
            videos.push(StoredFavoriteVideo {
                id: video.into(),
                bvid: detail.summary.bvid.clone(),
                title: detail.summary.title.clone(),
                creator: detail.summary.creator.clone(),
                duration_ms: detail.summary.duration_ms,
                cover_url: detail.summary.cover_url.clone(),
            });
        } else {
            retain_referenced_videos(&tree, &mut videos);
        }
        store
            .save_favorite_state(&tree, &videos)
            .map_err(|error| HostError::Storage(error.to_string()))?;
        Ok(json!({ "revision": self.next_revision() }))
    }

    fn rename_folder(&self, payload: &Value) -> Result<Value, HostError> {
        let node = string_field(payload, "nodeId")?;
        let name = string_field(payload, "name")?;
        let store = self.store.lock().expect("storage lock poisoned");
        let mut tree = store
            .load_favorites()
            .map_err(|error| HostError::Storage(error.to_string()))?;
        tree.rename_folder(node, name)
            .map_err(|error| HostError::Favorite(error.to_string()))?;
        store
            .save_favorites(&tree)
            .map_err(|error| HostError::Storage(error.to_string()))?;
        Ok(json!({ "revision": self.next_revision() }))
    }

    fn delete_folder(&self, payload: &Value) -> Result<Value, HostError> {
        let node = string_field(payload, "nodeId")?;
        let mut store = self.store.lock().expect("storage lock poisoned");
        let mut tree = store
            .load_favorites()
            .map_err(|error| HostError::Storage(error.to_string()))?;
        let mut videos = store
            .load_favorite_videos()
            .map_err(|error| HostError::Storage(error.to_string()))?;
        tree.delete_folder(node)
            .map_err(|error| HostError::Favorite(error.to_string()))?;
        retain_referenced_videos(&tree, &mut videos);
        store
            .save_favorite_state(&tree, &videos)
            .map_err(|error| HostError::Storage(error.to_string()))?;
        Ok(json!({ "revision": self.next_revision() }))
    }

    fn builtin_model_file_state(&self, model: &BuiltinModel) -> ModelFileState {
        let Some(fingerprint) = model_fingerprint(&self.config, model) else {
            self.model_integrity
                .lock()
                .expect("model integrity lock poisoned")
                .remove(model.id);
            return ModelFileState::Missing;
        };
        let mut cache = self
            .model_integrity
            .lock()
            .expect("model integrity lock poisoned");
        if let Some(entry) = cache.get(model.id)
            && entry.fingerprint == fingerprint
        {
            return entry.state;
        }
        let state = if fingerprint.model_size == model.size_bytes
            && fingerprint.license_size == model.license_size_bytes
            && file_sha256_matches(&builtin_model_path(&self.config, model), model.sha256)
            && file_sha256_matches(
                &builtin_model_license_path(&self.config, model),
                model.license_sha256,
            ) {
            ModelFileState::Valid
        } else {
            ModelFileState::Corrupt
        };
        cache.insert(model.id.into(), ModelIntegrityEntry { fingerprint, state });
        state
    }

    fn install_model(&self, payload: &Value) -> Result<Value, HostError> {
        let model_id = string_field(payload, "modelId")?;
        if let Some(task_id) = self.running_task("model", model_id) {
            return Ok(json!({ "taskId": task_id }));
        }
        if let Some(custom_model) = self.config.uvr_model.as_ref() {
            if model_id != "uvr-main" {
                return Err(HostError::ModelNotFound);
            }
            if !custom_model.is_file() {
                return Err(HostError::ModelNotInstalled);
            }
            let task_id = self.create_task("model", model_id);
            self.separator
                .as_ref()
                .ok_or(HostError::ModelNotInstalled)?
                .prepare_model(custom_model)
                .map_err(|error| HostError::Media(error.to_string()))?;
            let mut state = self.state.lock().expect("state lock poisoned");
            state.active_model_id = Some(model_id.into());
            complete_task(&mut state, &task_id, false);
            return Ok(json!({ "taskId": task_id }));
        }

        let specification = builtin_model(model_id).ok_or(HostError::ModelNotFound)?;
        let destination = builtin_model_path(&self.config, specification);
        let task_id = self.create_task("model", model_id);
        if self.builtin_model_file_state(specification) == ModelFileState::Valid {
            self.separator
                .as_ref()
                .ok_or(HostError::ModelNotInstalled)?
                .prepare_model(&destination)
                .map_err(|error| HostError::Media(error.to_string()))?;
            write_active_model(&self.config, model_id)?;
            let mut state = self.state.lock().expect("state lock poisoned");
            state.active_model_id = Some(model_id.into());
            complete_task(&mut state, &task_id, false);
            return Ok(json!({ "taskId": task_id }));
        }
        for invalid_path in [
            destination.clone(),
            builtin_model_license_path(&self.config, specification),
        ] {
            if invalid_path.is_file() {
                std::fs::remove_file(invalid_path)
                    .map_err(|error| HostError::Storage(error.to_string()))?;
            }
        }
        self.model_integrity
            .lock()
            .expect("model integrity lock poisoned")
            .remove(model_id);

        let state = self.state.clone();
        let config = self.config.clone();
        let separator = self
            .separator
            .as_ref()
            .ok_or(HostError::ModelNotInstalled)?
            .clone();
        let task_id_for_worker = task_id.clone();
        tokio::spawn(async move {
            let state_for_progress = state.clone();
            let task_for_progress = task_id_for_worker.clone();
            let state_for_verification = state.clone();
            let task_for_verification = task_id_for_worker.clone();
            let result = download_model(
                specification,
                &destination,
                move |downloaded, total| {
                    let mut state = state_for_progress.lock().expect("state lock poisoned");
                    let Some(task) = state.tasks.get_mut(&task_for_progress) else {
                        return false;
                    };
                    if task.cancel.load(Ordering::Acquire) {
                        return false;
                    }
                    task.status = "running".into();
                    task.phase = "downloading".into();
                    task.progress_permille =
                        ((downloaded.saturating_mul(900) / total.max(1)).min(900)) as u32;
                    bump(&mut state);
                    true
                },
                move || {
                    let mut state = state_for_verification.lock().expect("state lock poisoned");
                    if let Some(task) = state.tasks.get_mut(&task_for_verification) {
                        task.status = "running".into();
                        task.phase = "verifying".into();
                        task.progress_permille = 950;
                    }
                    bump(&mut state);
                },
            )
            .await;
            let result = result.and_then(|()| {
                separator
                    .prepare_model(&destination)
                    .map_err(|error| HostError::Media(error.to_string()))
            });
            let mut state = state.lock().expect("state lock poisoned");
            match result.and_then(|()| write_active_model(&config, specification.id)) {
                Ok(()) => {
                    state.active_model_id = Some(specification.id.into());
                    complete_task(&mut state, &task_id_for_worker, false);
                }
                Err(error) => fail_task(
                    &mut state,
                    &task_id_for_worker,
                    model_install_error_code(&error),
                ),
            }
        });
        Ok(json!({ "taskId": task_id }))
    }

    fn remove_model(&self, payload: &Value) -> Result<Value, HostError> {
        let model_id = string_field(payload, "modelId")?;
        if self.running_task("model", model_id).is_some() {
            return Err(HostError::TaskRunning);
        }
        let model = if let Some(custom_model) = self.config.uvr_model.as_ref() {
            if model_id != "uvr-main" {
                return Err(HostError::ModelNotFound);
            }
            custom_model.clone()
        } else {
            let specification = builtin_model(model_id).ok_or(HostError::ModelNotFound)?;
            builtin_model_path(&self.config, specification)
        };
        if model.is_file() {
            std::fs::remove_file(&model).map_err(|error| HostError::Storage(error.to_string()))?;
        }
        if let Some(specification) = builtin_model(model_id) {
            let license = builtin_model_license_path(&self.config, specification);
            if license.is_file() {
                std::fs::remove_file(license)
                    .map_err(|error| HostError::Storage(error.to_string()))?;
            }
        }
        self.model_integrity
            .lock()
            .expect("model integrity lock poisoned")
            .remove(model_id);
        let mut state = self.state.lock().expect("state lock poisoned");
        if state.active_model_id.as_deref() == Some(model_id) {
            state.active_model_id = None;
            remove_active_model_marker(&self.config)?;
        }
        bump(&mut state);
        Ok(json!({ "removed": true }))
    }

    fn create_task(&self, kind: &str, target_id: &str) -> String {
        let mut state = self.state.lock().expect("state lock poisoned");
        state.task_sequence += 1;
        let task_id = format!("{kind}-task-{}", state.task_sequence);
        state.tasks.insert(
            task_id.clone(),
            TaskState {
                id: task_id.clone(),
                kind: kind.into(),
                target_id: target_id.into(),
                status: "queued".into(),
                progress_permille: 0,
                phase: "queued".into(),
                playable: false,
                error_code: None,
                cancel: Arc::new(AtomicBool::new(false)),
            },
        );
        bump(&mut state);
        task_id
    }

    fn running_task(&self, kind: &str, target_id: &str) -> Option<String> {
        self.state
            .lock()
            .expect("state lock poisoned")
            .tasks
            .values()
            .find(|task| {
                task.kind == kind
                    && task.target_id == target_id
                    && matches!(task.status.as_str(), "queued" | "running")
            })
            .map(|task| task.id.clone())
    }

    fn update_settings(&self, payload: &Value) -> Result<Value, HostError> {
        let store = self.store.lock().expect("storage lock poisoned");
        let mut settings = store
            .load_settings()
            .map_err(|error| HostError::Storage(error.to_string()))?;
        if let Some(value) = payload.get("wifiOnly").and_then(Value::as_bool) {
            settings.wifi_only = value;
        }
        if let Some(value) = payload.get("resumePlayback").and_then(Value::as_bool) {
            settings.resume_playback = value;
        }
        if let Some(value) = payload.get("autoProfile").and_then(Value::as_bool) {
            settings.auto_profile = value;
        }
        if let Some(value) = payload.get("followSystem").and_then(Value::as_bool) {
            settings.follow_system = value;
        }
        store
            .save_settings(&settings)
            .map_err(|error| HostError::Storage(error.to_string()))?;
        self.next_revision();
        Ok(settings_dto(&settings))
    }

    fn clear_cache(&self) -> Result<Value, HostError> {
        if self
            .state
            .lock()
            .expect("state lock poisoned")
            .tasks
            .values()
            .any(|task| {
                task.kind == "separation" && matches!(task.status.as_str(), "queued" | "running")
            })
        {
            return Err(HostError::TaskRunning);
        }
        let mut bytes = self
            .cache
            .clear()
            .map_err(|error| HostError::Media(error.to_string()))?;
        if let Some(artifacts) = &self.separation_artifacts {
            bytes += artifacts
                .clear_obsolete()
                .map_err(|e| HostError::Storage(e.to_string()))?;
        }
        let separation = self.config.data_dir.join("separation");
        bytes += directory_size(&separation)?;
        if separation.exists() {
            std::fs::remove_dir_all(&separation)
                .map_err(|error| HostError::Storage(error.to_string()))?;
        }
        std::fs::create_dir_all(&separation)
            .map_err(|error| HostError::Storage(error.to_string()))?;
        self.next_revision();
        Ok(json!({ "clearedBytes": bytes }))
    }

    fn next_revision(&self) -> String {
        let mut state = self.state.lock().expect("state lock poisoned");
        bump(&mut state);
        state.revision.to_string()
    }
}

struct BuiltinModel {
    id: &'static str,
    name: &'static str,
    filename: &'static str,
    size_bytes: u64,
    url: &'static str,
    sha256: &'static str,
    license_filename: &'static str,
    license_size_bytes: u64,
    license_url: &'static str,
    license_sha256: &'static str,
}

const HUGGING_FACE_REVISION: &str = "94440723d4f98c98e1b767f7a20786a99e651ca3";
const BUILTIN_MODELS: &[BuiltinModel] = &[
    BuiltinModel {
        id: "uvr-karaoke-fast",
        name: "UVR Karaoke Fast",
        filename: "UVR_MDXNET_KARA.onnx",
        size_bytes: 29_704_436,
        url: "https://huggingface.co/notabilia/uvr5-models/resolve/94440723d4f98c98e1b767f7a20786a99e651ca3/UVR_MDXNET_KARA.onnx?download=true",
        sha256: "e3167c87333a48548413e972a286bf40bf5694001d2853861eb1435953f02d63",
        license_filename: "UVR_MDXNET_KARA.LICENSE",
        license_size_bytes: 1_951,
        license_url: "https://huggingface.co/notabilia/uvr5-models/resolve/94440723d4f98c98e1b767f7a20786a99e651ca3/UVR_MDXNET_KARA.LICENSE?download=true",
        license_sha256: "243174e0ad588d53859d4fbc6261bbaab57b5801386bd7f776a182240c774c89",
    },
    BuiltinModel {
        id: "uvr-karaoke-v2",
        name: "UVR Karaoke 2",
        filename: "UVR_MDXNET_KARA_2.onnx",
        size_bytes: 52_786_726,
        url: "https://huggingface.co/notabilia/uvr5-models/resolve/94440723d4f98c98e1b767f7a20786a99e651ca3/UVR_MDXNET_KARA_2.onnx?download=true",
        sha256: "bf32e15105a09c0f7dddd2b67346146334d6f3ecb399ed7638eba2ab07cbf5f4",
        license_filename: "UVR_MDXNET_KARA_2.LICENSE",
        license_size_bytes: 1_955,
        license_url: "https://huggingface.co/notabilia/uvr5-models/resolve/94440723d4f98c98e1b767f7a20786a99e651ca3/UVR_MDXNET_KARA_2.LICENSE?download=true",
        license_sha256: "e0623884ebc12474850ed39b9d4ba63ed8fc5fe157ff0f65d9c5dfdbdda8cd85",
    },
    BuiltinModel {
        id: "uvr-inst-hq3",
        name: "UVR Instrumental HQ 3",
        filename: "UVR-MDX-NET-Inst_HQ_3.onnx",
        size_bytes: 66_759_214,
        url: "https://huggingface.co/notabilia/uvr5-models/resolve/94440723d4f98c98e1b767f7a20786a99e651ca3/UVR-MDX-NET-Inst_HQ_3.onnx?download=true",
        sha256: "317554b07fe1ea5279a77f2b1520a41ea4b93432560c4ffd08792c30fddf9adc",
        license_filename: "UVR-MDX-NET-Inst_HQ_3.LICENSE",
        license_size_bytes: 1_963,
        license_url: "https://huggingface.co/notabilia/uvr5-models/resolve/94440723d4f98c98e1b767f7a20786a99e651ca3/UVR-MDX-NET-Inst_HQ_3.LICENSE?download=true",
        license_sha256: "1c2acb3d4b350e70123e432794b555a95ec6f1721b560cbb43f3c83be5dd4ba5",
    },
];

fn auth_dto(user: Option<&SourceUser>, waiting: bool) -> Value {
    match user {
        Some(user) => json!({
            "status": "authenticated",
            "user": { "id": user.id, "name": user.name, "avatarResourceId": user.avatar_url },
        }),
        None if waiting => json!({ "status": "waiting", "user": null }),
        None => json!({ "status": "anonymous", "user": null }),
    }
}

fn favorite_dto(node: &miaobb_native_core::domain::favorites::FavoriteNode) -> Value {
    json!({
        "id": node.id,
        "name": node.name,
        "children": node.children.iter().map(favorite_dto).collect::<Vec<_>>(),
        "videoIds": node.video_ids,
    })
}

fn settings_dto(settings: &AppSettings) -> Value {
    json!({
        "wifiOnly": settings.wifi_only,
        "resumePlayback": settings.resume_playback,
        "autoProfile": settings.auto_profile,
        "followSystem": settings.follow_system,
    })
}

fn builtin_model(model_id: &str) -> Option<&'static BuiltinModel> {
    BUILTIN_MODELS.iter().find(|model| model.id == model_id)
}

fn builtin_model_path(config: &HostConfig, model: &BuiltinModel) -> PathBuf {
    config.data_dir.join("models").join(model.filename)
}

fn builtin_model_license_path(config: &HostConfig, model: &BuiltinModel) -> PathBuf {
    config.data_dir.join("models").join(model.license_filename)
}

fn model_fingerprint(config: &HostConfig, model: &BuiltinModel) -> Option<ModelFingerprint> {
    let model_metadata = std::fs::metadata(builtin_model_path(config, model)).ok()?;
    let license_metadata = std::fs::metadata(builtin_model_license_path(config, model)).ok()?;
    Some(ModelFingerprint {
        model_size: model_metadata.len(),
        model_modified: model_metadata.modified().ok()?,
        license_size: license_metadata.len(),
        license_modified: license_metadata.modified().ok()?,
    })
}

fn file_sha256_matches(path: &PathBuf, expected: &str) -> bool {
    let Ok(mut input) = std::fs::File::open(path) else {
        return false;
    };
    let mut digest = Sha256::new();
    let mut buffer = [0_u8; 64 * 1024];
    loop {
        match input.read(&mut buffer) {
            Ok(0) => break,
            Ok(size) => digest.update(&buffer[..size]),
            Err(_) => return false,
        }
    }
    format!("{:x}", digest.finalize()) == expected
}

fn builtin_model_files_valid(config: &HostConfig, model: &BuiltinModel) -> bool {
    model_fingerprint(config, model).is_some_and(|fingerprint| {
        fingerprint.model_size == model.size_bytes
            && fingerprint.license_size == model.license_size_bytes
            && file_sha256_matches(&builtin_model_path(config, model), model.sha256)
            && file_sha256_matches(
                &builtin_model_license_path(config, model),
                model.license_sha256,
            )
    })
}

fn model_path(config: &HostConfig, model_id: &str) -> Option<PathBuf> {
    if let Some(path) = config.uvr_model.as_ref() {
        return (model_id == "uvr-main").then(|| path.clone());
    }
    builtin_model(model_id).map(|model| builtin_model_path(config, model))
}

fn model_dtos<'a>(
    active_model_id: Option<&str>,
    config: &HostConfig,
    tasks: impl Iterator<Item = &'a TaskState>,
    model_file_states: &HashMap<&str, ModelFileState>,
) -> Vec<Value> {
    let model_tasks = tasks
        .filter(|task| task.kind == "model")
        .collect::<Vec<_>>();
    if let Some(model) = config.uvr_model.as_ref() {
        let installed = active_model_id == Some("uvr-main") && model.is_file();
        let running = model_tasks.iter().find(|task| {
            task.target_id == "uvr-main" && matches!(task.status.as_str(), "queued" | "running")
        });
        let failed = model_tasks
            .iter()
            .any(|task| task.target_id == "uvr-main" && task.status == "failed");
        let size = std::fs::metadata(model).map_or(0, |metadata| metadata.len());
        return vec![json!({
            "id": "uvr-main",
            "name": "UVR Custom Model",
            "version": "configured",
            "sizeBytes": size,
            "status": if let Some(task) = running { if task.phase == "verifying" { "verifying" } else { "installing" } } else if installed { "installed" } else if failed { "failed" } else { "available" },
            "progressPermille": running.map_or(if installed { 1000 } else { 0 }, |task| task.progress_permille),
            "active": installed,
        })];
    }
    BUILTIN_MODELS
        .iter()
        .map(|model| {
            let file_state = model_file_states
                .get(model.id)
                .copied()
                .unwrap_or(ModelFileState::Missing);
            let active = active_model_id == Some(model.id) && file_state == ModelFileState::Valid;
            let running = model_tasks.iter().find(|task| {
                task.target_id == model.id && matches!(task.status.as_str(), "queued" | "running")
            });
            let failed = file_state == ModelFileState::Corrupt
                || model_tasks
                    .iter()
                    .any(|task| task.target_id == model.id && task.status == "failed");
            json!({
                "id": model.id,
                "name": model.name,
                "version": &HUGGING_FACE_REVISION[..8],
                "sizeBytes": model.size_bytes,
                "status": if let Some(task) = running { if task.phase == "verifying" { "verifying" } else { "installing" } } else if file_state == ModelFileState::Valid { "installed" } else if failed { "failed" } else { "available" },
                "progressPermille": running.map_or(if file_state == ModelFileState::Valid { 1000 } else { 0 }, |task| task.progress_permille),
                "active": active,
            })
        })
        .collect()
}

fn active_model_marker(config: &HostConfig) -> PathBuf {
    config.data_dir.join("models").join("active-model")
}

fn active_builtin_model(config: &HostConfig) -> Option<String> {
    let marker_path = active_model_marker(config);
    let marker = std::fs::read_to_string(&marker_path).ok();
    if let Some(model) = marker
        .as_deref()
        .map(str::trim)
        .and_then(builtin_model)
        .filter(|model| builtin_model_files_valid(config, model))
    {
        return Some(model.id.into());
    }
    if marker_path.is_file() {
        let _ = std::fs::remove_file(marker_path);
    }
    BUILTIN_MODELS
        .iter()
        .find(|model| builtin_model_files_valid(config, model))
        .map(|model| model.id.into())
}

fn write_active_model(config: &HostConfig, model_id: &str) -> Result<(), HostError> {
    let marker = active_model_marker(config);
    let parent = marker.parent().ok_or(HostError::ModelNotInstalled)?;
    std::fs::create_dir_all(parent).map_err(|error| HostError::Storage(error.to_string()))?;
    std::fs::write(marker, model_id).map_err(|error| HostError::Storage(error.to_string()))
}

fn remove_active_model_marker(config: &HostConfig) -> Result<(), HostError> {
    let marker = active_model_marker(config);
    if marker.is_file() {
        std::fs::remove_file(marker).map_err(|error| HostError::Storage(error.to_string()))?;
    }
    Ok(())
}

async fn download_model(
    model: &BuiltinModel,
    destination: &PathBuf,
    progress: impl Fn(u64, u64) -> bool,
    verifying: impl Fn(),
) -> Result<(), HostError> {
    let parent = destination.parent().ok_or(HostError::ModelNotInstalled)?;
    tokio::fs::create_dir_all(parent)
        .await
        .map_err(|error| HostError::ModelDownload(error.to_string()))?;
    let model_temporary = destination.with_extension("onnx.download");
    let from_mirror = download_builtin_file(
        model.url,
        false,
        &model_temporary,
        model.size_bytes,
        model.sha256,
        |downloaded| progress(downloaded, model.size_bytes),
    )
    .await?;
    verifying();
    let license_destination = parent.join(model.license_filename);
    let license_temporary = license_destination.with_extension("LICENSE.download");
    if let Err(error) = download_builtin_file(
        model.license_url,
        from_mirror,
        &license_temporary,
        model.license_size_bytes,
        model.license_sha256,
        |_| true,
    )
    .await
    {
        let _ = tokio::fs::remove_file(&model_temporary).await;
        return Err(error);
    }
    tokio::fs::rename(&license_temporary, &license_destination)
        .await
        .map_err(|error| HostError::ModelDownload(error.to_string()))?;
    if let Err(error) = tokio::fs::rename(&model_temporary, destination).await {
        let _ = tokio::fs::remove_file(&license_destination).await;
        return Err(HostError::ModelDownload(error.to_string()));
    }
    Ok(())
}

/// Both origins are untrusted byte sources. Only pinned built-in paths can use
/// the public mirror; model and license retain the same size and SHA-256 checks.
async fn download_builtin_file(
    url: &str,
    prefer_mirror: bool,
    temporary: &PathBuf,
    expected_size: u64,
    expected_sha256: &str,
    progress: impl Fn(u64) -> bool,
) -> Result<bool, HostError> {
    let known = BUILTIN_MODELS
        .iter()
        .any(|model| model.url == url || model.license_url == url);
    let mirror =
        known.then(|| url.replacen("https://huggingface.co/", "https://hf-mirror.com/", 1));
    let mut sources = vec![(url, false)];
    if let Some(mirror) = mirror.as_deref() {
        if prefer_mirror {
            sources.insert(0, (mirror, true));
        } else {
            sources.push((mirror, true));
        }
    }
    download_from_sources(
        &sources,
        temporary,
        expected_size,
        expected_sha256,
        progress,
    )
    .await
}

async fn download_from_sources(
    sources: &[(&str, bool)],
    temporary: &PathBuf,
    expected_size: u64,
    expected_sha256: &str,
    progress: impl Fn(u64) -> bool,
) -> Result<bool, HostError> {
    for (index, (url, mirror)) in sources.iter().enumerate() {
        match download_verified_file(url, temporary, expected_size, expected_sha256, &progress)
            .await
        {
            Ok(()) => return Ok(*mirror),
            Err(error) => {
                let can_try_another = matches!(
                    model_install_error_code(&error),
                    "MODEL_NETWORK_TIMEOUT"
                        | "MODEL_CONNECTION_FAILED"
                        | "MODEL_NETWORK_READ_FAILED"
                        | "MODEL_SERVER_ERROR"
                        | "MODEL_INTEGRITY_FAILED"
                );
                if !can_try_another || index + 1 == sources.len() {
                    return Err(error);
                }
            }
        }
    }
    Err(HostError::ModelDownload(
        "no model origin configured".into(),
    ))
}

async fn download_verified_file(
    url: &str,
    temporary: &PathBuf,
    expected_size: u64,
    expected_sha256: &str,
    progress: impl Fn(u64) -> bool,
) -> Result<(), HostError> {
    let client = miaobb_native_core::infrastructure::http::webpki_client_builder()
        .connect_timeout(std::time::Duration::from_secs(10))
        .read_timeout(std::time::Duration::from_secs(30))
        .timeout(std::time::Duration::from_secs(300))
        .build()
        .map_err(|error| HostError::ModelDownload(error.to_string()))?;
    for attempt in 0..4_u32 {
        let _ = tokio::fs::remove_file(temporary).await;
        match download_verified_file_once(
            &client,
            url,
            temporary,
            expected_size,
            expected_sha256,
            &progress,
        )
        .await
        {
            Ok(()) => return Ok(()),
            Err(failure) => {
                let _ = tokio::fs::remove_file(temporary).await;
                if failure.retryable && attempt < 3 {
                    tokio::time::sleep(std::time::Duration::from_millis(500 << attempt)).await;
                    continue;
                }
                return Err(failure.error);
            }
        }
    }
    unreachable!("download retry loop always returns")
}

fn model_install_error_code(error: &HostError) -> &'static str {
    match error {
        HostError::Media(_) => "MODEL_INITIALIZATION_FAILED",
        HostError::Storage(_) => "MODEL_STORAGE_FAILED",
        HostError::ModelDownload(message) => match message.as_str() {
            "MODEL_NETWORK_TIMEOUT" => "MODEL_NETWORK_TIMEOUT",
            "MODEL_CONNECTION_FAILED" => "MODEL_CONNECTION_FAILED",
            "MODEL_NETWORK_READ_FAILED" => "MODEL_NETWORK_READ_FAILED",
            "model size or checksum mismatch" | "model exceeds declared size" => {
                "MODEL_INTEGRITY_FAILED"
            }
            _ if message.starts_with("model server returned HTTP") => "MODEL_SERVER_ERROR",
            _ => "MODEL_DOWNLOAD_FAILED",
        },
        _ => "MODEL_DOWNLOAD_FAILED",
    }
}

struct DownloadAttemptFailure {
    error: HostError,
    retryable: bool,
}

impl DownloadAttemptFailure {
    fn network(error: reqwest::Error) -> Self {
        // Stable diagnostic categories, without signed download URLs or headers.
        Self::retryable(if error.is_timeout() {
            "MODEL_NETWORK_TIMEOUT"
        } else if error.is_connect() {
            "MODEL_CONNECTION_FAILED"
        } else {
            "MODEL_NETWORK_READ_FAILED"
        })
    }

    fn retryable(error: impl ToString) -> Self {
        Self {
            error: HostError::ModelDownload(error.to_string()),
            retryable: true,
        }
    }

    fn permanent(error: impl ToString) -> Self {
        Self {
            error: HostError::ModelDownload(error.to_string()),
            retryable: false,
        }
    }
}

async fn download_verified_file_once(
    client: &reqwest::Client,
    url: &str,
    temporary: &PathBuf,
    expected_size: u64,
    expected_sha256: &str,
    progress: &impl Fn(u64) -> bool,
) -> Result<(), DownloadAttemptFailure> {
    let mut response = client
        .get(url)
        .send()
        .await
        .map_err(DownloadAttemptFailure::network)?;
    let status = response.status();
    if !status.is_success() {
        let message = format!("model server returned HTTP {status}");
        return Err(
            if status == reqwest::StatusCode::TOO_MANY_REQUESTS || status.is_server_error() {
                DownloadAttemptFailure::retryable(message)
            } else {
                DownloadAttemptFailure::permanent(message)
            },
        );
    }
    let mut output = tokio::fs::File::create(temporary)
        .await
        .map_err(DownloadAttemptFailure::permanent)?;
    let mut digest = Sha256::new();
    let mut size = 0_u64;
    while let Some(chunk) = response
        .chunk()
        .await
        .map_err(DownloadAttemptFailure::retryable)?
    {
        digest.update(&chunk);
        size += chunk.len() as u64;
        if size > expected_size {
            return Err(DownloadAttemptFailure::permanent(
                "model exceeds declared size",
            ));
        }
        if !progress(size) {
            return Err(DownloadAttemptFailure::permanent(
                "model download cancelled",
            ));
        }
        output
            .write_all(&chunk)
            .await
            .map_err(DownloadAttemptFailure::permanent)?;
    }
    output
        .flush()
        .await
        .map_err(DownloadAttemptFailure::permanent)?;
    let checksum = format!("{:x}", digest.finalize());
    if checksum != expected_sha256 || size != expected_size {
        return Err(DownloadAttemptFailure::retryable(
            "model size or checksum mismatch",
        ));
    }
    Ok(())
}

fn complete_task(state: &mut HostState, task_id: &str, playable: bool) {
    if let Some(task) = state.tasks.get_mut(task_id) {
        task.status = "completed".into();
        task.phase = "ready".into();
        task.progress_permille = 1000;
        task.playable = playable;
        task.error_code = None;
    }
    bump(state);
}

fn fail_task(state: &mut HostState, task_id: &str, error_code: &str) {
    if let Some(task) = state.tasks.get_mut(task_id) {
        task.status = "failed".into();
        task.phase = "failed".into();
        task.error_code = Some(error_code.into());
    }
    bump(state);
}

fn retain_referenced_videos(
    tree: &miaobb_native_core::domain::favorites::FavoriteTree,
    videos: &mut Vec<StoredFavoriteVideo>,
) {
    fn collect(
        node: &miaobb_native_core::domain::favorites::FavoriteNode,
        ids: &mut HashSet<String>,
    ) {
        ids.extend(node.video_ids.iter().cloned());
        for child in &node.children {
            collect(child, ids);
        }
    }

    let mut referenced = HashSet::new();
    collect(tree.root(), &mut referenced);
    videos.retain(|video| referenced.contains(&video.id));
}

fn directory_size(path: &std::path::Path) -> Result<u64, HostError> {
    let entries = match std::fs::read_dir(path) {
        Ok(entries) => entries,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(0),
        Err(error) => return Err(HostError::Storage(error.to_string())),
    };
    let mut total = 0;
    for entry in entries {
        let entry = entry.map_err(|error| HostError::Storage(error.to_string()))?;
        let metadata = match std::fs::symlink_metadata(entry.path()) {
            Ok(metadata) => metadata,
            // A released resource can disappear during this advisory size scan.
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => continue,
            Err(error) => return Err(HostError::Storage(error.to_string())),
        };
        if metadata.is_dir() {
            total += directory_size(&entry.path())?;
        } else if metadata.is_file() {
            total += metadata.len();
        }
    }
    Ok(total)
}

fn error_dto(error: &HostError) -> HybridErrorDto {
    let (code, category, retryable, action) = match error {
        HostError::InvalidRequest(_) | HostError::InvalidPayload => {
            ("INVALID_REQUEST", "validation", false, None)
        }
        HostError::Source(SourceError::NotAuthenticated) => {
            ("AUTH_REQUIRED", "auth", false, Some("login"))
        }
        HostError::Source(_) => ("SOURCE_ERROR", "source", true, Some("retry")),
        HostError::Storage(_) | HostError::Favorite(_) => ("STORAGE_ERROR", "storage", false, None),
        HostError::TaskConflict => ("TASK_CONFLICT", "state", false, Some("refresh")),
        HostError::ArtifactNotReady => ("ARTIFACT_NOT_READY", "media", true, Some("wait")),
        HostError::Media(_) => ("MEDIA_ERROR", "media", true, Some("retry")),
        HostError::LoginNotStarted => ("LOGIN_NOT_STARTED", "auth", false, Some("login")),
        HostError::VideoNotLoaded => ("VIDEO_NOT_FOUND", "source", false, None),
        HostError::PlayerNotReady => ("PLAYER_NOT_READY", "media", true, Some("retry")),
        HostError::ModelNotInstalled => {
            ("MODEL_NOT_INSTALLED", "model", false, Some("install_model"))
        }
        HostError::ModelNotFound => ("MODEL_NOT_FOUND", "model", false, None),
        HostError::ModelDownload(_) => ("MODEL_DOWNLOAD_FAILED", "model", true, Some("retry")),
        HostError::MethodNotFound => ("METHOD_NOT_FOUND", "validation", false, None),
        HostError::TaskRunning => ("TASK_RUNNING", "resource", true, Some("retry")),
    };
    HybridErrorDto {
        code: code.into(),
        category: category.into(),
        retryable,
        user_action: action.map(str::to_owned),
        trace_id: format!("native-{}", Uuid::new_v4()),
    }
}

fn string_field<'a>(payload: &'a Value, name: &str) -> Result<&'a str, HostError> {
    payload
        .get(name)
        .and_then(Value::as_str)
        .ok_or(HostError::InvalidPayload)
}

fn cursor_page(cursor: &str) -> u32 {
    cursor
        .strip_prefix("page-")
        .and_then(|value| value.parse().ok())
        .unwrap_or(1)
}

fn bump(state: &mut HostState) {
    state.revision += 1;
}

fn now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |duration| duration.as_millis() as u64)
}

#[cfg(test)]
mod download_tests {
    use std::io::{Read as _, Write as _};
    use std::net::TcpListener;
    use std::path::PathBuf;
    use std::thread;

    use sha2::{Digest, Sha256};

    use super::download_verified_file;

    fn serve(responses: Vec<Vec<u8>>) -> (String, thread::JoinHandle<()>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        let worker = thread::spawn(move || {
            for response in responses {
                let (mut stream, _) = listener.accept().unwrap();
                let mut request = [0_u8; 4_096];
                let _ = stream.read(&mut request);
                stream.write_all(&response).unwrap();
                stream.flush().unwrap();
            }
        });
        (format!("http://{address}/model"), worker)
    }

    fn response(status: &str, declared_length: usize, body: &[u8]) -> Vec<u8> {
        let mut bytes = format!(
            "HTTP/1.1 {status}\r\nContent-Length: {declared_length}\r\nConnection: close\r\n\r\n"
        )
        .into_bytes();
        bytes.extend_from_slice(body);
        bytes
    }

    fn checksum(bytes: &[u8]) -> String {
        format!("{:x}", Sha256::digest(bytes))
    }

    #[tokio::test]
    async fn retries_an_interrupted_body_and_replaces_the_partial_file() {
        let expected = b"12345678";
        let (url, worker) = serve(vec![
            response("200 OK", expected.len(), b"1234"),
            response("200 OK", expected.len(), expected),
        ]);
        let directory = tempfile::tempdir().unwrap();
        let temporary = directory.path().join("model.download");

        download_verified_file(
            &url,
            &temporary,
            expected.len() as u64,
            &checksum(expected),
            |_| true,
        )
        .await
        .unwrap();

        worker.join().unwrap();
        assert_eq!(std::fs::read(temporary).unwrap(), expected);
    }

    #[tokio::test]
    async fn retries_rate_limits_and_cleans_up_checksum_failures() {
        let expected = b"12345678";
        let wrong = b"87654321";
        let responses = vec![
            response("429 Too Many Requests", 0, b""),
            response("200 OK", wrong.len(), wrong),
            response("200 OK", wrong.len(), wrong),
            response("200 OK", wrong.len(), wrong),
        ];
        let (url, worker) = serve(responses);
        let directory = tempfile::tempdir().unwrap();
        let temporary = PathBuf::from(directory.path()).join("model.download");

        let result = download_verified_file(
            &url,
            &temporary,
            expected.len() as u64,
            &checksum(expected),
            |_| true,
        )
        .await;

        worker.join().unwrap();
        assert!(result.is_err());
        assert!(!temporary.exists());
    }

    #[tokio::test]
    async fn alternate_origin_is_still_required_to_match_the_pinned_hash() {
        let expected = b"12345678";
        let (primary, primary_worker) = serve(vec![response("403 Forbidden", 0, b"")]);
        let (mirror, mirror_worker) = serve(vec![response("200 OK", expected.len(), expected)]);
        let directory = tempfile::tempdir().unwrap();
        let temporary = directory.path().join("model.download");
        let used_mirror = super::download_from_sources(
            &[(&primary, false), (&mirror, true)],
            &temporary,
            expected.len() as u64,
            &checksum(expected),
            |_| true,
        )
        .await
        .unwrap();
        primary_worker.join().unwrap();
        mirror_worker.join().unwrap();
        assert!(used_mirror);
        assert_eq!(std::fs::read(temporary).unwrap(), expected);

        let wrong = b"87654321";
        let (primary, primary_worker) = serve(vec![response("403 Forbidden", 0, b"")]);
        let (mirror, mirror_worker) = serve(
            (0..4)
                .map(|_| response("200 OK", wrong.len(), wrong))
                .collect(),
        );
        let temporary = directory.path().join("bad.download");
        let result = super::download_from_sources(
            &[(&primary, false), (&mirror, true)],
            &temporary,
            expected.len() as u64,
            &checksum(expected),
            |_| true,
        )
        .await;
        primary_worker.join().unwrap();
        mirror_worker.join().unwrap();
        assert!(result.is_err());
        assert!(!temporary.exists());
    }

    #[tokio::test]
    async fn oversized_response_is_rejected_without_retry_or_retained_partial_file() {
        let body = b"too much data";
        let (url, worker) = serve(vec![response("200 OK", body.len(), body)]);
        let directory = tempfile::tempdir().unwrap();
        let temporary = directory.path().join("model.download");
        let result =
            download_verified_file(&url, &temporary, 4, &checksum(b"1234"), |_| true).await;
        worker.join().unwrap();
        assert!(
            result
                .unwrap_err()
                .to_string()
                .contains("exceeds declared size")
        );
        assert!(!temporary.exists());
    }

    #[tokio::test]
    async fn cancellation_is_not_retried_and_removes_the_partial_file() {
        let body = b"12345678";
        let (url, worker) = serve(vec![response("200 OK", body.len(), body)]);
        let directory = tempfile::tempdir().unwrap();
        let temporary = directory.path().join("model.download");

        let result =
            download_verified_file(&url, &temporary, body.len() as u64, &checksum(body), |_| {
                false
            })
            .await;

        worker.join().unwrap();
        assert!(result.is_err());
        assert!(!temporary.exists());
    }
}

fn automatic_rule_contract(
    rule: miaobb_native_core::infrastructure::separation_scheduler::AutomaticRule,
) -> miaobb_contracts::playback::AutomaticSeparationRule {
    use miaobb_contracts::playback::{AutomaticSeparationRule, SourceKey};
    AutomaticSeparationRule {
        id: rule.id,
        revision: rule.revision,
        enabled: rule.enabled,
        priority: rule.priority,
        source: Some(SourceKey {
            provider: rule.identity.provider,
            video_id: rule.identity.video_id,
            part_id: rule.identity.part_id,
            source_version: rule.identity.source_version,
        }),
        model_hash: rule.identity.model_hash,
        processing_version: rule.identity.processing_version,
    }
}
