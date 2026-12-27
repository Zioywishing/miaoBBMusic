//! Portable LIM media codecs & playback kernel contract: integer-rational media time,
//! 5-dimension generation propagation, anchored [`PlaybackController`], pure-Rust streaming
//! ISO-BMFF/fMP4/DASH/MP4 and FLV/Enhanced-FLV demuxers, async hardware-decode traits
//! (`VideoDecoder`, `AudioDecoder`, `AudioSink` — compatible with future optional FFmpeg backends),
//! decoupled zero-allocation audio spectrum & RGB parade analysis, and split sync/async contract
//! test suites.
//!
//! All video frames converge into `lim-ui-core`'s single unified renderer via native
//! `skia_safe::Image` (`DrawOp::Image` + `Slot<Option<sk::Image>>`). Zero second native view stack,
//! zero networking, zero horizontal plugin dependencies, and `#![forbid(unsafe_code)]`.

#![forbid(unsafe_code)]

pub mod analysis;
pub mod contract_tests;
mod controller;
pub mod demux;
pub mod media;
pub mod pipeline;
mod synthetic;

use std::cmp::Ordering;
use std::fmt;
use std::sync::Arc;

use lim_ui_core::EngineError;

pub use controller::{
    FrameAcceptOutcome, PlaybackController, publish_frame_to_slot,
    publish_in_place_frame_invalidation,
};
pub use media::{
    AudioClockSnapshot, AudioCodec, AudioTrackConfig, CodecBackendCapabilities, EncodedPacket,
    MemoryBudget, OwnedPcmBlock, TrackDescriptor, VideoCodec, VideoFraming, VideoTrackConfig,
};
pub use pipeline::{
    AudioDecoder, AudioSink, DecoderSubmitOutcome, GpuFrameImporter, MediaBackendFactory,
    MediaPlayerBackend, MediaPlayerConfig, MediaPlayerEvent, MediaPlayerSnapshot, VideoDecoder,
};
pub use synthetic::{SyntheticCinemaConfig, SyntheticCinemaOutput, SyntheticMediaPlayer};

/// Cross-thread host wakeup callback invoked whenever a codec/decoder/audio event becomes ready.
pub type CodecWakeupHook = Arc<dyn Fn() + Send + Sync>;

/// Identifies which of the 5 propagation dimensions rejected a stale frame, packet, or callback.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum GenerationDimension {
    /// Player / bridge session lifetime generation.
    Session,
    /// Media source open / seek stream epoch.
    StreamEpoch,
    /// Dynamic codec configuration / resolution / colorimetry change generation.
    TrackConfig,
    /// Host GPU context loss / recreation generation.
    GpuContext,
    /// Monotonic `lim-ui-core` slot write ticket.
    SlotTicket,
}

/// Five-dimension generation stamp guarding every packet, decoded frame, GPU import, and slot
/// publication across async worker threads and platform bridges.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct GenerationStamp {
    /// Player / session generation.
    pub session_gen: u64,
    /// Active source / seek stream epoch.
    pub stream_epoch: u64,
    /// Active track configuration generation (incremented on SPS/PPS or resolution changes).
    pub track_config_gen: u64,
    /// Active host GPU context generation.
    pub gpu_ctx_gen: u64,
    /// Active monotonic slot write ticket.
    pub slot_ticket: u64,
}

impl GenerationStamp {
    /// Verifies that every dimension in `self` matches `expected`, reporting the exact stale
    /// dimension on mismatch.
    pub fn validate_against(self, expected: Self) -> Result<(), CodecError> {
        if self.session_gen != expected.session_gen {
            return Err(CodecError::StaleGeneration {
                dimension: GenerationDimension::Session,
                expected: expected.session_gen,
                actual: self.session_gen,
            });
        }
        if self.stream_epoch != expected.stream_epoch {
            return Err(CodecError::StaleEpoch {
                expected: expected.stream_epoch,
                actual: self.stream_epoch,
            });
        }
        if self.track_config_gen != expected.track_config_gen {
            return Err(CodecError::StaleGeneration {
                dimension: GenerationDimension::TrackConfig,
                expected: expected.track_config_gen,
                actual: self.track_config_gen,
            });
        }
        if self.gpu_ctx_gen != expected.gpu_ctx_gen {
            return Err(CodecError::StaleGeneration {
                dimension: GenerationDimension::GpuContext,
                expected: expected.gpu_ctx_gen,
                actual: self.gpu_ctx_gen,
            });
        }
        if self.slot_ticket != expected.slot_ticket {
            return Err(CodecError::StaleGeneration {
                dimension: GenerationDimension::SlotTicket,
                expected: expected.slot_ticket,
                actual: self.slot_ticket,
            });
        }
        Ok(())
    }
}

