//! Asynchronous hardware-decode & audio sink traits plus backend injection contracts.
//!
//! Strictly separates:
//! - **`drain()`** (flush delayed B-frames at end-of-stream without dropping them)
//! - **`reset(new_stream_epoch)`** (discard buffered frames/packets immediately on seek or source switch)
//!
//! Designed so native platform backends (`lim-codecs-apple`, `lim-codecs-android`, `lim-codecs-web`)
//! AND a future optional `lim-codecs-ffmpeg` crate implement the exact same portable traits, while
//! language adapters (`lim-codecs-rquickjs`, `lim-codecs-mlua`) remain 100% independent of platform
//! crates via [`MediaBackendFactory`].

use std::sync::Arc;

use lim_ui_core::skia_safe as sk;

use crate::media::{
    AudioClockSnapshot, AudioTrackConfig, CodecBackendCapabilities, EncodedPacket, OwnedPcmBlock,
    TrackDescriptor, VideoTrackConfig,
};
use crate::{CodecError, CodecWakeupHook, FrameInfo, MediaCommand, PlaybackState};

/// Backpressure-aware outcome of submitting an [`EncodedPacket`] to an async decoder.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum DecoderSubmitOutcome {
    /// Decoder accepted ownership of the packet.
    Accepted,
    /// Decoder input queue is saturated; caller MUST retain the packet and retry after polling.
    Backpressure,
}

/// Asynchronous video elementary-stream decoder contract (`VideoToolbox`, `MediaCodec`,
/// `WebCodecs`, or optional FFmpeg).
pub trait VideoDecoder {
    /// Concrete decoded video frame payload (e.g. hardware surface wrapper or `(FrameInfo, sk::Image)`).
    type Frame;

    /// Configures or reconfigures the decoder for `config`.
    fn configure(&mut self, config: VideoTrackConfig) -> Result<(), CodecError>;

    /// Submits a compressed packet in decode order (`dts`).
    fn submit_packet(&mut self, packet: EncodedPacket) -> Result<DecoderSubmitOutcome, CodecError>;

    /// Signals end-of-stream so the decoder emits all delayed/reordered B-frames without dropping
    /// them.
    fn drain(&mut self) -> Result<(), CodecError>;

    /// Discards all queued/delayed input and output frames immediately for a seek or source reset.
    fn reset(&mut self, new_stream_epoch: u64) -> Result<(), CodecError>;

    /// Non-blocking poll for the next decoded frame in presentation order (`pts`).
    fn poll_frame(&mut self) -> Result<Option<Self::Frame>, CodecError>;

    /// Installs or clears the wakeup hook fired when a decoded frame becomes ready.
    fn set_wakeup_hook(&mut self, wakeup: Option<CodecWakeupHook>);

    /// Permanently closes the decoder and releases all OS/hardware sessions.
    fn close(&mut self);
}

/// Asynchronous audio elementary-stream decoder contract (`AudioToolbox`, `MediaCodec`,
/// `WebCodecs`, or optional FFmpeg).
pub trait AudioDecoder {
    /// Configures or reconfigures the audio decoder for `config`.
    fn configure(&mut self, config: AudioTrackConfig) -> Result<(), CodecError>;

    /// Submits a compressed audio packet.
    fn submit_packet(&mut self, packet: EncodedPacket) -> Result<DecoderSubmitOutcome, CodecError>;

    /// Drains remaining delayed audio frames at end-of-stream without discarding them.
    fn drain(&mut self) -> Result<(), CodecError>;

    /// Discards queued audio state immediately for a seek or source reset.
    fn reset(&mut self, new_stream_epoch: u64) -> Result<(), CodecError>;

    /// Non-blocking poll for the next decoded frame-counted [`OwnedPcmBlock`].
    fn poll_pcm(&mut self) -> Result<Option<OwnedPcmBlock>, CodecError>;

    /// Installs or clears the wakeup hook fired when decoded PCM becomes ready.
    fn set_wakeup_hook(&mut self, wakeup: Option<CodecWakeupHook>);

    /// Permanently closes the audio decoder.
    fn close(&mut self);
}

/// Real-time audio output sink contract (`AudioUnit`, `AudioTrack`, `AudioWorklet`).
///
/// Audio hardware callbacks MUST NEVER acquire blocking mutexes, allocate heap memory, touch any
/// script VM, or compute FFTs; implementations bridge via lock-free SPSC ring buffers or
/// platform-managed buffers and expose an authoritative latency-calibrated [`AudioClockSnapshot`].
pub trait AudioSink {
    /// Configures the audio output device format (`sample_rate`, `channels`).
    fn configure(&mut self, sample_rate: u32, channels: u16) -> Result<(), CodecError>;

