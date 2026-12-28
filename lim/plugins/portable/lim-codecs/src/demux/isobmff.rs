//! Pure-Rust streaming ISO-BMFF / fMP4 / DASH & progressive MP4 demuxer (`#![forbid(unsafe_code)]`).
//!
//! Supports:
//! - Fragmented MP4 / DASH (`ftyp`, `moov`/`mvex`/`trex`, `sidx` v0/v1, `moof`/`mfhd`/`traf`/
//!   `tfhd`/`tfdt` v0/v1/`trun` v0 unsigned & v1 signed negative composition offsets, `mdat`).
//! - Independent dual-track DASH via `source_id` isolation (preventing `track_id == 1` collisions).
//! - Progressive MP4 (`stts`, `ctts`, `stsc`, `stsz`, `stco`/`co64`, `stss`, plus tail-`moov`
//!   [`DemuxEvent::SeekRangeRequired`] detection).
//! - Elementary codecs: H.264 (`avc1`/`avc3` + `avcC`), HEVC (`hvc1`/`hev1` + `hvcC`), AV1
//!   (`av01` + `av1C`), VP9 (`vp09`), AAC-LC (`mp4a` + `esds` AudioSpecificConfig), Opus (`Opus`
//!   + `dOps`), FLAC (`fLaC` + `dfLa`).
//! - Strict box-size bounds defending against malicious or truncated inputs.

use std::collections::{HashMap, VecDeque};
use std::sync::Arc;

use crate::demux::{DemuxEvent, DemuxInputOutcome, Demuxer};
use crate::media::{
    AudioCodec, AudioTrackConfig, EncodedPacket, TrackDescriptor, VideoCodec, VideoFraming,
    VideoTrackConfig,
};
use crate::{CodecError, MediaTime, SeekMode, VideoColorInfo};

/// Default maximum internal streaming buffer size (32 MiB).
pub const DEFAULT_MAX_BUFFER_BYTES: usize = 32 * 1024 * 1024;
/// Maximum metadata box size (`moov`, `moof`, `sidx`, `ftyp`) accepted in memory (16 MiB).
pub const MAX_METADATA_BOX_BYTES: u64 = 16 * 1024 * 1024;

#[derive(Debug, Clone)]
struct TrexDefaults {
    default_sample_duration: u32,
    default_sample_size: u32,
    default_sample_flags: u32,
}

#[derive(Debug, Clone)]
struct SidxEntry {
    byte_offset: u64,
    byte_size: u64,
    start_pts: i64,
    timescale: u32,
}

#[derive(Debug, Clone)]
struct PendingFragmentSample {
    track_id: u32,
    file_offset: u64,
    size: u32,
    dts: i64,
    pts: i64,
    duration: u32,
    is_keyframe: bool,
}

#[derive(Debug, Clone)]
struct ProgressiveSample {
    track_id: u32,
    file_offset: u64,
    size: u32,
    dts: i64,
    pts: i64,
    duration: u32,
    is_keyframe: bool,
}

#[derive(Debug, Clone)]
struct TrackMeta {
    track_id: u32,
    timescale: u32,
    track_config_gen: u64,
    is_video: bool,
    edit_media_offset: i64,
    descriptor: TrackDescriptor,
    progressive_samples: Vec<ProgressiveSample>,
}

/// Bounded streaming ISO-BMFF / fMP4 / DASH & progressive MP4 demuxer.
pub struct IsobmffDemuxer {
    source_id: u32,
    stream_epoch: u64,
    max_buffer_bytes: usize,
    buf: Vec<u8>,
    /// Absolute byte offset in the media stream corresponding to `buf[0]`.
    buf_file_offset: u64,
    /// Optional known total stream length (used for tail-`moov` range hints).
    total_stream_size: Option<u64>,
    eof: bool,
    eof_emitted: bool,
    saw_moov: bool,
    saw_mdat_before_moov: bool,
    movie_timescale: u32,
    tracks: Vec<TrackDescriptor>,
    track_meta: HashMap<u32, TrackMeta>,
    trex: HashMap<u32, TrexDefaults>,
    sidx_entries: Vec<SidxEntry>,
    pending_frag_samples: VecDeque<PendingFragmentSample>,
    progressive_queue: VecDeque<ProgressiveSample>,
    events: VecDeque<DemuxEvent>,
    /// If currently skipping an unindexed `mdat` box, remaining bytes to discard.
    skip_bytes_remaining: u64,
    /// Active fragment `mdat` file end if awaiting fragment payloads.
    active_mdat_end: Option<u64>,
}

impl IsobmffDemuxer {
    /// Creates a new [`IsobmffDemuxer`] tagged with `source_id` (`0` for primary/muxed or video
    /// DASH stream, `1` for split audio DASH stream).
    #[must_use]
    pub fn new(source_id: u32) -> Self {
        Self::with_max_buffer(source_id, DEFAULT_MAX_BUFFER_BYTES)
    }

    /// Creates a demuxer with an explicit maximum internal buffer limit.
    #[must_use]
    pub fn with_max_buffer(source_id: u32, max_buffer_bytes: usize) -> Self {
        Self {
            source_id,
            stream_epoch: 1,
            max_buffer_bytes: max_buffer_bytes.max(64 * 1024),
            buf: Vec::new(),
            buf_file_offset: 0,
            total_stream_size: None,
            eof: false,
            eof_emitted: false,
            saw_moov: false,
            saw_mdat_before_moov: false,
            movie_timescale: 1000,
            tracks: Vec::new(),
            track_meta: HashMap::new(),
            trex: HashMap::new(),
            sidx_entries: Vec::new(),
            pending_frag_samples: VecDeque::new(),
            progressive_queue: VecDeque::new(),
            events: VecDeque::new(),
            skip_bytes_remaining: 0,
            active_mdat_end: None,
        }
    }

    /// Sets the caller-known total stream length (enables accurate tail-`moov` byte-range hints).
    pub fn set_total_stream_size(&mut self, total_bytes: Option<u64>) {
        self.total_stream_size = total_bytes;
    }

    /// Repositions the logical file offset of the next pushed byte (used after honoring a
    /// [`DemuxEvent::SeekRangeRequired`] or [`Demuxer::seek_hint`] range fetch).
    pub fn set_stream_offset(&mut self, file_offset: u64, new_stream_epoch: u64) {
        self.buf.clear();
        self.buf_file_offset = file_offset;
        self.stream_epoch = new_stream_epoch;
        self.eof = false;
        self.eof_emitted = false;
        self.pending_frag_samples.clear();
        self.skip_bytes_remaining = 0;
        self.active_mdat_end = None;
        self.events
            .push_back(DemuxEvent::Discontinuity { stream_epoch: new_stream_epoch });
    }

    fn discard_front(&mut self, count: usize) {
        let n = count.min(self.buf.len());
        self.buf.drain(..n);
        self.buf_file_offset = self.buf_file_offset.saturating_add(n as u64);
    }

