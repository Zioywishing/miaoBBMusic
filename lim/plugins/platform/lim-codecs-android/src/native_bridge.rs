//! Strongly-typed Android `MediaCodec` + `SurfaceTexture` + `AudioTrack` native shell bridge
//! and [`AndroidMediaBackendFactory`].
//!
//! Zero generic RPC/PluginManager: every session carries a monotonic `session_gen`, strict
//! `stream_epoch` fencing, `SurfaceTexture.getTransformMatrix()` + crop metadata, and
//! wraparound-safe 32-bit `AudioTrack.getPlaybackHeadPosition()` clock calibration.

use std::collections::{HashMap, VecDeque};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};

use lim_codecs::demux::flv::FlvDemuxer;
use lim_codecs::demux::isobmff::IsobmffDemuxer;
use lim_codecs::demux::{DemuxEvent, DemuxInputOutcome, Demuxer};
use lim_codecs::{
    AudioClockSnapshot, AudioCodec, CodecBackendCapabilities, CodecError, CodecWakeupHook,
    EncodedPacket, FrameInfo, MediaBackendFactory, MediaCommand, MediaPlayerBackend,
    MediaPlayerConfig, MediaPlayerEvent, MediaPlayerSnapshot, MediaTime, OwnedPcmBlock,
    PlaybackController, PlaybackState, SyntheticMediaPlayer, TrackDescriptor, VideoCodec,
};
use lim_ui_core::skia_safe as sk;

use crate::IDENTITY_TRANSFORM_MATRIX;

/// Strongly-typed command polled by the Android Java/Kotlin `MediaCodec` + `AudioTrack` shell.
#[derive(Debug, Clone)]
pub enum AndroidCodecCommand {
    /// Configure hardware `MediaCodec` video decoder with `SurfaceTexture` output.
    ConfigureVideo {
        /// Session generation.
        session_gen: u64,
        /// Player instance ID.
        player_id: u64,
        /// Codec identifier.
        codec: VideoCodec,
        /// Coded dimensions `[width, height]`.
        coded_size: [u32; 2],
        /// Codec CSD (`avcC`/`hvcC` bytes).
        codec_config: Arc<[u8]>,
    },
    /// Configure `MediaCodec` audio decoder + `AudioTrack` PCM output.
    ConfigureAudio {
        /// Session generation.
        session_gen: u64,
        /// Player instance ID.
        player_id: u64,
        /// Audio codec.
        codec: AudioCodec,
        /// Sample rate in Hz.
        sample_rate: u32,
        /// Channel count.
        channels: u16,
        /// Codec CSD (`AudioSpecificConfig`).
        codec_config: Arc<[u8]>,
    },
    /// Queue a compressed video or audio packet onto Android `MediaCodec`.
    SubmitPacket {
        /// Session generation.
        session_gen: u64,
        /// Player instance ID.
        player_id: u64,
        /// `true` for video, `false` for audio.
        is_video: bool,
        /// Packet payload and timing.
        packet: EncodedPacket,
    },
    /// Signal end-of-stream (`BUFFER_FLAG_END_OF_STREAM`) to drain delayed frames.
    Drain {
        /// Session generation.
        session_gen: u64,
        /// Player instance ID.
        player_id: u64,
    },
    /// Flush `MediaCodec` + `AudioTrack` on seek under a new `stream_epoch`.
    Reset {
        /// Session generation.
        session_gen: u64,
        /// Player instance ID.
        player_id: u64,
        /// New active stream epoch.
        stream_epoch: u64,
    },
    /// Start or pause `AudioTrack` playback.
    SetPlaying {
        /// Session generation.
        session_gen: u64,
        /// Player instance ID.
        player_id: u64,
        /// `true` = play, `false` = pause.
        playing: bool,
    },
    /// Set `AudioTrack` volume `[0.0, 1.0]`.
    SetVolume {
        /// Session generation.
        session_gen: u64,
        /// Player instance ID.
        player_id: u64,
        /// Volume gain.
        volume: f32,
    },
    /// Release `MediaCodec`, `SurfaceTexture`, and `AudioTrack`.
    Release {
        /// Session generation.
        session_gen: u64,
        /// Player instance ID.
        player_id: u64,
    },
}

