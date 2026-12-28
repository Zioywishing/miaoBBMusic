//! End-to-end macOS hardware media player pipeline (`IsobmffDemuxer` / `FlvDemuxer` +
//! `VtVideoDecoder` + `AudioToolboxDecoder` + `CoreAudioUnitSink`) and [`AppleMediaBackendFactory`]
//! injected into `lim-codecs-rquickjs` / `lim-codecs-mlua` at the app entrypoint.

#![cfg(target_os = "macos")]

use std::collections::{HashMap, VecDeque};
use std::sync::Arc;

use lim_codecs::demux::flv::FlvDemuxer;
use lim_codecs::demux::isobmff::IsobmffDemuxer;
use lim_codecs::demux::{DemuxEvent, DemuxInputOutcome, Demuxer};
use lim_codecs::{
    AudioCodec, AudioDecoder, AudioSink, CodecBackendCapabilities, CodecError, CodecWakeupHook,
    DecoderSubmitOutcome, EncodedPacket, FrameAcceptOutcome, FrameInfo, MediaBackendFactory,
    MediaCommand, MediaPlayerBackend, MediaPlayerConfig, MediaPlayerEvent, MediaPlayerSnapshot,
    OwnedPcmBlock, PlaybackController, PlaybackState, SyntheticMediaPlayer, TrackDescriptor,
    VideoCodec, VideoDecoder,
};
use lim_ui_core::skia_safe as sk;

use crate::audiotoolbox::{AudioToolboxDecoder, CoreAudioUnitSink};
use crate::native_apple::OwnedCvPixelBuffer;
use crate::videotoolbox::{VtDecodedFrame, VtVideoDecoder};

/// Factory creating real macOS hardware players (`VideoToolbox` + `AudioToolbox` + `AudioUnit`),
/// or [`SyntheticMediaPlayer`] only when explicitly requested via `format_hint == "synthetic"`.
#[derive(Debug, Default, Clone, Copy)]
pub struct AppleMediaBackendFactory {
    /// Whether to disable opening the physical speaker device (useful in headless CI tests).
    pub headless_audio: bool,
    /// When `true`, `step()` defers `CVPixelBuffer` conversion to [`MediaPlayerBackend::import_gpu_frame`]
    /// so macOS Metal hosts execute true zero-CPU-readback Route B blits during `HostApp::on_gpu_import`.
    pub prefer_gpu_import: bool,
}

impl AppleMediaBackendFactory {
    /// Returns the certified macOS hardware capabilities (1.0× rate certified; H.264/HEVC + AAC-LC).
    #[must_use]
    pub fn certified_capabilities() -> CodecBackendCapabilities {
        CodecBackendCapabilities {
            backend_name: "apple-videotoolbox-audiounit",
            hardware_accelerated: true,
            video_codecs: vec![VideoCodec::H264, VideoCodec::Hevc],
            audio_codecs: vec![AudioCodec::AacLc, AudioCodec::PcmF32],
            min_playback_rate: 1.0,
            max_playback_rate: 1.0,
            pitch_preserving_rate: false,
            supports_pcm_tap: true,
            gpu_blit_owned: cfg!(feature = "metal"),
        }
    }
}

impl MediaBackendFactory for AppleMediaBackendFactory {
    fn capabilities(&self) -> CodecBackendCapabilities {
        Self::certified_capabilities()
    }

