//! Consumer ownership of immutable fragment generations. No task cancellation.
use std::collections::HashMap;
use std::path::{Component, Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde::Serialize;
use sha2::{Digest, Sha256};

use super::fragmented_media::FragmentManifest;
use super::media_gateway::NativeMediaGateway;

type Result<T> = std::io::Result<T>;
fn invalid(message: impl ToString) -> std::io::Error {
    std::io::Error::new(std::io::ErrorKind::InvalidData, message.to_string())
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ArtifactSnapshot {
    pub lease_id: String,
    pub manifest: FragmentManifest,
    /// URLs use the same ordering as manifest.fragments; repeated polls reuse them.
    pub init_url: Option<String>,
    pub fragment_urls: Vec<String>,
    /// Committed source timeline intervals, excluding encoder padding.
    pub coverage_ticks: Vec<[u64; 2]>,
}

struct Lease {
    directory: PathBuf,
    expires: Instant,
    generation: Option<String>,
    previous: Option<FragmentManifest>,
    files: HashMap<String, (String, String)>, // relative path -> (digest, URL)
}

pub struct ArtifactLeases {
    root: PathBuf,
    gateway: Arc<NativeMediaGateway>,
    ttl: Duration,
    leases: Mutex<HashMap<String, Lease>>,
}

impl ArtifactLeases {
    pub fn new(root: &Path, gateway: Arc<NativeMediaGateway>, ttl: Duration) -> Result<Self> {
        if ttl.is_zero() || ttl > Duration::from_secs(3600) {
            return Err(invalid("invalid artifact lease duration"));
        }
        Ok(Self {
            root: root.canonicalize()?,
            gateway,
            ttl,
            leases: Mutex::new(HashMap::new()),
        })
    }

    /// Only the resource service resolves a trusted generation directory; UI never supplies paths.
    pub fn acquire(&self, directory: &Path) -> Result<ArtifactSnapshot> {
        let directory = directory.canonicalize()?;
        if directory == self.root || !directory.starts_with(&self.root) {
            return Err(invalid("artifact outside repository"));
        }
        let id = uuid::Uuid::new_v4().to_string();
        self.leases.lock().map_err(invalid)?.insert(
            id.clone(),
            Lease {
                directory,
                expires: Instant::now() + self.ttl,
                generation: None,
                previous: None,
                files: HashMap::new(),
            },
        );
        match self.snapshot(&id) {
            Ok(snapshot) => Ok(snapshot),
            Err(error) => {
                self.release(&id);
                Err(error)
            }
        }
    }

    pub fn renew(&self, id: &str) -> Result<()> {
        self.reap_expired();
        let mut leases = self.leases.lock().map_err(invalid)?;
        let lease = leases
            .get_mut(id)
            .ok_or_else(|| invalid("artifact lease expired or released"))?;
        lease.expires = Instant::now() + self.ttl;
        Ok(())
    }

    pub fn snapshot(&self, id: &str) -> Result<ArtifactSnapshot> {
        self.reap_expired();
        let mut leases = self.leases.lock().map_err(invalid)?;
        let lease = leases
            .get_mut(id)
            .ok_or_else(|| invalid("artifact lease expired or released"))?;
        let manifest = FragmentManifest::read(&lease.directory)?;
        if lease
            .generation
            .as_ref()
            .is_some_and(|value| value != &manifest.generation)
            || lease
                .previous
                .as_ref()
                .is_some_and(|old| !extends(old, &manifest))
        {
            return Err(invalid(
                "artifact generation replaced or revision regressed",
            ));
        }
        let coverage_ticks = coverage(&manifest)?;
        let mut resolved = vec![];
        if let Some(init) = &manifest.init {
            resolved.push((&init.path, &init.sha256, None));
        }
        for fragment in &manifest.fragments {
            resolved.push((&fragment.path, &fragment.sha256, Some(fragment.byte_length)));
        }
        // Validate the entire snapshot before publishing any new URL.
        let mut paths = vec![];
        let mut seen = std::collections::HashSet::new();
        for (name, digest, length) in &resolved {
            if !seen.insert(*name) {
                return Err(invalid("duplicate artifact file"));
            }
            if let Some((old_digest, _)) = lease.files.get(*name) {
                if old_digest != *digest {
                    return Err(invalid("committed artifact mutated"));
                }
                paths.push(None);
            } else {
                let path = validated_file(&lease.directory, name, digest, *length)?;
                paths.push(Some(path));
            }
        }
        if lease.files.keys().any(|name| !seen.contains(name)) {
            return Err(invalid("committed artifact removed"));
        }
        let mime = manifest
            .init
            .as_ref()
            .map_or("application/octet-stream", |init| {
                init.mime
                    .split(';')
                    .next()
                    .unwrap_or("application/octet-stream")
            });
        for ((name, digest, _), path) in resolved.iter().zip(paths) {
            if let Some(path) = path {
                let url = self.gateway.register(&path, mime).map_err(invalid)?;
                lease
                    .files
                    .insert((*name).clone(), ((*digest).clone(), url));
            }
        }
        lease.generation = Some(manifest.generation.clone());
        lease.previous = Some(manifest.clone());
        let init_url = manifest
            .init
            .as_ref()
            .map(|init| lease.files[&init.path].1.clone());
        let fragment_urls = manifest
            .fragments
            .iter()
            .map(|fragment| lease.files[&fragment.path].1.clone())
            .collect();
        Ok(ArtifactSnapshot {
            lease_id: id.into(),
            manifest,
            init_url,
            fragment_urls,
            coverage_ticks,
        })
    }

    pub fn release(&self, id: &str) -> bool {
        let removed = self
            .leases
            .lock()
            .expect("artifact leases poisoned")
            .remove(id);
        if let Some(lease) = removed {
            for (_, url) in lease.files.values() {
                self.gateway.unregister(url);
            }
            true
        } else {
            false
        }
    }

    pub fn protects(&self, directory: &Path) -> bool {
        self.reap_expired();
        self.leases
            .lock()
            .expect("artifact leases poisoned")
            .values()
            .any(|lease| lease.directory.starts_with(directory))
    }

    /// Scheduler calls this periodically even when no player remains open.
    pub fn reap_expired(&self) {
        let mut leases = self.leases.lock().expect("artifact leases poisoned");
        let now = Instant::now();
        leases.retain(|_, lease| {
            if lease.expires > now {
                return true;
            }
            for (_, url) in lease.files.values() {
                self.gateway.unregister(url);
            }
            false
        });
    }
}

impl Drop for ArtifactLeases {
    fn drop(&mut self) {
        for lease in self
            .leases
            .get_mut()
            .expect("artifact leases poisoned")
            .values()
        {
            for (_, url) in lease.files.values() {
                self.gateway.unregister(url);
            }
        }
    }
}

fn validated_file(
    directory: &Path,
    name: &str,
    digest: &str,
    length: Option<u64>,
) -> Result<PathBuf> {
    if !matches!(
        Path::new(name).components().collect::<Vec<_>>().as_slice(),
        [Component::Normal(_)]
    ) {
        return Err(invalid("invalid artifact file name"));
    }
    let path = directory.join(name);
    let metadata = path.symlink_metadata()?;
    if !metadata.is_file()
        || metadata.file_type().is_symlink()
        || length.is_some_and(|value| value != metadata.len())
    {
        return Err(invalid("invalid artifact file size or type"));
    }
    let mut file = std::fs::File::open(&path)?;
    let mut hasher = Sha256::new();
    std::io::copy(&mut file, &mut hasher)?;
    if format!("{:x}", hasher.finalize()) != digest {
        return Err(invalid("artifact digest mismatch"));
    }
    Ok(path)
}

fn coverage(manifest: &FragmentManifest) -> Result<Vec<[u64; 2]>> {
    if !manifest.timeline_ready {
        return if manifest.fragments.is_empty() {
            Ok(vec![])
        } else {
            Err(invalid("unmapped source timeline"))
        };
    }
    if manifest
        .init
        .as_ref()
        .is_some_and(|init| init.timescale == 0)
        || (manifest.init.is_none() && !manifest.fragments.is_empty())
    {
        return Err(invalid("invalid artifact initialization"));
    }
    let mut ranges: Vec<[u64; 2]> = vec![];
    let mut previous = None;
    for fragment in &manifest.fragments {
        if fragment.duration_ticks == 0
            || previous.is_some_and(|sequence| fragment.sequence <= sequence)
        {
            return Err(invalid("invalid artifact fragment ordering"));
        }
        previous = Some(fragment.sequence);
        let start = i128::from(fragment.start_ticks) + i128::from(manifest.timestamp_offset_ticks);
        let end = start + i128::from(fragment.duration_ticks);
        let end = end
            .min(i128::from(
                manifest.valid_duration_ticks.unwrap_or(u64::MAX),
            ))
            .max(0) as u64;
        let start = start.max(0).min(i128::from(u64::MAX)) as u64;
        if start >= end {
            continue;
        }
        if let Some(last) = ranges.last_mut() {
            if start < last[0] {
                return Err(invalid("artifact timeline regressed"));
            }
            if start <= last[1] {
                last[1] = last[1].max(end);
                continue;
            }
        }
        ranges.push([start, end]);
    }
    Ok(ranges)
}

fn extends(old: &FragmentManifest, new: &FragmentManifest) -> bool {
    new.revision >= old.revision
        && (new.revision != old.revision || old == new)
        && (!old.finalized || old == new)
        && (old.init.is_none() || old.init == new.init)
        && (!old.timeline_ready
            || (new.timeline_ready && old.timestamp_offset_ticks == new.timestamp_offset_ticks))
        && (old.valid_duration_ticks.is_none()
            || old.valid_duration_ticks == new.valid_duration_ticks)
        && new.fragments.starts_with(&old.fragments)
}
