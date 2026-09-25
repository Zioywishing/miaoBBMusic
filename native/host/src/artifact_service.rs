//! Read-only ownership of producer artifacts. Releasing consumers never stops work.
use crate::separation_service::SeparationService;
use miaobb_contracts::playback::TrackSnapshot;
use miaobb_native_core::infrastructure::artifact_leases::ArtifactLeases;
use miaobb_native_core::infrastructure::media_gateway::NativeMediaGateway;
use std::sync::{Arc, Mutex};
use std::time::Duration;

pub struct SeparationArtifactService {
    producer: Arc<SeparationService>,
    leases: Arc<ArtifactLeases>,
    root: std::path::PathBuf,
    collection: Mutex<()>,
}
impl SeparationArtifactService {
    pub fn new(
        producer: Arc<SeparationService>,
        root: &std::path::Path,
        gateway: Arc<NativeMediaGateway>,
    ) -> std::io::Result<Self> {
        let leases = Arc::new(ArtifactLeases::new(
            root,
            gateway,
            Duration::from_secs(120),
        )?);
        let weak = Arc::downgrade(&leases);
        tokio::spawn(async move {
            loop {
                tokio::time::sleep(Duration::from_secs(15)).await;
                let Some(leases) = weak.upgrade() else { break };
                leases.reap_expired();
            }
        });
        Ok(Self {
            producer,
            leases,
            root: root.canonicalize()?,
            collection: Mutex::new(()),
        })
    }
    pub fn acquire(&self, key: &str) -> std::io::Result<TrackSnapshot> {
        let _guard = self
            .collection
            .lock()
            .map_err(|e| std::io::Error::other(e.to_string()))?;
        let task = self
            .producer
            .queue
            .get_by_artifact(key)
            .map_err(std::io::Error::other)?;
        if task.generation < 1 {
            return Err(std::io::Error::new(
                std::io::ErrorKind::WouldBlock,
                "ARTIFACT_NOT_READY",
            ));
        }
        let path = self
            .producer
            .worker
            .generation_directory(&task)
            .map_err(std::io::Error::other)?
            .join("instrumental");
        if !path.join("manifest.json").is_file() {
            return Err(std::io::Error::new(
                std::io::ErrorKind::WouldBlock,
                "ARTIFACT_NOT_READY",
            ));
        }
        self.leases
            .acquire(&path)
            .map(crate::media_service::track_contract)
    }
    pub fn get(&self, lease: &str) -> std::io::Result<TrackSnapshot> {
        self.leases.renew(lease)?;
        self.leases
            .snapshot(lease)
            .map(crate::media_service::track_contract)
    }
    /// Collect only superseded generations. The current producer and active consumers
    /// remain protected; inference input and verified windows belong to the task store.
    pub fn clear_obsolete(&self) -> std::io::Result<u64> {
        let _guard = self
            .collection
            .lock()
            .map_err(|e| std::io::Error::other(e.to_string()))?;
        let mut bytes = 0;
        for entry in std::fs::read_dir(&self.root)?.take(1000) {
            let entry = entry?;
            if !entry.file_type()?.is_dir() {
                continue;
            }
            let key = entry.file_name().to_string_lossy().into_owned();
            let Ok(task) = self.producer.queue.get_by_artifact(&key) else {
                continue;
            };
            for generation in std::fs::read_dir(entry.path())? {
                let generation = generation?;
                if !generation.file_type()?.is_dir() {
                    continue;
                }
                let name = generation.file_name().to_string_lossy().into_owned();
                let Some(number) = name
                    .strip_prefix("generation-")
                    .and_then(|s| s.parse::<i64>().ok())
                else {
                    continue;
                };
                // A concurrent claim can only increase generation, never make an old one current.
                if number < 1
                    || number >= task.generation
                    || self.leases.protects(&generation.path())
                {
                    continue;
                }
                let size = tree_size(&generation.path())?;
                std::fs::remove_dir_all(generation.path())?;
                bytes += size;
            }
        }
        Ok(bytes)
    }
    pub fn release(&self, lease: &str) -> bool {
        self.leases.release(lease)
    }
}

fn tree_size(path: &std::path::Path) -> std::io::Result<u64> {
    let mut bytes = 0;
    for entry in std::fs::read_dir(path)? {
        let entry = entry?;
        let kind = entry.file_type()?;
        if kind.is_dir() {
            bytes += tree_size(&entry.path())?;
        } else if kind.is_file() {
            bytes += entry.metadata()?.len();
        }
    }
    Ok(bytes)
}
