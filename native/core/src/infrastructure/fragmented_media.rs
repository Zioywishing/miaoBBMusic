//! File-backed immutable ISO BMFF fragments, independent of playback or task UI.
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::{Arc, Mutex};

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

type Result<T> = std::io::Result<T>;
fn invalid(message: &str) -> std::io::Error {
    std::io::Error::new(std::io::ErrorKind::InvalidData, message)
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MediaInit {
    pub mime: String,
    pub timescale: u32,
    pub default_duration: u32,
    pub sha256: String,
    pub path: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MediaFragment {
    pub sequence: u32,
    pub start_ticks: i64,
    pub duration_ticks: u64,
    pub byte_length: u64,
    pub sha256: String,
    pub path: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FragmentManifest {
    pub generation: String,
    pub revision: u64,
    pub init: Option<MediaInit>,
    pub fragments: Vec<MediaFragment>,
    pub finalized: bool,
    pub error: Option<String>,
    /// Added to encoded timestamps to map them to the source PCM timeline.
    #[serde(default)]
    pub timestamp_offset_ticks: i64,
    /// False until first-fragment PTS establishes normalization; not playable yet.
    #[serde(default = "ready_by_default")]
    pub timeline_ready: bool,
    /// Excludes encoder priming and trailing padding, in the init timescale.
    #[serde(default)]
    pub valid_duration_ticks: Option<u64>,
}

fn ready_by_default() -> bool {
    true
}

impl FragmentManifest {
    pub fn read(directory: &Path) -> Result<Self> {
        serde_json::from_slice(&std::fs::read(directory.join("manifest.json"))?)
            .map_err(|e| invalid(&e.to_string()))
    }
    fn persist(&self, directory: &Path) -> Result<()> {
        atomic_write(
            &directory.join("manifest.json"),
            &serde_json::to_vec(self).map_err(|e| invalid(&e.to_string()))?,
        )
    }
}

pub struct FragmentedMedia {
    child: Child,
    pub input: Option<ChildStdin>,
    reader: Option<std::thread::JoinHandle<Result<()>>>,
    manifest: Arc<Mutex<FragmentManifest>>,
    directory: PathBuf,
}

impl FragmentedMedia {
    /// Each generation gets a new directory. Callers cannot overwrite published bytes.
    pub fn spawn(command: Command, directory: &Path) -> Result<Self> {
        Self::spawn_aligned(command, directory, 0)
    }

    pub fn spawn_aligned(
        command: Command,
        directory: &Path,
        timestamp_offset_ticks: i64,
    ) -> Result<Self> {
        Self::spawn_internal(command, directory, timestamp_offset_ticks, None)
    }

    /// Map first presented sample to a shared source timeline, retaining codec priming.
    pub fn spawn_normalized(
        command: Command,
        directory: &Path,
        source_start_micros: i64,
        priming_samples: u32,
    ) -> Result<Self> {
        Self::spawn_internal(
            command,
            directory,
            0,
            Some((source_start_micros, priming_samples)),
        )
    }

    fn spawn_internal(
        mut command: Command,
        directory: &Path,
        timestamp_offset_ticks: i64,
        first_sample: Option<(i64, u32)>,
    ) -> Result<Self> {
        std::fs::create_dir(directory)?;
        let manifest = Arc::new(Mutex::new(FragmentManifest {
            generation: uuid::Uuid::new_v4().to_string(),
            revision: 0,
            init: None,
            fragments: vec![],
            finalized: false,
            error: None,
            timestamp_offset_ticks,
            timeline_ready: first_sample.is_none(),
            valid_duration_ticks: None,
        }));
        manifest
            .lock()
            .map_err(|_| invalid("manifest lock"))?
            .persist(directory)?;
        let mut child = command
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(std::fs::File::create(directory.join("encoder.log"))?)
            .spawn()?;
        let input = child.stdin.take();
        let stdout = child
            .stdout
            .take()
            .ok_or_else(|| invalid("missing output pipe"))?;
        let target = directory.to_owned();
        let shared = manifest.clone();
        let reader = std::thread::spawn(move || {
            let result = publish_stream(stdout, &target, &shared, first_sample);
            if let Err(error) = &result
                && let Ok(mut state) = shared.lock()
            {
                state.error = Some(error.to_string());
                state.revision += 1;
                let _ = state.persist(&target);
            }
            result
        });
        Ok(Self {
            child,
            input,
            reader: Some(reader),
            manifest,
            directory: directory.to_owned(),
        })
    }
    pub fn has_exited(&mut self) -> Result<bool> {
        match self.child.try_wait()? {
            None => Ok(false),
            Some(status) if status.success() => Ok(true),
            Some(_) => Err(invalid("media producer exited unsuccessfully")),
        }
    }

    pub fn snapshot(&self) -> Result<FragmentManifest> {
        self.manifest
            .lock()
            .map(|m| m.clone())
            .map_err(|_| invalid("manifest lock"))
    }
    pub fn set_valid_duration(&self, ticks: u64) -> Result<()> {
        let mut manifest = self.manifest.lock().map_err(|_| invalid("manifest lock"))?;
        if ticks == 0
            || manifest
                .valid_duration_ticks
                .is_some_and(|old| old != ticks)
        {
            return Err(invalid("source duration changed within generation"));
        }
        if manifest.valid_duration_ticks.is_none() {
            manifest.valid_duration_ticks = Some(ticks);
            manifest.revision += 1;
            manifest.persist(&self.directory)?;
        }
        Ok(())
    }
    pub fn finish(mut self) -> Result<FragmentManifest> {
        self.input.take();
        let status = self.child.wait()?;
        self.reader
            .take()
            .ok_or_else(|| invalid("missing reader"))?
            .join()
            .map_err(|_| invalid("fragment reader panicked"))??;
        let mut manifest = self.manifest.lock().map_err(|_| invalid("manifest lock"))?;
        if !status.success() {
            manifest.error = Some(format!("encoder exited: {status}"));
            manifest.revision += 1;
            manifest.persist(&self.directory)?;
            return Err(invalid("encoder failed; see encoder.log"));
        }
        if manifest.fragments.is_empty() {
            return Err(invalid("encoder produced no fragments"));
        }
        manifest.finalized = true;
        manifest.revision += 1;
        manifest.persist(&self.directory)?;
        Ok(manifest.clone())
    }
}
impl Drop for FragmentedMedia {
    fn drop(&mut self) {
        self.input.take();
        if self.child.try_wait().ok().flatten().is_none() {
            let _ = self.child.kill();
        }
        let _ = self.child.wait();
        if let Some(reader) = self.reader.take() {
            let _ = reader.join();
        }
    }
}

pub fn atomic_write(path: &Path, data: &[u8]) -> Result<()> {
    let temporary = path.with_extension(format!("{}.pending", uuid::Uuid::new_v4()));
    let result = (|| {
        let mut file = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&temporary)?;
        file.write_all(data)?;
        file.sync_all()?;
        drop(file);
        std::fs::rename(&temporary, path)?;
        if let Some(parent) = path.parent() {
            std::fs::File::open(parent)?.sync_all()?;
        }
        Ok(())
    })();
    if result.is_err() {
        let _ = std::fs::remove_file(&temporary);
    }
    result
}

fn publish_stream(
    mut reader: impl Read,
    directory: &Path,
    shared: &Mutex<FragmentManifest>,
    first_sample: Option<(i64, u32)>,
) -> Result<()> {
    let mut init = Vec::new();
    let mut pending = Vec::new();
    let mut metadata = None;
    loop {
        let mut header = [0_u8; 8];
        if reader.read(&mut header[..1])? == 0 {
            break;
        }
        reader.read_exact(&mut header[1..])?;
        let size = u32::from_be_bytes(header[..4].try_into().unwrap()) as usize;
        if !(8..=64 * 1024 * 1024).contains(&size) {
            return Err(invalid("invalid or oversized top-level box"));
        }
        let mut bytes = vec![0; size];
        bytes[..8].copy_from_slice(&header);
        reader.read_exact(&mut bytes[8..])?;
        match &header[4..8] {
            b"ftyp" | b"moov" => {
                if metadata.is_some() {
                    return Err(invalid("init replacement within generation"));
                }
                if init.len() + bytes.len() > 16 * 1024 * 1024 {
                    return Err(invalid("oversized initialization segment"));
                }
                init.extend_from_slice(&bytes);
                if &header[4..8] == b"moov" {
                    let parsed = parse_init(&init)?;
                    atomic_write(&directory.join("init.mp4"), &init)?;
                    let mut state = shared.lock().map_err(|_| invalid("manifest lock"))?;
                    state.init = Some(parsed.clone());
                    state.revision += 1;
                    state.persist(directory)?;
                    metadata = Some(parsed);
                }
            }
            b"moof" => {
                if !pending.is_empty() {
                    return Err(invalid("moof missing mdat"));
                }
                pending = bytes;
            }
            b"mdat" => {
                if pending.is_empty() {
                    return Err(invalid("mdat missing moof"));
                }
                let info = metadata
                    .as_ref()
                    .ok_or_else(|| invalid("media before init"))?;
                let (start, duration) = parse_fragment_time(&pending, info.default_duration)?;
                pending.extend_from_slice(&bytes);
                let mut state = shared.lock().map_err(|_| invalid("manifest lock"))?;
                if state.fragments.is_empty()
                    && let Some((micros, priming)) = first_sample
                {
                    let target = i128::from(micros) * i128::from(info.timescale) / 1_000_000
                        - i128::from(priming);
                    state.timestamp_offset_ticks = i64::try_from(target - i128::from(start))
                        .map_err(|_| invalid("source timeline overflow"))?;
                    state.timeline_ready = true;
                }
                let sequence = u32::try_from(state.fragments.len())
                    .map_err(|_| invalid("too many fragments"))?;
                let path = format!("{sequence:06}.m4s");
                atomic_write(&directory.join(&path), &pending)?;
                state.fragments.push(MediaFragment {
                    sequence,
                    start_ticks: start,
                    duration_ticks: duration,
                    byte_length: pending.len() as u64,
                    sha256: format!("{:x}", Sha256::digest(&pending)),
                    path,
                });
                state.revision += 1;
                state.persist(directory)?;
                pending.clear();
            }
            _ => {}
        }
    }
    if !pending.is_empty() || metadata.is_none() {
        return Err(invalid("incomplete fragmented media"));
    }
    Ok(())
}

fn be32(bytes: &[u8], offset: usize) -> Result<u32> {
    Ok(u32::from_be_bytes(
        bytes
            .get(offset..offset + 4)
            .ok_or_else(|| invalid("truncated box field"))?
            .try_into()
            .unwrap(),
    ))
}
fn be64(bytes: &[u8], offset: usize) -> Result<u64> {
    Ok(u64::from_be_bytes(
        bytes
            .get(offset..offset + 8)
            .ok_or_else(|| invalid("truncated box field"))?
            .try_into()
            .unwrap(),
    ))
}
fn boxes(bytes: &[u8]) -> Result<Vec<(&[u8], &[u8])>> {
    let mut result = vec![];
    let mut offset = 0;
    while offset < bytes.len() {
        let size = be32(bytes, offset)? as usize;
        if size < 8 || size > bytes.len() - offset {
            return Err(invalid("invalid child box size"));
        }
        result.push((
            &bytes[offset + 4..offset + 8],
            &bytes[offset..offset + size],
        ));
        offset += size;
    }
    Ok(result)
}
fn child<'a>(parent: &'a [u8], kind: &[u8]) -> Result<&'a [u8]> {
    boxes(parent.get(8..).ok_or_else(|| invalid("missing box body"))?)?
        .into_iter()
        .find(|(name, _)| *name == kind)
        .map(|(_, value)| value)
        .ok_or_else(|| invalid("required box absent"))
}

