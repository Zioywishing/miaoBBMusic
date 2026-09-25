//! Task identity contains media/model identity, never a playback session.
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct SeparationIdentity {
    pub provider: String,
    pub video_id: String,
    pub part_id: String,
    pub content_hash: String,
    pub model_hash: String,
    /// Versioned canonical processing configuration, including resampling and encoding.
    pub processing_version: String,
}

impl SeparationIdentity {
    pub fn artifact_key(&self) -> Result<String, &'static str> {
        if [
            &self.provider,
            &self.video_id,
            &self.part_id,
            &self.processing_version,
        ]
        .iter()
        .any(|value| value.trim().is_empty())
        {
            return Err("missing resource identity");
        }
        for hash in [&self.content_hash, &self.model_hash] {
            if hash.len() != 64
                || !hash
                    .bytes()
                    .all(|byte| byte.is_ascii_hexdigit() && !byte.is_ascii_uppercase())
            {
                return Err("hashes must be canonical lowercase SHA-256");
            }
        }
        // Identical verified audio may be reused across source URLs/parts. Different
        // parts are isolated by their actual content, not a signed URL or player ID.
        let bytes = serde_json::to_vec(&(
            1_u32,
            &self.content_hash,
            &self.model_hash,
            &self.processing_version,
        ))
        .map_err(|_| "identity encoding failed")?;
        Ok(format!("{:x}", Sha256::digest(bytes)))
    }
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum SeparationState {
    Queued,
    Running,
    Paused,
    Completed,
    Cancelled,
    Failed,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct SeparationTask {
    pub task_id: String,
    pub artifact_key: String,
    pub identity: SeparationIdentity,
    pub state: SeparationState,
    pub priority: i32,
    pub generation: i64,
    pub revision: i64,
    pub checkpoint: u64,
    pub stop_requested: Option<String>,
    pub error: Option<String>,
}

#[derive(Clone, Debug)]
pub struct WorkerLease {
    pub task: SeparationTask,
    pub owner: String,
    pub expires_at_ms: i64,
}
