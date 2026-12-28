//! Pure-Rust streaming FLV & Enhanced FLV (E-RTMP) demuxer (`#![forbid(unsafe_code)]`).
//!
//! Supports:
//! - Classic FLV: H.264 (`CodecID = 7`, `avcC` sequence header + length-prefixed NALU frames with
//!   signed 24-bit composition time offsets), AAC (`SoundFormat = 10`, `AudioSpecificConfig` + raw
//!   frames), MP3 (`SoundFormat = 2`).
//! - Enhanced FLV (`IsExHeader = 1`): HEVC (`hvc1`), AV1 (`av01`), AVC (`avc1`), VP9 (`vp09`),
//!   and Enhanced Audio (`mp4a`, `Opus`, `fLaC`) including `SequenceStart`, `CodedFrames` (with
//!   signed 24-bit CTS), `CodedFramesX` (`pts == dts`), and `SequenceEnd`.

use std::collections::VecDeque;
use std::sync::Arc;

use crate::demux::isobmff::parse_audio_specific_config;
use crate::demux::{DemuxEvent, DemuxInputOutcome, Demuxer};
use crate::media::{
    AudioCodec, AudioTrackConfig, EncodedPacket, TrackDescriptor, VideoCodec, VideoFraming,
    VideoTrackConfig,
};
use crate::{CodecError, MediaTime, SeekMode, VideoColorInfo};

const FLV_TIMESCALE: u32 = 1_000;
const VIDEO_TRACK_ID: u32 = 1;
const AUDIO_TRACK_ID: u32 = 2;
const DEFAULT_FLV_MAX_BUFFER: usize = 16 * 1024 * 1024;
const MAX_FLV_TAG_SIZE: usize = 16 * 1024 * 1024;

/// Bounded streaming FLV / Enhanced FLV demuxer.
pub struct FlvDemuxer {
    source_id: u32,
    stream_epoch: u64,
    max_buffer_bytes: usize,
    buf: Vec<u8>,
    header_parsed: bool,
    eof: bool,
    eof_emitted: bool,
    video_config_gen: u64,
    audio_config_gen: u64,
    tracks: Vec<TrackDescriptor>,
    events: VecDeque<DemuxEvent>,
}

impl FlvDemuxer {
    /// Creates a new [`FlvDemuxer`] tagged with `source_id`.
    #[must_use]
    pub fn new(source_id: u32) -> Self {
        Self::with_max_buffer(source_id, DEFAULT_FLV_MAX_BUFFER)
    }

    /// Creates a demuxer with an explicit maximum internal buffer ceiling.
    #[must_use]
    pub fn with_max_buffer(source_id: u32, max_buffer_bytes: usize) -> Self {
        Self {
            source_id,
            stream_epoch: 1,
            max_buffer_bytes: max_buffer_bytes.max(64 * 1024),
            buf: Vec::new(),
            header_parsed: false,
            eof: false,
            eof_emitted: false,
            video_config_gen: 0,
            audio_config_gen: 0,
            tracks: Vec::new(),
            events: VecDeque::new(),
        }
    }

    fn parse_step(&mut self) -> Result<(), CodecError> {
        if !self.header_parsed {
            if self.buf.len() < 13 {
                if self.eof && !self.buf.is_empty() {
                    return Err(CodecError::DemuxFailed("truncated FLV header at EOF".into()));
                }
                return Ok(());
            }
            if &self.buf[0..3] != b"FLV" {
                return Err(CodecError::DemuxFailed("invalid FLV signature".into()));
            }
            let data_offset = u32::from_be_bytes([
                self.buf[5],
                self.buf[6],
                self.buf[7],
                self.buf[8],
            ]) as usize;
            if !(9..=1024 * 1024).contains(&data_offset) {
                return Err(CodecError::DemuxFailed("invalid FLV data_offset".into()));
            }
            let needed = data_offset + 4; // header + PreviousTagSize0
            if self.buf.len() < needed {
                if self.eof {
                    return Err(CodecError::DemuxFailed("truncated FLV header".into()));
                }
                return Ok(());
            }
            self.buf.drain(..needed);
            self.header_parsed = true;
        }

        while self.buf.len() >= 11 {
            let tag_type = self.buf[0] & 0x1f;
            let data_size = ((self.buf[1] as usize) << 16)
                | ((self.buf[2] as usize) << 8)
                | (self.buf[3] as usize);
            if data_size > MAX_FLV_TAG_SIZE {
                return Err(CodecError::DemuxFailed(format!(
                    "FLV tag size {data_size} exceeds safety cap"
                )));
            }
            let ts_low = ((self.buf[4] as u32) << 16)
                | ((self.buf[5] as u32) << 8)
                | (self.buf[6] as u32);
            let ts_ext = (self.buf[7] as u32) << 24;
            let dts_ms = i64::from(ts_ext | ts_low);

            let total_tag = 11 + data_size + 4; // header + body + PreviousTagSize
            if self.buf.len() < total_tag {
                if self.eof {
                    return Err(CodecError::DemuxFailed("truncated FLV tag at EOF".into()));
                }
                break;
            }
            let body = self.buf[11..11 + data_size].to_vec();
            self.buf.drain(..total_tag);

            match tag_type {
                9 => self.handle_video_tag(dts_ms, &body)?,
                8 => self.handle_audio_tag(dts_ms, &body)?,
                18 => {} // AMF script data
                _ => {}
            }
            if !self.events.is_empty() {
                return Ok(());
            }
        }
        Ok(())
    }