    fn emit_ready_fragment_samples(&mut self) -> Result<bool, CodecError> {
        let mut emitted_any = false;
        while let Some(front) = self.pending_frag_samples.front() {
            let sample_end = front
                .file_offset
                .checked_add(u64::from(front.size))
                .ok_or_else(|| CodecError::DemuxFailed("fragment sample offset overflow".into()))?;
            let buf_end = self.buf_file_offset.saturating_add(self.buf.len() as u64);
            if front.file_offset < self.buf_file_offset {
                return Err(CodecError::DemuxFailed(format!(
                    "fragment sample offset {} precedes buffered window {}",
                    front.file_offset, self.buf_file_offset
                )));
            }
            if sample_end > buf_end {
                break;
            }
            let sample = self.pending_frag_samples.pop_front().expect("front");
            let rel_start = (sample.file_offset - self.buf_file_offset) as usize;
            let rel_end = rel_start + sample.size as usize;
            let payload: Arc<[u8]> = Arc::from(&self.buf[rel_start..rel_end]);

            let (timescale, config_gen) = self
                .track_meta
                .get(&sample.track_id)
                .map(|m| (m.timescale, m.track_config_gen))
                .unwrap_or((90_000, 1));
            let pkt = EncodedPacket {
                source_id: self.source_id,
                track_id: sample.track_id,
                stream_epoch: self.stream_epoch,
                track_config_gen: config_gen,
                dts: MediaTime::new(sample.dts, timescale)?,
                pts: MediaTime::new(sample.pts, timescale)?,
                duration: if sample.duration > 0 {
                    Some(MediaTime::new(i64::from(sample.duration), timescale)?)
                } else {
                    None
                },
                is_keyframe: sample.is_keyframe,
                data: payload,
            };
            self.events.push_back(DemuxEvent::Packet(pkt));
            emitted_any = true;

            // Advance buffer window past consumed bytes when safe.
            let next_needed = self
                .pending_frag_samples
                .front()
                .map(|s| s.file_offset)
                .or(self.active_mdat_end);
            if let Some(target_off) = next_needed {
                if target_off > self.buf_file_offset {
                    let drop_n = ((target_off - self.buf_file_offset) as usize).min(self.buf.len());
                    self.discard_front(drop_n);
                }
            } else {
                self.discard_front(rel_end);
            }
        }

        if self.pending_frag_samples.is_empty()
            && let Some(mdat_end) = self.active_mdat_end
        {
            if mdat_end > self.buf_file_offset {
                let remaining = mdat_end - self.buf_file_offset;
                let avail = self.buf.len() as u64;
                if avail >= remaining {
                    self.discard_front(remaining as usize);
                    self.active_mdat_end = None;
                } else {
                    self.discard_front(self.buf.len());
                    self.skip_bytes_remaining = remaining - avail;
                    self.active_mdat_end = None;
                }
            } else {
                self.active_mdat_end = None;
            }
        }
        Ok(emitted_any)
    }

    fn emit_ready_progressive_samples(&mut self) -> Result<bool, CodecError> {
        let mut emitted = false;
        while let Some(front) = self.progressive_queue.front() {
            let sample_end = front
                .file_offset
                .checked_add(u64::from(front.size))
                .ok_or_else(|| {
                    CodecError::DemuxFailed("progressive sample offset overflow".into())
                })?;
            let buf_end = self.buf_file_offset.saturating_add(self.buf.len() as u64);
            if front.file_offset < self.buf_file_offset || sample_end > buf_end {
                break;
            }
            let sample = self.progressive_queue.pop_front().expect("front");
            let rel_start = (sample.file_offset - self.buf_file_offset) as usize;
            let rel_end = rel_start + sample.size as usize;
            let payload: Arc<[u8]> = Arc::from(&self.buf[rel_start..rel_end]);
            let (timescale, config_gen) = self
                .track_meta
                .get(&sample.track_id)
                .map(|m| (m.timescale, m.track_config_gen))
                .unwrap_or((90_000, 1));
            self.events.push_back(DemuxEvent::Packet(EncodedPacket {
                source_id: self.source_id,
                track_id: sample.track_id,
                stream_epoch: self.stream_epoch,
                track_config_gen: config_gen,
                dts: MediaTime::new(sample.dts, timescale)?,
                pts: MediaTime::new(sample.pts, timescale)?,
                duration: if sample.duration > 0 {
                    Some(MediaTime::new(i64::from(sample.duration), timescale)?)
                } else {
                    None
                },
                is_keyframe: sample.is_keyframe,
                data: payload,
            }));
            emitted = true;
            if let Some(next) = self.progressive_queue.front() {
                if next.file_offset > self.buf_file_offset {
                    let drop_n =
                        ((next.file_offset - self.buf_file_offset) as usize).min(self.buf.len());
                    self.discard_front(drop_n);
                }
            } else {
                self.discard_front(rel_end);
            }
        }
        Ok(emitted)
    }

    fn parse_step(&mut self) -> Result<(), CodecError> {
        if !self.pending_frag_samples.is_empty() {
            let _ = self.emit_ready_fragment_samples()?;
            if !self.events.is_empty() || !self.pending_frag_samples.is_empty() {
                return Ok(());
            }
        }

        if !self.progressive_queue.is_empty() {
            let _ = self.emit_ready_progressive_samples()?;
            if !self.events.is_empty() {
                return Ok(());
            }
        }

        loop {
            if self.skip_bytes_remaining > 0 {
                let avail = self.buf.len() as u64;
                if avail == 0 {
                    break;
                }
                let take = avail.min(self.skip_bytes_remaining) as usize;
                self.discard_front(take);
                self.skip_bytes_remaining -= take as u64;
                continue;
            }

            if self.buf.len() < 8 {
                if self.eof && !self.buf.is_empty() {
                    return Err(CodecError::DemuxFailed(
                        "truncated ISO-BMFF box header at EOF".into(),
                    ));
                }
                break;
            }

            let box_file_offset = self.buf_file_offset;
            let (box_size, header_len, box_type) = match parse_box_header(&self.buf, self.eof)? {
                Some(h) => h,
                None => break,
            };

            if box_type == *b"mdat" {
                let payload_offset = box_file_offset + header_len as u64;
                let mdat_end = if box_size == 0 {
                    self.total_stream_size
                } else {
                    Some(box_file_offset + box_size)
                };

                if !self.pending_frag_samples.is_empty() {
                    self.active_mdat_end = mdat_end;
                    self.discard_front(header_len);
                    let _ = self.emit_ready_fragment_samples()?;
                    return Ok(());
                }

                if !self.progressive_queue.is_empty() {
                    let _ = self.emit_ready_progressive_samples()?;
                    if !self.events.is_empty() {
                        return Ok(());
                    }
                    // Wait for more bytes to satisfy progressive samples.
                    if let Some(front) = self.progressive_queue.front() {
                        let need_end = front.file_offset.saturating_add(u64::from(front.size));
                        if need_end > self.buf_file_offset.saturating_add(self.buf.len() as u64) {
                            break;
                        }
                    }
                }

                if !self.saw_moov && !self.saw_mdat_before_moov {
                    self.saw_mdat_before_moov = true;
                    if let Some(end) = mdat_end {
                        self.events.push_back(DemuxEvent::SeekRangeRequired {
                            source_id: self.source_id,
                            offset: end,
                            len: self.total_stream_size.map(|tot| tot.saturating_sub(end)),
                        });
                    }
                }

                // Skip unreferenced mdat payload incrementally (never buffer whole mdat!).
                if let Some(end) = mdat_end {
                    let payload_bytes = end.saturating_sub(payload_offset);
                    self.discard_front(header_len);
                    self.skip_bytes_remaining = payload_bytes;
                    if !self.events.is_empty() {
                        return Ok(());
                    }
                    continue;
                } else {
                    // Size == 0 extends to EOF; discard buffered bytes.
                    self.discard_front(self.buf.len());
                    break;
                }
            }

            // Metadata box: enforce upper bound to stop malicious huge boxes.
            if box_size == 0 {
                if !self.eof {
                    break;
                }
            } else if box_size > MAX_METADATA_BOX_BYTES {
                return Err(CodecError::DemuxFailed(format!(
                    "ISO-BMFF box '{}' size {} exceeds {} byte safety cap",
                    fourcc_str(box_type),
                    box_size,
                    MAX_METADATA_BOX_BYTES
                )));
            }

            let full_len = if box_size == 0 {
                self.buf.len()
            } else {
                box_size as usize
            };
            if self.buf.len() < full_len {
                if self.eof {
                    return Err(CodecError::DemuxFailed(format!(
                        "truncated ISO-BMFF '{}' box at EOF (have {}, need {})",
                        fourcc_str(box_type),
                        self.buf.len(),
                        full_len
                    )));
                }
                break;
            }

            let payload = self.buf[header_len..full_len].to_vec();
            self.discard_front(full_len);

            match &box_type {
                b"ftyp" | b"free" | b"skip" | b"styp" | b"meta" | b"udta" | b"mfra" => {}
                b"moov" => {
                    self.parse_moov(&payload)?;
                    if !self.events.is_empty() {
                        return Ok(());
                    }
                }
                b"sidx" => {
                    self.parse_sidx(&payload, box_file_offset + full_len as u64)?;
                }
                b"moof" => {
                    self.parse_moof(&payload, box_file_offset)?;
                    if !self.pending_frag_samples.is_empty() {
                        let _ = self.emit_ready_fragment_samples()?;
                        if !self.events.is_empty() {
                            return Ok(());
                        }
                    }
                }
                _ => {}
            }
        }

        Ok(())
    }

