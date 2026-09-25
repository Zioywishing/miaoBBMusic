use std::path::PathBuf;
use std::sync::Arc;
use thiserror::Error;

use async_trait::async_trait;

use crate::domain::favorites::{FavoriteTree, FavoriteTreeError};

#[derive(Debug, Error)]
pub enum ApplicationError {
    #[error(transparent)]
    Favorite(#[from] FavoriteTreeError),
    #[error("native repository failed: {0}")]
    Repository(String),
}

pub trait FavoriteRepository {
    fn load_favorites(&self) -> Result<FavoriteTree, ApplicationError>;
    fn save_favorites(&self, tree: &FavoriteTree) -> Result<(), ApplicationError>;
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SeparationCheckpoint {
    pub directory: PathBuf,
    pub identity: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SeparationRequest {
    pub checkpoint: Option<SeparationCheckpoint>,
    pub input_audio: PathBuf,
    pub model_path: PathBuf,
    pub output_dir: PathBuf,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SeparationArtifacts {
    pub instrumental_path: PathBuf,
    pub vocal_path: PathBuf,
}

#[derive(Clone, Debug)]
pub struct SeparationUpdate {
    pub progress_permille: u32,
    /// Exact decoded stereo PCM byte length (44.1 kHz, signed 16-bit, 2 channels).
    /// Published after decode and before the first PCM chunk.
    pub total_pcm_bytes: Option<u64>,
    pub instrumental_pcm: Vec<u8>,
    pub vocal_pcm: Vec<u8>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InferenceRuntime {
    pub device_kind: String,
    pub provider: String,
    pub accelerated: bool,
    pub fallback_reason: Option<String>,
}

impl InferenceRuntime {
    pub fn cpu(provider: impl Into<String>, fallback_reason: Option<String>) -> Self {
        Self {
            device_kind: "cpu".into(),
            provider: provider.into(),
            accelerated: false,
            fallback_reason,
        }
    }
}

pub type SeparationObserver = Arc<dyn Fn(SeparationUpdate) -> bool + Send + Sync>;

#[derive(Debug, Error)]
pub enum SeparationError {
    #[error("all separation paths must be absolute and inputs must exist")]
    InvalidPath,
    #[error("UVR process failed to start: {0}")]
    Spawn(#[from] std::io::Error),
    #[error("UVR process failed with exit code {0:?}")]
    ProcessFailed(Option<i32>),
    #[error("UVR process completed without both output stems")]
    MissingOutput,
    #[error("UVR audio decode failed: {0}")]
    Audio(String),
    #[error("UVR model inference failed: {0}")]
    Inference(String),
    #[error("UVR separation was cancelled")]
    Cancelled,
}

#[async_trait]
pub trait AudioSeparator: Send + Sync {
    fn inference_runtime(&self) -> InferenceRuntime {
        InferenceRuntime::cpu("CPU", None)
    }

    fn prepare_model(&self, _model_path: &std::path::Path) -> Result<(), SeparationError> {
        Ok(())
    }

    /// Emit PCM to the consumer without requiring standalone stem files.
    async fn separate_streaming(
        &self,
        request: SeparationRequest,
        observer: SeparationObserver,
    ) -> Result<(), SeparationError> {
        self.separate(request, Some(observer)).await.map(|_| ())
    }

    async fn separate(
        &self,
        request: SeparationRequest,
        observer: Option<SeparationObserver>,
    ) -> Result<SeparationArtifacts, SeparationError>;
}
