use std::io::{Read, Write};
use std::path::{Path, PathBuf};

use sha2::{Digest, Sha256};
use thiserror::Error;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CacheKind {
    Video,
    OriginalAudio,
    Instrumental,
    Vocal,
    Cover,
}

impl CacheKind {
    fn label(self) -> &'static str {
        match self {
            Self::Video => "video",
            Self::OriginalAudio => "original",
            Self::Instrumental => "instrumental",
            Self::Vocal => "vocal",
            Self::Cover => "cover",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CacheEntry {
    pub resource_id: String,
    pub path: PathBuf,
    pub size_bytes: u64,
}

#[derive(Debug, Error)]
pub enum CacheError {
    #[error("cache I/O failed: {0}")]
    Io(#[from] std::io::Error),
    #[error("cache resource id is invalid")]
    InvalidResourceId,
}

pub struct NativeFileCache {
    root: PathBuf,
}

impl NativeFileCache {
    pub fn new(root: &Path) -> Result<Self, CacheError> {
        std::fs::create_dir_all(root)?;
        Ok(Self {
            root: root.canonicalize()?,
        })
    }

    pub fn put(&self, kind: CacheKind, bytes: &[u8]) -> Result<CacheEntry, CacheError> {
        self.put_reader(kind, &mut std::io::Cursor::new(bytes))
    }

    /// Bounded ingestion; each writer owns its temporary file until atomic commit.
    pub fn put_reader(
        &self,
        kind: CacheKind,
        reader: &mut impl Read,
    ) -> Result<CacheEntry, CacheError> {
        let temporary = self.root.join(format!(".{}.pending", uuid::Uuid::new_v4()));
        let result = (|| {
            let mut output = std::fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&temporary)?;
            let mut digest = Sha256::new();
            digest.update(kind.label().as_bytes());
            digest.update([0]);
            let mut size_bytes = 0_u64;
            let mut buffer = [0_u8; 65536];
            loop {
                let count = reader.read(&mut buffer)?;
                if count == 0 {
                    break;
                }
                output.write_all(&buffer[..count])?;
                digest.update(&buffer[..count]);
                size_bytes = size_bytes
                    .checked_add(count as u64)
                    .ok_or_else(|| std::io::Error::other("cache length overflow"))?;
            }
            output.sync_all()?;
            drop(output);
            let resource_id = format!("{}-{:x}", kind.label(), digest.finalize());
            let path = self.path_for(&resource_id)?;
            std::fs::rename(&temporary, &path)?;
            std::fs::File::open(&self.root)?.sync_all()?;
            Ok(CacheEntry {
                resource_id,
                path,
                size_bytes,
            })
        })();
        if result.is_err() {
            let _ = std::fs::remove_file(&temporary);
        }
        result
    }

    pub fn read(&self, resource_id: &str) -> Result<Vec<u8>, CacheError> {
        Ok(std::fs::read(self.path_for(resource_id)?)?)
    }

    pub fn clear(&self) -> Result<u64, CacheError> {
        let mut cleared = 0;
        for item in std::fs::read_dir(&self.root)? {
            let item = item?;
            if item.file_type()?.is_file() {
                cleared += item.metadata()?.len();
                std::fs::remove_file(item.path())?;
            }
        }
        Ok(cleared)
    }

    pub fn size_bytes(&self) -> Result<u64, CacheError> {
        let mut total = 0;
        for item in std::fs::read_dir(&self.root)? {
            let item = item?;
            if item.file_type()?.is_file() {
                total += item.metadata()?.len();
            }
        }
        Ok(total)
    }

    fn path_for(&self, resource_id: &str) -> Result<PathBuf, CacheError> {
        let valid = resource_id.len() <= 96
            && !resource_id.is_empty()
            && resource_id
                .bytes()
                .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-');
        if !valid {
            return Err(CacheError::InvalidResourceId);
        }
        Ok(self.root.join(format!("{resource_id}.bin")))
    }
}