    fn parse_moov(&mut self, data: &[u8]) -> Result<(), CodecError> {
        self.saw_moov = true;
        for (btype, payload) in BoxIter::new(data)? {
            match &btype {
                b"mvhd" => {
                    if let Some(ts) = parse_mvhd_timescale(payload) {
                        self.movie_timescale = ts;
                    }
                }
                b"mvex" => {
                    for (sub_type, sub_data) in BoxIter::new(payload)? {
                        if &sub_type == b"trex"
                            && let Some((track_id, defaults)) = parse_trex(sub_data)
                        {
                            self.trex.insert(track_id, defaults);
                        }
                    }
                }
                b"trak" => {
                    if let Some(meta) = self.parse_trak(payload)? {
                        let desc = meta.descriptor.clone();
                        let tid = meta.track_id;
                        if !meta.progressive_samples.is_empty() {
                            self.progressive_queue.extend(meta.progressive_samples.iter().cloned());
                        }
                        self.track_meta.insert(tid, meta);
                        self.tracks.retain(|t| t.track_key() != (self.source_id, tid));
                        self.tracks.push(desc.clone());
                        self.events.push_back(DemuxEvent::TrackDiscovered(desc));
                    }
                }
                _ => {}
            }
        }

        // Sort interleaved progressive MP4 samples by file offset for sequential streaming.
        if self.progressive_queue.len() > 1 {
            let mut sorted: Vec<ProgressiveSample> = self.progressive_queue.drain(..).collect();
            sorted.sort_by_key(|s| (s.file_offset, s.dts));
            self.progressive_queue.extend(sorted);
        }

        // If `moov` was fetched at tail of a progressive MP4, ask for the first sample range!
        if self.saw_mdat_before_moov
            && let Some(first) = self.progressive_queue.front()
        {
            self.events.push_back(DemuxEvent::SeekRangeRequired {
                source_id: self.source_id,
                offset: first.file_offset,
                len: None,
            });
        }

        Ok(())
    }

    fn parse_trak(&self, data: &[u8]) -> Result<Option<TrackMeta>, CodecError> {
        let mut track_id = 0u32;
        let mut tkhd_size = [0u32; 2];
        let mut edit_media_offset = 0i64;
        let mut mdia_slice: Option<&[u8]> = None;

        for (btype, payload) in BoxIter::new(data)? {
            match &btype {
                b"tkhd" => {
                    if let Some((id, w, h)) = parse_tkhd(payload) {
                        track_id = id;
                        tkhd_size = [w, h];
                    }
                }
                b"edts" => {
                    for (st, sd) in BoxIter::new(payload)? {
                        if &st == b"elst"
                            && let Some(offset) = parse_elst_media_offset(sd)
                        {
                            edit_media_offset = offset;
                        }
                    }
                }
                b"mdia" => mdia_slice = Some(payload),
                _ => {}
            }
        }

        let Some(mdia) = mdia_slice else {
            return Ok(None);
        };
        if track_id == 0 {
            return Ok(None);
        }

        let mut timescale = 90_000u32;
        let mut duration_ticks: Option<u64> = None;
        let mut handler: Option<[u8; 4]> = None;
        let mut minf_slice: Option<&[u8]> = None;

        for (btype, payload) in BoxIter::new(mdia)? {
            match &btype {
                b"mdhd" => {
                    if let Some((ts, dur)) = parse_mdhd(payload) {
                        timescale = ts.max(1);
                        if dur > 0 {
                            duration_ticks = Some(dur);
                        }
                    }
                }
                b"hdlr" if payload.len() >= 12 => {
                    handler = Some([payload[8], payload[9], payload[10], payload[11]]);
                }
                b"minf" => minf_slice = Some(payload),
                _ => {}
            }
        }

        let Some(minf) = minf_slice else {
            return Ok(None);
        };
        let mut stbl_slice: Option<&[u8]> = None;
        for (btype, payload) in BoxIter::new(minf)? {
            if &btype == b"stbl" {
                stbl_slice = Some(payload);
            }
        }
        let Some(stbl) = stbl_slice else {
            return Ok(None);
        };

        let mut stsd_slice: Option<&[u8]> = None;
        let mut stts_slice: Option<&[u8]> = None;
        let mut ctts_slice: Option<&[u8]> = None;
        let mut stsc_slice: Option<&[u8]> = None;
        let mut stsz_slice: Option<&[u8]> = None;
        let mut stco_slice: Option<&[u8]> = None;
        let mut co64_slice: Option<&[u8]> = None;
        let mut stss_slice: Option<&[u8]> = None;

        for (btype, payload) in BoxIter::new(stbl)? {
            match &btype {
                b"stsd" => stsd_slice = Some(payload),
                b"stts" => stts_slice = Some(payload),
                b"ctts" => ctts_slice = Some(payload),
                b"stsc" => stsc_slice = Some(payload),
                b"stsz" => stsz_slice = Some(payload),
                b"stco" => stco_slice = Some(payload),
                b"co64" => co64_slice = Some(payload),
                b"stss" => stss_slice = Some(payload),
                _ => {}
            }
        }

        let Some(stsd) = stsd_slice else {
            return Ok(None);
        };

        let duration = duration_ticks
            .and_then(|d| i64::try_from(d).ok())
            .and_then(|d| MediaTime::new(d, timescale).ok());

        let is_video = handler == Some(*b"vide");
        let is_audio = handler == Some(*b"soun");
        if !is_video && !is_audio {
            return Ok(None);
        }

        let config_gen = self
            .track_meta
            .get(&track_id)
            .map_or(1, |m| m.track_config_gen.saturating_add(1));

        let Some(mut descriptor) = parse_stsd(
            stsd,
            self.source_id,
            track_id,
            config_gen,
            timescale,
            duration,
            tkhd_size,
            edit_media_offset,
            is_video,
        )?
        else {
            return Ok(None);
        };

        let progressive_samples = build_progressive_samples(
            track_id,
            edit_media_offset,
            stts_slice,
            ctts_slice,
            stsc_slice,
            stsz_slice,
            stco_slice,
            co64_slice,
            stss_slice,
        )?;
        if let TrackDescriptor::Video(ref mut v) = descriptor
            && ctts_slice.is_some()
        {
            v.has_b_frames = true;
        }

        Ok(Some(TrackMeta {
            track_id,
            timescale,
            track_config_gen: config_gen,
            is_video,
            edit_media_offset,
            descriptor,
            progressive_samples,
        }))
    }