/// Hardware frame notification posted by Android's EGL owner thread after
/// `SurfaceTexture.updateTexImage()` + `AndroidGlTextureImporter::import_gl_texture`.
#[derive(Clone)]
pub struct AndroidImportedGlFrame {
    /// Player ID.
    pub player_id: u64,
    /// Session generation at import time.
    pub session_gen: u64,
    /// Frame metadata (`stream_epoch`, `serial`, `pts`, dimensions).
    pub info: FrameInfo,
    /// 4x4 `SurfaceTexture.getTransformMatrix()` associated with this frame.
    pub transform_matrix: [f32; 16],
    /// Immutable Route B Skia GPU image.
    pub image: sk::Image,
}

/// 32-bit `AudioTrack.getPlaybackHeadPosition()` wraparound-safe clock tracker.
#[derive(Debug, Default, Clone)]
pub struct AudioTrackPlayheadTracker {
    last_raw_u32: u32,
    wraps: u64,
    anchor_pts: Option<MediaTime>,
    sample_rate: u32,
    output_latency_secs: f64,
    underrun_count: u64,
    running: bool,
}

impl AudioTrackPlayheadTracker {
    /// Resets playhead tracking on seek or flush.
    pub fn reset(&mut self, sample_rate: u32) {
        self.last_raw_u32 = 0;
        self.wraps = 0;
        self.anchor_pts = None;
        self.sample_rate = sample_rate.max(1);
    }

    /// Updates the tracker with a fresh `AudioTrack.getPlaybackHeadPosition()` sample (unsigned
    /// 32-bit frame counter that wraps every ~24.8 hours at 48kHz), latency, and underrun count.
    pub fn update(
        &mut self,
        raw_head_u32: u32,
        anchor_pts: MediaTime,
        output_latency_secs: f64,
        underrun_count: u64,
        running: bool,
    ) -> Option<AudioClockSnapshot> {
        if raw_head_u32 < self.last_raw_u32 && (self.last_raw_u32 - raw_head_u32) > (1u32 << 31) {
            self.wraps = self.wraps.saturating_add(1);
        }
        self.last_raw_u32 = raw_head_u32;
        if self.anchor_pts.is_none() {
            self.anchor_pts = Some(anchor_pts);
        }
        self.output_latency_secs = output_latency_secs.max(0.0);
        self.underrun_count = underrun_count;
        self.running = running;

        let total_frames = (self.wraps << 32) | u64::from(raw_head_u32);
        let sr = self.sample_rate.max(1);
        let anchor_secs = self.anchor_pts?.to_secs_f64().ok()?;
        let played_secs = total_frames as f64 / f64::from(sr);
        let presented_secs = (anchor_secs + played_secs - self.output_latency_secs).max(0.0);
        let presented_pts = MediaTime::from_secs_f64(presented_secs, sr).ok()?;
        Some(AudioClockSnapshot {
            presented_pts,
            output_latency_secs: self.output_latency_secs,
            buffered_frames: 0,
            underrun_count: self.underrun_count,
            running: self.running,
            playback_rate: 1.0,
        })
    }
}

struct AndroidBridgeState {
    session_gen: u64,
    commands: VecDeque<AndroidCodecCommand>,
    imported_frames: HashMap<u64, VecDeque<AndroidImportedGlFrame>>,
    audio_clocks: HashMap<u64, AudioClockSnapshot>,
    wakeup: Option<CodecWakeupHook>,
    playback_params_rate_supported: bool,
}

/// Process-wide strongly-typed bridge between Rust `lim-codecs-android` and the Android JNI shell.
#[derive(Clone)]
pub struct NativeMediaCodecBridge {
    next_player_id: Arc<AtomicU64>,
    state: Arc<Mutex<AndroidBridgeState>>,
}

impl Default for NativeMediaCodecBridge {
    fn default() -> Self {
        Self::new()
    }
}