/// Explicit error returned by `lim-codecs` demuxers, decoders, audio sinks, playback controller,
/// and `lim-ui-core` slot publication.
#[derive(Debug, Clone, PartialEq)]
pub enum CodecError {
    /// Invalid configuration parameter (e.g. zero dimensions, invalid sample rate or frame rate).
    InvalidConfig(&'static str),
    /// Invalid media timestamp or duration (e.g. zero timescale, non-finite seconds, overflow).
    InvalidTime(&'static str),
    /// Playback rate is non-finite, non-positive, or outside the backend's supported rate range.
    InvalidRate(f64),
    /// Volume is non-finite or outside `[0.0, 1.0]`.
    InvalidVolume(f32),
    /// Operation attempted after the player, decoder, or output was closed.
    Closed,
    /// Received a frame or callback belonging to an older or mismatched stream/seek epoch.
    StaleEpoch {
        /// Currently active stream epoch.
        expected: u64,
        /// Epoch carried by the rejected item.
        actual: u64,
    },
    /// Received an item failing one of the 5-dimension [`GenerationStamp`] checks.
    StaleGeneration {
        /// Which generation dimension mismatched.
        dimension: GenerationDimension,
        /// Expected live generation.
        expected: u64,
        /// Stale generation carried by the item.
        actual: u64,
    },
    /// A new frame serial was published with a `skia_safe::Image` whose `unique_id()` matched the
    /// slot's previous image, violating Skia's immutable image identity contract.
    UnexpectedImageIdentity,
    /// Container demuxer rejected malformed, truncated, or oversized input.
    DemuxFailed(String),
    /// Video or audio decoder failed to configure or decode media data.
    DecodeFailed(String),
    /// Audio device / output sink failed.
    AudioOutputFailed(String),
    /// Submission or buffering exceeded the configured byte or duration memory ceiling.
    MemoryBudgetExceeded {
        /// Configured ceiling in bytes.
        limit_bytes: usize,
        /// Requested or accumulated bytes.
        requested_bytes: usize,
    },
    /// Downstream queue is full; caller must retain input and retry after draining.
    Backpressure,
    /// Operation, codec, playback rate, or readback is unsupported on this backend.
    Unsupported(&'static str),
    /// Underlying `lim-ui-core` engine error.
    Engine(EngineError),
}

impl fmt::Display for CodecError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidConfig(msg) => write!(f, "invalid codec config: {msg}"),
            Self::InvalidTime(msg) => write!(f, "invalid media time: {msg}"),
            Self::InvalidRate(rate) => write!(f, "invalid or unsupported playback rate: {rate}"),
            Self::InvalidVolume(vol) => write!(f, "invalid volume: {vol} (expected 0.0..=1.0)"),
            Self::Closed => f.write_str("codec player or output is closed"),
            Self::StaleEpoch { expected, actual } => write!(
                f,
                "stale media stream epoch: expected {expected}, got {actual}"
            ),
            Self::StaleGeneration {
                dimension,
                expected,
                actual,
            } => write!(
                f,
                "stale {dimension:?} generation: expected {expected}, got {actual}"
            ),
            Self::UnexpectedImageIdentity => f.write_str(
                "new video frame serial reused previous SkImage unique_id; immutable image identity required",
            ),
            Self::DemuxFailed(msg) => write!(f, "media demux failed: {msg}"),
            Self::DecodeFailed(msg) => write!(f, "media decode failed: {msg}"),
            Self::AudioOutputFailed(msg) => write!(f, "audio output failed: {msg}"),
            Self::MemoryBudgetExceeded {
                limit_bytes,
                requested_bytes,
            } => write!(
                f,
                "codec memory budget exceeded: requested {requested_bytes} bytes > limit {limit_bytes}"
            ),
            Self::Backpressure => f.write_str("codec pipeline backpressure: retry after draining"),
            Self::Unsupported(msg) => write!(f, "unsupported codec operation: {msg}"),
            Self::Engine(err) => write!(f, "engine error: {err}"),
        }
    }
}

