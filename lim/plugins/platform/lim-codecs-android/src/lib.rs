//! Android hardware video decode backend (`MediaCodec` / `SurfaceTexture` / `AHardwareBuffer`)
//! feeding `lim-ui-core`'s single unified `skia_safe::Image` rendering pipeline (`DrawOp::Image` +
//! `Slot<Option<sk::Image>>` + `DrawOp::Backdrop`).
//!
//! All external GPU frames follow verified **Route B** (`borrow_texture_from` -> GPU-to-GPU blit
//! with `SurfaceTexture.getTransformMatrix()` applied into a reusable Skia-owned
//! `gpu::surfaces::render_target` -> `image_snapshot()` with strictly distinct `unique_id()` ->
//! GL fence / Vulkan signal semaphore before recycling the external buffer).

#[cfg(all(target_os = "android", feature = "gl"))]
pub mod gl_importer;
pub mod native_bridge;
#[cfg(all(target_os = "android", feature = "vulkan"))]
pub mod vk_importer;

pub use native_bridge::{
    AndroidBridgeMediaPlayer, AndroidCodecCommand, AndroidImportedGlFrame,
    AndroidMediaBackendFactory, AudioTrackPlayheadTracker, NativeMediaCodecBridge,
    global_android_codec_bridge,
};

use std::collections::VecDeque;
use std::fmt;

use lim_ui_core::skia_safe as sk;
use lim_codecs::{
    ExternalTextureId, FrameAvailable, FrameInfo, MediaCommand, MediaTime, PlaybackController,
    PlaybackState, SyntheticCinemaConfig, SyntheticCinemaOutput, CodecError, VideoOutput,
};

#[cfg(all(target_os = "android", feature = "gl"))]
pub use gl_importer::{
    AndroidGlTextureImporter, GL_RGBA8, GL_TEXTURE_2D, GL_TEXTURE_EXTERNAL_OES,
};
#[cfg(all(target_os = "android", feature = "vulkan"))]
pub use vk_importer::AndroidVulkanStagingImporter;

/// Column-major 4x4 identity matrix matching `SurfaceTexture.getTransformMatrix()` when no UV flip
/// or crop is needed.
pub const IDENTITY_TRANSFORM_MATRIX: [f32; 16] = [
    1.0, 0.0, 0.0, 0.0, // col 0
    0.0, 1.0, 0.0, 0.0, // col 1
    0.0, 0.0, 1.0, 0.0, // col 2
    0.0, 0.0, 0.0, 1.0, // col 3
];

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
    /// Verified Android GLES Route B capability profile (`SurfaceTexture` -> Skia-owned GL staging
    /// blit).
    pub const fn android_gles_route_b() -> Self {
        Self {
            zero_copy: false,
            gpu_blit_owned: true,
            supports_pcm_tap: false,
            supports_exact_seek: true,
        }
    }

    /// Verified Android Vulkan Route B capability profile (`AHardwareBuffer` -> `VkImage` ->
    /// Skia-owned Vulkan staging blit).
    pub const fn android_vulkan_route_b() -> Self {
        Self {
            zero_copy: false,
            gpu_blit_owned: true,
            supports_pcm_tap: false,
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
    /// Active EGL/Vulkan GPU context was lost; texture must be re-created/re-attached.
    ContextLost,
    /// Operation denied on DRM-protected media surfaces (e.g. CPU readback or analysis tap).
    ProtectedContent,
    /// Platform GPU import failed.
    ImportFailed(String),
}

impl fmt::Display for TextureError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidHandle(id) => write!(
                f,
                "invalid or stale Android external texture handle (index={}, gen={})",
                id.index, id.generation
            ),
            Self::AlreadyUnregistered(id) => write!(
                f,
                "Android external texture handle already unregistered (index={}, gen={})",
                id.index, id.generation
            ),
            Self::ContextLost => f.write_str("Android external texture GPU context was lost"),
            Self::ProtectedContent => {
                f.write_str("operation unsupported on DRM-protected Android video surface")
            }
            Self::ImportFailed(msg) => write!(f, "Android external texture import failed: {msg}"),
        }
    }
}