    fn publish_video_track(&mut self, cfg: VideoTrackConfig) {
        self.tracks
            .retain(|t| t.track_key() != (self.source_id, VIDEO_TRACK_ID));
        let desc = TrackDescriptor::Video(cfg);
        self.tracks.push(desc.clone());
        self.events.push_back(DemuxEvent::TrackDiscovered(desc));
    }

    fn publish_audio_track(&mut self, cfg: AudioTrackConfig) {
        self.tracks
            .retain(|t| t.track_key() != (self.source_id, AUDIO_TRACK_ID));
        let desc = TrackDescriptor::Audio(cfg);
        self.tracks.push(desc.clone());
        self.events.push_back(DemuxEvent::TrackDiscovered(desc));
    }

    fn handle_video_tag(&mut self, dts_ms: i64, body: &[u8]) -> Result<(), CodecError> {
        if body.is_empty() {
            return Ok(());
        }
        let first = body[0];
        let is_ex_header = (first & 0x80) != 0;

        if is_ex_header {
            // Enhanced FLV (E-RTMP)
            if body.len() < 5 {
                return Err(CodecError::DemuxFailed(
                    "Enhanced FLV video tag truncated".into(),
                ));
            }
            let frame_type = (first >> 4) & 0x07;
            let packet_type = first & 0x0f;
            let fourcc = [body[1], body[2], body[3], body[4]];
            let (codec, default_framing) = match &fourcc {
                b"hvc1" => (
                    VideoCodec::Hevc,
                    VideoFraming::LengthPrefixedHvcc { length_size: 4 },
                ),
                b"av01" => (VideoCodec::Av1, VideoFraming::RawUnit),
                b"avc1" => (
                    VideoCodec::H264,
                    VideoFraming::LengthPrefixedAvcc { length_size: 4 },
                ),
                b"vp09" => (VideoCodec::Vp9, VideoFraming::RawUnit),
                _ => return Ok(()),
            };
            let rest = &body[5..];
            match packet_type {
                0 => {
                    // SequenceStart
                    self.video_config_gen = self.video_config_gen.saturating_add(1);
                    let framing = match codec {
                        VideoCodec::H264 if rest.len() >= 5 => VideoFraming::LengthPrefixedAvcc {
                            length_size: (rest[4] & 0x03) + 1,
                        },
                        VideoCodec::Hevc if rest.len() >= 22 => VideoFraming::LengthPrefixedHvcc {
                            length_size: (rest[21] & 0x03) + 1,
                        },
                        _ => default_framing,
                    };
                    self.publish_video_track(VideoTrackConfig {
                        source_id: self.source_id,
                        track_id: VIDEO_TRACK_ID,
                        track_config_gen: self.video_config_gen,
                        codec,
                        coded_size: [0, 0],
                        display_size: [0, 0],
                        timescale: FLV_TIMESCALE,
                        duration: None,
                        framing,
                        codec_config: Arc::from(rest),
                        color: VideoColorInfo::bt709_limited(),
                        has_b_frames: false,
                    });
                }
                1 => {
                    // CodedFrames (with signed 24-bit CTS for hvc1/avc1)
                    let (cts_ms, payload) = if matches!(codec, VideoCodec::Hevc | VideoCodec::H264) {
                        if rest.len() < 3 {
                            return Err(CodecError::DemuxFailed(
                                "Enhanced FLV CodedFrames missing CTS".into(),
                            ));
                        }
                        (read_be_i24(rest, 0), &rest[3..])
                    } else {
                        (0, rest)
                    };
                    if payload.is_empty() {
                        return Ok(());
                    }
                    self.events.push_back(DemuxEvent::Packet(EncodedPacket {
                        source_id: self.source_id,
                        track_id: VIDEO_TRACK_ID,
                        stream_epoch: self.stream_epoch,
                        track_config_gen: self.video_config_gen.max(1),
                        dts: MediaTime::new(dts_ms, FLV_TIMESCALE)?,
                        pts: MediaTime::new(dts_ms.saturating_add(cts_ms), FLV_TIMESCALE)?,
                        duration: None,
                        is_keyframe: frame_type == 1,
                        data: Arc::from(payload),
                    }));
                }
                3 => {
                    // CodedFramesX (PTS == DTS, zero CTS bytes)
                    if rest.is_empty() {
                        return Ok(());
                    }
                    self.events.push_back(DemuxEvent::Packet(EncodedPacket {
                        source_id: self.source_id,
                        track_id: VIDEO_TRACK_ID,
                        stream_epoch: self.stream_epoch,
                        track_config_gen: self.video_config_gen.max(1),
                        dts: MediaTime::new(dts_ms, FLV_TIMESCALE)?,
                        pts: MediaTime::new(dts_ms, FLV_TIMESCALE)?,
                        duration: None,
                        is_keyframe: frame_type == 1,
                        data: Arc::from(rest),
                    }));
                }
                _ => {}
            }
            return Ok(());
        }

        // Classic FLV H.264 (CodecID == 7)
        let frame_type = (first >> 4) & 0x0f;
        let codec_id = first & 0x0f;
        if codec_id != 7 {
            return Ok(());
        }
        if body.len() < 5 {
            return Err(CodecError::DemuxFailed("FLV AVC tag truncated".into()));
        }
        let avc_packet_type = body[1];
        let cts_ms = read_be_i24(body, 2);
        let payload = &body[5..];

        match avc_packet_type {
            0 => {
                // AVC sequence header (avcC)
                self.video_config_gen = self.video_config_gen.saturating_add(1);
                let length_size = if payload.len() >= 5 {
                    (payload[4] & 0x03) + 1
                } else {
                    4
                };
                self.publish_video_track(VideoTrackConfig {
                    source_id: self.source_id,
                    track_id: VIDEO_TRACK_ID,
                    track_config_gen: self.video_config_gen,
                    codec: VideoCodec::H264,
                    coded_size: [0, 0],
                    display_size: [0, 0],
                    timescale: FLV_TIMESCALE,
                    duration: None,
                    framing: VideoFraming::LengthPrefixedAvcc { length_size },
                    codec_config: Arc::from(payload),
                    color: VideoColorInfo::bt709_limited(),
                    has_b_frames: false,
                });
            }
            1 => {
                if payload.is_empty() {
                    return Ok(());
                }
                self.events.push_back(DemuxEvent::Packet(EncodedPacket {
                    source_id: self.source_id,
                    track_id: VIDEO_TRACK_ID,
                    stream_epoch: self.stream_epoch,
                    track_config_gen: self.video_config_gen.max(1),
                    dts: MediaTime::new(dts_ms, FLV_TIMESCALE)?,
                    pts: MediaTime::new(dts_ms.saturating_add(cts_ms), FLV_TIMESCALE)?,
                    duration: None,
                    is_keyframe: frame_type == 1,
                    data: Arc::from(payload),
                }));
            }
            _ => {}
        }
        Ok(())
    }