    fn create_player(
        &self,
        config: &MediaPlayerConfig,
    ) -> Result<Box<dyn MediaPlayerBackend>, CodecError> {
        if config.format_hint == "synthetic" {
            return Ok(Box::new(SyntheticMediaPlayer::from_config(config)?));
        }
        Ok(Box::new(ApplePacketMediaPlayer::new_with_options(
            config,
            self.headless_audio,
            self.prefer_gpu_import,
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

type PixelBufferImporterFn = Box<dyn FnMut(&OwnedCvPixelBuffer) -> Result<sk::Image, CodecError>>;

/// Real macOS packet-level media player combining streaming pure-Rust demuxers (`fMP4`/`DASH`/
/// `MP4`/`FLV`) with `VideoToolbox` hardware decode and `AudioToolbox`/`AudioUnit` audio output.
pub struct ApplePacketMediaPlayer {
    format_hint: String,
    demuxers: HashMap<u32, AnyDemuxer>,
    video_tracks: HashMap<(u32, u32), bool>,
    audio_tracks: HashMap<(u32, u32), bool>,
    video_decoder: VtVideoDecoder,
    audio_decoder: AudioToolboxDecoder,
    audio_sink: Option<CoreAudioUnitSink>,
    headless_audio: bool,
    controller: PlaybackController,
    pending_video_pkts: VecDeque<EncodedPacket>,
    pending_audio_pkts: VecDeque<EncodedPacket>,
    pending_pcm: VecDeque<(OwnedPcmBlock, usize)>,
    ready_frames: VecDeque<VtDecodedFrame>,
    events: VecDeque<MediaPlayerEvent>,
    tracks: Vec<TrackDescriptor>,
    video_size: [u32; 2],
    last_pcm_tap: Option<OwnedPcmBlock>,
    wakeup: Option<CodecWakeupHook>,
    gpu_importer_fn: Option<PixelBufferImporterFn>,
    prefer_gpu_import: bool,
    pending_gpu_frame: Option<VtDecodedFrame>,
}

impl ApplePacketMediaPlayer {
    /// Creates a new [`ApplePacketMediaPlayer`] with immediate raster/custom-importer conversion.
    pub fn new(config: &MediaPlayerConfig, headless_audio: bool) -> Result<Self, CodecError> {
        Self::new_with_options(config, headless_audio, false)
    }

    /// Creates a new [`ApplePacketMediaPlayer`], optionally deferring `CVPixelBuffer` conversion
    /// to [`MediaPlayerBackend::import_gpu_frame`] for zero-CPU-readback Metal Route B hosts.
    pub fn new_with_options(
        config: &MediaPlayerConfig,
        headless_audio: bool,
        prefer_gpu_import: bool,
    ) -> Result<Self, CodecError> {
        let mut controller = PlaybackController::new();
        controller.set_looping(config.looping);
        controller.open(None)?;
        if config.autoplay {
            controller.apply_command(MediaCommand::Play)?;
        }
        let initial_epoch = controller.stream_epoch();
        let mut video_decoder = VtVideoDecoder::new();
        let _ = video_decoder.reset(initial_epoch);
        let mut audio_decoder = AudioToolboxDecoder::new();
        let _ = audio_decoder.reset(initial_epoch);
        Ok(Self {
            format_hint: config.format_hint.clone(),
            demuxers: HashMap::new(),
            video_tracks: HashMap::new(),
            audio_tracks: HashMap::new(),
            video_decoder,
            audio_decoder,
            audio_sink: if headless_audio {
                None
            } else {
                Some(CoreAudioUnitSink::new())
            },
            headless_audio,
            controller,
            pending_video_pkts: VecDeque::new(),
            pending_audio_pkts: VecDeque::new(),
            pending_pcm: VecDeque::new(),
            ready_frames: VecDeque::new(),
            events: VecDeque::new(),
            tracks: Vec::new(),
            video_size: [0, 0],
            last_pcm_tap: None,
            wakeup: None,
            gpu_importer_fn: None,
            prefer_gpu_import,
            pending_gpu_frame: None,
        })
    }

    /// Installs a scoped GPU Route B importer converting `OwnedCvPixelBuffer` into a Metal
    /// `skia_safe::Image` (zero CPU pixel readback). When absent (e.g. headless raster tests),
    /// falls back cleanly to CPU raster upload from the locked `CVPixelBuffer`.
    pub fn set_gpu_pixel_buffer_importer(
        &mut self,
        importer: impl FnMut(&OwnedCvPixelBuffer) -> Result<sk::Image, CodecError> + 'static,
    ) {
        self.gpu_importer_fn = Some(Box::new(importer));
    }

    fn ensure_demuxer(&mut self, source_id: u32, probe: &[u8]) -> &mut AnyDemuxer {
        let epoch = self.controller.stream_epoch();
        let format_hint = self.format_hint.clone();
        self.demuxers.entry(source_id).or_insert_with(|| {
            let is_flv = format_hint.eq_ignore_ascii_case("flv")
                || (probe.len() >= 3 && &probe[0..3] == b"FLV");
            let mut demux = if is_flv {
                AnyDemuxer::Flv(FlvDemuxer::new(source_id))
            } else {
                AnyDemuxer::Isobmff(Box::new(IsobmffDemuxer::new(source_id)))
            };
            demux.as_mut().reset(epoch);
            demux
        })
    }

    fn drain_demuxer(&mut self, source_id: u32) -> Result<(), CodecError> {
        let mut discovered = Vec::new();
        let mut packets = Vec::new();
        let mut extra_events = Vec::new();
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
                    }) => extra_events.push(MediaPlayerEvent::SeekRangeRequired {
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

        if !discovered.is_empty() {
            for desc in &discovered {
                match desc {
                    TrackDescriptor::Video(v) => {
                        self.video_tracks.insert((v.source_id, v.track_id), true);
                        self.video_size = v.display_size;
                        self.video_decoder.configure(v.clone())?;
                        if let Some(dur) = v.duration {
                            let _ = self.controller.mark_ready(Some(dur));
                        } else {
                            let _ = self.controller.mark_ready(None);
                        }
                    }
                    TrackDescriptor::Audio(a) => {
                        self.audio_tracks.insert((a.source_id, a.track_id), true);
                        self.audio_decoder.configure(a.clone())?;
                        if !self.headless_audio
                            && let Some(sink) = &mut self.audio_sink
                        {
                            let _ = sink.configure(a.sample_rate, a.channels);
                            let _ = sink.set_volume(self.controller.volume());
                            if self.controller.state() == PlaybackState::Playing {
                                let _ = sink.start();
                            }
                        }
                        if let Some(dur) = a.duration {
                            let _ = self.controller.mark_ready(Some(dur));
                        } else {
                            let _ = self.controller.mark_ready(None);
                        }
                    }
                }
                self.tracks.retain(|t| t.track_key() != desc.track_key());
                self.tracks.push(desc.clone());
            }
            self.events.push_back(MediaPlayerEvent::TracksDiscovered {
                tracks: self.tracks.clone(),
            });
        }

        self.events.extend(extra_events);

        for pkt in packets {
            let key = (pkt.source_id, pkt.track_id);
            if self.video_tracks.contains_key(&key) {
                self.pending_video_pkts.push_back(pkt);
            } else if self.audio_tracks.contains_key(&key) {
                self.pending_audio_pkts.push_back(pkt);
            }
        }

        self.pump_decoders()?;
        if eof_hit {
            let _ = self.video_decoder.drain();
            let _ = self.audio_decoder.drain();
            self.pump_decoders()?;
        }
        Ok(())
    }

    fn pump_decoders(&mut self) -> Result<(), CodecError> {
        while let Some(pkt) = self.pending_video_pkts.front().cloned() {
            match self.video_decoder.submit_packet(pkt)? {
                DecoderSubmitOutcome::Accepted => {
                    self.pending_video_pkts.pop_front();
                }
                DecoderSubmitOutcome::Backpressure => break,
            }
        }
        while let Some(pkt) = self.pending_audio_pkts.front().cloned() {
            match self.audio_decoder.submit_packet(pkt)? {
                DecoderSubmitOutcome::Accepted => {
                    self.pending_audio_pkts.pop_front();
                }
                DecoderSubmitOutcome::Backpressure => break,
            }
        }
        while let Some(frame) = self.video_decoder.poll_frame()? {
            self.ready_frames.push_back(frame);
        }
        while let Some(pcm) = self.audio_decoder.poll_pcm()? {
            self.last_pcm_tap = Some(pcm.clone());
            if self.audio_sink.is_some() {
                self.pending_pcm.push_back((pcm, 0));
            }
        }
        if let Some(sink) = &mut self.audio_sink {
            while let Some((block, offset)) = self.pending_pcm.front_mut() {
                let accepted = sink.enqueue_pcm(block, *offset)?;
                *offset += accepted;
                if *offset >= block.frames {
                    self.pending_pcm.pop_front();
                } else {
                    break;
                }
            }
        }
        Ok(())
    }

    fn convert_pixel_buffer(&mut self, pb: &OwnedCvPixelBuffer) -> Result<sk::Image, CodecError> {
        if let Some(importer) = &mut self.gpu_importer_fn {
            return importer(pb);
        }
        // Headless CPU fallback: read locked BGRA rows safely.
        let w = pb.width();
        let h = pb.height();
        let info = sk::ImageInfo::new(
            (w as i32, h as i32),
            sk::ColorType::BGRA8888,
            sk::AlphaType::Premul,
            sk::ColorSpace::new_srgb(),
        );
        let row_bytes = w * 4;
        let mut pixels = vec![0u8; row_bytes * h];
        // SAFETY: Lock/copy/unlock BGRA pixel buffer when no Metal GPU importer is attached.
        unsafe {
            #[link(name = "CoreVideo", kind = "framework")]
            unsafe extern "C" {
                fn CVPixelBufferLockBaseAddress(pb: *mut std::ffi::c_void, flags: u64) -> i32;
                fn CVPixelBufferUnlockBaseAddress(pb: *mut std::ffi::c_void, flags: u64) -> i32;
                fn CVPixelBufferGetBaseAddress(pb: *mut std::ffi::c_void) -> *mut std::ffi::c_void;
                fn CVPixelBufferGetBytesPerRow(pb: *mut std::ffi::c_void) -> usize;
            }
            if CVPixelBufferLockBaseAddress(pb.as_raw(), 1) == 0 {
                let base = CVPixelBufferGetBaseAddress(pb.as_raw()) as *const u8;
                let stride = CVPixelBufferGetBytesPerRow(pb.as_raw());
                if !base.is_null() && stride >= row_bytes {
                    for y in 0..h {
                        std::ptr::copy_nonoverlapping(
                            base.add(y * stride),
                            pixels.as_mut_ptr().add(y * row_bytes),
                            row_bytes,
                        );
                    }
                }
                let _ = CVPixelBufferUnlockBaseAddress(pb.as_raw(), 1);
            }
        }
        sk::images::raster_from_data(&info, sk::Data::new_copy(&pixels), row_bytes).ok_or_else(
            || CodecError::DecodeFailed("failed to wrap raster CVPixelBuffer SkImage".into()),
        )
    }
}

impl MediaPlayerBackend for ApplePacketMediaPlayer {
    fn capabilities(&self) -> CodecBackendCapabilities {
        AppleMediaBackendFactory::certified_capabilities()
    }

    fn set_wakeup_hook(&mut self, wakeup: Option<CodecWakeupHook>) {
        self.wakeup = wakeup.clone();
        self.video_decoder.set_wakeup_hook(wakeup.clone());
        self.audio_decoder.set_wakeup_hook(wakeup);
    }

    fn push_bytes(&mut self, source_id: u32, bytes: Arc<[u8]>) -> Result<usize, CodecError> {
        if self.controller.state() == PlaybackState::Closed {
            return Err(CodecError::Closed);
        }
        let demux = self.ensure_demuxer(source_id, &bytes);
        let consumed = match demux.as_mut().push_bytes(&bytes)? {
            DemuxInputOutcome::Consumed { bytes } | DemuxInputOutcome::Partial { bytes } => bytes,
            DemuxInputOutcome::Backpressure => 0,
        };
        self.drain_demuxer(source_id)?;
        Ok(consumed)
    }

    fn signal_eof(&mut self, source_id: u32) -> Result<(), CodecError> {
        if let Some(demux) = self.demuxers.get_mut(&source_id) {
            demux.as_mut().signal_eof();
        }
        self.drain_demuxer(source_id)
    }

    fn apply_command(&mut self, cmd: MediaCommand) -> Result<(), CodecError> {
        self.controller.apply_command(cmd)?;
        match cmd {
            MediaCommand::Play => {
                if let Some(sink) = &mut self.audio_sink {
                    let _ = sink.start();
                }
            }
            MediaCommand::Pause => {
                if let Some(sink) = &mut self.audio_sink {
                    let _ = sink.pause();
                }
            }
            MediaCommand::Seek { .. } => {
                let epoch = self.controller.stream_epoch();
                self.pending_video_pkts.clear();
                self.pending_audio_pkts.clear();
                self.pending_pcm.clear();
                self.ready_frames.clear();
                self.pending_gpu_frame = None;
                let _ = self.video_decoder.reset(epoch);
                let _ = self.audio_decoder.reset(epoch);
                if let Some(sink) = &mut self.audio_sink {
                    sink.flush();
                }
                for demux in self.demuxers.values_mut() {
                    demux.as_mut().reset(epoch);
                }
            }
            MediaCommand::SetVolume(v) => {
                if let Some(sink) = &mut self.audio_sink {
                    sink.set_volume(v)?;
                }
            }
            MediaCommand::SetRate(r) => {
                if let Some(sink) = &mut self.audio_sink {
                    sink.set_rate(r)?;
                }
            }
            MediaCommand::Close => {
                self.video_decoder.close();
                self.audio_decoder.close();
                if let Some(sink) = &mut self.audio_sink {
                    sink.close();
                }
                self.ready_frames.clear();
            }
        }
        self.events.push_back(MediaPlayerEvent::StateChanged {
            state: self.controller.state(),
            stream_epoch: self.controller.stream_epoch(),
        });
        Ok(())
    }

    fn step(&mut self, dt_secs: f64) -> Result<Option<(FrameInfo, sk::Image)>, CodecError> {
        if self.controller.state() == PlaybackState::Closed {
            return Ok(None);
        }
        self.pump_decoders()?;

        // Synchronize clock from authoritative hardware audio sink if actively playing audio;
        // otherwise advance the high-precision anchored clock.
        if let Some(clk) = self.audio_sink.as_ref().and_then(AudioSink::clock)
            && clk.running
        {
            self.controller.sync_external_clock(clk.presented_pts)?;
        } else {
            let _ = self.controller.advance_clock(dt_secs)?;
        }

        let target = self.controller.position();
        let active_epoch = self.controller.stream_epoch();
        let mut chosen: Option<VtDecodedFrame> = None;

        while let Some(front) = self.ready_frames.front() {
            if front.info.stream_epoch != active_epoch {
                self.ready_frames.pop_front();
                continue;
            }
            if front.info.pts.checked_cmp(target)? != std::cmp::Ordering::Greater
                || chosen.is_none()
            {
                let f = self.ready_frames.pop_front().expect("front");
                match self.controller.accept_frame(&f.info)? {
                    FrameAcceptOutcome::Accepted => {
                        chosen = Some(f);
                    }
                    FrameAcceptOutcome::DroppedPreSeek | FrameAcceptOutcome::DuplicateSkipped => {}
                }
                if chosen
                    .as_ref()
                    .is_some_and(|c| c.info.pts.checked_cmp(target).ok() == Some(std::cmp::Ordering::Greater))
                {
                    break;
                }
            } else {
                break;
            }
        }

        if let Some(frame) = chosen {
            if self.prefer_gpu_import && self.gpu_importer_fn.is_none() {
                self.pending_gpu_frame = Some(frame);
                return Ok(None);
            }
            let img = self.convert_pixel_buffer(&frame.pixel_buffer)?;
            return Ok(Some((frame.info, img)));
        }
        Ok(None)
    }

    fn import_gpu_frame(
        &mut self,
        importer: &mut lim_codecs::GpuFrameImporter<'_>,
    ) -> Result<Option<(FrameInfo, sk::Image)>, CodecError> {
        let Some(frame) = self.pending_gpu_frame.take() else {
            return Ok(None);
        };
        if let Some(res) = importer(&frame.pixel_buffer) {
            return Ok(Some((frame.info, res?)));
        }
        let img = self.convert_pixel_buffer(&frame.pixel_buffer)?;
        Ok(Some((frame.info, img)))
    }

    fn poll_pcm_for_analysis(&mut self) -> Option<OwnedPcmBlock> {
        if let Some(sink) = &mut self.audio_sink
            && let Some(tap) = sink.read_pcm_tap(1024)
        {
            return Some(tap);
        }
        self.last_pcm_tap.take()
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

    fn on_gpu_context_lost(&mut self) {
        self.ready_frames.clear();
        self.pending_gpu_frame = None;
    }
}

/// Reusable macOS Metal Route B bridge owned by the application entrypoint and passed into
/// `CodecsAdapterStore::import_gpu_frames` during `HostApp::on_gpu_import`.
#[cfg(feature = "metal")]
pub struct AppleMetalGpuBridge {
    importer: crate::MetalExternalTextureImporter,
    cache: Option<crate::CvMetalTextureCacheBridge>,
}

#[cfg(feature = "metal")]
impl Default for AppleMetalGpuBridge {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(feature = "metal")]
impl AppleMetalGpuBridge {
    /// Creates a new [`AppleMetalGpuBridge`].
    #[must_use]
    pub fn new() -> Self {
        Self {
            importer: crate::MetalExternalTextureImporter::new(),
            cache: None,
        }
    }

    /// Discards cached GPU staging surface and CoreVideo texture cache on GPU context loss.
    pub fn on_gpu_context_lost(&mut self) {
        self.importer.on_gpu_context_lost();
        self.cache = None;
    }

    /// Attempts to import a `'static` native frame payload from `MediaPlayerBackend::import_gpu_frame`
    /// via zero-CPU-readback Metal Route B.
    pub fn import_any(
        &mut self,
        ctx: &mut sk::gpu::DirectContext,
        queue: &metal::CommandQueueRef,
        payload: &dyn std::any::Any,
    ) -> Option<Result<sk::Image, CodecError>> {
        let pb = payload.downcast_ref::<OwnedCvPixelBuffer>()?;
        let cache = match self.cache.as_ref() {
            Some(c) => c,
            None => match crate::CvMetalTextureCacheBridge::from_metal_device(queue.device()) {
                Ok(c) => self.cache.insert(c),
                Err(e) => return Some(Err(e)),
            },
        };
        let res = self
            .importer
            .import_cv_pixel_buffer(ctx, queue, cache, pb, Some(sk::ColorSpace::new_srgb()))
            .map(|(img, _receipt)| img);
        Some(res)
    }
}