impl std::error::Error for TextureError {}

/// Source descriptor stored in [`ExternalTextureRegistry`] for an Android video texture.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum AndroidTextureSource {
    /// `SurfaceTexture` backed by a GLES `GL_TEXTURE_EXTERNAL_OES` or `GL_TEXTURE_2D` texture ID.
    SurfaceTextureOes {
        /// GL texture object name owned on the EGL context.
        gl_texture_id: u32,
    },
    /// `ImageReader` / `AHardwareBuffer` backed by Vulkan external memory.
    HardwareBufferVk {
        /// `AHardwareBuffer_Format` value.
        format: u32,
        /// `AHardwareBuffer_UsageFlags` bitmask.
        usage: u64,
    },
    /// CPU-backed synthetic cinema fallback source for host contract testing.
    SyntheticCpu,
}

#[derive(Debug)]
struct RegisteredTextureSlot {
    generation: u32,
    source: Option<AndroidTextureSource>,
    pending: Option<FrameAvailable>,
    needs_reattach_after_context_loss: bool,
}

/// Dedicated Android external texture lifecycle registry following Blueprint Section 12.3.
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

    /// Registers an Android external texture source and returns its generational
    /// [`ExternalTextureId`].
    pub fn register_texture(
        &mut self,
        source: AndroidTextureSource,
    ) -> Result<ExternalTextureId, TextureError> {
        if let Some(index) = self.free_indices.pop() {
            let slot = &mut self.slots[index as usize];
            slot.generation = slot.generation.wrapping_add(1).max(1);
            slot.source = Some(source);
            slot.pending = None;
            slot.needs_reattach_after_context_loss = false;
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
            needs_reattach_after_context_loss: false,
        });
        Ok(ExternalTextureId { index, generation })
    }

    /// Coalesces a [`FrameAvailable`] notification from `SurfaceTexture.OnFrameAvailableListener`
    /// or `AImageReader` into the pending wakeup queue.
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
        slot.needs_reattach_after_context_loss = false;
        if was_empty {
            self.pending_order.push_back(frame.texture);
        }
        Ok(())
    }

    /// Unregisters an external texture handle, rejecting duplicate or stale unregister calls.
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
        slot.needs_reattach_after_context_loss = false;
        self.free_indices.push(texture.index);
        Ok(())
    }

    /// Returns `true` if `texture` is registered with a matching generation.
    pub fn is_registered(&self, texture: ExternalTextureId) -> bool {
        self.slots
            .get(texture.index as usize)
            .is_some_and(|s| s.source.is_some() && s.generation == texture.generation)
    }

    /// Drains coalesced [`FrameAvailable`] wakeups in FIFO order.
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

    /// Marks all live textures as needing re-attach/re-import following EGL or Vulkan context loss.
    pub fn on_gpu_context_lost(&mut self) {
        self.gpu_context_generation = self.gpu_context_generation.saturating_add(1);
        self.pending_order.clear();
        for slot in &mut self.slots {
            if slot.source.is_some() {
                slot.pending = None;
                slot.needs_reattach_after_context_loss = true;
            }
        }
    }

    /// Returns whether `texture` currently needs re-attachment after a GPU context loss.
    pub fn needs_reattach(&self, texture: ExternalTextureId) -> bool {
        self.slots
            .get(texture.index as usize)
            .is_some_and(|s| {
                s.source.is_some()
                    && s.generation == texture.generation
                    && s.needs_reattach_after_context_loss
            })
    }

    /// Monotonic GPU context loss counter.
    #[inline]
    pub fn gpu_context_generation(&self) -> u64 {
        self.gpu_context_generation
    }
}

