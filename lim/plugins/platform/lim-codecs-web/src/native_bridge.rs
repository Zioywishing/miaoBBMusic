//! Strongly-typed Web `WebCodecs` + `AudioWorklet` (MessagePort transferable baseline — zero
//! COOP/COEP required) shell bridge and [`WebMediaBackendFactory`].

use std::collections::{HashMap, VecDeque};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};

use lim_codecs::demux::flv::FlvDemuxer;
use lim_codecs::demux::isobmff::IsobmffDemuxer;
use lim_codecs::demux::{DemuxEvent, DemuxInputOutcome, Demuxer};
use lim_codecs::{
    AudioClockSnapshot, AudioCodec, CodecBackendCapabilities, CodecError, CodecWakeupHook,
    EncodedPacket, FrameInfo, MediaBackendFactory, MediaCommand, MediaPlayerBackend,
    MediaPlayerConfig, MediaPlayerEvent, MediaPlayerSnapshot, OwnedPcmBlock, PlaybackController,
    PlaybackState, SyntheticMediaPlayer, TrackDescriptor, VideoCodec,
};
use lim_ui_core::skia_safe as sk;

/// Default maximum `VideoDecoder.decodeQueueSize` before applying backpressure.
pub const DEFAULT_MAX_WEB_DECODE_QUEUE_SIZE: u32 = 8;

/// Honest runtime WebCodecs / AudioWorklet tier reported by browser feature detection.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WebCodecRuntimeSupport {
    /// Whether `window.VideoDecoder` is available.
    pub webcodecs_video: bool,
    /// Whether `window.AudioDecoder` is available.
    pub webcodecs_audio: bool,
    /// Whether `AudioWorklet` MessagePort output is available.
    pub audio_worklet_message_port: bool,
    /// Whether the browser confirmed hardware-prefer acceleration for at least one codec
    /// (`false` means software WebCodecs fallback — never misreported as hardware!).
    pub hardware_accelerated: bool,
    /// Browser-verified supported video codecs.
    pub video_codecs: Vec<VideoCodec>,
    /// Browser-verified supported audio codecs.
    pub audio_codecs: Vec<AudioCodec>,
}

impl Default for WebCodecRuntimeSupport {
    fn default() -> Self {
        Self {
            webcodecs_video: true,
            webcodecs_audio: true,
            audio_worklet_message_port: true,
            hardware_accelerated: false,
            video_codecs: vec![VideoCodec::H264],
            audio_codecs: vec![AudioCodec::AacLc, AudioCodec::Opus],
        }
    }
}

/// Strongly-typed command polled by `shells/web/` for `WebCodecs` & `AudioWorklet`.
#[derive(Debug, Clone)]
pub enum WebCodecCommand {
    /// Configure browser `VideoDecoder`.
    ConfigureVideo {
        /// Session generation.
        session_gen: u64,
        /// Player instance ID.
        player_id: u64,
        /// Video codec.
        codec: VideoCodec,
        /// Coded dimensions `[width, height]`.
        coded_size: [u32; 2],
        /// Extradata (`avcC`/`hvcC`).
        codec_config: Arc<[u8]>,
    },
    /// Configure browser `AudioDecoder` + `AudioWorklet` MessagePort ring.
    ConfigureAudio {
        /// Session generation.
        session_gen: u64,
        /// Player instance ID.
        player_id: u64,
        /// Audio codec.
        codec: AudioCodec,
        /// Sample rate.
        sample_rate: u32,
        /// Channel count.
        channels: u16,
        /// Extradata (`AudioSpecificConfig`).
        codec_config: Arc<[u8]>,
    },
    /// Decode an encoded video/audio chunk via `EncodedVideoChunk` / `EncodedAudioChunk`.
    DecodeChunk {
        /// Session generation.
        session_gen: u64,
        /// Player instance ID.
        player_id: u64,
        /// `true` for video, `false` for audio.
        is_video: bool,
        /// Packet data and timing.
        packet: EncodedPacket,
    },
    /// Flush `VideoDecoder`/`AudioDecoder` at EOS to emit delayed B-frames.
    Drain {
        /// Session generation.
        session_gen: u64,
        /// Player instance ID.
        player_id: u64,
    },
    /// Reset decoders & flush `AudioWorklet` MessagePort queue on seek.
    Reset {
        /// Session generation.
        session_gen: u64,
        /// Player instance ID.
        player_id: u64,
        /// New stream epoch.
        stream_epoch: u64,
    },
    /// Play or pause `AudioContext` / `AudioWorklet`.
    SetPlaying {
        /// Session generation.
        session_gen: u64,
        /// Player instance ID.
        player_id: u64,
        /// `true` = play, `false` = pause.
        playing: bool,
    },
    /// Set `GainNode` linear volume `[0.0, 1.0]`.
    SetVolume {
        /// Session generation.
        session_gen: u64,
        /// Player instance ID.
        player_id: u64,
        /// Gain.
        volume: f32,
    },
    /// Close `VideoDecoder`/`AudioDecoder` and tear down `AudioWorkletNode`.
    Close {
        /// Session generation.
        session_gen: u64,
        /// Player instance ID.
        player_id: u64,
    },
}