impl NativeMediaCodecBridge {
    /// Creates a new [`NativeMediaCodecBridge`] starting at `session_gen = 1`.
    #[must_use]
    pub fn new() -> Self {
        Self {
            next_player_id: Arc::new(AtomicU64::new(1)),
            state: Arc::new(Mutex::new(AndroidBridgeState {
                session_gen: 1,
                commands: VecDeque::new(),
                imported_frames: HashMap::new(),
                audio_clocks: HashMap::new(),
                wakeup: None,
                playback_params_rate_supported: false,
            })),
        }
    }

    /// Declares whether the host Android API level supports pitch-preserving `PlaybackParams`.
    pub fn set_playback_params_rate_supported(&self, supported: bool) {
        self.state
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .playback_params_rate_supported = supported;
    }

    /// Installs or clears the wakeup hook notified whenever Android delivers a frame or clock.
    pub fn set_wakeup_hook(&self, wakeup: Option<CodecWakeupHook>) {
        self.state.lock().unwrap_or_else(|p| p.into_inner()).wakeup = wakeup;
    }

    /// Advances the bridge session generation (called on Activity/EGL lifecycle reset).
    pub fn reset_session(&self) -> u64 {
        let mut g = self.state.lock().unwrap_or_else(|p| p.into_inner());
        g.session_gen = g.session_gen.saturating_add(1);
        g.commands.clear();
        g.imported_frames.clear();
        g.audio_clocks.clear();
        g.session_gen
    }

    /// Drains up to `max` pending commands for the Android shell.
    pub fn poll_commands(&self, max: usize) -> Vec<AndroidCodecCommand> {
        let mut g = self.state.lock().unwrap_or_else(|p| p.into_inner());
        let n = max.min(g.commands.len());
        g.commands.drain(..n).collect()
    }

    /// Pushes a Route B GLES-imported frame from the Android EGL thread. Stale `session_gen`
    /// frames are dropped safely.
    pub fn push_imported_frame(&self, frame: AndroidImportedGlFrame) -> bool {
        let hook = {
            let mut g = self.state.lock().unwrap_or_else(|p| p.into_inner());
            if g.session_gen != frame.session_gen {
                return false;
            }
            g.imported_frames
                .entry(frame.player_id)
                .or_default()
                .push_back(frame);
            g.wakeup.clone()
        };
        if let Some(h) = hook {
            h();
        }
        true
    }

    /// Publishes an authoritative `AudioTrack` clock snapshot from JNI.
    pub fn update_audio_clock(&self, session_gen: u64, player_id: u64, clock: AudioClockSnapshot) {
        let mut g = self.state.lock().unwrap_or_else(|p| p.into_inner());
        if g.session_gen == session_gen {
            g.audio_clocks.insert(player_id, clock);
        }
    }

    fn alloc_player(&self) -> (u64, u64) {
        let id = self.next_player_id.fetch_add(1, Ordering::Relaxed);
        let sgen = self.state.lock().unwrap_or_else(|p| p.into_inner()).session_gen;
        (id, sgen)
    }

    fn push_cmd(&self, cmd: AndroidCodecCommand) {
        self.state
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .commands
            .push_back(cmd);
    }

    fn pop_frame(&self, player_id: u64) -> Option<AndroidImportedGlFrame> {
        self.state
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .imported_frames
            .get_mut(&player_id)
            .and_then(VecDeque::pop_front)
    }

    fn audio_clock(&self, player_id: u64) -> Option<AudioClockSnapshot> {
        self.state
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .audio_clocks
            .get(&player_id)
            .copied()
    }
}

/// Returns the process-global [`NativeMediaCodecBridge`] wired to Android JNI.
pub fn global_android_codec_bridge() -> &'static NativeMediaCodecBridge {
    static BRIDGE: OnceLock<NativeMediaCodecBridge> = OnceLock::new();
    BRIDGE.get_or_init(NativeMediaCodecBridge::new)
}

