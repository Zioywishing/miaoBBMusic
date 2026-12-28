//! Optional deterministic procedural cinema frame and harmonic PCM generator implementing
//! [`VideoOutput`] and [`MediaPlayerBackend`] strictly for headless tests and explicit opt-in
//! synthetic testing (never masquerades as a hardware decoder).

use std::f32::consts::PI;
use std::sync::Arc;

use lim_ui_core::skia_safe as sk;

use crate::media::{CodecBackendCapabilities, OwnedPcmBlock};
use crate::pipeline::{
    MediaPlayerBackend, MediaPlayerConfig, MediaPlayerEvent, MediaPlayerSnapshot,
};
use crate::{
    CodecError, CodecWakeupHook, FrameInfo, MediaCommand, MediaTime, PlaybackController,
    PlaybackState, SeekMode, VideoColorInfo, VideoOutput,
};

/// Configuration for [`SyntheticCinemaOutput`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SyntheticCinemaConfig {
    /// Output frame width in pixels (`> 0`).
    pub width: u32,
    /// Output frame height in pixels (`> 0`).
    pub height: u32,
    /// Frame rate numerator (e.g. `24`).
    pub fps_num: u32,
    /// Frame rate denominator (e.g. `1`, or `1001` with `fps_num = 24000`).
    pub fps_den: u32,
    /// Total clip duration in seconds (`> 0.0`).
    pub duration_secs: f64,
    /// Audio PCM sample rate in Hz (e.g. `48_000`).
    pub sample_rate: u32,
}

impl Default for SyntheticCinemaConfig {
    fn default() -> Self {
        Self {
            width: 64,
            height: 36,
            fps_num: 24,
            fps_den: 1,
            duration_secs: 10.0,
            sample_rate: 48_000,
        }
    }
}

impl SyntheticCinemaConfig {
    /// Validates all fields of the synthetic cinema configuration.
    pub fn validate(&self) -> Result<(), CodecError> {
        if self.width == 0 || self.height == 0 {
            return Err(CodecError::InvalidConfig(
                "synthetic video width and height must be > 0",
            ));
        }
        if self.fps_num == 0 || self.fps_den == 0 {
            return Err(CodecError::InvalidConfig(
                "synthetic video fps_num and fps_den must be > 0",
            ));
        }
        if !self.duration_secs.is_finite() || self.duration_secs <= 0.0 {
            return Err(CodecError::InvalidConfig(
                "synthetic video duration_secs must be finite and > 0.0",
            ));
        }
        if self.sample_rate == 0 {
            return Err(CodecError::InvalidConfig(
                "synthetic audio sample_rate must be > 0",
            ));
        }
        Ok(())
    }
}

/// Deterministic procedural cinema backend implementing `VideoOutput<Frame = (FrameInfo, sk::Image)>`.
pub struct SyntheticCinemaOutput {
    config: SyntheticCinemaConfig,
    stream_epoch: u64,
    rate: f64,
    volume: f32,
    closed: bool,
    gpu_loss_count: u64,
    last_frame: Option<(u64, u64, FrameInfo, sk::Image)>,
}

impl SyntheticCinemaOutput {
    /// Creates a new deterministic synthetic cinema output starting at `stream_epoch = 1`.
    pub fn new(config: SyntheticCinemaConfig) -> Result<Self, CodecError> {
        config.validate()?;
        Ok(Self {
            config,
            stream_epoch: 1,
            rate: 1.0,
            volume: 1.0,
            closed: false,
            gpu_loss_count: 0,
            last_frame: None,
        })
    }

    /// Returns the active stream epoch.
    #[inline]
    pub fn stream_epoch(&self) -> u64 {
        self.stream_epoch
    }

    /// Returns how many times [`VideoOutput::on_gpu_context_lost`] has been invoked.
    #[inline]
    pub fn gpu_loss_count(&self) -> u64 {
        self.gpu_loss_count
    }

    /// Returns the total clip duration as an exact rational [`MediaTime`].
    pub fn duration(&self) -> Result<MediaTime, CodecError> {
        MediaTime::from_secs_f64(self.config.duration_secs, self.config.fps_num)
    }