    fn parse_sidx(&mut self, data: &[u8], sidx_end_offset: u64) -> Result<(), CodecError> {
        if data.len() < 12 {
            return Err(CodecError::DemuxFailed("sidx box too short".into()));
        }
        let version = data[0];
        let timescale = read_be_u32(data, 8).max(1);
        let (mut cur_pts, first_offset, mut pos) = if version == 0 {
            if data.len() < 24 {
                return Err(CodecError::DemuxFailed("sidx v0 truncated".into()));
            }
            (
                i64::from(read_be_u32(data, 12)),
                u64::from(read_be_u32(data, 16)),
                20usize,
            )
        } else {
            if data.len() < 32 {
                return Err(CodecError::DemuxFailed("sidx v1 truncated".into()));
            }
            (
                read_be_u64(data, 12) as i64,
                read_be_u64(data, 20),
                28usize,
            )
        };

        if pos + 4 > data.len() {
            return Err(CodecError::DemuxFailed("sidx missing reference count".into()));
        }
        let ref_count = read_be_u16(data, pos + 2) as usize;
        pos += 4;

        let mut byte_offset = sidx_end_offset.saturating_add(first_offset);
        self.sidx_entries.clear();
        for _ in 0..ref_count {
            if pos + 12 > data.len() {
                return Err(CodecError::DemuxFailed("sidx entry truncated".into()));
            }
            let w0 = read_be_u32(data, pos);
            let subseg_dur = read_be_u32(data, pos + 4);
            pos += 12;

            let ref_type = (w0 >> 31) & 1;
            let ref_size = u64::from(w0 & 0x7fff_ffff);
            if ref_type == 0 {
                self.sidx_entries.push(SidxEntry {
                    byte_offset,
                    byte_size: ref_size,
                    start_pts: cur_pts,
                    timescale,
                });
            }
            byte_offset = byte_offset.saturating_add(ref_size);
            cur_pts = cur_pts.saturating_add(i64::from(subseg_dur));
        }
        Ok(())
    }

    fn parse_moof(&mut self, data: &[u8], moof_file_offset: u64) -> Result<(), CodecError> {
        let mut samples = Vec::new();
        for (btype, payload) in BoxIter::new(data)? {
            if &btype == b"traf" {
                self.parse_traf(payload, moof_file_offset, &mut samples)?;
            }
        }
        // Sort fragment samples by file offset for clean streaming slices across multi-traf moofs.
        samples.sort_by_key(|s| (s.file_offset, s.dts));
        self.pending_frag_samples.extend(samples);
        Ok(())
    }