impl std::error::Error for CodecError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Engine(err) => Some(err),
            _ => None,
        }
    }
}

impl From<EngineError> for CodecError {
    fn from(err: EngineError) -> Self {
        Self::Engine(err)
    }
}

/// Exact integer-rational media timestamp (`value / timescale` seconds).
///
/// Mirrors `CMTime` / ISO-BMFF / MPEG-TS / WebCodecs rational timing so 24000/1001, 24fps, 60fps,
/// 48kHz, and 90kHz clocks never suffer cumulative floating-point drift.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct MediaTime {
    /// Numerator in ticks of `1 / timescale` seconds.
    pub value: i64,
    /// Denominator (ticks per second); must be `> 0`.
    pub timescale: u32,
}

fn gcd_u64(mut a: u64, mut b: u64) -> u64 {
    while b != 0 {
        let r = a % b;
        a = b;
        b = r;
    }
    a
}

impl MediaTime {
    /// Zero media time (`0 / 1`).
    pub const ZERO: Self = Self {
        value: 0,
        timescale: 1,
    };

    /// Constructs a validated `MediaTime`, rejecting `timescale == 0`.
    pub fn new(value: i64, timescale: u32) -> Result<Self, CodecError> {
        if timescale == 0 {
            return Err(CodecError::InvalidTime("timescale must be > 0"));
        }
        Ok(Self { value, timescale })
    }

    /// Validates that `self.timescale > 0`.
    #[inline]
    pub fn validate(self) -> Result<(), CodecError> {
        if self.timescale == 0 {
            return Err(CodecError::InvalidTime("timescale must be > 0"));
        }
        Ok(())
    }

    /// Converts finite floating-point seconds into a rational `MediaTime` at `timescale`.
    pub fn from_secs_f64(secs: f64, timescale: u32) -> Result<Self, CodecError> {
        if timescale == 0 {
            return Err(CodecError::InvalidTime("timescale must be > 0"));
        }
        if !secs.is_finite() {
            return Err(CodecError::InvalidTime("seconds must be finite"));
        }
        let scaled = (secs * f64::from(timescale)).round();
        if !scaled.is_finite() || scaled < i64::MIN as f64 || scaled >= 9_223_372_036_854_775_808.0
        {
            return Err(CodecError::InvalidTime(
                "seconds * timescale overflows i64",
            ));
        }
        Ok(Self {
            value: scaled as i64,
            timescale,
        })
    }

    /// Converts this `MediaTime` to `f64` seconds.
    pub fn to_secs_f64(self) -> Result<f64, CodecError> {
        self.validate()?;
        Ok(self.value as f64 / f64::from(self.timescale))
    }

    /// Converts this `MediaTime` to whole microseconds (rounded to nearest).
    pub fn to_micros(self) -> Result<i64, CodecError> {
        Ok(self.rescale(1_000_000)?.value)
    }

    /// Rescales this timestamp to `new_timescale` with checked `i128` rounding.
    pub fn rescale(self, new_timescale: u32) -> Result<Self, CodecError> {
        self.validate()?;
        if new_timescale == 0 {
            return Err(CodecError::InvalidTime("new_timescale must be > 0"));
        }
        if self.timescale == new_timescale {
            return Ok(self);
        }
        let num = i128::from(self.value) * i128::from(new_timescale);
        let den = i128::from(self.timescale);
        let half = if num >= 0 { den / 2 } else { -(den / 2) };
        let rounded = (num + half) / den;
        let value = i64::try_from(rounded)
            .map_err(|_| CodecError::InvalidTime("rescaled MediaTime overflows i64"))?;
        Ok(Self {
            value,
            timescale: new_timescale,
        })
    }

    /// Exact rational comparison using `i128` cross-multiplication (zero float precision loss).
    pub fn checked_cmp(self, other: Self) -> Result<Ordering, CodecError> {
        self.validate()?;
        other.validate()?;
        let lhs = i128::from(self.value) * i128::from(other.timescale);
        let rhs = i128::from(other.value) * i128::from(self.timescale);
        Ok(lhs.cmp(&rhs))
    }