/// WebGL2 Route B imported frame delivered from the browser shell (its JS `VideoFrame` has
/// ALREADY been closed by single-authority import in `WebGlTextureImporter`).
#[derive(Clone)]
pub struct WebImportedGlFrame {
    /// Player ID.
    pub player_id: u64,
    /// Session generation.
    pub session_gen: u64,
    /// Frame metadata.
    pub info: FrameInfo,
    /// Immutable Skia-owned GPU image.
    pub image: sk::Image,
}

struct WebBridgeState {
    session_gen: u64,
    support: WebCodecRuntimeSupport,
    max_decode_queue_size: u32,
    decode_queue_depth: HashMap<u64, u32>,
    commands: VecDeque<WebCodecCommand>,
    imported_frames: HashMap<u64, VecDeque<WebImportedGlFrame>>,
    audio_clocks: HashMap<u64, AudioClockSnapshot>,
    wakeup: Option<CodecWakeupHook>,
}

/// Strongly-typed bridge connecting `lim-codecs-web` to `shells/web/` (`WebCodecs` +
/// `AudioWorklet` MessagePort baseline).
#[derive(Clone)]
pub struct NativeWebCodecsBridge {
    next_player_id: Arc<AtomicU64>,
    state: Arc<Mutex<WebBridgeState>>,
}

impl Default for NativeWebCodecsBridge {
    fn default() -> Self {
        Self::new()
    }
}

impl NativeWebCodecsBridge {
    /// Creates a new [`NativeWebCodecsBridge`].
    #[must_use]
    pub fn new() -> Self {
        Self {
            next_player_id: Arc::new(AtomicU64::new(1)),
            state: Arc::new(Mutex::new(WebBridgeState {
                session_gen: 1,
                support: WebCodecRuntimeSupport::default(),
                max_decode_queue_size: DEFAULT_MAX_WEB_DECODE_QUEUE_SIZE,
                decode_queue_depth: HashMap::new(),
                commands: VecDeque::new(),
                imported_frames: HashMap::new(),
                audio_clocks: HashMap::new(),
                wakeup: None,
            })),
        }
    }

    /// Publishes honest browser capability probing results (`VideoDecoder.isConfigSupported`).
    pub fn set_runtime_support(&self, support: WebCodecRuntimeSupport) {
        self.state.lock().unwrap_or_else(|p| p.into_inner()).support = support;
    }

    /// Updates observed browser `VideoDecoder.decodeQueueSize` for bounded backpressure.
    pub fn report_decode_queue_size(&self, player_id: u64, queue_size: u32) {
        self.state
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .decode_queue_depth
            .insert(player_id, queue_size);
    }