fn descriptor(bytes: &[u8], tag: u8) -> Result<&[u8]> {
    let mut cursor = 0;
    while cursor < bytes.len() {
        let kind = bytes[cursor];
        cursor += 1;
        let mut length = 0_usize;
        let mut complete = false;
        for _ in 0..4 {
            let byte = *bytes
                .get(cursor)
                .ok_or_else(|| invalid("truncated descriptor"))?;
            cursor += 1;
            length = (length << 7) | usize::from(byte & 127);
            if byte & 128 == 0 {
                complete = true;
                break;
            }
        }
        if !complete {
            return Err(invalid("invalid descriptor length"));
        }
        let body = bytes
            .get(cursor..cursor + length)
            .ok_or_else(|| invalid("truncated descriptor body"))?;
        if kind == tag {
            return Ok(body);
        }
        cursor += length;
    }
    Err(invalid("required codec descriptor absent"))
}

fn validate_aac_lc(entry: &[u8]) -> Result<()> {
    let esds = boxes(
        entry
            .get(36..)
            .ok_or_else(|| invalid("truncated audio entry"))?,
    )?
    .into_iter()
    .find(|(kind, _)| *kind == b"esds")
    .map(|(_, value)| value)
    .ok_or_else(|| invalid("missing AAC configuration"))?;
    let es = descriptor(esds.get(12..).ok_or_else(|| invalid("truncated esds"))?, 3)?;
    let flags = *es
        .get(2)
        .ok_or_else(|| invalid("truncated ES descriptor"))?;
    // Our AAC encoder writes an ordinary elementary stream descriptor. Reject
    // optional remote/URL descriptors instead of guessing their offsets.
    if flags != 0 {
        return Err(invalid("unsupported ES descriptor flags"));
    }
    let config = descriptor(&es[3..], 4)?;
    if config.first() != Some(&0x40) {
        return Err(invalid("not MPEG-4 audio"));
    }
    let asc = descriptor(
        config
            .get(13..)
            .ok_or_else(|| invalid("truncated audio config"))?,
        5,
    )?;
    if asc.len() < 2 || asc[0] >> 3 != 2 {
        return Err(invalid("AAC-LC required"));
    }
    Ok(())
}

