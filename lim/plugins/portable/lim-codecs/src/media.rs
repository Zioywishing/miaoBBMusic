//! Media codec descriptors, packets, owned frame-counted PCM blocks, audio clock snapshots, and
//! memory budgets shared by demuxers, hardware decoders, audio sinks, and future optional backends
//! (such as `lim-codecs-ffmpeg`).

use std::sync::Arc;

use crate::{CodecError, MediaTime, VideoColorInfo};

/// Supported video codec identifiers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum VideoCodec {
    /// H.264 / AVC (`avc1`, `avc3`).
    H264,
    /// H.265 / HEVC (`hvc1`, `hev1`).
    Hevc,
    /// Alliance for Open Media AV1 (`av01`).
    Av1,
    /// Google VP9 (`vp09`).
    Vp9,
}

/// Supported audio codec identifiers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum AudioCodec {
    /// AAC-LC / HE-AAC (`mp4a`).
    AacLc,
    /// Opus (`Opus`).
    Opus,
    /// Free Lossless Audio Codec (`fLaC`).
    Flac,
    /// MPEG-1/2 Layer III (`mp3`).
    Mp3,
    /// Uncompressed interleaved 32-bit float PCM.
    PcmF32,
}

/// Bitstream NALU / frame packaging format preserved from the container demuxer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum VideoFraming {
    /// ISO-BMFF AVCC length-prefixed NALUs (usually `length_size == 4`).
    LengthPrefixedAvcc {
        /// Byte width of each NALU length prefix (`1`, `2`, or `4`).
        length_size: u8,
    },
    /// ISO-BMFF HVCC length-prefixed NALUs (usually `length_size == 4`).
    LengthPrefixedHvcc {
        /// Byte width of each NALU length prefix (`1`, `2`, or `4`).
        length_size: u8,
    },
    /// Start-code delimited Annex-B bitstream (`0x000001` / `0x00000001`).
    AnnexB,
    /// Raw AV1 Open Bitstream Units (OBU) or VP9 superframe payload.
    RawUnit,
}

/// Video elementary stream track configuration produced by a demuxer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VideoTrackConfig {
    /// Caller-assigned source stream identifier (isolates dual-track DASH segments that both use
    /// `track_id == 1`).
    pub source_id: u32,
    /// Container track identifier.
    pub track_id: u32,
    /// Monotonic configuration generation incremented on SPS/PPS/extradata changes.
    pub track_config_gen: u64,
    /// Video codec.
    pub codec: VideoCodec,
    /// Encoded dimensions `[width, height]`.
    pub coded_size: [u32; 2],
    /// Display dimensions `[width, height]`.
    pub display_size: [u32; 2],
    /// Track media timescale (ticks per second, `> 0`).
    pub timescale: u32,
    /// Known track duration, if available.
    pub duration: Option<MediaTime>,
    /// Bitstream NALU framing preserved for hardware decoders.
    pub framing: VideoFraming,
    /// Raw codec extradata record (`avcC`, `hvcC`, `av1C`, etc.).
    pub codec_config: Arc<[u8]>,
    /// Colorimetry metadata.
    pub color: VideoColorInfo,
    /// Whether the stream may contain reordered B-frames (`pts != dts`).
    pub has_b_frames: bool,
}

/// Audio elementary stream track configuration produced by a demuxer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AudioTrackConfig {
    /// Caller-assigned source stream identifier.
    pub source_id: u32,
    /// Container track identifier.
    pub track_id: u32,
    /// Monotonic configuration generation.
    pub track_config_gen: u64,
    /// Audio codec.
    pub codec: AudioCodec,
    /// Sample rate in Hz (`> 0`).
    pub sample_rate: u32,
    /// Channel count (`> 0`).
    pub channels: u16,
    /// Track media timescale (`> 0`).
    pub timescale: u32,
    /// Known track duration, if available.
    pub duration: Option<MediaTime>,
    /// Raw codec extradata (`AudioSpecificConfig` from `esds`, `OpusHead`, FLAC `STREAMINFO`, etc.).
    pub codec_config: Arc<[u8]>,
    /// Number of leading encoder priming frames to trim (e.g. AAC-LC 1024/2112 samples).
    pub priming_frames: u32,
}

/// Discovered elementary track descriptor emitted by a [`crate::demux::Demuxer`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TrackDescriptor {
    /// Video track configuration.
    Video(VideoTrackConfig),
    /// Audio track configuration.
    Audio(AudioTrackConfig),
}

impl TrackDescriptor {
    /// Returns `(source_id, track_id)`.
    #[inline]
    pub fn track_key(&self) -> (u32, u32) {
        match self {
            Self::Video(v) => (v.source_id, v.track_id),
            Self::Audio(a) => (a.source_id, a.track_id),
        }
    }
}

/// Compressed elementary stream packet with distinct decode (`dts`) and presentation (`pts`)
/// timestamps for accurate B-frame reordering.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EncodedPacket {
    /// Source stream identifier (prevents collision between split DASH audio/video sources).
    pub source_id: u32,
    /// Container track identifier.
    pub track_id: u32,
    /// Active stream epoch when this packet was demuxed.
    pub stream_epoch: u64,
    /// Track configuration generation matching the codec extradata required to decode this packet.
    pub track_config_gen: u64,
    /// Decode timestamp.
    pub dts: MediaTime,
    /// Presentation timestamp (may differ from `dts` in streams with B-frames).
    pub pts: MediaTime,
    /// Optional packet duration.
    pub duration: Option<MediaTime>,
    /// `true` if this packet is an independent random-access point / keyframe.
    pub is_keyframe: bool,
    /// Zero-copy refcounted compressed bitstream payload.
    pub data: Arc<[u8]>,
}

