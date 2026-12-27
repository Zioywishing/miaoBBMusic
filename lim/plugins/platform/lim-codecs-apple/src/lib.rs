//! Apple hardware video decode backend (`AVFoundation` / `CoreVideo` / `Metal`) feeding
//! `lim-ui-core`'s single unified `skia_safe::Image` rendering pipeline (`DrawOp::Image` +
//! `Slot<Option<sk::Image>>` + `DrawOp::Backdrop`).
//!
//! All external GPU frames follow verified **Route B** (`borrow_texture_from` -> GPU-to-GPU blit
//! into a reusable Skia-owned `gpu::surfaces::render_target` -> `image_snapshot()` with strictly
//! distinct `unique_id()` -> async `MTLCommandBuffer` FIFO completion handler releasing the
//! `CVMetalTexture` / `CVPixelBuffer` without `SyncCpu::Yes` stalls).

#[cfg(target_os = "macos")]
pub mod audiotoolbox;
#[cfg(all(target_os = "macos", feature = "metal"))]
pub mod metal_importer;
#[cfg(target_os = "macos")]
pub mod native_apple;
#[cfg(target_os = "macos")]
pub mod player;
#[cfg(target_os = "macos")]
pub mod videotoolbox;

use std::collections::{HashMap, VecDeque};
use std::fmt;

use lim_ui_core::skia_safe as sk;
use lim_codecs::{
    ExternalTextureId, FrameAvailable, FrameInfo, MediaCommand, MediaTime, PlaybackController,
    PlaybackState, SyntheticCinemaConfig, SyntheticCinemaOutput, CodecError, VideoOutput,
};

#[cfg(target_os = "macos")]
pub use audiotoolbox::{AudioToolboxDecoder, CoreAudioUnitSink, SpscPcmRing};
#[cfg(all(target_os = "macos", feature = "metal"))]
pub use metal_importer::{MetalExternalTextureImporter, MetalImportReceipt};
#[cfg(target_os = "macos")]
pub use native_apple::{
    AvPlayerVideoDecoder, CMTime, CvMetalTextureCacheBridge, K_CV_PIXEL_FORMAT_TYPE_32BGRA,
    MTL_PIXEL_FORMAT_BGRA8_UNORM, OwnedCvMetalTexture, OwnedCvPixelBuffer,
};
#[cfg(all(target_os = "macos", feature = "metal"))]
pub use player::AppleMetalGpuBridge;
#[cfg(target_os = "macos")]
pub use player::{AppleMediaBackendFactory, ApplePacketMediaPlayer};
#[cfg(target_os = "macos")]
pub use videotoolbox::{VtDecodedFrame, VtVideoDecoder};

/// Honest hardware import and decoder capability declaration per Blueprint Section 12.4.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ImportCapability {
    /// Whether external hardware frames are sampled with physical zero-copy (`false` for Route B).
    pub zero_copy: bool,
    /// Whether external hardware frames are GPU-blitted into Skia-owned immutable textures (`true`
    /// for Route B, zero CPU readback).
    pub gpu_blit_owned: bool,
    /// Whether this backend can expose a bounded PCM audio tap for decoupled spectrum analysis.
    pub supports_pcm_tap: bool,
    /// Whether this backend supports frame-accurate exact seeking.
    pub supports_exact_seek: bool,
}

impl ImportCapability {
    /// Returns the verified Apple Route B capability profile (`AVFoundation` + `CVMetalTextureCache`
    /// -> Skia-owned Metal staging blit).
    pub const fn apple_route_b() -> Self {
        Self {
            zero_copy: false,
            gpu_blit_owned: true,
            supports_pcm_tap: true,
            supports_exact_seek: true,
        }
    }
}

/// Errors returned by [`ExternalTextureRegistry`] lifecycle operations.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TextureError {
    /// Referenced [`ExternalTextureId`] does not exist or its generation is stale.
    InvalidHandle(ExternalTextureId),
    /// Attempted to unregister a texture handle that was already unregistered.
    AlreadyUnregistered(ExternalTextureId),
    /// Active GPU context was lost; texture must be re-imported after context recovery.
    ContextLost,
    /// Platform GPU import failed.
    ImportFailed(String),
}