    fn parse_traf(
        &mut self,
        data: &[u8],
        moof_file_offset: u64,
        out_samples: &mut Vec<PendingFragmentSample>,
    ) -> Result<(), CodecError> {
        let mut track_id = 0u32;
        let mut base_data_offset: Option<u64> = None;
        let mut default_base_is_moof = false;
        let mut def_dur: Option<u32> = None;
        let mut def_size: Option<u32> = None;
        let mut def_flags: Option<u32> = None;
        let mut base_decode_time: i64 = 0;
        let mut truns: Vec<&[u8]> = Vec::new();

        for (btype, payload) in BoxIter::new(data)? {
            match &btype {
                b"tfhd" => {
                    if payload.len() < 8 {
                        return Err(CodecError::DemuxFailed("tfhd truncated".into()));
                    }
                    let flags = read_be_u24(payload, 1);
                    track_id = read_be_u32(payload, 4);
                    let mut p = 8usize;
                    if (flags & 0x000001) != 0 {
                        if p + 8 > payload.len() {
                            return Err(CodecError::DemuxFailed("tfhd base_data_offset".into()));
                        }
                        base_data_offset = Some(read_be_u64(payload, p));
                        p += 8;
                    }
                    if (flags & 0x000002) != 0 {
                        p += 4; // sample_description_index
                    }
                    if (flags & 0x000008) != 0 {
                        if p + 4 > payload.len() {
                            return Err(CodecError::DemuxFailed("tfhd def_dur".into()));
                        }
                        def_dur = Some(read_be_u32(payload, p));
                        p += 4;
                    }
                    if (flags & 0x000010) != 0 {
                        if p + 4 > payload.len() {
                            return Err(CodecError::DemuxFailed("tfhd def_size".into()));
                        }
                        def_size = Some(read_be_u32(payload, p));
                        p += 4;
                    }
                    if (flags & 0x000020) != 0 {
                        if p + 4 > payload.len() {
                            return Err(CodecError::DemuxFailed("tfhd def_flags".into()));
                        }
                        def_flags = Some(read_be_u32(payload, p));
                    }
                    default_base_is_moof = (flags & 0x020000) != 0;
                }
                b"tfdt" => {
                    if payload.len() < 8 {
                        return Err(CodecError::DemuxFailed("tfdt truncated".into()));
                    }
                    let version = payload[0];
                    if version == 0 {
                        base_decode_time = i64::from(read_be_u32(payload, 4));
                    } else {
                        if payload.len() < 12 {
                            return Err(CodecError::DemuxFailed("tfdt v1 truncated".into()));
                        }
                        base_decode_time = read_be_u64(payload, 4) as i64;
                    }
                }
                b"trun" => truns.push(payload),
                _ => {}
            }
        }

        if track_id == 0 {
            return Ok(());
        }
        let trex = self.trex.get(&track_id);
        let default_duration = def_dur
            .or_else(|| trex.map(|t| t.default_sample_duration))
            .unwrap_or(0);
        let default_size = def_size
            .or_else(|| trex.map(|t| t.default_sample_size))
            .unwrap_or(0);
        let default_flags = def_flags
            .or_else(|| trex.map(|t| t.default_sample_flags))
            .unwrap_or(0);
        let (is_video, edit_offset) = self
            .track_meta
            .get(&track_id)
            .map(|m| (m.is_video, m.edit_media_offset))
            .unwrap_or((true, 0));

        let anchor_offset = if let Some(bdo) = base_data_offset {
            bdo
        } else {
            let _ = default_base_is_moof;
            moof_file_offset
        };

        let mut cur_dts = base_decode_time;
        let mut implicit_offset = anchor_offset;
        let mut saw_nonzero_cto = false;

        for trun in truns {
            if trun.len() < 8 {
                return Err(CodecError::DemuxFailed("trun truncated".into()));
            }
            let version = trun[0];
            let flags = read_be_u24(trun, 1);
            let sample_count = read_be_u32(trun, 4) as usize;
            let mut p = 8usize;

            let mut cur_offset = if (flags & 0x000001) != 0 {
                if p + 4 > trun.len() {
                    return Err(CodecError::DemuxFailed("trun data_offset".into()));
                }
                let rel = read_be_i32(trun, p);
                p += 4;
                let signed = (anchor_offset as i128) + i128::from(rel);
                if signed < 0 {
                    return Err(CodecError::DemuxFailed(
                        "trun negative absolute data_offset".into(),
                    ));
                }
                signed as u64
            } else {
                implicit_offset
            };

            let first_sample_flags = if (flags & 0x000004) != 0 {
                if p + 4 > trun.len() {
                    return Err(CodecError::DemuxFailed("trun first_sample_flags".into()));
                }
                let f = read_be_u32(trun, p);
                p += 4;
                Some(f)
            } else {
                None
            };

            let has_dur = (flags & 0x000100) != 0;
            let has_size = (flags & 0x000200) != 0;
            let has_flags = (flags & 0x000400) != 0;
            let has_cto = (flags & 0x000800) != 0;

            for i in 0..sample_count {
                let dur = if has_dur {
                    if p + 4 > trun.len() {
                        return Err(CodecError::DemuxFailed("trun sample duration".into()));
                    }
                    let v = read_be_u32(trun, p);
                    p += 4;
                    v
                } else {
                    default_duration
                };
                let size = if has_size {
                    if p + 4 > trun.len() {
                        return Err(CodecError::DemuxFailed("trun sample size".into()));
                    }
                    let v = read_be_u32(trun, p);
                    p += 4;
                    v
                } else {
                    default_size
                };
                let sflags = if has_flags {
                    if p + 4 > trun.len() {
                        return Err(CodecError::DemuxFailed("trun sample flags".into()));
                    }
                    let v = read_be_u32(trun, p);
                    p += 4;
                    v
                } else if i == 0 {
                    first_sample_flags.unwrap_or(default_flags)
                } else {
                    default_flags
                };
                let cto: i64 = if has_cto {
                    if p + 4 > trun.len() {
                        return Err(CodecError::DemuxFailed("trun composition offset".into()));
                    }
                    let v = if version == 0 {
                        i64::from(read_be_u32(trun, p))
                    } else {
                        // trun v1 explicitly uses signed i32 composition time offsets!
                        i64::from(read_be_i32(trun, p))
                    };
                    p += 4;
                    if v != 0 {
                        saw_nonzero_cto = true;
                    }
                    v
                } else {
                    0
                };

                let is_non_sync = (sflags & 0x0001_0000) != 0;
                let depends_on = (sflags >> 24) & 0x03;
                let is_keyframe = if is_video {
                    !is_non_sync || depends_on == 2
                } else {
                    true
                };

                let pts = cur_dts.saturating_add(cto).saturating_sub(edit_offset);
                let dts = cur_dts.saturating_sub(edit_offset);

                out_samples.push(PendingFragmentSample {
                    track_id,
                    file_offset: cur_offset,
                    size,
                    dts,
                    pts,
                    duration: dur,
                    is_keyframe,
                });

                cur_offset = cur_offset.saturating_add(u64::from(size));
                cur_dts = cur_dts.saturating_add(i64::from(dur));
            }
            implicit_offset = cur_offset;
        }

        if saw_nonzero_cto
            && let Some(meta) = self.track_meta.get_mut(&track_id)
            && let TrackDescriptor::Video(ref mut v) = meta.descriptor
        {
            v.has_b_frames = true;
        }
        Ok(())
    }
}

impl Demuxer for IsobmffDemuxer {
    fn push_bytes(&mut self, bytes: &[u8]) -> Result<DemuxInputOutcome, CodecError> {
        if bytes.is_empty() {
            return Ok(DemuxInputOutcome::Consumed { bytes: 0 });
        }
        let avail_space = self.max_buffer_bytes.saturating_sub(self.buf.len());
        if avail_space == 0 {
            return Ok(DemuxInputOutcome::Backpressure);
        }
        let take = bytes.len().min(avail_space);
        self.buf.extend_from_slice(&bytes[..take]);
        if take == bytes.len() {
            Ok(DemuxInputOutcome::Consumed { bytes: take })
        } else {
            Ok(DemuxInputOutcome::Partial { bytes: take })
        }
    }

    fn signal_eof(&mut self) {
        self.eof = true;
    }

    fn poll_event(&mut self) -> Result<Option<DemuxEvent>, CodecError> {
        if let Some(ev) = self.events.pop_front() {
            return Ok(Some(ev));
        }
        self.parse_step()?;
        if let Some(ev) = self.events.pop_front() {
            return Ok(Some(ev));
        }
        if self.eof {
            if !self.pending_frag_samples.is_empty() {
                return Err(CodecError::DemuxFailed(
                    "truncated fMP4 fragment mdat before all trun samples arrived".into(),
                ));
            }
            if !self.eof_emitted {
                self.eof_emitted = true;
                return Ok(Some(DemuxEvent::EndOfStream));
            }
            return Ok(None);
        }
        Ok(Some(DemuxEvent::NeedMoreData))
    }

    fn seek_hint(
        &mut self,
        target: MediaTime,
        _mode: SeekMode,
    ) -> Result<Option<(u64, Option<u64>)>, CodecError> {
        target.validate()?;
        if !self.sidx_entries.is_empty() {
            let mut chosen: Option<&SidxEntry> = None;
            for entry in &self.sidx_entries {
                let entry_time = MediaTime::new(entry.start_pts, entry.timescale)?;
                if entry_time.checked_cmp(target)? != std::cmp::Ordering::Greater {
                    chosen = Some(entry);
                } else {
                    break;
                }
            }
            let entry = chosen.unwrap_or(&self.sidx_entries[0]);
            return Ok(Some((entry.byte_offset, Some(entry.byte_size))));
        }

        // Progressive MP4 seek: find the latest sync sample <= target across tracks.
        let mut best_offset: Option<u64> = None;
        for meta in self.track_meta.values() {
            if meta.progressive_samples.is_empty() {
                continue;
            }
            let mut candidate: Option<&ProgressiveSample> = None;
            for s in &meta.progressive_samples {
                let s_pts = MediaTime::new(s.pts, meta.timescale)?;
                if s.is_keyframe && s_pts.checked_cmp(target)? != std::cmp::Ordering::Greater {
                    candidate = Some(s);
                }
            }
            if let Some(c) = candidate.or_else(|| meta.progressive_samples.first()) {
                best_offset = Some(match best_offset {
                    Some(prev) => prev.min(c.file_offset),
                    None => c.file_offset,
                });
            }
        }
        Ok(best_offset.map(|off| (off, None)))
    }