    fn handle_audio_tag(&mut self, dts_ms: i64, body: &[u8]) -> Result<(), CodecError> {
        if body.is_empty() {
            return Ok(());
        }
        let first = body[0];
        let sound_format = (first >> 4) & 0x0f;

        if sound_format == 9 {
            // Enhanced FLV Audio (E-RTMP)
            if body.len() < 5 {
                return Err(CodecError::DemuxFailed(
                    "Enhanced FLV audio tag truncated".into(),
                ));
            }
            let packet_type = first & 0x0f;
            let fourcc = [body[1], body[2], body[3], body[4]];
            let codec = match &fourcc {
                b"mp4a" => AudioCodec::AacLc,
                b"Opus" => AudioCodec::Opus,
                b"fLaC" => AudioCodec::Flac,
                _ => return Ok(()),
            };
            let rest = &body[5..];
            match packet_type {
                0 => {
                    self.audio_config_gen = self.audio_config_gen.saturating_add(1);
                    let (sr, ch) = match codec {
                        AudioCodec::AacLc => parse_audio_specific_config(rest).unwrap_or((48_000, 2)),
                        AudioCodec::Opus => (48_000, 2),
                        AudioCodec::Flac => (48_000, 2),
                        _ => (48_000, 2),
                    };
                    self.publish_audio_track(AudioTrackConfig {
                        source_id: self.source_id,
                        track_id: AUDIO_TRACK_ID,
                        track_config_gen: self.audio_config_gen,
                        codec,
                        sample_rate: sr,
                        channels: ch,
                        timescale: FLV_TIMESCALE,
                        duration: None,
                        codec_config: Arc::from(rest),
                        priming_frames: 0,
                    });
                }
                1 => {
                    if rest.is_empty() {
                        return Ok(());
                    }
                    self.events.push_back(DemuxEvent::Packet(EncodedPacket {
                        source_id: self.source_id,
                        track_id: AUDIO_TRACK_ID,
                        stream_epoch: self.stream_epoch,
                        track_config_gen: self.audio_config_gen.max(1),
                        dts: MediaTime::new(dts_ms, FLV_TIMESCALE)?,
                        pts: MediaTime::new(dts_ms, FLV_TIMESCALE)?,
                        duration: None,
                        is_keyframe: true,
                        data: Arc::from(rest),
                    }));
                }
                _ => {}
            }
            return Ok(());
        }

        match sound_format {
            10 => {
                // Classic AAC
                if body.len() < 2 {
                    return Err(CodecError::DemuxFailed("FLV AAC tag truncated".into()));
                }
                let aac_type = body[1];
                let payload = &body[2..];
                if aac_type == 0 {
                    self.audio_config_gen = self.audio_config_gen.saturating_add(1);
                    let (sr, ch) = parse_audio_specific_config(payload).unwrap_or((48_000, 2));
                    self.publish_audio_track(AudioTrackConfig {
                        source_id: self.source_id,
                        track_id: AUDIO_TRACK_ID,
                        track_config_gen: self.audio_config_gen,
                        codec: AudioCodec::AacLc,
                        sample_rate: sr,
                        channels: ch,
                        timescale: FLV_TIMESCALE,
                        duration: None,
                        codec_config: Arc::from(payload),
                        priming_frames: 0,
                    });
                } else if aac_type == 1 && !payload.is_empty() {
                    self.events.push_back(DemuxEvent::Packet(EncodedPacket {
                        source_id: self.source_id,
                        track_id: AUDIO_TRACK_ID,
                        stream_epoch: self.stream_epoch,
                        track_config_gen: self.audio_config_gen.max(1),
                        dts: MediaTime::new(dts_ms, FLV_TIMESCALE)?,
                        pts: MediaTime::new(dts_ms, FLV_TIMESCALE)?,
                        duration: None,
                        is_keyframe: true,
                        data: Arc::from(payload),
                    }));
                }
            }
            2 => {
                // Classic MP3
                if self.audio_config_gen == 0 {
                    self.audio_config_gen = 1;
                    let sr = match (first >> 2) & 0x03 {
                        0 => 5_512,
                        1 => 11_025,
                        2 => 22_050,
                        _ => 44_100,
                    };
                    let ch = if (first & 1) != 0 { 2 } else { 1 };
                    self.publish_audio_track(AudioTrackConfig {
                        source_id: self.source_id,
                        track_id: AUDIO_TRACK_ID,
                        track_config_gen: self.audio_config_gen,
                        codec: AudioCodec::Mp3,
                        sample_rate: sr,
                        channels: ch,
                        timescale: FLV_TIMESCALE,
                        duration: None,
                        codec_config: Arc::from([]),
                        priming_frames: 0,
                    });
                }
                let payload = &body[1..];
                if !payload.is_empty() {
                    self.events.push_back(DemuxEvent::Packet(EncodedPacket {
                        source_id: self.source_id,
                        track_id: AUDIO_TRACK_ID,
                        stream_epoch: self.stream_epoch,
                        track_config_gen: self.audio_config_gen.max(1),
                        dts: MediaTime::new(dts_ms, FLV_TIMESCALE)?,
                        pts: MediaTime::new(dts_ms, FLV_TIMESCALE)?,
                        duration: None,
                        is_keyframe: true,
                        data: Arc::from(payload),
                    }));
                }
            }
            _ => {}
        }
        Ok(())
    }
}