impl fmt::Display for TextureError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidHandle(id) => write!(
                f,
                "invalid or stale external texture handle (index={}, gen={})",
                id.index, id.generation
            ),
            Self::AlreadyUnregistered(id) => write!(
                f,
                "external texture handle already unregistered (index={}, gen={})",
                id.index, id.generation
            ),
            Self::ContextLost => f.write_str("external texture GPU context was lost"),
            Self::ImportFailed(msg) => write!(f, "external texture import failed: {msg}"),
        }
    }
}

impl std::error::Error for TextureError {}

/// Source descriptor stored in [`ExternalTextureRegistry`] for an Apple video texture.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum AppleTextureSource {
    /// `AVPlayerItemVideoOutput` backed by `CVPixelBuffer` + `CVMetalTextureCache`.
    AvPlayerVideoOutput,
    /// Direct `CVPixelBuffer` / `VideoToolbox` surface producer.
    CvPixelBufferSurface,
    /// CPU-backed synthetic cinema fallback source for headless testing.
    SyntheticCpu,
}

#[derive(Debug)]
struct RegisteredTextureSlot {
    generation: u32,
    source: Option<AppleTextureSource>,
    pending: Option<FrameAvailable>,
    needs_reimport_after_context_loss: bool,
}

/// Dedicated external texture lifecycle registry following Blueprint Section 12.3.
///
/// Tracks generational [`ExternalTextureId`] handles, coalesces consecutive [`FrameAvailable`]
/// wakeups for the same source, rejects stale/duplicate unregister calls, and tracks GPU context
/// loss invalidation without acting as a generic plugin manager.
#[derive(Debug, Default)]
pub struct ExternalTextureRegistry {
    slots: Vec<RegisteredTextureSlot>,
    free_indices: Vec<u32>,
    pending_order: VecDeque<ExternalTextureId>,
    gpu_context_generation: u64,
}

impl ExternalTextureRegistry {
    /// Creates an empty external texture registry.
    pub fn new() -> Self {
        Self::default()
    }

    /// Registers a new external texture source and returns its generational [`ExternalTextureId`].
    pub fn register_texture(
        &mut self,
        source: AppleTextureSource,
    ) -> Result<ExternalTextureId, TextureError> {
        if let Some(index) = self.free_indices.pop() {
            let slot = &mut self.slots[index as usize];
            slot.generation = slot.generation.wrapping_add(1).max(1);
            slot.source = Some(source);
            slot.pending = None;
            slot.needs_reimport_after_context_loss = false;
            return Ok(ExternalTextureId {
                index,
                generation: slot.generation,
            });
        }

        let index = u32::try_from(self.slots.len())
            .map_err(|_| TextureError::ImportFailed("external texture table exhausted".into()))?;
        let generation = 1;
        self.slots.push(RegisteredTextureSlot {
            generation,
            source: Some(source),
            pending: None,
            needs_reimport_after_context_loss: false,
        });
        Ok(ExternalTextureId { index, generation })
    }

    /// Records a [`FrameAvailable`] notification from a decode/platform producer.
    ///
    /// Consecutive notifications for the same texture handle are coalesced in-place so the render
    /// scheduler wakes cleanly without unbounded queue growth.
    pub fn mark_frame_available(&mut self, frame: FrameAvailable) -> Result<(), TextureError> {
        let slot = self
            .slots
            .get_mut(frame.texture.index as usize)
            .ok_or(TextureError::InvalidHandle(frame.texture))?;
        if slot.source.is_none() || slot.generation != frame.texture.generation {
            return Err(TextureError::InvalidHandle(frame.texture));
        }

        let was_empty = slot.pending.is_none();
        slot.pending = Some(frame);
        slot.needs_reimport_after_context_loss = false;
        if was_empty {
            self.pending_order.push_back(frame.texture);
        }
        Ok(())
    }