/// Factory creating Android GLES + `MediaCodec` + `AudioTrack` players (injectable into
/// `CodecsAdapterStore` at the Android app entrypoint).
#[derive(Clone)]
pub struct AndroidMediaBackendFactory {
    bridge: NativeMediaCodecBridge,
}

impl Default for AndroidMediaBackendFactory {
    fn default() -> Self {
        Self::new(global_android_codec_bridge().clone())
    }
}

impl AndroidMediaBackendFactory {
    /// Creates a factory backed by `bridge`.
    #[must_use]
    pub fn new(bridge: NativeMediaCodecBridge) -> Self {
        Self { bridge }
    }
}

impl MediaBackendFactory for AndroidMediaBackendFactory {
    fn capabilities(&self) -> CodecBackendCapabilities {
        let rate_ok = self
            .bridge
            .state
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .playback_params_rate_supported;
        CodecBackendCapabilities {
            backend_name: "android-mediacodec-gles",
            hardware_accelerated: true,
            video_codecs: vec![VideoCodec::H264, VideoCodec::Hevc, VideoCodec::Av1],
            audio_codecs: vec![AudioCodec::AacLc, AudioCodec::Opus, AudioCodec::Flac],
            min_playback_rate: if rate_ok { 0.5 } else { 1.0 },
            max_playback_rate: if rate_ok { 2.0 } else { 1.0 },
            pitch_preserving_rate: rate_ok,
            supports_pcm_tap: false,
            gpu_blit_owned: true,
        }
    }

    fn create_player(
        &self,
        config: &MediaPlayerConfig,
    ) -> Result<Box<dyn MediaPlayerBackend>, CodecError> {
        if config.format_hint == "synthetic" {
            return Ok(Box::new(SyntheticMediaPlayer::from_config(config)?));
        }
        Ok(Box::new(AndroidBridgeMediaPlayer::new(
            self.bridge.clone(),
            config,
        )?))
    }
}

enum AnyDemuxer {
    Isobmff(Box<IsobmffDemuxer>),
    Flv(FlvDemuxer),
}

impl AnyDemuxer {
    fn as_mut(&mut self) -> &mut dyn Demuxer {
        match self {
            Self::Isobmff(d) => d.as_mut(),
            Self::Flv(d) => d,
        }
    }
}

/// Android hardware media player piping pure-Rust demuxed packets through [`NativeMediaCodecBridge`].
pub struct AndroidBridgeMediaPlayer {
    bridge: NativeMediaCodecBridge,
    player_id: u64,
    session_gen: u64,
    format_hint: String,
    demuxers: HashMap<u32, AnyDemuxer>,
    video_tracks: HashMap<(u32, u32), bool>,
    audio_tracks: HashMap<(u32, u32), bool>,
    controller: PlaybackController,
    tracks: Vec<TrackDescriptor>,
    video_size: [u32; 2],
    latest_transform: [f32; 16],
    events: VecDeque<MediaPlayerEvent>,
}

impl AndroidBridgeMediaPlayer {
    /// Creates an [`AndroidBridgeMediaPlayer`].
    pub fn new(
        bridge: NativeMediaCodecBridge,
        config: &MediaPlayerConfig,
    ) -> Result<Self, CodecError> {
        let (player_id, session_gen) = bridge.alloc_player();
        let mut controller = PlaybackController::new();
        controller.set_looping(config.looping);
        controller.open(None)?;
        if config.autoplay {
            controller.apply_command(MediaCommand::Play)?;
        }
        Ok(Self {
            bridge,
            player_id,
            session_gen,
            format_hint: config.format_hint.clone(),
            demuxers: HashMap::new(),
            video_tracks: HashMap::new(),
            audio_tracks: HashMap::new(),
            controller,
            tracks: Vec::new(),
            video_size: [0, 0],
            latest_transform: IDENTITY_TRANSFORM_MATRIX,
            events: VecDeque::new(),
        })
    }