    /// Generates deterministic stereo harmonic PCM samples centered on musical tones modulated by
    /// `pts`, suitable for testing [`crate::analysis::spectrum_32`].
    pub fn generate_pcm_block(
        &self,
        pts: MediaTime,
        frame_count: usize,
    ) -> Result<OwnedPcmBlock, CodecError> {
        if self.closed {
            return Err(CodecError::Closed);
        }
        pts.validate()?;
        if frame_count == 0 {
            return Err(CodecError::InvalidConfig("frame_count must be > 0"));
        }
        let t0 = pts.to_secs_f64()?;
        let sr = f64::from(self.config.sample_rate);
        let mut samples = Vec::with_capacity(frame_count * 2);
        for i in 0..frame_count {
            let t = (t0 + i as f64 / sr) as f32;
            let fundamental = (2.0 * PI * 440.0 * t).sin() * 0.55;
            let harmonic = (2.0 * PI * 1760.0 * t).sin() * 0.30;
            let bass = (2.0 * PI * 110.0 * t).sin() * 0.15;
            let sample = (fundamental + harmonic + bass) * self.volume;
            samples.push(sample);
            samples.push(sample * 0.95);
        }
        OwnedPcmBlock::new(pts, self.config.sample_rate, 2, samples)
    }

    fn render_frame_image(&self, frame_index: u64) -> Result<sk::Image, CodecError> {
        let w = self.config.width as usize;
        let h = self.config.height as usize;
        let row_bytes = w
            .checked_mul(4)
            .ok_or(CodecError::InvalidConfig("row byte overflow"))?;
        let total = row_bytes
            .checked_mul(h)
            .ok_or(CodecError::InvalidConfig("pixel buffer overflow"))?;
        let mut rgba = vec![0u8; total];

        let phase = (frame_index % 256) as f32 / 255.0;
        for y in 0..h {
            let fy = y as f32 / h.max(1) as f32;
            for x in 0..w {
                let fx = x as f32 / w.max(1) as f32;
                let r = (((fx + phase).fract()) * 255.0).round() as u8;
                let g = (((fy * 0.8 + phase * 0.5).fract()) * 255.0).round() as u8;
                let b = (((1.0 - fx * 0.6 + fy * 0.4 + phase * 0.25).fract()) * 255.0).round()
                    as u8;
                let off = (y * w + x) * 4;
                rgba[off] = r;
                rgba[off + 1] = g;
                rgba[off + 2] = b;
                rgba[off + 3] = 255;
            }
        }

        let w_i32 = i32::try_from(self.config.width)
            .map_err(|_| CodecError::InvalidConfig("width exceeds i32::MAX"))?;
        let h_i32 = i32::try_from(self.config.height)
            .map_err(|_| CodecError::InvalidConfig("height exceeds i32::MAX"))?;
        let info = sk::ImageInfo::new(
            (w_i32, h_i32),
            sk::ColorType::RGBA8888,
            sk::AlphaType::Opaque,
            sk::ColorSpace::new_srgb(),
        );
        sk::images::raster_from_data(&info, sk::Data::new_copy(&rgba), row_bytes).ok_or_else(|| {
            CodecError::DecodeFailed("failed to construct synthetic cinema SkImage".into())
        })
    }
}

impl VideoOutput for SyntheticCinemaOutput {
    type Frame = (FrameInfo, sk::Image);