    /// Enqueues interleaved f32 PCM frames without blocking. Returns the number of **frames**
    /// accepted (`< block.frames` signals backpressure so the caller retains the remainder).
    fn enqueue_pcm(&mut self, block: &OwnedPcmBlock, frame_offset: usize)
        -> Result<usize, CodecError>;

    /// Starts hardware audio playback.
    fn start(&mut self) -> Result<(), CodecError>;

    /// Pauses hardware audio playback.
    fn pause(&mut self) -> Result<(), CodecError>;

    /// Discards all buffered audio frames immediately (called on seek/stop).
    fn flush(&mut self);

    /// Sets linear gain in `[0.0, 1.0]`.
    fn set_volume(&mut self, volume: f32) -> Result<(), CodecError>;

    /// Sets playback rate; MUST return `Err(CodecError::Unsupported(_))` for uncertified rates.
    fn set_rate(&mut self, rate: f64) -> Result<(), CodecError>;

    /// Returns the authoritative latency-calibrated audio clock snapshot, if active.
    fn clock(&self) -> Option<AudioClockSnapshot>;

    /// Non-blocking read of recent played PCM frames for optional spectrum analysis.
    fn read_pcm_tap(&mut self, max_frames: usize) -> Option<OwnedPcmBlock>;

    /// Permanently stops and tears down the audio device.
    fn close(&mut self);
}

/// Configuration passed when creating a media player via a [`MediaBackendFactory`].
#[derive(Debug, Clone, PartialEq)]
pub struct MediaPlayerConfig {
    /// Optional container hint (`"fmp4"`, `"mp4"`, `"flv"`, `"synthetic"`, or `"auto"`).
    pub format_hint: String,
    /// Optional synthetic dimensions/fps when explicitly requesting the synthetic test backend.
    pub width: u32,
    /// Optional synthetic height.
    pub height: u32,
    /// Optional synthetic duration in seconds.
    pub duration_secs: f64,
    /// Optional synthetic frame rate.
    pub fps: f64,
    /// Optional synthetic seed.
    pub seed: u64,
    /// Start playing automatically once prepared.
    pub autoplay: bool,
    /// Loop automatically on end-of-stream.
    pub looping: bool,
    /// Enable optional 32-band spectrum analysis (`false` by default for zero overhead).
    pub enable_spectrum: bool,
    /// Enable optional RGB parade histogram analysis (`false` by default for zero overhead).
    pub enable_parade: bool,
}

impl Default for MediaPlayerConfig {
    fn default() -> Self {
        Self {
            format_hint: "auto".to_string(),
            width: 0,
            height: 0,
            duration_secs: 0.0,
            fps: 24.0,
            seed: 0,
            autoplay: false,
            looping: false,
            enable_spectrum: false,
            enable_parade: false,
        }
    }
}

/// Public snapshot of a media player's current playback state, clock, and capabilities.
#[derive(Debug, Clone, PartialEq)]
pub struct MediaPlayerSnapshot {
    /// Lifecycle state.
    pub state: PlaybackState,
    /// Whether the user's playback intent is Playing.
    pub playing: bool,
    /// Current playback time in seconds.
    pub time_secs: f64,
    /// Known total duration in seconds (`0.0` if live/unknown).
    pub duration_secs: f64,
    /// Active playback rate multiplier.
    pub rate: f64,
    /// Active linear volume `[0.0, 1.0]`.
    pub volume: f32,
    /// Active stream/seek epoch.
    pub stream_epoch: u64,
    /// Active video dimensions `[width, height]` if known.
    pub video_size: [u32; 2],
    /// Whether real hardware decoding is active (`false` for synthetic).
    pub hardware_accelerated: bool,
    /// Discovered elementary tracks.
    pub tracks: Vec<TrackDescriptor>,
}

/// Structured asynchronous player event delivered to script adapters or native observers.
#[derive(Debug, Clone, PartialEq)]
pub enum MediaPlayerEvent {
    /// Player lifecycle state changed.
    StateChanged {
        /// New lifecycle state.
        state: PlaybackState,
        /// Active stream epoch.
        stream_epoch: u64,
    },
    /// Demuxer discovered elementary tracks.
    TracksDiscovered {
        /// Discovered tracks.
        tracks: Vec<TrackDescriptor>,
    },
    /// Container requires an explicit byte-range fetch (e.g. DASH `sidx` seek or tail-`moov` MP4).
    SeekRangeRequired {
        /// Source stream ID.
        source_id: u32,
        /// Absolute byte offset.
        offset: u64,
        /// Optional byte length (`None` = to EOF).
        len: Option<u64>,
    },
    /// Unrecoverable decode or demux error.
    Error {
        /// Explicit error description.
        message: String,
    },
    /// Reached end-of-stream.
    Ended {
        /// Stream epoch that ended.
        stream_epoch: u64,
    },
}