    fn drain_demuxer(&mut self, source_id: u32) -> Result<(), CodecError> {
        let mut discovered = Vec::new();
        let mut packets = Vec::new();
        let mut eof_hit = false;
        if let Some(demux) = self.demuxers.get_mut(&source_id) {
            loop {
                match demux.as_mut().poll_event()? {
                    Some(DemuxEvent::TrackDiscovered(desc)) => discovered.push(desc),
                    Some(DemuxEvent::Packet(pkt)) => packets.push(pkt),
                    Some(DemuxEvent::SeekRangeRequired {
                        source_id,
                        offset,
                        len,
                    }) => self.events.push_back(MediaPlayerEvent::SeekRangeRequired {
                        source_id,
                        offset,
                        len,
                    }),
                    Some(DemuxEvent::Discontinuity { .. }) => continue,
                    Some(DemuxEvent::EndOfStream) => {
                        eof_hit = true;
                        break;
                    }
                    Some(DemuxEvent::NeedMoreData) | None => {
                        break;
                    }
                }
            }
        }
        for desc in &discovered {
            match desc {
                TrackDescriptor::Video(v) => {
                    self.video_tracks.insert((v.source_id, v.track_id), true);
                    self.video_size = v.display_size;
                    let _ = self.controller.mark_ready(v.duration);
                    self.bridge.push_cmd(AndroidCodecCommand::ConfigureVideo {
                        session_gen: self.session_gen,
                        player_id: self.player_id,
                        codec: v.codec,
                        coded_size: v.coded_size,
                        codec_config: Arc::clone(&v.codec_config),
                    });
                }
                TrackDescriptor::Audio(a) => {
                    self.audio_tracks.insert((a.source_id, a.track_id), true);
                    let _ = self.controller.mark_ready(a.duration);
                    self.bridge.push_cmd(AndroidCodecCommand::ConfigureAudio {
                        session_gen: self.session_gen,
                        player_id: self.player_id,
                        codec: a.codec,
                        sample_rate: a.sample_rate,
                        channels: a.channels,
                        codec_config: Arc::clone(&a.codec_config),
                    });
                }
            }
            self.tracks.retain(|t| t.track_key() != desc.track_key());
            self.tracks.push(desc.clone());
        }
        if !discovered.is_empty() {
            self.events.push_back(MediaPlayerEvent::TracksDiscovered {
                tracks: self.tracks.clone(),
            });
        }
        for pkt in packets {
            let key = (pkt.source_id, pkt.track_id);
            let is_video = self.video_tracks.contains_key(&key);
            if is_video || self.audio_tracks.contains_key(&key) {
                self.bridge.push_cmd(AndroidCodecCommand::SubmitPacket {
                    session_gen: self.session_gen,
                    player_id: self.player_id,
                    is_video,
                    packet: pkt,
                });
            }
        }
        if eof_hit {
            self.bridge.push_cmd(AndroidCodecCommand::Drain {
                session_gen: self.session_gen,
                player_id: self.player_id,
            });
        }
        Ok(())
    }
}

impl MediaPlayerBackend for AndroidBridgeMediaPlayer {
    fn capabilities(&self) -> CodecBackendCapabilities {
        AndroidMediaBackendFactory::new(self.bridge.clone()).capabilities()
    }

    fn set_wakeup_hook(&mut self, wakeup: Option<CodecWakeupHook>) {
        self.bridge.set_wakeup_hook(wakeup);
    }

    fn push_bytes(&mut self, source_id: u32, bytes: Arc<[u8]>) -> Result<usize, CodecError> {
        if self.controller.state() == PlaybackState::Closed {
            return Err(CodecError::Closed);
        }
        let format_hint = self.format_hint.clone();
        let epoch = self.controller.stream_epoch();
        let demux = self.demuxers.entry(source_id).or_insert_with(|| {
            let mut d = if format_hint.eq_ignore_ascii_case("flv")
                || (bytes.len() >= 3 && &bytes[0..3] == b"FLV")
            {
                AnyDemuxer::Flv(FlvDemuxer::new(source_id))
            } else {
                AnyDemuxer::Isobmff(Box::new(IsobmffDemuxer::new(source_id)))
            };
            d.as_mut().reset(epoch);
            d
        });
        let consumed = match demux.as_mut().push_bytes(&bytes)? {
            DemuxInputOutcome::Consumed { bytes } | DemuxInputOutcome::Partial { bytes } => bytes,
            DemuxInputOutcome::Backpressure => 0,
        };
        self.drain_demuxer(source_id)?;
        Ok(consumed)
    }

