//! Native media resource lifetime. Contains no player state or separation tasks.
use crate::source::{PlayableStream, PlaybackSources};
use miaobb_native_core::infrastructure::artifact_leases::{ArtifactLeases, ArtifactSnapshot};
use miaobb_native_core::infrastructure::media_gateway::NativeMediaGateway;
use miaobb_native_core::infrastructure::original_media::{OriginalMediaProducer, SourceTimeline};
use serde::Serialize;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

type Result<T> = std::io::Result<T>;
fn invalid(error: impl ToString) -> std::io::Error {
    std::io::Error::other(error.to_string())
}
const TTL: Duration = Duration::from_secs(120);

struct Registrations {
    gateway: Arc<NativeMediaGateway>,
    urls: Vec<String>,
}
impl Registrations {
    fn add(&mut self, stream: PlayableStream) -> Result<String> {
        let url = match stream.bytes {
            Some(bytes) => self.gateway.register_bytes(bytes, &stream.content_type),
            None => self.gateway.register_remote(
                &stream.url,
                &stream.content_type,
                stream.cookie_header.as_deref(),
            ),
        }
        .map_err(invalid)?;
        self.urls.push(url.clone());
        Ok(url)
    }
}
impl Drop for Registrations {
    fn drop(&mut self) {
        for url in &self.urls {
            self.gateway.unregister(url);
        }
    }
}
// Every original resource owns a unique directory; its lifetime never follows a task.
struct ResourceDirectory(PathBuf);
impl Drop for ResourceDirectory {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}
struct Resource {
    timeline: SourceTimeline,
    video_lease: String,
    audio_lease: String,
    expires: Instant,
    error: Option<String>,
}
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MediaResourceSnapshot {
    pub resource_id: String,
    pub timeline: SourceTimeline,
    pub video: ArtifactSnapshot,
    pub original: ArtifactSnapshot,
    pub error: Option<String>,
}
pub struct MediaResourceService {
    root: PathBuf,
    ffmpeg: PathBuf,
    ffprobe: PathBuf,
    gateway: Arc<NativeMediaGateway>,
    leases: Arc<ArtifactLeases>,
    resources: Mutex<HashMap<String, Resource>>,
}
impl MediaResourceService {
    pub fn new(root: &Path, ffmpeg: &Path, gateway: Arc<NativeMediaGateway>) -> Result<Arc<Self>> {
        std::fs::create_dir_all(root)?;
        let ffprobe = ffmpeg.with_file_name(
            if ffmpeg
                .file_name()
                .is_some_and(|name| name == "libmiaobb_ffmpeg.so")
            {
                "libmiaobb_ffprobe.so"
            } else {
                "ffprobe"
            },
        );
        if !ffmpeg.is_file() || !ffprobe.is_file() {
            return Err(invalid("bundled media toolchain missing"));
        }
        let leases = Arc::new(ArtifactLeases::new(root, gateway.clone(), TTL)?);
        Ok(Arc::new(Self {
            root: root.canonicalize()?,
            ffmpeg: ffmpeg.into(),
            ffprobe,
            gateway,
            leases,
            resources: Mutex::new(HashMap::new()),
        }))
    }
    pub async fn resolve(
        self: &Arc<Self>,
        streams: PlaybackSources,
    ) -> Result<MediaResourceSnapshot> {
        let mut registrations = Registrations {
            gateway: self.gateway.clone(),
            urls: vec![],
        };
        let video = registrations.add(streams.video)?;
        let audio = streams
            .audio
            .map(|stream| registrations.add(stream))
            .transpose()?;
        let id = uuid::Uuid::new_v4().to_string();
        let directory = ResourceDirectory(self.root.join(&id));
        let producer = OriginalMediaProducer::start(
            &self.ffmpeg,
            &self.ffprobe,
            &self.gateway,
            &video,
            audio.as_deref(),
            &directory.0,
        )
        .await?;
        let video = self.leases.acquire(&producer.video_directory)?;
        let audio = match self.leases.acquire(&producer.audio_directory) {
            Ok(value) => value,
            Err(error) => {
                self.leases.release(&video.lease_id);
                return Err(error);
            }
        };
        let result = MediaResourceSnapshot {
            resource_id: id.clone(),
            timeline: producer.timeline.clone(),
            video,
            original: audio,
            error: None,
        };
        self.resources.lock().map_err(invalid)?.insert(
            id.clone(),
            Resource {
                timeline: result.timeline.clone(),
                video_lease: result.video.lease_id.clone(),
                audio_lease: result.original.lease_id.clone(),
                expires: Instant::now() + TTL,
                error: None,
            },
        );
        let weak = Arc::downgrade(self);
        tokio::spawn(async move {
            let directory = directory;
            let mut producer = Some(producer);
            let mut registrations = Some(registrations);
            loop {
                tokio::time::sleep(Duration::from_millis(200)).await;
                let Some(service) = weak.upgrade() else { break };
                let expired = service
                    .resources
                    .lock()
                    .expect("media resources poisoned")
                    .get(&id)
                    .is_none_or(|resource| resource.expires <= Instant::now());
                if expired {
                    service.release(&id);
                    break;
                }
                if let Some(active) = producer.as_mut() {
                    match active.has_exited() {
                        Ok(false) => {}
                        result => {
                            let active = producer.take().expect("active media producer");
                            let error = match result {
                                Ok(true) => tokio::task::spawn_blocking(move || active.finish())
                                    .await
                                    .map_err(invalid)
                                    .and_then(|result| result)
                                    .err(),
                                Err(error) => {
                                    drop(active);
                                    Some(error)
                                }
                                Ok(false) => unreachable!(),
                            };
                            if let Some(error) = error
                                && let Some(resource) = service
                                    .resources
                                    .lock()
                                    .expect("media resources poisoned")
                                    .get_mut(&id)
                            {
                                resource.error = Some(error.to_string());
                            }
                            registrations.take();
                        }
                    }
                }
                service.leases.reap_expired();
            }
            // Stop readers/processes before unlinking their committed media.
            let _ = tokio::task::spawn_blocking(move || {
                drop(producer);
                drop(registrations);
                drop(directory);
            })
            .await;
        });
        Ok(result)
    }
    pub fn snapshot(&self, id: &str) -> Result<MediaResourceSnapshot> {
        let mut resources = self.resources.lock().map_err(invalid)?;
        let resource = resources
            .get_mut(id)
            .ok_or_else(|| invalid("media resource released or expired"))?;
        if resource.expires <= Instant::now() {
            return Err(invalid("media resource expired"));
        }
        self.leases.renew(&resource.video_lease)?;
        self.leases.renew(&resource.audio_lease)?;
        resource.expires = Instant::now() + TTL;
        Ok(MediaResourceSnapshot {
            resource_id: id.into(),
            timeline: resource.timeline.clone(),
            video: self.leases.snapshot(&resource.video_lease)?,
            original: self.leases.snapshot(&resource.audio_lease)?,
            error: resource.error.clone(),
        })
    }
    pub fn release(&self, id: &str) -> bool {
        let removed = self
            .resources
            .lock()
            .expect("media resources poisoned")
            .remove(id);
        if let Some(resource) = removed {
            self.leases.release(&resource.video_lease);
            self.leases.release(&resource.audio_lease);
            true
        } else {
            false
        }
    }
}
impl Drop for MediaResourceService {
    fn drop(&mut self) {
        for resource in self
            .resources
            .get_mut()
            .expect("media resources poisoned")
            .values()
        {
            self.leases.release(&resource.video_lease);
            self.leases.release(&resource.audio_lease);
        }
    }
}