    /// Unregisters an external texture handle, discarding any queued pending notifications.
    pub fn unregister_texture(&mut self, texture: ExternalTextureId) -> Result<(), TextureError> {
        let slot = self
            .slots
            .get_mut(texture.index as usize)
            .ok_or(TextureError::InvalidHandle(texture))?;
        if slot.generation != texture.generation {
            return Err(TextureError::InvalidHandle(texture));
        }
        if slot.source.is_none() {
            return Err(TextureError::AlreadyUnregistered(texture));
        }
        slot.source = None;
        slot.pending = None;
        slot.needs_reimport_after_context_loss = false;
        self.free_indices.push(texture.index);
        Ok(())
    }

    /// Returns `true` if `texture` is currently registered and generation-valid.
    pub fn is_registered(&self, texture: ExternalTextureId) -> bool {
        self.slots
            .get(texture.index as usize)
            .is_some_and(|s| s.source.is_some() && s.generation == texture.generation)
    }

    /// Drains all coalesced [`FrameAvailable`] notifications in FIFO wakeup order.
    pub fn take_pending_frames(&mut self) -> Vec<FrameAvailable> {
        let mut out = Vec::new();
        while let Some(id) = self.pending_order.pop_front() {
            if let Some(slot) = self.slots.get_mut(id.index as usize)
                && slot.source.is_some()
                && slot.generation == id.generation
                && let Some(frame) = slot.pending.take()
            {
                out.push(frame);
            }
        }
        out
    }

    /// Handles GPU context loss by incrementing the context generation and flagging all live
    /// external texture entries for fresh re-import on the new GPU context.
    pub fn on_gpu_context_lost(&mut self) {
        self.gpu_context_generation = self.gpu_context_generation.saturating_add(1);
        self.pending_order.clear();
        for slot in &mut self.slots {
            if slot.source.is_some() {
                slot.pending = None;
                slot.needs_reimport_after_context_loss = true;
            }
        }
    }

    /// Monotonic counter incremented on every [`Self::on_gpu_context_lost`].
    #[inline]
    pub fn gpu_context_generation(&self) -> u64 {
        self.gpu_context_generation
    }
}

/// Concrete Apple decoded video frame carrying timing/epoch metadata and a Skia-owned immutable
/// `sk::Image` ready for `lim-ui-core` `Slot<Option<sk::Image>>`.
#[derive(Clone)]
pub struct AppleVideoFrame {
    /// Stream epoch, content serial, PTS, dimensions, and colorimetry.
    pub info: FrameInfo,
    /// Immutable Skia-owned image (GPU-backed via Metal Route B or CPU fallback).
    pub image: sk::Image,
    /// `true` when `image` was produced by the Metal GPU blit importer with zero CPU readback.
    pub is_gpu_backed: bool,
}

impl fmt::Debug for AppleVideoFrame {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("AppleVideoFrame")
            .field("info", &self.info)
            .field("image_unique_id", &self.image.unique_id())
            .field("is_gpu_backed", &self.is_gpu_backed)
            .finish()
    }
}

/// Apple hardware video output backend implementing `lim_codecs::VideoOutput<Frame = AppleVideoFrame>`.
///
/// Combines `lim_codecs::PlaybackController`, an [`ExternalTextureRegistry`], and a hardware-imported
/// frame inbox (populated by `AvPlayerVideoDecoder` + `MetalExternalTextureImporter` on macOS)
/// as well as an optional deterministic synthetic cinema mode for host contract verification.
pub struct AppleVideoOutput {
    controller: PlaybackController,
    textures: ExternalTextureRegistry,
    primary_texture: ExternalTextureId,
    capability: ImportCapability,
    queued_frames: VecDeque<AppleVideoFrame>,
    last_frame: Option<AppleVideoFrame>,
    synthetic_fallback: Option<SyntheticCinemaOutput>,
    retired_stale_frames: u64,
    dropped_on_context_loss: u64,
    source_textures: HashMap<u64, ExternalTextureId>,
}