// Pinned FFmpeg writes a version-zero dfLa containing one 34-byte STREAMINFO.
// Validate the negotiated PCM format instead of accepting only the sample-entry tag.
fn validate_flac(entry: &[u8], timescale: u32) -> Result<()> {
    let dfla = boxes(
        entry
            .get(36..)
            .ok_or_else(|| invalid("truncated FLAC entry"))?,
    )?
    .into_iter()
    .find(|(kind, _)| *kind == b"dfLa")
    .map(|(_, value)| value)
    .ok_or_else(|| invalid("missing dfLa"))?;
    if dfla.len() != 50 || dfla[8..16] != [0, 0, 0, 0, 0x80, 0, 0, 34] {
        return Err(invalid("unsupported FLAC metadata"));
    }
    let format = u64::from_be_bytes(dfla[26..34].try_into().unwrap());
    let rate = (format >> 44) as u32;
    let channels = ((format >> 41) & 7) + 1;
    let bits = ((format >> 36) & 31) + 1;
    if rate != timescale || ![44100, 48000].contains(&rate) || channels != 2 || bits != 16 {
        return Err(invalid("FLAC stereo s16 sample format required"));
    }
    Ok(())
}

pub fn parse_init(bytes: &[u8]) -> Result<MediaInit> {
    let moov = boxes(bytes)?
        .into_iter()
        .find(|(kind, _)| *kind == b"moov")
        .map(|(_, value)| value)
        .ok_or_else(|| invalid("missing moov"))?;
    if boxes(&moov[8..])?
        .iter()
        .filter(|(kind, _)| *kind == b"trak")
        .count()
        != 1
    {
        return Err(invalid("one track per initialization segment required"));
    }
    let mdia = child(child(moov, b"trak")?, b"mdia")?;
    let mdhd = child(mdia, b"mdhd")?;
    let version = *mdhd.get(8).ok_or_else(|| invalid("missing mdhd version"))?;
    if version > 1 {
        return Err(invalid("unsupported mdhd version"));
    }
    let timescale = be32(mdhd, if version == 1 { 28 } else { 20 })?;
    if timescale == 0 {
        return Err(invalid("zero timescale"));
    }
    let stsd = child(child(child(mdia, b"minf")?, b"stbl")?, b"stsd")?;
    if be32(stsd, 12)? != 1 {
        return Err(invalid("multiple sample descriptions unsupported"));
    }
    let entry = stsd
        .get(16..)
        .ok_or_else(|| invalid("missing sample description"))?;
    let kind = entry.get(4..8).ok_or_else(|| invalid("missing codec"))?;
    let mime = if kind == b"avc1" || kind == b"avc3" {
        let avcc = boxes(
            entry
                .get(86..)
                .ok_or_else(|| invalid("truncated video entry"))?,
        )?
        .into_iter()
        .find(|(kind, _)| *kind == b"avcC")
        .map(|(_, value)| value)
        .ok_or_else(|| invalid("missing avcC"))?;
        let profile = avcc
            .get(9..12)
            .ok_or_else(|| invalid("missing AVC profile"))?;
        format!(
            "video/mp4; codecs=\"{}.{:02x}{:02x}{:02x}\"",
            if kind == b"avc3" { "avc3" } else { "avc1" },
            profile[0],
            profile[1],
            profile[2]
        )
    } else if kind == b"fLaC" {
        validate_flac(entry, timescale)?;
        "audio/mp4; codecs=\"fLaC\"".into()
    } else if kind == b"mp4a" {
        validate_aac_lc(entry)?;
        "audio/mp4; codecs=\"mp4a.40.2\"".into()
    } else {
        return Err(invalid("unsupported track codec"));
    };
    let default_duration = be32(child(child(moov, b"mvex")?, b"trex")?, 20)?;
    Ok(MediaInit {
        mime,
        timescale,
        default_duration,
        sha256: format!("{:x}", Sha256::digest(bytes)),
        path: "init.mp4".into(),
    })
}