/// Dual byte-and-duration memory ceiling preventing high-resolution (e.g. 4K RGBA) decode queues
/// from causing OOM spikes.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MemoryBudget {
    /// Maximum total buffered bytes across queued packets or decoded frames.
    pub max_buffered_bytes: usize,
    /// Maximum buffered media duration in seconds.
    pub max_buffered_duration_secs: f64,
}

impl Default for MemoryBudget {
    fn default() -> Self {
        Self {
            // 64 MiB default hard ceiling (fits ~2 4K BGRA frames or generous compressed packets).
            max_buffered_bytes: 64 * 1024 * 1024,
            max_buffered_duration_secs: 4.0,
        }
    }
}

impl MemoryBudget {
    /// Validates budget parameters and checks whether adding `additional_bytes` exceeds the limit.
    pub fn check_bytes(&self, current_bytes: usize, additional_bytes: usize) -> Result<(), CodecError> {
        let total = current_bytes.saturating_add(additional_bytes);
        if total > self.max_buffered_bytes {
            return Err(CodecError::MemoryBudgetExceeded {
                limit_bytes: self.max_buffered_bytes,
                requested_bytes: total,
            });
        }
        Ok(())
    }
}

/// Owned, frame-counted interleaved 32-bit floating-point PCM audio block.
///
/// Explicitly measures audio length in **frames** (`samples.len() == frames * channels`) so mono,
/// stereo, and multi-channel timing never confuses sample count with frame count.
#[derive(Debug, Clone, PartialEq)]
pub struct OwnedPcmBlock {
    /// Presentation timestamp of the first audio frame in this block.
    pub pts: MediaTime,
    /// Sample rate in Hz (`> 0`).
    pub sample_rate: u32,
    /// Interleaved channel count (`> 0`).
    pub channels: u16,
    /// Number of audio frames (`samples.len() / channels`).
    pub frames: usize,
    /// Interleaved 32-bit float samples (`len == frames * channels`).
    pub samples: Arc<[f32]>,
}

impl OwnedPcmBlock {
    /// Constructs a validated [`OwnedPcmBlock`], verifying `pts`, `sample_rate > 0`, `channels > 0`,
    /// and `samples.len() % channels == 0`.
    pub fn new(
        pts: MediaTime,
        sample_rate: u32,
        channels: u16,
        samples: impl Into<Arc<[f32]>>,
    ) -> Result<Self, CodecError> {
        pts.validate()?;
        if sample_rate == 0 {
            return Err(CodecError::InvalidConfig("PCM sample_rate must be > 0"));
        }
        if channels == 0 {
            return Err(CodecError::InvalidConfig("PCM channels must be > 0"));
        }
        let samples: Arc<[f32]> = samples.into();
        let ch = usize::from(channels);
        if !samples.len().is_multiple_of(ch) {
            return Err(CodecError::InvalidConfig(
                "PCM sample buffer length must be a multiple of channels",
            ));
        }
        let frames = samples.len() / ch;
        Ok(Self {
            pts,
            sample_rate,
            channels,
            frames,
            samples,
        })
    }

    /// Exact rational duration of this PCM block (`frames / sample_rate`).
    pub fn duration(&self) -> Result<MediaTime, CodecError> {
        let frames_i64 = i64::try_from(self.frames)
            .map_err(|_| CodecError::InvalidTime("PCM frame count overflows i64"))?;
        MediaTime::new(frames_i64, self.sample_rate)
    }
}

/// Authoritative latency-calibrated audio output clock snapshot reported by a real [`crate::pipeline::AudioSink`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AudioClockSnapshot {
    /// Estimated media timestamp currently hitting the speaker/headphones (accounting for
    /// hardware output latency).
    pub presented_pts: MediaTime,
    /// Hardware/OS output buffer latency in seconds (`>= 0.0`).
    pub output_latency_secs: f64,
    /// Audio frames currently queued ahead of the hardware callback.
    pub buffered_frames: usize,
    /// Cumulative real-time callback underrun count.
    pub underrun_count: u64,
    /// Whether the hardware audio sink is currently actively running.
    pub running: bool,
    /// Active audio playback rate (`1.0` for nominal speed).
    pub playback_rate: f64,
}

/// Honest, non-synthetic runtime capability report for a platform codec backend.
#[derive(Debug, Clone, PartialEq)]
pub struct CodecBackendCapabilities {
    /// Human-readable backend name (e.g. `"apple-videotoolbox-audiounit"`, `"synthetic"`).
    pub backend_name: &'static str,
    /// `true` if backed by real platform hardware decoding (NOT synthetic).
    pub hardware_accelerated: bool,
    /// Supported video codecs on this platform/configuration.
    pub video_codecs: Vec<VideoCodec>,
    /// Supported audio codecs on this platform/configuration.
    pub audio_codecs: Vec<AudioCodec>,
    /// Minimum certified playback rate (e.g. `1.0` when only 1.0× is certified).
    pub min_playback_rate: f64,
    /// Maximum certified playback rate (e.g. `1.0` when only 1.0× is certified).
    pub max_playback_rate: f64,
    /// Whether pitch-preserving time-stretch is certified across the rate range.
    pub pitch_preserving_rate: bool,
    /// Whether real PCM audio tap is available for spectrum analysis.
    pub supports_pcm_tap: bool,
    /// Whether GPU Route B hardware texture import is active.
    pub gpu_blit_owned: bool,
}