impl AppleVideoOutput {
    /// Creates an Apple hardware video output ready to receive Route B Metal-imported frames via
    /// [`Self::submit_imported_frame`].
    pub fn new() -> Self {
        let mut textures = ExternalTextureRegistry::new();
        let primary_texture = textures
            .register_texture(AppleTextureSource::AvPlayerVideoOutput)
            .expect("initial texture registration");
        Self {
            controller: PlaybackController::new(),
            textures,
            primary_texture,
            capability: ImportCapability::apple_route_b(),
            queued_frames: VecDeque::new(),
            last_frame: None,
            synthetic_fallback: None,
            retired_stale_frames: 0,
            dropped_on_context_loss: 0,
            source_textures: HashMap::new(),
        }
    }

    /// Creates an Apple video output backed by `SyntheticCinemaOutput` for deterministic headless
    /// host tests and [`lim_codecs::contract_tests::verify_sync_video_output_contract`].
    pub fn new_synthetic(config: SyntheticCinemaConfig) -> Result<Self, CodecError> {
        let synthetic = SyntheticCinemaOutput::new(config)?;
        let dur = synthetic.duration()?;
        let mut out = Self::new();
        out.textures
            .unregister_texture(out.primary_texture)
            .expect("unregister initial handle");
        out.primary_texture = out
            .textures
            .register_texture(AppleTextureSource::SyntheticCpu)
            .expect("register synthetic handle");
        out.controller.open(Some(dur))?;
        out.controller.mark_ready(Some(dur))?;
        out.synthetic_fallback = Some(synthetic);
        Ok(out)
    }

    /// Returns the honest Route B import capability report for this Apple backend.
    #[inline]
    pub fn capability(&self) -> ImportCapability {
        self.capability
    }

    /// Returns the primary registered [`ExternalTextureId`] owned by this output.
    #[inline]
    pub fn primary_texture_id(&self) -> ExternalTextureId {
        self.primary_texture
    }

    /// Read-only access to the underlying [`PlaybackController`].
    #[inline]
    pub fn controller(&self) -> &PlaybackController {
        &self.controller
    }

    /// Mutable access to the underlying [`PlaybackController`].
    #[inline]
    pub fn controller_mut(&mut self) -> &mut PlaybackController {
        &mut self.controller
    }

    /// Read-only access to the [`ExternalTextureRegistry`].
    #[inline]
    pub fn textures(&self) -> &ExternalTextureRegistry {
        &self.textures
    }

    /// Mutable access to the [`ExternalTextureRegistry`].
    #[inline]
    pub fn textures_mut(&mut self) -> &mut ExternalTextureRegistry {
        &mut self.textures
    }

    /// Count of stale-epoch frames explicitly rejected and retired immediately.
    #[inline]
    pub fn retired_stale_frames(&self) -> u64 {
        self.retired_stale_frames
    }

    /// Count of GPU-backed cached/queued frames evicted during [`VideoOutput::on_gpu_context_lost`].
    #[inline]
    pub fn dropped_on_context_loss(&self) -> u64 {
        self.dropped_on_context_loss
    }