/// Converts a column-major 4x4 Android `SurfaceTexture.getTransformMatrix()` UV matrix into a
/// pixel-space 2D [`sk::Matrix`] for a texture of size `(width, height)`.
///
/// Android `SurfaceTexture` delivers normalized texture-coordinate transforms (vertical flips,
/// decoder stride crop windows, and 90°/180°/270° camera/video rotations). Non-positive or
/// non-finite dimensions safely return the identity matrix.
pub fn surface_texture_matrix_to_skia(
    transform_matrix: &[f32; 16],
    width: f32,
    height: f32,
) -> sk::Matrix {
    if !width.is_finite() || !height.is_finite() || width <= 0.0 || height <= 0.0 {
        return sk::Matrix::new_identity();
    }
    if transform_matrix.iter().any(|v| !v.is_finite()) {
        return sk::Matrix::new_identity();
    }

    // Column-major 4x4 layout:
    //   u' = m[0] * u + m[4] * v + m[12]
    //   v' = m[1] * u + m[5] * v + m[13]
    // Pixel-space mapping (x = u * w, y = v * h):
    //   x' = m[0] * x + m[4] * (w / h) * y + m[12] * w
    //   y' = m[1] * (h / w) * x + m[5] * y + m[13] * h
    let sx = transform_matrix[0];
    let kx = transform_matrix[4] * (width / height);
    let tx = transform_matrix[12] * width;
    let ky = transform_matrix[1] * (height / width);
    let sy = transform_matrix[5];
    let ty = transform_matrix[13] * height;

    sk::Matrix::new_all(sx, kx, tx, ky, sy, ty, 0.0, 0.0, 1.0)
}

/// Concrete Android decoded video frame carrying timing/epoch metadata, the 4x4
/// `SurfaceTexture.getTransformMatrix()`, and an immutable Skia-owned `sk::Image`.
#[derive(Clone)]
pub struct AndroidVideoFrame {
    /// Stream epoch, content serial, PTS, dimensions, and colorimetry.
    pub info: FrameInfo,
    /// Immutable Skia-owned image (GPU-backed via Route B GL/Vulkan blit or CPU fallback).
    pub image: sk::Image,
    /// Column-major 4x4 `SurfaceTexture` texture coordinate transform matrix.
    pub transform_matrix: [f32; 16],
    /// `true` when `image` was imported on the Android GPU without CPU readback.
    pub is_gpu_backed: bool,
}

impl fmt::Debug for AndroidVideoFrame {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("AndroidVideoFrame")
            .field("info", &self.info)
            .field("image_unique_id", &self.image.unique_id())
            .field("transform_matrix", &self.transform_matrix)
            .field("is_gpu_backed", &self.is_gpu_backed)
            .finish()
    }
}

/// Android hardware video output backend implementing `lim_codecs::VideoOutput<Frame = AndroidVideoFrame>`.
///
/// Manages [`PlaybackController`] state, [`ExternalTextureRegistry`], `FrameAvailable` notifications,
/// `SurfaceTexture` transform matrices, DRM-protected capability guards, and safe
/// `on_gpu_context_lost()` invalidation.
pub struct AndroidVideoOutput {
    controller: PlaybackController,
    textures: ExternalTextureRegistry,
    primary_texture: ExternalTextureId,
    capability: ImportCapability,
    is_protected_content: bool,
    latest_transform_matrix: [f32; 16],
    queued_frames: VecDeque<AndroidVideoFrame>,
    last_frame: Option<AndroidVideoFrame>,
    synthetic_fallback: Option<SyntheticCinemaOutput>,
    retired_stale_frames: u64,
    dropped_on_context_loss: u64,
}

impl AndroidVideoOutput {
    /// Creates an Android hardware video output configured for Route B GLES (`SurfaceTexture`)
    /// frame submission.
    pub fn new() -> Self {
        Self::with_capability(
            AndroidTextureSource::SurfaceTextureOes { gl_texture_id: 0 },
            ImportCapability::android_gles_route_b(),
        )
    }

    /// Creates an Android hardware video output configured with a specific source and honest
    /// [`ImportCapability`] (e.g. GLES vs Vulkan `AHardwareBuffer`).
    pub fn with_capability(source: AndroidTextureSource, capability: ImportCapability) -> Self {
        let mut textures = ExternalTextureRegistry::new();
        let primary_texture = textures
            .register_texture(source)
            .expect("initial Android texture registration");
        Self {
            controller: PlaybackController::new(),
            textures,
            primary_texture,
            capability,
            is_protected_content: false,
            latest_transform_matrix: IDENTITY_TRANSFORM_MATRIX,
            queued_frames: VecDeque::new(),
            last_frame: None,
            synthetic_fallback: None,
            retired_stale_frames: 0,
            dropped_on_context_loss: 0,
        }
    }