impl Demuxer for FlvDemuxer {
    fn push_bytes(&mut self, bytes: &[u8]) -> Result<DemuxInputOutcome, CodecError> {
        if bytes.is_empty() {
            return Ok(DemuxInputOutcome::Consumed { bytes: 0 });
        }
        let avail = self.max_buffer_bytes.saturating_sub(self.buf.len());
        if avail == 0 {
            return Ok(DemuxInputOutcome::Backpressure);
        }
        let take = bytes.len().min(avail);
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
        _target: MediaTime,
        _mode: SeekMode,
    ) -> Result<Option<(u64, Option<u64>)>, CodecError> {
        Ok(None)
    }

    fn reset(&mut self, new_stream_epoch: u64) {
        self.stream_epoch = new_stream_epoch;
        self.buf.clear();
        self.events.clear();
        self.eof = false;
        self.eof_emitted = false;
        self.header_parsed = false;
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

fn read_be_i24(b: &[u8], o: usize) -> i64 {
    let raw = ((b[o] as u32) << 16) | ((b[o + 1] as u32) << 8) | (b[o + 2] as u32);
    // Sign-extend 24-bit signed integer.
    if (raw & 0x80_0000) != 0 {
        i64::from((raw | 0xff00_0000) as i32)
    } else {
        i64::from(raw)
    }
}