    /// Checked rational addition. Preserves exact common timescale via `lcm` when representable in
    /// `u32`, otherwise rescales to `self.timescale`.
    pub fn checked_add(self, rhs: Self) -> Result<Self, CodecError> {
        self.validate()?;
        rhs.validate()?;
        if self.timescale == rhs.timescale {
            let value = self
                .value
                .checked_add(rhs.value)
                .ok_or(CodecError::InvalidTime("MediaTime addition overflow"))?;
            return Ok(Self {
                value,
                timescale: self.timescale,
            });
        }
        let a = u64::from(self.timescale);
        let b = u64::from(rhs.timescale);
        let g = gcd_u64(a, b);
        let lcm = (a / g).saturating_mul(b);
        if let Ok(common) = u32::try_from(lcm) {
            let lhs_scaled = i128::from(self.value) * i128::from(common / self.timescale);
            let rhs_scaled = i128::from(rhs.value) * i128::from(common / rhs.timescale);
            let sum = lhs_scaled
                .checked_add(rhs_scaled)
                .ok_or(CodecError::InvalidTime("MediaTime addition overflow"))?;
            let value = i64::try_from(sum)
                .map_err(|_| CodecError::InvalidTime("MediaTime addition overflow"))?;
            Ok(Self {
                value,
                timescale: common,
            })
        } else {
            let rhs_rescaled = rhs.rescale(self.timescale)?;
            let value = self
                .value
                .checked_add(rhs_rescaled.value)
                .ok_or(CodecError::InvalidTime("MediaTime addition overflow"))?;
            Ok(Self {
                value,
                timescale: self.timescale,
            })
        }
    }

    /// Checked rational subtraction.
    pub fn checked_sub(self, rhs: Self) -> Result<Self, CodecError> {
        rhs.validate()?;
        let neg_val = rhs
            .value
            .checked_neg()
            .ok_or(CodecError::InvalidTime("MediaTime subtraction overflow"))?;
        self.checked_add(Self {
            value: neg_val,
            timescale: rhs.timescale,
        })
    }
}

/// Lifecycle state of a media player.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum PlaybackState {
    /// Initial state before any media source is opened.
    #[default]
    Idle,
    /// Opening or probing media container / codec.
    Opening,
    /// Media is prepared and ready to play.
    Ready,
    /// Actively advancing playback clock and presenting frames.
    Playing,
    /// Playback paused; current frame remains displayed.
    Paused,
    /// Waiting for upstream data or decoder pipeline.
    Buffering,
    /// Seeking to a new target timestamp under a new `stream_epoch`.
    Seeking,
    /// Reached end of stream (EOS).
    Ended,
    /// Unrecoverable playback error occurred.
    Failed,
    /// Player has been explicitly closed; all resources retired.
    Closed,
}

/// Seek precision requested by [`MediaCommand::Seek`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum SeekMode {
    /// Frame-accurate seek: drops decoded frames whose PTS precedes the target before settling.
    #[default]
    Exact,
    /// Fast scrub seek: settles immediately on the first keyframe/frame decoded in the new epoch.
    NearestKeyframe,
}

/// Portable control commands sent to a [`PlaybackController`] and [`VideoOutput`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum MediaCommand {
    /// Start or resume playback.
    Play,
    /// Pause playback.
    Pause,
    /// Seek to `position` with requested precision `mode`, creating a new `stream_epoch`.
    Seek {
        /// Target media timestamp (`>= 0`).
        position: MediaTime,
        /// Exact vs nearest-keyframe seek mode.
        mode: SeekMode,
    },
    /// Set positive playback speed multiplier (must be within backend's supported rate range).
    SetRate(f64),
    /// Set linear audio volume in `[0.0, 1.0]`.
    SetVolume(f32),
    /// Permanently close the player and retire queued/in-flight resources.
    Close,
}

/// Electro-optical transfer function of decoded video frames.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum Transfer {
    /// Standard sRGB transfer curve.
    Srgb,
    /// ITU-R BT.709 / Rec.709 transfer curve.
    #[default]
    Bt709,
    /// Perceptual Quantizer (SMPTE ST 2084 / HDR10).
    Pq,
    /// Hybrid Log-Gamma (ARIB STD-B67).
    Hlg,
    /// Scene-referred linear light.
    Linear,
}

/// Color gamut primaries of decoded video frames.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum ColorPrimaries {
    /// Standard sRGB primaries.
    Srgb,
    /// ITU-R BT.709 primaries.
    #[default]
    Bt709,
    /// ITU-R BT.2020 wide-gamut primaries.
    Bt2020,
    /// Display P3 wide-gamut primaries.
    DisplayP3,
}