    /// Creates an Android video output backed by `SyntheticCinemaOutput` for deterministic host
    /// tests and [`lim_codecs::contract_tests::verify_sync_video_output_contract`].
    pub fn new_synthetic(config: SyntheticCinemaConfig) -> Result<Self, CodecError> {
        let synthetic = SyntheticCinemaOutput::new(config)?;
        let dur = synthetic.duration()?;
        let mut out = Self::with_capability(
            AndroidTextureSource::SyntheticCpu,
            ImportCapability::android_gles_route_b(),
        );
        out.controller.open(Some(dur))?;
        out.controller.mark_ready(Some(dur))?;
        out.synthetic_fallback = Some(synthetic);
        Ok(out)
    }

    /// Returns the honest Route B import capability declaration.
    #[inline]
    pub fn capability(&self) -> ImportCapability {
        self.capability
    }

    /// Returns the primary registered [`ExternalTextureId`].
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

    /// Sets whether the active media stream is DRM-protected (Widevine L1 / `AHardwareBuffer`
    /// protected usage), disallowing CPU pixel extraction / analysis taps per Blueprint §12.6.
    pub fn set_protected_content(&mut self, protected: bool) {
        self.is_protected_content = protected;
    }

    /// Returns `true` if the active media stream is marked DRM-protected.
    #[inline]
    pub fn is_protected_content(&self) -> bool {
        self.is_protected_content
    }

    /// Guards CPU readback / frame analysis taps on DRM-protected Android media streams.
    pub fn check_pixel_analysis_allowed(&self) -> Result<(), CodecError> {
        if self.is_protected_content {
            return Err(CodecError::Unsupported(
                "pixel analysis / readback disallowed on DRM-protected Android video",
            ));
        }
        Ok(())
    }

    /// Most recently observed 4x4 `SurfaceTexture` transform matrix.
    #[inline]
    pub fn latest_transform_matrix(&self) -> [f32; 16] {
        self.latest_transform_matrix
    }

    /// Count of stale-epoch frames rejected and retired immediately.
    #[inline]
    pub fn retired_stale_frames(&self) -> u64 {
        self.retired_stale_frames
    }

    /// Count of GPU-backed frames discarded on [`VideoOutput::on_gpu_context_lost`].
    #[inline]
    pub fn dropped_on_context_loss(&self) -> u64 {
        self.dropped_on_context_loss
    }