    /// Installs or clears the wakeup hook fired when a decoded frame or clock arrives.
    pub fn set_wakeup_hook(&self, wakeup: Option<CodecWakeupHook>) {
        self.state.lock().unwrap_or_else(|p| p.into_inner()).wakeup = wakeup;
    }

    /// Advances the bridge session generation, fencing stale browser callbacks.
    pub fn reset_session(&self) -> u64 {
        let mut g = self.state.lock().unwrap_or_else(|p| p.into_inner());
        g.session_gen = g.session_gen.saturating_add(1);
        g.commands.clear();
        g.imported_frames.clear();
        g.audio_clocks.clear();
        g.decode_queue_depth.clear();
        g.session_gen
    }

    /// Drains up to `max` pending commands for the Web shell.
    pub fn poll_commands(&self, max: usize) -> Vec<WebCodecCommand> {
        let mut g = self.state.lock().unwrap_or_else(|p| p.into_inner());
        let n = max.min(g.commands.len());
        g.commands.drain(..n).collect()
    }

    /// Submits a WebGL2 Route B imported frame whose browser `VideoFrame` is already closed.
    pub fn push_imported_frame(&self, frame: WebImportedGlFrame) -> bool {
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

    /// Updates the player's `AudioWorklet` clock snapshot.
    pub fn update_audio_clock(&self, session_gen: u64, player_id: u64, clock: AudioClockSnapshot) {
        let mut g = self.state.lock().unwrap_or_else(|p| p.into_inner());
        if g.session_gen == session_gen {
            g.audio_clocks.insert(player_id, clock);
        }
    }

    fn is_backpressured(&self, player_id: u64) -> bool {
        let g = self.state.lock().unwrap_or_else(|p| p.into_inner());
        g.decode_queue_depth.get(&player_id).copied().unwrap_or(0) >= g.max_decode_queue_size
    }

    fn alloc_player(&self) -> (u64, u64) {
        let id = self.next_player_id.fetch_add(1, Ordering::Relaxed);
        let sgen = self.state.lock().unwrap_or_else(|p| p.into_inner()).session_gen;
        (id, sgen)
    }

    fn push_cmd(&self, cmd: WebCodecCommand) {
        self.state
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .commands
            .push_back(cmd);
    }

    fn pop_frame(&self, player_id: u64) -> Option<WebImportedGlFrame> {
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

/// Returns the process-global [`NativeWebCodecsBridge`].
pub fn global_web_codecs_bridge() -> &'static NativeWebCodecsBridge {
    static BRIDGE: OnceLock<NativeWebCodecsBridge> = OnceLock::new();
    BRIDGE.get_or_init(NativeWebCodecsBridge::new)
}

/// Factory creating Web `WebCodecs` + `AudioWorklet` players (injectable into
/// `CodecsAdapterStore` at the Web app entrypoint).
#[derive(Clone)]
pub struct WebMediaBackendFactory {
    bridge: NativeWebCodecsBridge,
}

impl Default for WebMediaBackendFactory {
    fn default() -> Self {
        Self::new(global_web_codecs_bridge().clone())
    }
}

impl WebMediaBackendFactory {
    /// Creates a factory backed by `bridge`.
    #[must_use]
    pub fn new(bridge: NativeWebCodecsBridge) -> Self {
        Self { bridge }
    }
}

impl MediaBackendFactory for WebMediaBackendFactory {
    fn capabilities(&self) -> CodecBackendCapabilities {
        let support = self
            .bridge
            .state
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .support
            .clone();
        CodecBackendCapabilities {
            backend_name: "web-webcodecs-audioworklet",
            hardware_accelerated: support.hardware_accelerated,
            video_codecs: support.video_codecs,
            audio_codecs: support.audio_codecs,
            min_playback_rate: 1.0,
            max_playback_rate: 1.0,
            pitch_preserving_rate: false,
            supports_pcm_tap: support.audio_worklet_message_port,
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
        Ok(Box::new(WebBridgeMediaPlayer::new(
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

/// Web media player piping pure-Rust demuxed packets through [`NativeWebCodecsBridge`].
pub struct WebBridgeMediaPlayer {
    bridge: NativeWebCodecsBridge,
    player_id: u64,
    session_gen: u64,
    format_hint: String,
    demuxers: HashMap<u32, AnyDemuxer>,
    video_tracks: HashMap<(u32, u32), bool>,
    audio_tracks: HashMap<(u32, u32), bool>,
    pending_packets: VecDeque<(bool, EncodedPacket)>,
    controller: PlaybackController,
    tracks: Vec<TrackDescriptor>,
    video_size: [u32; 2],
    events: VecDeque<MediaPlayerEvent>,
}

impl WebBridgeMediaPlayer {
    /// Creates a [`WebBridgeMediaPlayer`].
    pub fn new(
        bridge: NativeWebCodecsBridge,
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
            pending_packets: VecDeque::new(),
            controller,
            tracks: Vec::new(),
            video_size: [0, 0],
            events: VecDeque::new(),
        })
    }

    fn flush_pending_packets(&mut self) {
        while !self.bridge.is_backpressured(self.player_id) {
            let Some((is_video, pkt)) = self.pending_packets.pop_front() else {
                break;
            };
            self.bridge.push_cmd(WebCodecCommand::DecodeChunk {
                session_gen: self.session_gen,
                player_id: self.player_id,
                is_video,
                packet: pkt,
            });
        }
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
                    self.bridge.push_cmd(WebCodecCommand::ConfigureVideo {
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
                    self.bridge.push_cmd(WebCodecCommand::ConfigureAudio {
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
                self.pending_packets.push_back((is_video, pkt));
            }
        }
        self.flush_pending_packets();
        if eof_hit {
            self.bridge.push_cmd(WebCodecCommand::Drain {
                session_gen: self.session_gen,
                player_id: self.player_id,
            });
        }
        Ok(())
    }
}

impl MediaPlayerBackend for WebBridgeMediaPlayer {
    fn capabilities(&self) -> CodecBackendCapabilities {
        WebMediaBackendFactory::new(self.bridge.clone()).capabilities()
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
            MediaCommand::Play => self.bridge.push_cmd(WebCodecCommand::SetPlaying {
                session_gen: self.session_gen,
                player_id: self.player_id,
                playing: true,
            }),
            MediaCommand::Pause => self.bridge.push_cmd(WebCodecCommand::SetPlaying {
                session_gen: self.session_gen,
                player_id: self.player_id,
                playing: false,
            }),
            MediaCommand::Seek { .. } => {
                let epoch = self.controller.stream_epoch();
                self.pending_packets.clear();
                for d in self.demuxers.values_mut() {
                    d.as_mut().reset(epoch);
                }
                self.bridge.push_cmd(WebCodecCommand::Reset {
                    session_gen: self.session_gen,
                    player_id: self.player_id,
                    stream_epoch: epoch,
                });
            }
            MediaCommand::SetVolume(v) => self.bridge.push_cmd(WebCodecCommand::SetVolume {
                session_gen: self.session_gen,
                player_id: self.player_id,
                volume: v,
            }),
            MediaCommand::Close => {
                self.pending_packets.clear();
                self.bridge.push_cmd(WebCodecCommand::Close {
                    session_gen: self.session_gen,
                    player_id: self.player_id,
                });
            }
            MediaCommand::SetRate(_) => {}
        }
        Ok(())
    }

    fn step(&mut self, dt_secs: f64) -> Result<Option<(FrameInfo, sk::Image)>, CodecError> {
        if self.controller.state() == PlaybackState::Closed {
            return Ok(None);
        }
        self.flush_pending_packets();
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
        let caps = self.capabilities();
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
            hardware_accelerated: caps.hardware_accelerated,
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