    fn reset(&mut self, new_stream_epoch: u64) {
        self.stream_epoch = new_stream_epoch;
        self.buf.clear();
        self.pending_frag_samples.clear();
        self.events.clear();
        self.eof = false;
        self.eof_emitted = false;
        self.skip_bytes_remaining = 0;
        self.active_mdat_end = None;
        self.events
            .push_back(DemuxEvent::Discontinuity { stream_epoch: new_stream_epoch });
    }

    fn tracks(&self) -> &[TrackDescriptor] {
        &self.tracks
    }

    fn buffered_bytes(&self) -> usize {
        self.buf.len()
    }
}

// ============================================================================
// Pure-Rust Safe Binary Box Parsing Helpers
// ============================================================================

struct BoxIter<'a> {
    data: &'a [u8],
    pos: usize,
}

impl<'a> BoxIter<'a> {
    fn new(data: &'a [u8]) -> Result<Self, CodecError> {
        Ok(Self { data, pos: 0 })
    }
}

impl<'a> Iterator for BoxIter<'a> {
    type Item = ([u8; 4], &'a [u8]);

    fn next(&mut self) -> Option<Self::Item> {
        if self.pos + 8 > self.data.len() {
            return None;
        }
        let slice = &self.data[self.pos..];
        let size32 = u64::from(read_be_u32(slice, 0));
        let btype = [slice[4], slice[5], slice[6], slice[7]];
        let (box_size, header_len) = if size32 == 1 {
            if slice.len() < 16 {
                self.pos = self.data.len();
                return None;
            }
            (read_be_u64(slice, 8), 16usize)
        } else if size32 == 0 {
            (slice.len() as u64, 8usize)
        } else {
            (size32, 8usize)
        };
        if box_size < header_len as u64 || (box_size as usize) > slice.len() {
            self.pos = self.data.len();
            return None;
        }
        let end = self.pos + box_size as usize;
        let payload = &self.data[self.pos + header_len..end];
        self.pos = end;
        Some((btype, payload))
    }
}

fn parse_box_header(buf: &[u8], eof: bool) -> Result<Option<(u64, usize, [u8; 4])>, CodecError> {
    if buf.len() < 8 {
        return Ok(None);
    }
    let size32 = u64::from(read_be_u32(buf, 0));
    let btype = [buf[4], buf[5], buf[6], buf[7]];
    if size32 == 1 {
        if buf.len() < 16 {
            if eof {
                return Err(CodecError::DemuxFailed(
                    "truncated 64-bit ISO-BMFF box header at EOF".into(),
                ));
            }
            return Ok(None);
        }
        let size64 = read_be_u64(buf, 8);
        if size64 < 16 {
            return Err(CodecError::DemuxFailed("invalid 64-bit box size < 16".into()));
        }
        Ok(Some((size64, 16, btype)))
    } else if size32 == 0 {
        Ok(Some((0, 8, btype)))
    } else if size32 < 8 {
        Err(CodecError::DemuxFailed(format!(
            "invalid ISO-BMFF box size {size32} < 8"
        )))
    } else {
        Ok(Some((size32, 8, btype)))
    }
}

fn parse_mvhd_timescale(data: &[u8]) -> Option<u32> {
    if data.len() < 16 {
        return None;
    }
    let version = data[0];
    let ts = if version == 0 {
        read_be_u32(data, 12)
    } else if data.len() >= 24 {
        read_be_u32(data, 20)
    } else {
        return None;
    };
    (ts > 0).then_some(ts)
}

fn parse_tkhd(data: &[u8]) -> Option<(u32, u32, u32)> {
    if data.len() < 84 {
        return None;
    }
    let version = data[0];
    let (track_id, size_off) = if version == 0 {
        (read_be_u32(data, 12), 76usize)
    } else if data.len() >= 96 {
        (read_be_u32(data, 20), 88usize)
    } else {
        return None;
    };
    let w = read_be_u32(data, size_off) >> 16;
    let h = read_be_u32(data, size_off + 4) >> 16;
    Some((track_id, w, h))
}

fn parse_elst_media_offset(data: &[u8]) -> Option<i64> {
    if data.len() < 8 {
        return None;
    }
    let version = data[0];
    let count = read_be_u32(data, 4) as usize;
    if count == 0 {
        return None;
    }
    let mut pos = 8usize;
    for _ in 0..count {
        let media_time = if version == 0 {
            if pos + 12 > data.len() {
                return None;
            }
            let mt = i64::from(read_be_i32(data, pos + 4));
            pos += 12;
            mt
        } else {
            if pos + 20 > data.len() {
                return None;
            }
            let mt = read_be_u64(data, pos + 8) as i64;
            pos += 20;
            mt
        };
        if media_time >= 0 {
            return Some(media_time);
        }
    }
    None
}

fn parse_mdhd(data: &[u8]) -> Option<(u32, u64)> {
    if data.len() < 20 {
        return None;
    }
    let version = data[0];
    if version == 0 {
        Some((read_be_u32(data, 12), u64::from(read_be_u32(data, 16))))
    } else if data.len() >= 32 {
        Some((read_be_u32(data, 20), read_be_u64(data, 24)))
    } else {
        None
    }
}

fn parse_trex(data: &[u8]) -> Option<(u32, TrexDefaults)> {
    if data.len() < 24 {
        return None;
    }
    let track_id = read_be_u32(data, 4);
    Some((
        track_id,
        TrexDefaults {
            default_sample_duration: read_be_u32(data, 12),
            default_sample_size: read_be_u32(data, 16),
            default_sample_flags: read_be_u32(data, 20),
        },
    ))
}

#[allow(clippy::too_many_arguments)]
fn parse_stsd(
    data: &[u8],
    source_id: u32,
    track_id: u32,
    track_config_gen: u64,
    timescale: u32,
    duration: Option<MediaTime>,
    tkhd_size: [u32; 2],
    edit_media_offset: i64,
    is_video: bool,
) -> Result<Option<TrackDescriptor>, CodecError> {
    if data.len() < 8 {
        return Ok(None);
    }
    let entries_slice = &data[8..];
    let Some((fourcc, entry)) = BoxIter::new(entries_slice)?.next() else {
        return Ok(None);
    };

    if is_video {
        if entry.len() < 78 {
            return Err(CodecError::DemuxFailed("video stsd sample entry truncated".into()));
        }
        let coded_w = u32::from(read_be_u16(entry, 24));
        let coded_h = u32::from(read_be_u16(entry, 26));
        let display_w = if tkhd_size[0] > 0 { tkhd_size[0] } else { coded_w };
        let display_h = if tkhd_size[1] > 0 { tkhd_size[1] } else { coded_h };
        let child_boxes = &entry[78..];

        let (codec, mut framing, mut config_bytes) = match &fourcc {
            b"avc1" | b"avc3" => (
                VideoCodec::H264,
                VideoFraming::LengthPrefixedAvcc { length_size: 4 },
                Vec::new(),
            ),
            b"hvc1" | b"hev1" => (
                VideoCodec::Hevc,
                VideoFraming::LengthPrefixedHvcc { length_size: 4 },
                Vec::new(),
            ),
            b"av01" => (VideoCodec::Av1, VideoFraming::RawUnit, Vec::new()),
            b"vp09" => (VideoCodec::Vp9, VideoFraming::RawUnit, Vec::new()),
            _ => return Ok(None),
        };

        for (cb, cp) in BoxIter::new(child_boxes)? {
            match (&codec, &cb) {
                (VideoCodec::H264, b"avcC") => {
                    if cp.len() >= 5 {
                        let ls = (cp[4] & 0x03) + 1;
                        framing = VideoFraming::LengthPrefixedAvcc { length_size: ls };
                    }
                    config_bytes = cp.to_vec();
                }
                (VideoCodec::Hevc, b"hvcC") => {
                    if cp.len() >= 22 {
                        let ls = (cp[21] & 0x03) + 1;
                        framing = VideoFraming::LengthPrefixedHvcc { length_size: ls };
                    }
                    config_bytes = cp.to_vec();
                }
                (VideoCodec::Av1, b"av1C") | (VideoCodec::Vp9, b"vpcC") => {
                    config_bytes = cp.to_vec();
                }
                _ => {}
            }
        }

        return Ok(Some(TrackDescriptor::Video(VideoTrackConfig {
            source_id,
            track_id,
            track_config_gen,
            codec,
            coded_size: [coded_w, coded_h],
            display_size: [display_w, display_h],
            timescale,
            duration,
            framing,
            codec_config: Arc::from(config_bytes),
            color: VideoColorInfo::bt709_limited(),
            has_b_frames: false,
        })));
    }

    // Audio sample entry
    if entry.len() < 28 {
        return Err(CodecError::DemuxFailed("audio stsd sample entry truncated".into()));
    }
    let mut channels = read_be_u16(entry, 16).max(1);
    let mut sample_rate = (read_be_u32(entry, 24) >> 16).max(1);
    let child_boxes = &entry[28..];
    let mut priming_frames = u32::try_from(edit_media_offset.max(0)).unwrap_or(0);

    let (codec, mut config_bytes) = match &fourcc {
        b"mp4a" => (AudioCodec::AacLc, Vec::new()),
        b"Opus" => (AudioCodec::Opus, Vec::new()),
        b"fLaC" => (AudioCodec::Flac, Vec::new()),
        _ => return Ok(None),
    };

    for (cb, cp) in BoxIter::new(child_boxes)? {
        match (&codec, &cb) {
            (AudioCodec::AacLc, b"esds") => {
                if let Some(asc) = parse_esds_audio_specific_config(cp) {
                    if let Some((sr, ch)) = parse_audio_specific_config(&asc) {
                        sample_rate = sr;
                        channels = ch;
                    }
                    config_bytes = asc;
                }
            }
            (AudioCodec::Opus, b"dOps") => {
                if cp.len() >= 10 {
                    channels = u16::from(cp[1]).max(1);
                    priming_frames = u32::from(read_be_u16(cp, 2));
                    sample_rate = 48_000;
                }
                config_bytes = cp.to_vec();
            }
            (AudioCodec::Flac, b"dfLa") => {
                // FullBox (4 bytes) + metadata block header (4 bytes) + 34-byte STREAMINFO
                if cp.len() >= 26 {
                    let si = &cp[8..];
                    let sr = (u32::from(si[10]) << 12)
                        | (u32::from(si[11]) << 4)
                        | (u32::from(si[12]) >> 4);
                    let ch = (((si[12] >> 1) & 0x07) + 1) as u16;
                    if sr > 0 {
                        sample_rate = sr;
                    }
                    channels = ch.max(1);
                }
                config_bytes = cp.to_vec();
            }
            _ => {}
        }
    }

    Ok(Some(TrackDescriptor::Audio(AudioTrackConfig {
        source_id,
        track_id,
        track_config_gen,
        codec,
        sample_rate,
        channels,
        timescale,
        duration,
        codec_config: Arc::from(config_bytes),
        priming_frames,
    })))
}

/// Extracts the ISO 14496-3 `AudioSpecificConfig` (tag `0x05`) from an ISO-BMFF `esds` box.
pub fn parse_esds_audio_specific_config(esds: &[u8]) -> Option<Vec<u8>> {
    if esds.len() < 8 {
        return None;
    }
    let mut pos = 4usize; // skip FullBox version + flags
    while pos < esds.len() {
        let tag = esds[pos];
        pos += 1;
        let len = read_mp4_descr_len(esds, &mut pos)?;
        if pos + len > esds.len() {
            return None;
        }
        match tag {
            0x03 => {
                // ES_DescrTag: 2-byte ES_ID + 1-byte flags (+ optional fields)
                if len < 3 {
                    return None;
                }
                let flags = esds[pos + 2];
                pos += 3;
                if (flags & 0x80) != 0 {
                    pos = pos.checked_add(2)?;
                }
                if (flags & 0x40) != 0 {
                    let url_len = *esds.get(pos)? as usize;
                    pos = pos.checked_add(1 + url_len)?;
                }
                if (flags & 0x20) != 0 {
                    pos = pos.checked_add(2)?;
                }
            }
            0x04 => {
                // DecoderConfigDescrTag: 13-byte fixed header followed by nested DecSpecificInfoTag
                if len < 13 {
                    return None;
                }
                pos += 13;
            }
            0x05 => {
                return Some(esds[pos..pos + len].to_vec());
            }
            _ => {
                pos += len;
            }
        }
    }
    None
}

fn read_mp4_descr_len(data: &[u8], pos: &mut usize) -> Option<usize> {
    let mut len = 0usize;
    for _ in 0..4 {
        let b = *data.get(*pos)?;
        *pos += 1;
        len = (len << 7) | usize::from(b & 0x7f);
        if (b & 0x80) == 0 {
            return Some(len);
        }
    }
    Some(len)
}

/// Parses `(sample_rate, channels)` from a standard ISO 14496-3 `AudioSpecificConfig` (2+ bytes).
#[must_use]
pub fn parse_audio_specific_config(asc: &[u8]) -> Option<(u32, u16)> {
    const FREQ_TABLE: [u32; 13] = [
        96_000, 88_200, 64_000, 48_000, 44_100, 32_000, 24_000, 22_050, 16_000, 12_000, 11_025,
        8_000, 7_350,
    ];
    if asc.len() < 2 {
        return None;
    }
    let freq_idx = (((asc[0] & 0x07) << 1) | (asc[1] >> 7)) as usize;
    let sample_rate = *FREQ_TABLE.get(freq_idx)?;
    let ch_cfg = (asc[1] >> 3) & 0x0f;
    let channels = match ch_cfg {
        1..=6 => u16::from(ch_cfg),
        7 => 8,
        _ => 2,
    };
    Some((sample_rate, channels))
}

#[allow(clippy::too_many_arguments)]
fn build_progressive_samples(
    track_id: u32,
    edit_offset: i64,
    stts: Option<&[u8]>,
    ctts: Option<&[u8]>,
    stsc: Option<&[u8]>,
    stsz: Option<&[u8]>,
    stco: Option<&[u8]>,
    co64: Option<&[u8]>,
    stss: Option<&[u8]>,
) -> Result<Vec<ProgressiveSample>, CodecError> {
    let (Some(stts), Some(stsc), Some(stsz)) = (stts, stsc, stsz) else {
        return Ok(Vec::new());
    };
    if stsz.len() < 12 {
        return Ok(Vec::new());
    }
    let fixed_size = read_be_u32(stsz, 4);
    let sample_count = read_be_u32(stsz, 8) as usize;
    if sample_count == 0 {
        return Ok(Vec::new());
    }
    if sample_count > 1_000_000 {
        return Err(CodecError::DemuxFailed(
            "progressive MP4 sample_count exceeds safety cap".into(),
        ));
    }

    let mut sizes = Vec::with_capacity(sample_count);
    if fixed_size > 0 {
        sizes.resize(sample_count, fixed_size);
    } else {
        if 12 + sample_count * 4 > stsz.len() {
            return Err(CodecError::DemuxFailed("stsz table truncated".into()));
        }
        for i in 0..sample_count {
            sizes.push(read_be_u32(stsz, 12 + i * 4));
        }
    }

    let mut chunk_offsets = Vec::new();
    if let Some(stco) = stco
        && stco.len() >= 8
    {
        let n = read_be_u32(stco, 4) as usize;
        if 8 + n * 4 <= stco.len() {
            for i in 0..n {
                chunk_offsets.push(u64::from(read_be_u32(stco, 8 + i * 4)));
            }
        }
    } else if let Some(co64) = co64
        && co64.len() >= 8
    {
        let n = read_be_u32(co64, 4) as usize;
        if 8 + n * 8 <= co64.len() {
            for i in 0..n {
                chunk_offsets.push(read_be_u64(co64, 8 + i * 8));
            }
        }
    }
    if chunk_offsets.is_empty() {
        return Ok(Vec::new());
    }

    // Parse stsc: (first_chunk_1based, samples_per_chunk)
    let mut stsc_runs = Vec::new();
    if stsc.len() >= 8 {
        let n = read_be_u32(stsc, 4) as usize;
        for i in 0..n {
            if 8 + (i + 1) * 12 <= stsc.len() {
                stsc_runs.push((
                    read_be_u32(stsc, 8 + i * 12) as usize,
                    read_be_u32(stsc, 8 + i * 12 + 4) as usize,
                ));
            }
        }
    }
    if stsc_runs.is_empty() {
        return Ok(Vec::new());
    }

    let mut sample_offsets = Vec::with_capacity(sample_count);
    let total_chunks = chunk_offsets.len();
    for (run_idx, &(first_chunk, spc)) in stsc_runs.iter().enumerate() {
        let end_chunk = stsc_runs
            .get(run_idx + 1)
            .map_or(total_chunks + 1, |&(next_fc, _)| next_fc);
        for chunk_1 in first_chunk..end_chunk {
            let Some(&base_off) = chunk_offsets.get(chunk_1.saturating_sub(1)) else {
                break;
            };
            let mut off = base_off;
            for _ in 0..spc {
                let sidx = sample_offsets.len();
                if sidx >= sample_count {
                    break;
                }
                sample_offsets.push(off);
                off = off.saturating_add(u64::from(sizes[sidx]));
            }
        }
    }

    // Parse stts -> dts + durations
    let mut durations = Vec::with_capacity(sample_count);
    if stts.len() >= 8 {
        let n = read_be_u32(stts, 4) as usize;
        for i in 0..n {
            if 8 + (i + 1) * 8 <= stts.len() {
                let cnt = read_be_u32(stts, 8 + i * 8) as usize;
                let delta = read_be_u32(stts, 8 + i * 8 + 4);
                for _ in 0..cnt {
                    if durations.len() >= sample_count {
                        break;
                    }
                    durations.push(delta);
                }
            }
        }
    }

    // Parse optional ctts -> composition offsets (v0 unsigned, v1 signed)
    let mut ctos = vec![0i64; sample_count];
    if let Some(ctts) = ctts
        && ctts.len() >= 8
    {
        let version = ctts[0];
        let n = read_be_u32(ctts, 4) as usize;
        let mut cursor = 0usize;
        for i in 0..n {
            if 8 + (i + 1) * 8 <= ctts.len() {
                let cnt = read_be_u32(ctts, 8 + i * 8) as usize;
                let val = if version == 0 {
                    i64::from(read_be_u32(ctts, 8 + i * 8 + 4))
                } else {
                    i64::from(read_be_i32(ctts, 8 + i * 8 + 4))
                };
                for _ in 0..cnt {
                    if cursor >= sample_count {
                        break;
                    }
                    ctos[cursor] = val;
                    cursor += 1;
                }
            }
        }
    }

    // Parse optional stss -> keyframes (1-based indices)
    let mut sync_set = std::collections::HashSet::new();
    let has_stss = if let Some(stss) = stss
        && stss.len() >= 8
    {
        let n = read_be_u32(stss, 4) as usize;
        for i in 0..n {
            if 8 + (i + 1) * 4 <= stss.len() {
                sync_set.insert(read_be_u32(stss, 8 + i * 4) as usize);
            }
        }
        true
    } else {
        false
    };

    let count = sample_offsets.len().min(sizes.len());
    let mut out = Vec::with_capacity(count);
    let mut dts = 0i64;
    for i in 0..count {
        let dur = *durations.get(i).unwrap_or(&0);
        let pts = dts.saturating_add(ctos[i]).saturating_sub(edit_offset);
        let is_keyframe = if has_stss {
            sync_set.contains(&(i + 1))
        } else {
            true
        };
        out.push(ProgressiveSample {
            track_id,
            file_offset: sample_offsets[i],
            size: sizes[i],
            dts: dts.saturating_sub(edit_offset),
            pts,
            duration: dur,
            is_keyframe,
        });
        dts = dts.saturating_add(i64::from(dur));
    }
    Ok(out)
}

fn fourcc_str(b: [u8; 4]) -> String {
    b.iter()
        .map(|&c| if c.is_ascii_graphic() { c as char } else { '?' })
        .collect()
}

fn read_be_u16(b: &[u8], o: usize) -> u16 {
    u16::from_be_bytes([b[o], b[o + 1]])
}

fn read_be_u24(b: &[u8], o: usize) -> u32 {
    (u32::from(b[o]) << 16) | (u32::from(b[o + 1]) << 8) | u32::from(b[o + 2])
}

fn read_be_u32(b: &[u8], o: usize) -> u32 {
    u32::from_be_bytes([b[o], b[o + 1], b[o + 2], b[o + 3]])
}

fn read_be_i32(b: &[u8], o: usize) -> i32 {
    i32::from_be_bytes([b[o], b[o + 1], b[o + 2], b[o + 3]])
}

fn read_be_u64(b: &[u8], o: usize) -> u64 {
    u64::from_be_bytes([
        b[o],
        b[o + 1],
        b[o + 2],
        b[o + 3],
        b[o + 4],
        b[o + 5],
        b[o + 6],
        b[o + 7],
    ])
}