    /// Submits a Route B imported [`AndroidVideoFrame`] after verifying texture registration,
    /// transform matrix finiteness, and active `stream_epoch`.
    pub fn submit_imported_frame(
        &mut self,
        texture: ExternalTextureId,
        frame: AndroidVideoFrame,
    ) -> Result<(), CodecError> {
        if self.controller.state() == PlaybackState::Closed {
            return Err(CodecError::Closed);
        }
        frame.info.pts.validate()?;
        if let Some(dur) = frame.info.duration {
            dur.validate()?;
        }
        if frame.transform_matrix.iter().any(|v| !v.is_finite()) {
            return Err(CodecError::InvalidConfig(
                "SurfaceTexture transform_matrix contains non-finite value",
            ));
        }
        if !self.textures.is_registered(texture) {
            return Err(CodecError::DecodeFailed(format!(
                "unregistered or stale Android ExternalTextureId ({}, gen={})",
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
        self.latest_transform_matrix = frame.transform_matrix;
        self.queued_frames.push_back(frame);
        Ok(())
    }
}

impl Default for AndroidVideoOutput {
    fn default() -> Self {
        Self::new()
    }
}

impl VideoOutput for AndroidVideoOutput {
    type Frame = AndroidVideoFrame;

    fn acquire_frame(&mut self, target: MediaTime) -> Result<Option<Self::Frame>, CodecError> {
        if self.controller.state() == PlaybackState::Closed {
            return Err(CodecError::Closed);
        }
        target.validate()?;
        if target.value < 0 {
            return Err(CodecError::InvalidTime("target timestamp must be >= 0"));
        }

        let active_epoch = self.controller.stream_epoch();
        let mut selected: Option<AndroidVideoFrame> = None;

        while let Some(front) = self.queued_frames.front() {
            if front.info.stream_epoch != active_epoch {
                self.queued_frames.pop_front();
                self.retired_stale_frames = self.retired_stale_frames.saturating_add(1);
                continue;
            }
            if front.info.pts.checked_cmp(target)? != std::cmp::Ordering::Greater {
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
                self.retired_stale_frames = self.retired_stale_frames.saturating_add(1);
            }
        }

        if let Some(frame) = selected {
            let _ = self.textures.take_pending_frames();
            self.latest_transform_matrix = frame.transform_matrix;
            self.last_frame = Some(frame.clone());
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
            let frame = AndroidVideoFrame {
                info,
                image,
                transform_matrix: self.latest_transform_matrix,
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
                self.retired_stale_frames = self
                    .retired_stale_frames
                    .saturating_add(self.queued_frames.len() as u64);
                self.queued_frames.clear();
                self.last_frame = None;
            }
            MediaCommand::Close => {
                self.retired_stale_frames = self
                    .retired_stale_frames
                    .saturating_add(self.queued_frames.len() as u64);
                self.queued_frames.clear();
                self.last_frame = None;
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
                evicted += 1;
                false
            } else {
                true
            }
        });
        if let Some(last) = &self.last_frame
            && last.is_gpu_backed
        {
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
    use lim_codecs::{SeekMode, VideoColorInfo, contract_tests, publish_frame_to_slot};

    #[test]
    fn android_video_output_passes_shared_contract_tests() {
        contract_tests::verify_playback_controller_contract();
        let mut output = AndroidVideoOutput::new_synthetic(SyntheticCinemaConfig::default())
            .expect("synthetic android video output");
        assert_eq!(output.capability(), ImportCapability::android_gles_route_b());
        assert!(!output.capability().zero_copy);
        assert!(output.capability().gpu_blit_owned);

        contract_tests::verify_sync_video_output_contract(&mut output, |frame| frame.info);
    }

    #[test]
    fn surface_texture_transform_matrix_maps_identity_yflip_and_crop() {
        // 1. Identity
        let m_id = surface_texture_matrix_to_skia(&IDENTITY_TRANSFORM_MATRIX, 1920.0, 1080.0);
        assert_eq!(m_id.map_point((100.0, 200.0)), sk::Point::new(100.0, 200.0));

        // 2. Standard Android SurfaceTexture Y-flip: v' = 1 - v
        let y_flip: [f32; 16] = [
            1.0, 0.0, 0.0, 0.0, // col 0
            0.0, -1.0, 0.0, 0.0, // col 1
            0.0, 0.0, 1.0, 0.0, // col 2
            0.0, 1.0, 0.0, 1.0, // col 3
        ];
        let m_flip = surface_texture_matrix_to_skia(&y_flip, 1280.0, 720.0);
        assert_eq!(m_flip.map_point((0.0, 0.0)), sk::Point::new(0.0, 720.0));
        assert_eq!(
            m_flip.map_point((1280.0, 720.0)),
            sk::Point::new(1280.0, 0.0)
        );

        // 3. Padded decoder crop window (scale 0.5x + offset 0.25 in X, Y-flip in Y)
        let crop: [f32; 16] = [
            0.5, 0.0, 0.0, 0.0, // col 0
            0.0, -0.5, 0.0, 0.0, // col 1
            0.0, 0.0, 1.0, 0.0, // col 2
            0.25, 0.75, 0.0, 1.0, // col 3
        ];
        let m_crop = surface_texture_matrix_to_skia(&crop, 100.0, 200.0);
        assert_eq!(m_crop.map_point((0.0, 0.0)), sk::Point::new(25.0, 150.0));
        assert_eq!(m_crop.map_point((100.0, 200.0)), sk::Point::new(75.0, 50.0));
    }

    #[test]
    fn android_epoch_serial_context_loss_and_slot_publication() {
        let mut output = AndroidVideoOutput::new();
        let tex = output.primary_texture_id();
        output.on_command(MediaCommand::Play).unwrap();
        let epoch1 = output.controller().stream_epoch();

        let make_img = |val: u8| {
            let info = sk::ImageInfo::new(
                (16, 16),
                sk::ColorType::RGBA8888,
                sk::AlphaType::Opaque,
                sk::ColorSpace::new_srgb(),
            );
            let px = vec![val; 16 * 16 * 4];
            sk::images::raster_from_data(&info, sk::Data::new_copy(&px), 16 * 4).unwrap()
        };

        let y_flip: [f32; 16] = [
            1.0, 0.0, 0.0, 0.0, 0.0, -1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 1.0, 0.0, 1.0,
        ];
        let f1 = AndroidVideoFrame {
            info: FrameInfo {
                stream_epoch: epoch1,
                serial: 1,
                pts: MediaTime::new(0, 30).unwrap(),
                duration: Some(MediaTime::new(1, 30).unwrap()),
                coded_size: [16, 16],
                display_size: [16, 16],
                color: VideoColorInfo::bt709_limited(),
            },
            image: make_img(77),
            transform_matrix: y_flip,
            is_gpu_backed: true,
        };
        output.submit_imported_frame(tex, f1.clone()).unwrap();
        assert_eq!(output.latest_transform_matrix(), y_flip);

        // GPU context loss must evict GPU-backed cached/queued frames and flag texture reattach.
        output.on_gpu_context_lost();
        assert_eq!(output.dropped_on_context_loss(), 1);
        assert!(output.textures().needs_reattach(tex));
        assert_eq!(output.textures().gpu_context_generation(), 1);
        assert!(
            output
                .acquire_frame(MediaTime::new(0, 30).unwrap())
                .unwrap()
                .is_none()
        );

        // Re-submit fresh frame after context recovery -> publishes cleanly to UiEngine Slot!
        let f2 = AndroidVideoFrame {
            info: FrameInfo {
                serial: 2,
                ..f1.info
            },
            image: make_img(155),
            transform_matrix: IDENTITY_TRANSFORM_MATRIX,
            is_gpu_backed: true,
        };
        output.submit_imported_frame(tex, f2).unwrap();
        assert!(!output.textures().needs_reattach(tex));
        let acq = output
            .acquire_frame(MediaTime::new(0, 30).unwrap())
            .unwrap()
            .expect("recovered frame");

        let mut engine = UiEngine::new();
        let vp = ViewportId(1);
        let root = engine
            .create_viewport(
                vp,
                sk::Size::new(32.0, 32.0),
                1.0,
                Style {
                    size: Size {
                        width: length(32.0),
                        height: length(32.0),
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
                        width: length(32.0),
                        height: length(32.0),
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
                        bounds: BoundsPolicy::Envelope(sk::Rect::from_wh(32.0, 32.0)),
                    }],
                    ..Default::default()
                },
            )
            .unwrap();
        engine.append_child(root, node).unwrap();

        let mut pub_ctrl = PlaybackController::new();
        pub_ctrl.apply_command(MediaCommand::Play).unwrap();
        assert!(
            publish_frame_to_slot(&mut pub_ctrl, &mut engine, slot, &acq.info, acq.image).unwrap()
        );

        // Seek rejects stale epoch.
        output
            .on_command(MediaCommand::Seek {
                position: MediaTime::new(60, 30).unwrap(),
                mode: SeekMode::NearestKeyframe,
            })
            .unwrap();
        assert_eq!(
            output.submit_imported_frame(tex, f1),
            Err(CodecError::StaleEpoch {
                expected: epoch1 + 1,
                actual: epoch1,
            })
        );
        assert_eq!(output.retired_stale_frames(), 1);

        // DRM protected guard.
        output.set_protected_content(true);
        assert!(matches!(
            output.check_pixel_analysis_allowed(),
            Err(CodecError::Unsupported(_))
        ));
    }
}