/// Luma/chroma quantization range of decoded video frames.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum ColorRange {
    /// Full `[0, 255]` range.
    Full,
    /// Video / studio limited `[16, 235]` range.
    #[default]
    Limited,
}

/// Colorimetry metadata describing how a decoded video frame maps to display color space.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct VideoColorInfo {
    /// Transfer function.
    pub transfer: Transfer,
    /// Color gamut primaries.
    pub primaries: ColorPrimaries,
    /// Quantization range.
    pub range: ColorRange,
}

impl VideoColorInfo {
    /// Standard full-range sRGB colorimetry.
    pub const fn srgb_full() -> Self {
        Self {
            transfer: Transfer::Srgb,
            primaries: ColorPrimaries::Srgb,
            range: ColorRange::Full,
        }
    }

    /// Standard limited-range Rec.709 colorimetry.
    pub const fn bt709_limited() -> Self {
        Self {
            transfer: Transfer::Bt709,
            primaries: ColorPrimaries::Bt709,
            range: ColorRange::Limited,
        }
    }
}

/// Metadata accompanying a single decoded video frame.
///
/// `stream_epoch` separates distinct sources and seeks; `serial` uniquely identifies content
/// versions within an epoch; `pts` governs presentation synchronization (never conflated with
/// `serial`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FrameInfo {
    /// Generation incremented on each source open or seek.
    pub stream_epoch: u64,
    /// Content version within `stream_epoch`.
    pub serial: u64,
    /// Presentation timestamp.
    pub pts: MediaTime,
    /// Optional frame display duration.
    pub duration: Option<MediaTime>,
    /// Encoded / buffer pixel dimensions `[width, height]`.
    pub coded_size: [u32; 2],
    /// Intended display dimensions after aspect/crop `[width, height]`.
    pub display_size: [u32; 2],
    /// Frame colorimetry metadata.
    pub color: VideoColorInfo,
}

/// Generational identifier for a registered platform external texture.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ExternalTextureId {
    /// Slot index in the host's external texture table.
    pub index: u32,
    /// Monotonic generation rejecting stale callbacks after unregister/reuse.
    pub generation: u32,
}

/// Lightweight notification posted from decode/platform threads to wake the render scheduler.
///
/// Decode threads MUST NEVER call `UiEngine::set_slot()` directly; they emit `FrameAvailable` so
/// the engine/GPU owner acquires and imports the frame on its own thread.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct FrameAvailable {
    /// Target registered external texture handle.
    pub texture: ExternalTextureId,
    /// Stream epoch of the newly available frame.
    pub stream_epoch: u64,
    /// Frame content serial within `stream_epoch`.
    pub serial: u64,
}

/// Generic ownership carrier pairing [`FrameInfo`] with a concrete platform hardware frame resource
/// (`CVPixelBuffer`, `AHardwareBuffer`, `VideoFrame`, etc.) and producer synchronization fence.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ExternalFrame<F, S> {
    /// Frame timing, epoch, serial, and color metadata.
    pub info: FrameInfo,
    /// Concrete platform-owned hardware buffer or texture handle.
    pub resource: F,
    /// Producer-side synchronization primitive (fence / completion token).
    pub acquire_sync: S,
}

/// Hardware-decode-ready video output abstraction.
///
/// Each platform backend (`lim-codecs-apple`, `lim-codecs-android`, `lim-codecs-web`) keeps its own
/// concrete `Frame` associated type—avoiding any giant cross-platform handle enum in portable code.
pub trait VideoOutput {
    /// Concrete frame payload owned by this backend.
    type Frame;

    /// Acquires the frame best matching `target` presentation time, or `Ok(None)` if no new frame
    /// is available yet.
    fn acquire_frame(&mut self, target: MediaTime) -> Result<Option<Self::Frame>, CodecError>;

    /// Applies a control command (`Play`, `Pause`, `Seek`, `SetRate`, `SetVolume`, `Close`).
    fn on_command(&mut self, cmd: MediaCommand) -> Result<(), CodecError>;

    /// Notifies the backend that the active GPU context was lost so any GPU-bound textures or
    /// caches are discarded safely.
    fn on_gpu_context_lost(&mut self);
}