pub fn parse_fragment_time(bytes: &[u8], fallback_duration: u32) -> Result<(i64, u64)> {
    let traf = child(bytes, b"traf")?;
    let tfhd = child(traf, b"tfhd")?;
    let flags = be32(tfhd, 8)? & 0x00ff_ffff;
    let mut offset = 16;
    if flags & 1 != 0 {
        offset += 8;
    }
    if flags & 2 != 0 {
        offset += 4;
    }
    let default_duration = if flags & 8 != 0 {
        be32(tfhd, offset)?
    } else {
        fallback_duration
    };
    let tfdt = child(traf, b"tfdt")?;
    let version = *tfdt.get(8).ok_or_else(|| invalid("missing tfdt version"))?;
    if version > 1 {
        return Err(invalid("unsupported tfdt version"));
    }
    let base = if version == 1 {
        be64(tfdt, 12)?
    } else {
        be32(tfdt, 12)? as u64
    };
    let mut dts = i64::try_from(base).map_err(|_| invalid("timestamp overflow"))?;
    let mut first = i64::MAX;
    let mut end = i64::MIN;
    for (_, trun) in boxes(&traf[8..])?
        .into_iter()
        .filter(|(kind, _)| *kind == b"trun")
    {
        let flags = be32(trun, 8)? & 0x00ff_ffff;
        let count = be32(trun, 12)?;
        if count > 1_000_000 {
            return Err(invalid("sample count exceeds limit"));
        }
        let mut offset = 16;
        if flags & 1 != 0 {
            offset += 4;
        }
        if flags & 4 != 0 {
            offset += 4;
        }
        for _ in 0..count {
            let duration = if flags & 0x100 != 0 {
                let value = be32(trun, offset)?;
                offset += 4;
                value
            } else {
                default_duration
            };
            if duration == 0 {
                return Err(invalid("zero sample duration"));
            }
            if flags & 0x200 != 0 {
                be32(trun, offset)?;
                offset += 4;
            }
            if flags & 0x400 != 0 {
                be32(trun, offset)?;
                offset += 4;
            }
            let cts = if flags & 0x800 != 0 {
                let value = be32(trun, offset)?;
                offset += 4;
                if trun[8] == 1 {
                    value as i32 as i64
                } else {
                    value as i64
                }
            } else {
                0
            };
            let pts = dts
                .checked_add(cts)
                .ok_or_else(|| invalid("timestamp overflow"))?;
            first = first.min(pts);
            end = end.max(
                pts.checked_add(duration as i64)
                    .ok_or_else(|| invalid("timestamp overflow"))?,
            );
            dts = dts
                .checked_add(duration as i64)
                .ok_or_else(|| invalid("timestamp overflow"))?;
        }
    }
    if end <= first {
        return Err(invalid("empty fragment"));
    }
    Ok((
        first,
        end.checked_sub(first)
            .ok_or_else(|| invalid("duration overflow"))? as u64,
    ))
}