    fn signal_eof(&mut self, source_id: u32) -> Result<(), CodecError> {
        if let Some(d) = self.demuxers.get_mut(&source_id) {
            d.as_mut().signal_eof();
        }
        self.drain_demuxer(source_id)
    }

    fn apply_command(&mut self, cmd: MediaCommand) -> Result<(), CodecError> {
        self.controller.apply_command(cmd)?;
        match cmd {
            MediaCommand::Play => self.bridge.push_cmd(AndroidCodecCommand::SetPlaying {
                session_gen: self.session_gen,
                player_id: self.player_id,
                playing: true,
            }),
            MediaCommand::Pause => self.bridge.push_cmd(AndroidCodecCommand::SetPlaying {
                session_gen: self.session_gen,
                player_id: self.player_id,
                playing: false,
            }),
            MediaCommand::Seek { .. } => {
                let epoch = self.controller.stream_epoch();
                for d in self.demuxers.values_mut() {
                    d.as_mut().reset(epoch);
                }
                self.bridge.push_cmd(AndroidCodecCommand::Reset {
                    session_gen: self.session_gen,
                    player_id: self.player_id,
                    stream_epoch: epoch,
                });
            }
            MediaCommand::SetVolume(v) => self.bridge.push_cmd(AndroidCodecCommand::SetVolume {
                session_gen: self.session_gen,
                player_id: self.player_id,
                volume: v,
            }),
            MediaCommand::Close => self.bridge.push_cmd(AndroidCodecCommand::Release {
                session_gen: self.session_gen,
                player_id: self.player_id,
            }),
            MediaCommand::SetRate(_) => {}
        }
        Ok(())
    }

    fn step(&mut self, dt_secs: f64) -> Result<Option<(FrameInfo, sk::Image)>, CodecError> {
        if self.controller.state() == PlaybackState::Closed {
            return Ok(None);
        }
        if let Some(clk) = self.bridge.audio_clock(self.player_id)
            && clk.running
        {
            self.controller.sync_external_clock(clk.presented_pts)?;
        } else {
            let _ = self.controller.advance_clock(dt_secs)?;
        }
        while let Some(frame) = self.bridge.pop_frame(self.player_id) {
            if frame.info.stream_epoch != self.controller.stream_epoch() {
                continue;
            }
            if self.controller.accept_frame_info(&frame.info)? {
                self.latest_transform = frame.transform_matrix;
                return Ok(Some((frame.info, frame.image)));
            }
        }
        Ok(None)
    }

    fn poll_pcm_for_analysis(&mut self) -> Option<OwnedPcmBlock> {
        None
    }

    fn poll_events(&mut self, max: usize) -> Vec<MediaPlayerEvent> {
        let n = max.min(self.events.len());
        self.events.drain(..n).collect()
    }

    fn snapshot(&self) -> MediaPlayerSnapshot {
        MediaPlayerSnapshot {
            state: self.controller.state(),
            playing: self.controller.state() == PlaybackState::Playing,
            time_secs: self.controller.position_secs(),
            duration_secs: self
                .controller
                .duration()
                .and_then(|d| d.to_secs_f64().ok())
                .unwrap_or(0.0),
            rate: self.controller.rate(),
            volume: self.controller.volume(),
            stream_epoch: self.controller.stream_epoch(),
            video_size: self.video_size,
            hardware_accelerated: true,
            tracks: self.tracks.clone(),
        }
    }

    fn is_active(&self) -> bool {
        matches!(
            self.controller.state(),
            PlaybackState::Playing | PlaybackState::Seeking | PlaybackState::Buffering
        )
    }

    fn on_gpu_context_lost(&mut self) {}
}