    fn acquire_frame(&mut self, target: MediaTime) -> Result<Option<Self::Frame>, CodecError> {
        if self.closed {
            return Err(CodecError::Closed);
        }
        target.validate()?;
        if target.value < 0 {
            return Err(CodecError::InvalidTime("target timestamp must be >= 0"));
        }

        let secs = target.to_secs_f64()?.clamp(0.0, self.config.duration_secs);
        let fps = f64::from(self.config.fps_num) / f64::from(self.config.fps_den);
        let frame_index = (secs * fps).floor().max(0.0) as u64;
        let serial = frame_index + 1;

        if let Some((cached_epoch, cached_serial, cached_info, cached_img)) = &self.last_frame
            && *cached_epoch == self.stream_epoch
            && *cached_serial == serial
        {
            return Ok(Some((*cached_info, cached_img.clone())));
        }

        let pts = MediaTime {
            value: (frame_index as i64).saturating_mul(i64::from(self.config.fps_den)),
            timescale: self.config.fps_num,
        };
        let duration = Some(MediaTime {
            value: i64::from(self.config.fps_den),
            timescale: self.config.fps_num,
        });
        let info = FrameInfo {
            stream_epoch: self.stream_epoch,
            serial,
            pts,
            duration,
            coded_size: [self.config.width, self.config.height],
            display_size: [self.config.width, self.config.height],
            color: VideoColorInfo::srgb_full(),
        };
        let image = self.render_frame_image(frame_index)?;
        self.last_frame = Some((self.stream_epoch, serial, info, image.clone()));
        Ok(Some((info, image)))
    }

    fn on_command(&mut self, cmd: MediaCommand) -> Result<(), CodecError> {
        if self.closed {
            return Err(CodecError::Closed);
        }
        match cmd {
            MediaCommand::Play | MediaCommand::Pause => Ok(()),
            MediaCommand::Seek { position, mode: _ } => {
                position.validate()?;
                if position.value < 0 {
                    return Err(CodecError::InvalidTime("seek position must be >= 0"));
                }
                self.stream_epoch = self.stream_epoch.saturating_add(1);
                self.last_frame = None;
                Ok(())
            }
            MediaCommand::SetRate(rate) => {
                if !rate.is_finite() || rate <= 0.0 {
                    return Err(CodecError::InvalidRate(rate));
                }
                self.rate = rate;
                Ok(())
            }
            MediaCommand::SetVolume(volume) => {
                if !volume.is_finite() || !(0.0..=1.0).contains(&volume) {
                    return Err(CodecError::InvalidVolume(volume));
                }
                self.volume = volume;
                Ok(())
            }
            MediaCommand::Close => {
                self.closed = true;
                self.last_frame = None;
                Ok(())
            }
        }
    }

    fn on_gpu_context_lost(&mut self) {
        self.gpu_loss_count = self.gpu_loss_count.saturating_add(1);
        self.last_frame = None;
    }
}

/// Optional [`MediaPlayerBackend`] adapter wrapping [`SyntheticCinemaOutput`] strictly for
/// deterministic unit/adapter tests (honestly reports `hardware_accelerated: false`).
pub struct SyntheticMediaPlayer {
    output: SyntheticCinemaOutput,
    controller: PlaybackController,
    seed: u64,
    duration_secs: f64,
    last_pcm: Option<OwnedPcmBlock>,
    last_emitted_serial: Option<(u64, u64)>,
}

impl SyntheticMediaPlayer {
    /// Creates a deterministic synthetic media player from `config`.
    pub fn from_config(config: &MediaPlayerConfig) -> Result<Self, CodecError> {
        let width = if config.width > 0 { config.width } else { 64 };
        let height = if config.height > 0 { config.height } else { 36 };
        let duration_secs = if config.duration_secs > 0.0 {
            config.duration_secs
        } else {
            10.0
        };
        let fps = if config.fps > 0.0 { config.fps } else { 24.0 };
        let (fps_num, fps_den) = if (fps - fps.round()).abs() < 1e-6 {
            (fps.round() as u32, 1)
        } else {
            ((fps * 1000.0).round() as u32, 1000)
        };
        let output = SyntheticCinemaOutput::new(SyntheticCinemaConfig {
            width,
            height,
            fps_num,
            fps_den,
            duration_secs,
            sample_rate: 48_000,
        })?;
        let dur = output.duration()?;
        let mut controller = PlaybackController::new();
        controller.set_supported_rate_range(0.25, 4.0)?;
        controller.set_looping(config.looping);
        controller.mark_ready(Some(dur))?;
        if config.autoplay {
            controller.apply_command(MediaCommand::Play)?;
        }
        Ok(Self {
            output,
            controller,
            seed: config.seed,
            duration_secs,
            last_pcm: None,
            last_emitted_serial: None,
        })
    }