    /// Submits a Route B imported [`AppleVideoFrame`] associated with `texture` into the output
    /// queue after verifying texture handle validity and active `stream_epoch`.
    ///
    /// Stale-epoch frames are rejected immediately with [`CodecError::StaleEpoch`] so they never
    /// overwrite a newer seek/source binding.
    pub fn submit_imported_frame(
        &mut self,
        texture: ExternalTextureId,
        frame: AppleVideoFrame,
    ) -> Result<(), CodecError> {
        if self.controller.state() == PlaybackState::Closed {
            return Err(CodecError::Closed);
        }
        frame.info.pts.validate()?;
        if let Some(dur) = frame.info.duration {
            dur.validate()?;
        }
        if !self.textures.is_registered(texture) {
            return Err(CodecError::DecodeFailed(format!(
                "unregistered or stale Apple ExternalTextureId ({}, gen={})",
                texture.index, texture.generation
            )));
        }
        let expected = self.controller.stream_epoch();
        if frame.info.stream_epoch != expected {
            self.retired_stale_frames = self.retired_stale_frames.saturating_add(1);
            return Err(CodecError::StaleEpoch {
                expected,
                actual: frame.info.stream_epoch,
            });
        }

        self.textures
            .mark_frame_available(FrameAvailable {
                texture,
                stream_epoch: frame.info.stream_epoch,
                serial: frame.info.serial,
            })
            .map_err(|e| CodecError::DecodeFailed(e.to_string()))?;
        self.source_textures.insert(frame.info.serial, texture);
        self.queued_frames.push_back(frame);
        Ok(())
    }
}

impl Default for AppleVideoOutput {
    fn default() -> Self {
        Self::new()
    }
}

impl VideoOutput for AppleVideoOutput {
    type Frame = AppleVideoFrame;

    fn acquire_frame(&mut self, target: MediaTime) -> Result<Option<Self::Frame>, CodecError> {
        if self.controller.state() == PlaybackState::Closed {
            return Err(CodecError::Closed);
        }
        target.validate()?;
        if target.value < 0 {
            return Err(CodecError::InvalidTime("target timestamp must be >= 0"));
        }

        let active_epoch = self.controller.stream_epoch();

        // Drain any hardware-submitted frames, discarding stale epochs and selecting the latest
        // frame whose PTS <= target (or the earliest queued frame if all are ahead of target).
        let mut selected: Option<AppleVideoFrame> = None;
        while let Some(front) = self.queued_frames.front() {
            if front.info.stream_epoch != active_epoch {
                let stale = self.queued_frames.pop_front().expect("front");
                self.source_textures.remove(&stale.info.serial);
                self.retired_stale_frames = self.retired_stale_frames.saturating_add(1);
                continue;
            }
            if front.info.pts.checked_cmp(target)? != std::cmp::Ordering::Greater {
                if let Some(prev) = selected.take() {
                    self.source_textures.remove(&prev.info.serial);
                }
                selected = self.queued_frames.pop_front();
            } else {
                break;
            }
        }
        if selected.is_none()
            && self.last_frame.is_none()
            && let Some(front) = self.queued_frames.pop_front()
        {
            if front.info.stream_epoch == active_epoch {
                selected = Some(front);
            } else {
                self.source_textures.remove(&front.info.serial);
                self.retired_stale_frames = self.retired_stale_frames.saturating_add(1);
            }
        }

        if let Some(frame) = selected {
            let _ = self.textures.take_pending_frames();
            if let Some(old) = self.last_frame.replace(frame.clone()) {
                self.source_textures.remove(&old.info.serial);
            }
            return Ok(Some(frame));
        }

        if let Some(cached) = &self.last_frame
            && cached.info.stream_epoch == active_epoch
        {
            return Ok(Some(cached.clone()));
        }

        if let Some(synthetic) = &mut self.synthetic_fallback
            && let Some((mut info, image)) = synthetic.acquire_frame(target)?
        {
            info.stream_epoch = active_epoch;
            let frame = AppleVideoFrame {
                info,
                image,
                is_gpu_backed: false,
            };
            self.last_frame = Some(frame.clone());
            return Ok(Some(frame));
        }

        Ok(None)
    }