impl MediaResourceSnapshot {
    /// Typed v2 boundary exposes opaque URLs, never filesystem paths or source credentials.
    pub fn into_contract(self) -> miaobb_contracts::playback::MediaResourceSnapshot {
        use miaobb_contracts::playback as dto;
        dto::MediaResourceSnapshot {
            resource_id: self.resource_id,
            timeline: Some(dto::SourceTimeline {
                origin_micros: self.timeline.origin_micros,
                video_start_micros: self.timeline.video_start_micros,
                audio_start_micros: self.timeline.audio_start_micros,
                duration_micros: self.timeline.duration_micros,
            }),
            video: Some(track_contract(self.video)),
            original: Some(track_contract(self.original)),
            error: self.error,
        }
    }
}

pub(crate) fn track_contract(value: ArtifactSnapshot) -> miaobb_contracts::playback::TrackSnapshot {
    use miaobb_contracts::playback as dto;
    let manifest = value.manifest;
    let init = manifest.init;
    dto::TrackSnapshot {
        lease_id: value.lease_id,
        generation: manifest.generation,
        revision: manifest.revision,
        timeline_ready: manifest.timeline_ready,
        mime: init
            .as_ref()
            .map_or_else(String::new, |init| init.mime.clone()),
        timescale: init.as_ref().map_or(0, |init| init.timescale),
        timestamp_offset_ticks: manifest.timestamp_offset_ticks,
        valid_duration_ticks: manifest.valid_duration_ticks,
        init_url: value.init_url,
        init_sha256: init.map(|init| init.sha256),
        fragments: manifest
            .fragments
            .into_iter()
            .zip(value.fragment_urls)
            .map(|(fragment, url)| dto::FragmentDescriptor {
                sequence: fragment.sequence,
                start_ticks: fragment.start_ticks,
                duration_ticks: fragment.duration_ticks,
                byte_length: fragment.byte_length,
                sha256: fragment.sha256,
                url,
            })
            .collect(),
        coverage: value
            .coverage_ticks
            .into_iter()
            .map(|range| dto::CoverageRange {
                start_ticks: range[0],
                end_ticks: range[1],
            })
            .collect(),
        finalized: manifest.finalized,
        error: manifest.error,
    }
}