    fn sync_output_epoch(&mut self, target: MediaTime) -> Result<(), CodecError> {
        while self.output.stream_epoch() < self.controller.stream_epoch() {
            self.output.on_command(MediaCommand::Seek {
                position: target,
                mode: SeekMode::Exact,
            })?;
        }
        Ok(())
    }
}

impl MediaPlayerBackend for SyntheticMediaPlayer {
    fn capabilities(&self) -> CodecBackendCapabilities {
        CodecBackendCapabilities {
            backend_name: "synthetic-cinema",
            hardware_accelerated: false,
            video_codecs: Vec::new(),
            audio_codecs: Vec::new(),
            min_playback_rate: 0.25,
            max_playback_rate: 4.0,
            pitch_preserving_rate: false,
            supports_pcm_tap: true,
            gpu_blit_owned: false,
        }
    }

    fn set_wakeup_hook(&mut self, _wakeup: Option<CodecWakeupHook>) {}

    fn push_bytes(&mut self, _source_id: u32, _bytes: Arc<[u8]>) -> Result<usize, CodecError> {
        Err(CodecError::Unsupported(
            "SyntheticMediaPlayer does not consume container bytes",
        ))
    }

    fn signal_eof(&mut self, _source_id: u32) -> Result<(), CodecError> {
        Ok(())
    }

    fn apply_command(&mut self, cmd: MediaCommand) -> Result<(), CodecError> {
        self.controller.apply_command(cmd)?;
        self.output.on_command(cmd)?;
        if matches!(cmd, MediaCommand::Seek { .. } | MediaCommand::Close) {
            self.last_emitted_serial = None;
        }
        let pos = self.controller.position();
        if self.controller.state() != PlaybackState::Closed {
            self.sync_output_epoch(pos)?;
        }
        Ok(())
    }

    fn step(&mut self, dt_secs: f64) -> Result<Option<(FrameInfo, sk::Image)>, CodecError> {
        if self.controller.state() == PlaybackState::Closed {
            return Ok(None);
        }
        let _ = self.controller.advance_clock(dt_secs)?;
        let pos = self.controller.position();
        self.sync_output_epoch(pos)?;
        let Some((info, img)) = self.output.acquire_frame(pos)? else {
            return Ok(None);
        };
        if self.last_emitted_serial == Some((info.stream_epoch, info.serial)) {
            return Ok(None);
        }
        let _ = self.controller.accept_frame(&info)?;
        self.last_emitted_serial = Some((info.stream_epoch, info.serial));
        let seed_offset = (self.seed % 997) as f64 * 0.013;
        let pcm_pts = MediaTime::from_secs_f64(info.pts.to_secs_f64()? + seed_offset, 90_000)?;
        self.last_pcm = Some(self.output.generate_pcm_block(pcm_pts, 1024)?);
        Ok(Some((info, img)))
    }

    fn poll_pcm_for_analysis(&mut self) -> Option<OwnedPcmBlock> {
        self.last_pcm.take()
    }

    fn poll_events(&mut self, _max: usize) -> Vec<MediaPlayerEvent> {
        Vec::new()
    }

    fn snapshot(&self) -> MediaPlayerSnapshot {
        MediaPlayerSnapshot {
            state: self.controller.state(),
            playing: self.controller.state() == PlaybackState::Playing,
            time_secs: self.controller.position_secs(),
            duration_secs: self.duration_secs,
            rate: self.controller.rate(),
            volume: self.controller.volume(),
            stream_epoch: self.controller.stream_epoch(),
            video_size: [self.output.config.width, self.output.config.height],
            hardware_accelerated: false,
            tracks: Vec::new(),
        }
    }

    fn is_active(&self) -> bool {
        matches!(
            self.controller.state(),
            PlaybackState::Playing | PlaybackState::Seeking | PlaybackState::Buffering
        )
    }

    fn on_gpu_context_lost(&mut self) {
        self.output.on_gpu_context_lost();
        self.last_emitted_serial = None;
        let pos = self.controller.position();
        let _ = self.controller.apply_command(MediaCommand::Seek {
            position: pos,
            mode: SeekMode::Exact,
        });
    }
}
