//! Immutable, content-bound completed inference windows. Encoding generations remain separate.
use super::fragmented_media::atomic_write;
use sha2::{Digest, Sha256};
use std::io;
use std::path::{Path, PathBuf};

pub type Stereo = [Vec<f32>; 2];
pub struct WindowCache {
    root: PathBuf,
    identity: String,
}
impl WindowCache {
    pub fn new(root: &Path, identity: &str) -> io::Result<Self> {
        if identity.len() != 64
            || !identity
                .bytes()
                .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
        {
            return Err(io::Error::other("invalid checkpoint identity"));
        }
        std::fs::create_dir_all(root)?;
        if std::fs::symlink_metadata(root)?.file_type().is_symlink() {
            return Err(io::Error::other("checkpoint directory is a symlink"));
        }
        Ok(Self {
            root: root.to_path_buf(),
            identity: identity.into(),
        })
    }
    fn header(&self, offset: usize, count: usize, total: usize) -> Vec<u8> {
        format!(
            "miaobb-mdx-window-v1:{}:{offset}:{count}:{total}\n",
            self.identity
        )
        .into_bytes()
    }
    pub fn load(
        &self,
        offset: usize,
        count: usize,
        total: usize,
    ) -> io::Result<Option<(Stereo, Stereo)>> {
        let path = self.root.join(format!("{offset}.window"));
        let metadata = match std::fs::symlink_metadata(&path) {
            Ok(m) => m,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
            Err(e) => return Err(e),
        };
        let header = self.header(offset, count, total);
        let expected = header
            .len()
            .checked_add(
                count
                    .checked_mul(16)
                    .ok_or_else(|| io::Error::other("checkpoint size overflow"))?,
            )
            .and_then(|v| v.checked_add(32))
            .ok_or_else(|| io::Error::other("checkpoint size overflow"))?;
        if !metadata.file_type().is_file()
            || expected > 64 * 1024 * 1024
            || metadata.len() != expected as u64
        {
            return Ok(None);
        }
        let data = std::fs::read(path)?;
        if data.len() != expected
            || !data.starts_with(&header)
            || Sha256::digest(&data[..expected - 32])[..] != data[expected - 32..]
        {
            return Ok(None);
        }
        let mut channels: [Vec<f32>; 4] = std::array::from_fn(|_| Vec::with_capacity(count));
        for (i, bytes) in data[header.len()..expected - 32]
            .chunks_exact(4)
            .enumerate()
        {
            let value = f32::from_le_bytes(bytes.try_into().unwrap());
            if !value.is_finite() {
                return Ok(None);
            }
            channels[i / count].push(value);
        }
        let [a, b, c, d] = channels;
        Ok(Some(([a, b], [c, d])))
    }
    pub fn save(
        &self,
        offset: usize,
        total: usize,
        instrumental: &Stereo,
        vocals: &Stereo,
    ) -> io::Result<()> {
        let count = instrumental[0].len();
        if count == 0
            || count > 4_000_000
            || [instrumental, vocals].iter().any(|s| {
                s.iter()
                    .any(|c| c.len() != count || c.iter().any(|v| !v.is_finite()))
            })
        {
            return Err(io::Error::other("invalid checkpoint samples"));
        }
        let mut data = self.header(offset, count, total);
        for channel in instrumental.iter().chain(vocals.iter()) {
            for value in channel {
                data.extend_from_slice(&value.to_le_bytes())
            }
        }
        let hash = Sha256::digest(&data);
        data.extend_from_slice(&hash);
        atomic_write(&self.root.join(format!("{offset}.window")), &data)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn exact_windows_survive_reopen_and_reject_corruption_or_another_identity() {
        let dir = tempfile::tempdir().unwrap();
        let id = "a".repeat(64);
        let cache = WindowCache::new(dir.path(), &id).unwrap();
        let a = [vec![0.125, -0.3], vec![0.5, -0.9]];
        let b = [vec![0.4, 0.1], vec![0.3, 0.2]];
        cache.save(12, 20, &a, &b).unwrap();
        drop(cache);
        let cache = WindowCache::new(dir.path(), &id).unwrap();
        assert_eq!(cache.load(12, 2, 20).unwrap(), Some((a, b)));
        assert!(cache.load(12, 2, 21).unwrap().is_none());
        assert!(
            WindowCache::new(dir.path(), &"b".repeat(64))
                .unwrap()
                .load(12, 2, 20)
                .unwrap()
                .is_none()
        );
        let path = dir.path().join("12.window");
        let mut data = std::fs::read(&path).unwrap();
        let end = data.len();
        data[end - 33] ^= 1;
        std::fs::write(path, data).unwrap();
        assert!(cache.load(12, 2, 20).unwrap().is_none());
    }
}