/// Scoped GPU frame importer callback passed from `HostApp::on_gpu_import` through
/// `CodecsAdapterStore::import_gpu_frames` into [`MediaPlayerBackend::import_gpu_frame`].
pub type GpuFrameImporter<'a> =
    dyn FnMut(&dyn std::any::Any) -> Option<Result<sk::Image, CodecError>> + 'a;

/// Polymorphic media player backend trait injected into language adapters (`lim-codecs-rquickjs`
/// and `lim-codecs-mlua`) by the app entrypoint, preserving strict M×N zero reverse dependency.
pub trait MediaPlayerBackend {
    /// Returns this backend's honest capability declaration.
    fn capabilities(&self) -> CodecBackendCapabilities;

    /// Installs or clears the host wakeup hook fired on async decode/demux readiness.
    fn set_wakeup_hook(&mut self, wakeup: Option<CodecWakeupHook>);

    /// Feeds raw container bytes directly into `source_id` (`0` = primary/muxed or video, `1` =
    /// split DASH audio). Returns number of bytes consumed (`0` indicates backpressure).
    ///
    /// Accepts `Arc<[u8]>` so Rust app entrypoints can pass bytes straight from `lim-fetch` or
    /// `lim-fs` without copying or crossing any script VM!
    fn push_bytes(&mut self, source_id: u32, bytes: Arc<[u8]>) -> Result<usize, CodecError>;

    /// Signals end-of-stream for `source_id` so the demuxer and decoders drain delayed frames.
    fn signal_eof(&mut self, source_id: u32) -> Result<(), CodecError>;

    /// Applies a playback control command (`Play`, `Pause`, `Seek`, `SetRate`, `SetVolume`, `Close`).
    fn apply_command(&mut self, cmd: MediaCommand) -> Result<(), CodecError>;

    /// Advances playback by `dt_secs` (anchored clock or external audio clock) and returns a newly
    /// ready immutable `sk::Image` + `FrameInfo` if the presentation frame changed.
    fn step(&mut self, dt_secs: f64) -> Result<Option<(FrameInfo, sk::Image)>, CodecError>;

    /// Optional GPU-scoped frame import hook invoked from `HostApp::on_gpu_import` immediately
    /// before `UiEngine::prepare_frame`.
    ///
    /// Platform backends that defer hardware texture import until the host borrows its active GPU
    /// context pass their `'static` native frame payload (e.g. `OwnedCvPixelBuffer` on Apple) to
    /// `importer`, which converts it to a Skia GPU `sk::Image` without introducing any dependency
    /// from `lim-codecs` or language adapters onto `lim-host` or GPU crates.
    fn import_gpu_frame(
        &mut self,
        _importer: &mut GpuFrameImporter<'_>,
    ) -> Result<Option<(FrameInfo, sk::Image)>, CodecError> {
        Ok(None)
    }

    /// Optionally pops a recent PCM audio block for spectrum analysis when enabled.
    fn poll_pcm_for_analysis(&mut self) -> Option<OwnedPcmBlock>;

    /// Drains up to `max` structured player events.
    fn poll_events(&mut self, max: usize) -> Vec<MediaPlayerEvent>;

    /// Returns a snapshot of the player's current state and clock.
    fn snapshot(&self) -> MediaPlayerSnapshot;

    /// Returns `true` if the player requires continuous frame stepping (e.g. actively playing).
    fn is_active(&self) -> bool;

    /// Notifies the backend of a host GPU context loss.
    fn on_gpu_context_lost(&mut self);
}

/// Factory registered by the application entrypoint into `CodecsAdapterStore` to create real
/// platform media players (`lim-codecs-apple`, `lim-codecs-android`, `lim-codecs-web`, or future
/// `lim-codecs-ffmpeg`) without language adapters depending on platform crates.
pub trait MediaBackendFactory: Send + Sync {
    /// Reports the factory's honest platform capabilities.
    fn capabilities(&self) -> CodecBackendCapabilities;

    /// Instantiates a new [`MediaPlayerBackend`] for `config`.
    fn create_player(
        &self,
        config: &MediaPlayerConfig,
    ) -> Result<Box<dyn MediaPlayerBackend>, CodecError>;
}