    fn on_command(&mut self, cmd: MediaCommand) -> Result<(), CodecError> {
        self.controller.apply_command(cmd)?;
        if let Some(synthetic) = &mut self.synthetic_fallback {
            synthetic.on_command(cmd)?;
        }
        match cmd {
            MediaCommand::Seek { .. } => {
                // Retire all queued/cached frames from the superseded stream epoch.
                self.retired_stale_frames = self
                    .retired_stale_frames
                    .saturating_add(self.queued_frames.len() as u64);
                self.queued_frames.clear();
                self.source_textures.clear();
                self.last_frame = None;
            }
            MediaCommand::Close => {
                self.retired_stale_frames = self
                    .retired_stale_frames
                    .saturating_add(self.queued_frames.len() as u64);
                self.queued_frames.clear();
                self.last_frame = None;
                self.source_textures.clear();
                let _ = self.textures.unregister_texture(self.primary_texture);
            }
            MediaCommand::Play
            | MediaCommand::Pause
            | MediaCommand::SetRate(_)
            | MediaCommand::SetVolume(_) => {}
        }
        Ok(())
    }

    fn on_gpu_context_lost(&mut self) {
        self.textures.on_gpu_context_lost();
        let mut evicted = 0u64;
        self.queued_frames.retain(|f| {
            if f.is_gpu_backed {
                self.source_textures.remove(&f.info.serial);
                evicted += 1;
                false
            } else {
                true
            }
        });
        if let Some(last) = &self.last_frame
            && last.is_gpu_backed
        {
            self.source_textures.remove(&last.info.serial);
            evicted += 1;
            self.last_frame = None;
        }
        self.dropped_on_context_loss = self.dropped_on_context_loss.saturating_add(evicted);
        if let Some(synthetic) = &mut self.synthetic_fallback {
            synthetic.on_gpu_context_lost();
            self.last_frame = None;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use lim_ui_core::{
        BoundsPolicy, DrawOp, ImageSource, UiEngine, ViewportId, VisualSpec,
        taffy::prelude::{Size, Style, length},
    };
    use lim_codecs::{
        SeekMode, VideoColorInfo, contract_tests, publish_frame_to_slot,
    };

    #[test]
    fn apple_video_output_passes_shared_contract_tests() {
        contract_tests::verify_playback_controller_contract();
        let mut output = AppleVideoOutput::new_synthetic(SyntheticCinemaConfig::default())
            .expect("synthetic apple video output");
        assert_eq!(output.capability(), ImportCapability::apple_route_b());
        assert!(!output.capability().zero_copy);
        assert!(output.capability().gpu_blit_owned);

        contract_tests::verify_sync_video_output_contract(&mut output, |frame| frame.info);
    }

    #[test]
    fn external_texture_registry_coalesces_and_rejects_stale_handles() {
        let mut reg = ExternalTextureRegistry::new();
        let id1 = reg
            .register_texture(AppleTextureSource::AvPlayerVideoOutput)
            .expect("register");
        assert!(reg.is_registered(id1));

        // Coalesce consecutive notifications for the same texture.
        reg.mark_frame_available(FrameAvailable {
            texture: id1,
            stream_epoch: 1,
            serial: 1,
        })
        .unwrap();
        reg.mark_frame_available(FrameAvailable {
            texture: id1,
            stream_epoch: 1,
            serial: 2,
        })
        .unwrap();
        let pending = reg.take_pending_frames();
        assert_eq!(pending.len(), 1);
        assert_eq!(pending[0].serial, 2);

        // Unregister and ensure double-unregister & stale-handle notifications fail explicitly.
        reg.unregister_texture(id1).unwrap();
        assert!(!reg.is_registered(id1));
        assert_eq!(
            reg.unregister_texture(id1),
            Err(TextureError::AlreadyUnregistered(id1))
        );
        assert_eq!(
            reg.mark_frame_available(FrameAvailable {
                texture: id1,
                stream_epoch: 1,
                serial: 3,
            }),
            Err(TextureError::InvalidHandle(id1))
        );

        // Re-register reuses slot index with incremented generation; old handle stays rejected.
        let id2 = reg
            .register_texture(AppleTextureSource::CvPixelBufferSurface)
            .unwrap();
        assert_eq!(id2.index, id1.index);
        assert!(id2.generation > id1.generation);
        assert_eq!(
            reg.unregister_texture(id1),
            Err(TextureError::InvalidHandle(id1))
        );
    }

    #[test]
    fn apple_output_rejects_stale_epoch_and_publishes_to_ui_engine_slot() {
        let mut output = AppleVideoOutput::new();
        let tex = output.primary_texture_id();
        output.on_command(MediaCommand::Play).unwrap();

        let make_cpu_img = |shade: u8| {
            let info = sk::ImageInfo::new(
                (16, 16),
                sk::ColorType::RGBA8888,
                sk::AlphaType::Opaque,
                sk::ColorSpace::new_srgb(),
            );
            let pixels = vec![shade; 16 * 16 * 4];
            sk::images::raster_from_data(&info, sk::Data::new_copy(&pixels), 16 * 4).unwrap()
        };

        let epoch1 = output.controller().stream_epoch();
        let frame1 = AppleVideoFrame {
            info: FrameInfo {
                stream_epoch: epoch1,
                serial: 1,
                pts: MediaTime::new(0, 24).unwrap(),
                duration: Some(MediaTime::new(1, 24).unwrap()),
                coded_size: [16, 16],
                display_size: [16, 16],
                color: VideoColorInfo::srgb_full(),
            },
            image: make_cpu_img(40),
            is_gpu_backed: false,
        };
        output.submit_imported_frame(tex, frame1).unwrap();

        let acquired = output
            .acquire_frame(MediaTime::new(0, 24).unwrap())
            .unwrap()
            .expect("frame 1");

        let mut engine = UiEngine::new();
        let vp = ViewportId(1);
        let root = engine
            .create_viewport(
                vp,
                sk::Size::new(64.0, 64.0),
                1.0,
                Style {
                    size: Size {
                        width: length(64.0),
                        height: length(64.0),
                    },
                    ..Default::default()
                },
            )
            .unwrap();
        let slot = engine.create_slot::<Option<sk::Image>>(None);
        let node = engine
            .create_node(
                vp,
                Style {
                    size: Size {
                        width: length(64.0),
                        height: length(64.0),
                    },
                    ..Default::default()
                },
                VisualSpec {
                    content: vec![DrawOp::Image {
                        image: ImageSource::Slot(slot),
                        src: None,
                        dst: None,
                        sampling: sk::SamplingOptions::default(),
                        paint: None,
                        bounds: BoundsPolicy::Envelope(sk::Rect::from_wh(64.0, 64.0)),
                    }],
                    ..Default::default()
                },
            )
            .unwrap();
        engine.append_child(root, node).unwrap();

        let mut pub_ctrl = PlaybackController::new();
        pub_ctrl.apply_command(MediaCommand::Play).unwrap();
        assert!(
            publish_frame_to_slot(&mut pub_ctrl, &mut engine, slot, &acquired.info, acquired.image.clone())
                .unwrap()
        );
        // Duplicate serial is skipped cleanly (Case A).
        assert!(
            !publish_frame_to_slot(&mut pub_ctrl, &mut engine, slot, &acquired.info, acquired.image)
                .unwrap()
        );

        // Seek advances epoch and rejects late frames from epoch1.
        output
            .on_command(MediaCommand::Seek {
                position: MediaTime::new(10, 24).unwrap(),
                mode: SeekMode::Exact,
            })
            .unwrap();
        let stale = AppleVideoFrame {
            info: FrameInfo {
                stream_epoch: epoch1,
                serial: 2,
                pts: MediaTime::new(1, 24).unwrap(),
                duration: Some(MediaTime::new(1, 24).unwrap()),
                coded_size: [16, 16],
                display_size: [16, 16],
                color: VideoColorInfo::srgb_full(),
            },
            image: make_cpu_img(90),
            is_gpu_backed: false,
        };
        assert_eq!(
            output.submit_imported_frame(tex, stale),
            Err(CodecError::StaleEpoch {
                expected: epoch1 + 1,
                actual: epoch1,
            })
        );
        assert_eq!(output.retired_stale_frames(), 1);
    }
}
