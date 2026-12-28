//! Bounded, crash-safe on-disk cache for fetched encoded image variants.
//!
//! Stored under `<cache_root>/images-v1/` so `NativeFileCache::clear()` never
//! races with it while `NativeHost::clear_cache()` accounts for and clears
//! both cleanly.

use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::SystemTime;

const DEFAULT_MAX_BYTES: u64 = 64 * 1024 * 1024;
const DEFAULT_MAX_FILES: usize = 1500;
const MAX_SINGLE_ENTRY_BYTES: usize = 4 * 1024 * 1024;

pub struct ImageDiskCache {
    root: PathBuf,
    max_bytes: u64,
    max_files: usize,
    evict_lock: Mutex<()>,
}

impl ImageDiskCache {
    pub fn new(root: &Path) -> std::io::Result<Self> {
        Self::with_limits(root, DEFAULT_MAX_BYTES, DEFAULT_MAX_FILES)
    }

    pub fn with_limits(
        root: &Path,
        max_bytes: u64,
        max_files: usize,
    ) -> std::io::Result<Self> {
        fs::create_dir_all(root)?;
        Ok(Self {
            root: root.canonicalize()?,
            max_bytes: max_bytes.max(64 * 1024),
            max_files: max_files.max(4),
            evict_lock: Mutex::new(()),
        })
    }

    fn path_for(&self, key: &str) -> Option<PathBuf> {
        if key.len() != 64 || !key.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f')) {
            return None;
        }
        Some(self.root.join(format!("{key}.bin")))
    }

    #[must_use]
    pub fn get(&self, key: &str) -> Option<Vec<u8>> {
        let path = self.path_for(key)?;
        let bytes = fs::read(&path).ok()?;
        if bytes.is_empty() || bytes.len() > MAX_SINGLE_ENTRY_BYTES {
            let _ = fs::remove_file(&path);
            return None;
        }
        Some(bytes)
    }

    pub fn put(&self, key: &str, bytes: &[u8]) -> std::io::Result<()> {
        if bytes.is_empty() || bytes.len() > MAX_SINGLE_ENTRY_BYTES {
            return Ok(());
        }
        let Some(target) = self.path_for(key) else {
            return Ok(());
        };
        let _ = fs::create_dir_all(&self.root);
        let temp = self
            .root
            .join(format!(".{}.tmp", uuid::Uuid::new_v4().simple()));
        let write_result = (|| -> std::io::Result<()> {
            let mut file = fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&temp)?;
            file.write_all(bytes)?;
            file.flush()?;
            drop(file);
            fs::rename(&temp, &target)?;
            Ok(())
        })();
        if write_result.is_err() {
            let _ = fs::remove_file(&temp);
            return write_result;
        }
        self.evict_if_needed();
        Ok(())
    }

    pub fn size_bytes(&self) -> std::io::Result<u64> {
        if !self.root.exists() {
            return Ok(0);
        }
        let mut total = 0u64;
        for entry in fs::read_dir(&self.root)? {
            let entry = entry?;
            if entry.file_type()?.is_file()
                && entry
                    .path()
                    .extension()
                    .and_then(|s| s.to_str())
                    .is_some_and(|ext| ext == "bin")
            {
                total = total.saturating_add(entry.metadata()?.len());
            }
        }
        Ok(total)
    }

    pub fn clear(&self) -> std::io::Result<u64> {
        let _guard = self.evict_lock.lock().unwrap_or_else(|e| e.into_inner());
        if !self.root.exists() {
            return Ok(0);
        }
        let mut cleared = 0u64;
        for entry in fs::read_dir(&self.root)? {
            let entry = entry?;
            if entry.file_type()?.is_file() {
                cleared = cleared.saturating_add(entry.metadata().map(|m| m.len()).unwrap_or(0));
                let _ = fs::remove_file(entry.path());
            }
        }
        Ok(cleared)
    }

    fn evict_if_needed(&self) {
        let Ok(_guard) = self.evict_lock.try_lock() else {
            return;
        };
        let Ok(read_dir) = fs::read_dir(&self.root) else {
            return;
        };
        let mut files: Vec<(PathBuf, u64, SystemTime)> = Vec::new();
        let mut total_bytes = 0u64;
        for entry in read_dir.flatten() {
            let Ok(ft) = entry.file_type() else {
                continue;
            };
            if !ft.is_file() {
                continue;
            }
            let path = entry.path();
            if path.extension().and_then(|s| s.to_str()) != Some("bin") {
                continue;
            }
            let Ok(meta) = entry.metadata() else {
                continue;
            };
            let len = meta.len();
            let modified = meta.modified().unwrap_or(SystemTime::UNIX_EPOCH);
            total_bytes = total_bytes.saturating_add(len);
            files.push((path, len, modified));
        }
        if total_bytes <= self.max_bytes && files.len() <= self.max_files {
            return;
        }
        // Evict oldest files down to 75% watermark to amortize directory scans.
        files.sort_by_key(|(_, _, modified)| *modified);
        let target_bytes = self.max_bytes * 3 / 4;
        let target_files = (self.max_files * 3 / 4).max(1);
        let mut remaining_files = files.len();
        for (path, len, _) in files {
            if total_bytes <= target_bytes && remaining_files <= target_files {
                break;
            }
            if fs::remove_file(&path).is_ok() {
                total_bytes = total_bytes.saturating_sub(len);
                remaining_files = remaining_files.saturating_sub(1);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::infrastructure::image_variants::{ImageFormatPref, ImageTier, variant_cache_key};

    #[test]
    fn disk_cache_roundtrip_eviction_and_clear() {
        let dir = tempfile::tempdir().unwrap();
        let cache = ImageDiskCache::with_limits(dir.path(), 64 * 1024, 4).unwrap();
        let keys: Vec<String> = (0..6)
            .map(|i| {
                variant_cache_key(
                    &format!("https://i0.hdslb.com/bfs/archive/{i}.jpg"),
                    ImageTier::Medium,
                    ImageFormatPref::Webp,
                )
            })
            .collect();

        for (idx, key) in keys.iter().enumerate() {
            let payload = vec![idx as u8 + 1; 20 * 1024];
            cache.put(key, &payload).unwrap();
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        assert!(cache.size_bytes().unwrap() <= 64 * 1024);
        assert!(cache.get(keys.last().unwrap()).is_some());
        let cleared = cache.clear().unwrap();
        assert!(cleared > 0);
        assert_eq!(cache.size_bytes().unwrap(), 0);
    }
}
