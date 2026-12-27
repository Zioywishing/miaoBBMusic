//! Web hardware video decode backend (`HTMLVideoElement` / `WebCodecs`) feeding `lim-ui-core`'s
//! single unified `skia_safe::Image` rendering pipeline (`DrawOp::Image` +
//! `Slot<Option<sk::Image>>` + `DrawOp::Backdrop`).
//!
//! Zero `<video>` DOM overlay rendering: decoded frames are uploaded to a WebGL2 `GL_TEXTURE_2D`
//! and imported via verified **Route B** (`borrow_texture_from` -> GPU-to-GPU blit into a reusable
//! Skia-owned `gpu::surfaces::render_target` -> `image_snapshot()` with strictly distinct
//! `unique_id()`), with explicit `AutoplayBlocked` / `CorsTainted` error reporting and guaranteed
//! `on_frame_released` callbacks so `shells/web/` always calls `VideoFrame.close()`.

pub mod native_bridge;
#[cfg(all(target_os = "emscripten", feature = "gl"))]
pub mod webgl_importer;

pub use native_bridge::{
    DEFAULT_MAX_WEB_DECODE_QUEUE_SIZE, NativeWebCodecsBridge, WebBridgeMediaPlayer,
    WebCodecCommand, WebCodecRuntimeSupport, WebImportedGlFrame, WebMediaBackendFactory,
    global_web_codecs_bridge,
};

use std::collections::VecDeque;
use std::fmt;

use lim_ui_core::skia_safe as sk;
use lim_codecs::{
    ExternalTextureId, FrameAvailable, FrameInfo, MediaCommand, MediaTime, PlaybackController,
    PlaybackState, SyntheticCinemaConfig, SyntheticCinemaOutput, CodecError, VideoOutput,
};

#[cfg(all(target_os = "emscripten", feature = "gl"))]
pub use webgl_importer::{GL_RGBA8, GL_TEXTURE_2D, WebGlTextureImporter};

/// Explicit error reason string used in [`CodecError::Unsupported`] when browser autoplay policy
/// blocks `HTMLVideoElement.play()` without a prior user gesture.
pub const AUTOPLAY_BLOCKED_REASON: &str =
    "AutoplayBlocked: browser autoplay policy rejected Play without user gesture";

/// Explicit error reason string used in [`CodecError::Unsupported`] when a cross-origin video
/// lacks CORS clearance and cannot be uploaded into WebGL2 without tainting the canvas.
pub const CORS_TAINTED_REASON: &str =
    "CorsTainted: cross-origin video lacks CORS clearance for WebGL texture import";

/// Honest hardware import and decoder capability declaration per Blueprint Section 12.4 & 12.6.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ImportCapability {
    /// Whether external hardware frames are sampled with physical zero-copy (`false` for WebGL2
    /// Route B — browsers never guarantee physical zero-copy across `texImage2D` / blit).
    pub zero_copy: bool,
    /// Whether external hardware frames are GPU-blitted into Skia-owned immutable textures (`true`
    /// for Route B, zero CPU readback).
    pub gpu_blit_owned: bool,
    /// Whether this backend can expose a bounded PCM audio tap (`WebAudio` / `AudioWorklet`).
    pub supports_pcm_tap: bool,
    /// Whether this backend supports frame-accurate exact seeking (`WebCodecs` / `fastSeek=false`).
    pub supports_exact_seek: bool,
}

impl ImportCapability {
    /// Returns the verified Web Route B capability profile (`HTMLVideoElement`/`WebCodecs` ->
    /// WebGL2 `texImage2D` -> Skia-owned GL staging blit).
    pub const fn web_webgl2_route_b() -> Self {
        Self {
            zero_copy: false,
            gpu_blit_owned: true,
            supports_pcm_tap: true,
            supports_exact_seek: true,
        }
    }
}

/// Browser-enforced media restriction explicitly surfaced by [`WebVideoOutput`] per Blueprint §12.6.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum WebMediaRestriction {
    /// Browser blocked `play()` because no user gesture has unlocked media autoplay yet.
    AutoplayBlocked,
    /// Cross-origin video lacks CORS headers (`crossorigin="anonymous"` + server ACAO); GPU upload
    /// is forbidden to avoid WebGL `SECURITY_ERR` / tainted canvas.
    CorsTainted,
}

/// Errors returned by [`ExternalTextureRegistry`] lifecycle operations.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TextureError {
    /// Referenced [`ExternalTextureId`] does not exist or its generation is stale.
    InvalidHandle(ExternalTextureId),
    /// Attempted to unregister a texture handle that was already unregistered.
    AlreadyUnregistered(ExternalTextureId),
    /// Active WebGL2 context was lost (`webglcontextlost`).
    ContextLost,
    /// Cross-origin video is CORS-tainted and cannot be uploaded into WebGL2.
    CorsTainted,
    /// Platform GPU import failed.
    ImportFailed(String),
}

impl fmt::Display for TextureError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidHandle(id) => write!(
                f,
                "invalid or stale Web external texture handle (index={}, gen={})",
                id.index, id.generation
            ),
            Self::AlreadyUnregistered(id) => write!(
                f,
                "Web external texture handle already unregistered (index={}, gen={})",
                id.index, id.generation
            ),
            Self::ContextLost => f.write_str("WebGL2 external texture context was lost"),
            Self::CorsTainted => f.write_str(CORS_TAINTED_REASON),
            Self::ImportFailed(msg) => write!(f, "Web external texture import failed: {msg}"),
        }
    }
}

impl std::error::Error for TextureError {}

/// Source descriptor stored in [`ExternalTextureRegistry`] for a Web video texture.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum WebTextureSource {
    /// Internal hidden `HTMLVideoElement` uploaded via `gl.texImage2D`.
    HtmlVideoElement,
    /// `WebCodecs` `VideoDecoder` producing `VideoFrame` instances requiring explicit `.close()`.
    WebCodecsVideoFrame,
    /// CPU-backed synthetic cinema fallback source for host contract testing.
    SyntheticCpu,
}

#[derive(Debug)]
struct RegisteredTextureSlot {
    generation: u32,
    source: Option<WebTextureSource>,
    pending: Option<FrameAvailable>,
    needs_reimport_after_context_loss: bool,
}

/// Dedicated Web external texture lifecycle registry following Blueprint Section 12.3.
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

    /// Registers a Web external texture source and returns its generational [`ExternalTextureId`].
    pub fn register_texture(
        &mut self,
        source: WebTextureSource,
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

    /// Coalesces a [`FrameAvailable`] notification (e.g. from `requestVideoFrameCallback` or
    /// `WebCodecs` decoder output) into the pending wakeup queue.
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

    /// Unregisters a texture handle, rejecting duplicate or stale unregister attempts.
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

    /// Returns `true` if `texture` is currently registered with a matching generation.
    pub fn is_registered(&self, texture: ExternalTextureId) -> bool {
        self.slots
            .get(texture.index as usize)
            .is_some_and(|s| s.source.is_some() && s.generation == texture.generation)
    }

    /// Drains coalesced [`FrameAvailable`] notifications in FIFO order.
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

    /// Handles `webglcontextlost` by advancing the context generation and clearing stale wakeups.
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

    /// Monotonic GPU context loss counter.
    #[inline]
    pub fn gpu_context_generation(&self) -> u64 {
        self.gpu_context_generation
    }
}

/// Concrete Web decoded video frame carrying timing/epoch metadata and an immutable Skia-owned
/// `sk::Image` ready for `lim-ui-core` `Slot<Option<sk::Image>>`.
#[derive(Clone)]
pub struct WebVideoFrame {
    /// Stream epoch, content serial, PTS, dimensions, and colorimetry.
    pub info: FrameInfo,
    /// Immutable Skia-owned image (WebGL2 Route B GPU-backed or CPU fallback).
    pub image: sk::Image,
    /// `true` when `image` was imported from WebGL2 without CPU readback.
    pub is_gpu_backed: bool,
}

impl fmt::Debug for WebVideoFrame {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("WebVideoFrame")
            .field("info", &self.info)
            .field("image_unique_id", &self.image.unique_id())
            .field("is_gpu_backed", &self.is_gpu_backed)
            .finish()
    }
}

struct QueuedWebFrame {
    frame: WebVideoFrame,
    frame_token: Option<u64>,
}

/// Web hardware video output backend implementing `lim_codecs::VideoOutput<Frame = WebVideoFrame>`.
///
/// Manages [`PlaybackController`], [`ExternalTextureRegistry`], explicit `AutoplayBlocked` /
/// `CorsTainted` error reporting, and deterministic `on_frame_released` invocation so `shells/web/`
/// always calls `VideoFrame.close()` on every acquired, stale, dropped, or closed frame.
pub struct WebVideoOutput {
    controller: PlaybackController,
    textures: ExternalTextureRegistry,
    primary_texture: ExternalTextureId,
    capability: ImportCapability,
    autoplay_blocked: bool,
    cors_tainted: bool,
    last_restriction: Option<WebMediaRestriction>,
    queued_frames: VecDeque<QueuedWebFrame>,
    last_frame: Option<WebVideoFrame>,
    synthetic_fallback: Option<SyntheticCinemaOutput>,
    on_frame_released: Option<Box<dyn FnMut(u64)>>,
    released_tokens: std::collections::HashSet<u64>,
    released_frame_count: u64,
    retired_stale_frames: u64,
    dropped_on_context_loss: u64,
}

impl WebVideoOutput {
    /// Creates a Web hardware video output configured for Route B WebGL2 frame submission.
    pub fn new() -> Self {
        let mut textures = ExternalTextureRegistry::new();
        let primary_texture = textures
            .register_texture(WebTextureSource::WebCodecsVideoFrame)
            .expect("initial Web texture registration");
        Self {
            controller: PlaybackController::new(),
            textures,
            primary_texture,
            capability: ImportCapability::web_webgl2_route_b(),
            autoplay_blocked: false,
            cors_tainted: false,
            last_restriction: None,
            queued_frames: VecDeque::new(),
            last_frame: None,
            synthetic_fallback: None,
            on_frame_released: None,
            released_tokens: std::collections::HashSet::new(),
            released_frame_count: 0,
            retired_stale_frames: 0,
            dropped_on_context_loss: 0,
        }
    }

    /// Creates a Web video output backed by `SyntheticCinemaOutput` for deterministic host tests
    /// and [`lim_codecs::contract_tests::verify_sync_video_output_contract`].
    pub fn new_synthetic(config: SyntheticCinemaConfig) -> Result<Self, CodecError> {
        let synthetic = SyntheticCinemaOutput::new(config)?;
        let dur = synthetic.duration()?;
        let mut out = Self::new();
        out.textures
            .unregister_texture(out.primary_texture)
            .expect("unregister initial handle");
        out.primary_texture = out
            .textures
            .register_texture(WebTextureSource::SyntheticCpu)
            .expect("register synthetic handle");
        out.controller.open(Some(dur))?;
        out.controller.mark_ready(Some(dur))?;
        out.synthetic_fallback = Some(synthetic);
        Ok(out)
    }

    /// Registers the callback invoked whenever an external `VideoFrame` token is ready to be
    /// closed (`videoFrame.close()`) by `shells/web/`.
    pub fn set_on_frame_released(&mut self, callback: impl FnMut(u64) + 'static) {
        self.on_frame_released = Some(Box::new(callback));
    }

    /// Explicitly notifies the release callback for `frame_token` with strict single-release
    /// authority (duplicate release attempts for the same token are ignored safely so
    /// `VideoFrame.close()` is never invoked twice).
    pub fn notify_frame_released(&mut self, frame_token: u64) {
        if !self.released_tokens.insert(frame_token) {
            return;
        }
        if self.released_tokens.len() > 4096 {
            self.released_tokens.clear();
            self.released_tokens.insert(frame_token);
        }
        self.released_frame_count = self.released_frame_count.saturating_add(1);
        if let Some(cb) = &mut self.on_frame_released {
            cb(frame_token);
        }
    }

    /// Total number of external `VideoFrame` tokens released via [`Self::notify_frame_released`]
    /// or automatic retirement (stale epoch, seek, context loss, close, or drop).
    #[inline]
    pub fn released_frame_count(&self) -> u64 {
        self.released_frame_count
    }

    /// Marks whether the browser currently blocks unmuted/gestureless `Play`.
    ///
    /// While `true`, `on_command(MediaCommand::Play)` explicitly returns
    /// `Err(CodecError::Unsupported(AUTOPLAY_BLOCKED_REASON))` instead of silently failing.
    pub fn set_autoplay_blocked(&mut self, blocked: bool) {
        self.autoplay_blocked = blocked;
        if !blocked && self.last_restriction == Some(WebMediaRestriction::AutoplayBlocked) {
            self.last_restriction = None;
        }
    }

    /// Returns whether browser autoplay is currently blocked.
    #[inline]
    pub fn is_autoplay_blocked(&self) -> bool {
        self.autoplay_blocked
    }

    /// Marks whether the active cross-origin video source is CORS-tainted.
    ///
    /// While `true`, frame submission and texture acquisition explicitly return
    /// `Err(CodecError::Unsupported(CORS_TAINTED_REASON))` and release any submitted `VideoFrame`
    /// token immediately.
    pub fn set_cors_tainted(&mut self, tainted: bool) {
        self.cors_tainted = tainted;
        if tainted {
            self.last_restriction = Some(WebMediaRestriction::CorsTainted);
        } else if self.last_restriction == Some(WebMediaRestriction::CorsTainted) {
            self.last_restriction = None;
        }
    }

    /// Returns whether the active source is marked CORS-tainted.
    #[inline]
    pub fn is_cors_tainted(&self) -> bool {
        self.cors_tainted
    }

    /// Most recent structured browser restriction (`AutoplayBlocked` or `CorsTainted`), if any.
    #[inline]
    pub fn last_restriction(&self) -> Option<WebMediaRestriction> {
        self.last_restriction
    }

    /// Returns the honest Route B import capability report.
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

    /// Count of stale-epoch frames explicitly rejected and retired immediately.
    #[inline]
    pub fn retired_stale_frames(&self) -> u64 {
        self.retired_stale_frames
    }

    /// Count of GPU-backed frames dropped on [`VideoOutput::on_gpu_context_lost`].
    #[inline]
    pub fn dropped_on_context_loss(&self) -> u64 {
        self.dropped_on_context_loss
    }

    fn release_optional_token(&mut self, token: Option<u64>) {
        if let Some(tok) = token {
            self.notify_frame_released(tok);
        }
    }

    fn drain_and_release_queue(&mut self) -> u64 {
        let mut count = 0u64;
        while let Some(entry) = self.queued_frames.pop_front() {
            count += 1;
            self.release_optional_token(entry.frame_token);
        }
        count
    }

    /// Submits a Route B imported [`WebVideoFrame`] with an optional `VideoFrame` release token.
    ///
    /// Guarantees that if submission is rejected for ANY reason (`Closed`, `CorsTainted`, invalid
    /// texture handle, invalid timestamp, or `StaleEpoch`), `frame_token` is STILL immediately
    /// passed to `on_frame_released` so `shells/web/` never leaks a `VideoFrame`.
    pub fn submit_imported_frame(
        &mut self,
        texture: ExternalTextureId,
        frame: WebVideoFrame,
        frame_token: Option<u64>,
    ) -> Result<(), CodecError> {
        if self.controller.state() == PlaybackState::Closed {
            self.release_optional_token(frame_token);
            return Err(CodecError::Closed);
        }
        if self.cors_tainted {
            self.last_restriction = Some(WebMediaRestriction::CorsTainted);
            self.release_optional_token(frame_token);
            return Err(CodecError::Unsupported(CORS_TAINTED_REASON));
        }
        if let Err(err) = frame.info.pts.validate() {
            self.release_optional_token(frame_token);
            return Err(err);
        }
        if let Some(dur) = frame.info.duration
            && let Err(err) = dur.validate()
        {
            self.release_optional_token(frame_token);
            return Err(err);
        }
        if !self.textures.is_registered(texture) {
            self.release_optional_token(frame_token);
            return Err(CodecError::DecodeFailed(format!(
                "unregistered or stale Web ExternalTextureId ({}, gen={})",
                texture.index, texture.generation
            )));
        }
        let expected = self.controller.stream_epoch();
        if frame.info.stream_epoch != expected {
            self.retired_stale_frames = self.retired_stale_frames.saturating_add(1);
            self.release_optional_token(frame_token);
            return Err(CodecError::StaleEpoch {
                expected,
                actual: frame.info.stream_epoch,
            });
        }

        if let Err(err) = self.textures.mark_frame_available(FrameAvailable {
            texture,
            stream_epoch: frame.info.stream_epoch,
            serial: frame.info.serial,
        }) {
            self.release_optional_token(frame_token);
            return Err(CodecError::DecodeFailed(err.to_string()));
        }

        self.queued_frames.push_back(QueuedWebFrame { frame, frame_token });
        Ok(())
    }
}

impl Default for WebVideoOutput {
    fn default() -> Self {
        Self::new()
    }
}

impl Drop for WebVideoOutput {
    fn drop(&mut self) {
        let _ = self.drain_and_release_queue();
    }
}

impl VideoOutput for WebVideoOutput {
    type Frame = WebVideoFrame;

    fn acquire_frame(&mut self, target: MediaTime) -> Result<Option<Self::Frame>, CodecError> {
        if self.controller.state() == PlaybackState::Closed {
            return Err(CodecError::Closed);
        }
        target.validate()?;
        if target.value < 0 {
            return Err(CodecError::InvalidTime("target timestamp must be >= 0"));
        }
        if self.cors_tainted {
            self.last_restriction = Some(WebMediaRestriction::CorsTainted);
            let _ = self.drain_and_release_queue();
            return Err(CodecError::Unsupported(CORS_TAINTED_REASON));
        }

        let active_epoch = self.controller.stream_epoch();
        let mut selected: Option<QueuedWebFrame> = None;

        while let Some(front) = self.queued_frames.front() {
            if front.frame.info.stream_epoch != active_epoch {
                let stale = self.queued_frames.pop_front().expect("front");
                self.retired_stale_frames = self.retired_stale_frames.saturating_add(1);
                self.release_optional_token(stale.frame_token);
                continue;
            }
            if front.frame.info.pts.checked_cmp(target)? != std::cmp::Ordering::Greater {
                if let Some(superseded) = selected.take() {
                    // Coalesced frame skipped before presentation: still close its VideoFrame!
                    self.release_optional_token(superseded.frame_token);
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
            if front.frame.info.stream_epoch == active_epoch {
                selected = Some(front);
            } else {
                self.retired_stale_frames = self.retired_stale_frames.saturating_add(1);
                self.release_optional_token(front.frame_token);
            }
        }

        if let Some(chosen) = selected {
            let _ = self.textures.take_pending_frames();
            // Frame is now a Skia-owned Route B `sk::Image`; release any remaining JS VideoFrame
            // token immediately so the browser decoder pool never starves.
            self.release_optional_token(chosen.frame_token);
            self.last_frame = Some(chosen.frame.clone());
            return Ok(Some(chosen.frame));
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
            let frame = WebVideoFrame {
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
        if self.controller.state() == PlaybackState::Closed {
            return Err(CodecError::Closed);
        }
        if matches!(cmd, MediaCommand::Play) && self.autoplay_blocked {
            self.last_restriction = Some(WebMediaRestriction::AutoplayBlocked);
            return Err(CodecError::Unsupported(AUTOPLAY_BLOCKED_REASON));
        }

        self.controller.apply_command(cmd)?;
        if let Some(synthetic) = &mut self.synthetic_fallback {
            synthetic.on_command(cmd)?;
        }
        match cmd {
            MediaCommand::Seek { .. } => {
                let retired = self.drain_and_release_queue();
                self.retired_stale_frames = self.retired_stale_frames.saturating_add(retired);
                self.last_frame = None;
            }
            MediaCommand::Close => {
                let retired = self.drain_and_release_queue();
                self.retired_stale_frames = self.retired_stale_frames.saturating_add(retired);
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
        let mut retained = VecDeque::with_capacity(self.queued_frames.len());
        while let Some(entry) = self.queued_frames.pop_front() {
            if entry.frame.is_gpu_backed {
                evicted += 1;
                self.release_optional_token(entry.frame_token);
            } else {
                retained.push_back(entry);
            }
        }
        self.queued_frames = retained;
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
    use std::cell::RefCell;
    use std::rc::Rc;

    use lim_ui_core::{
        BoundsPolicy, DrawOp, ImageSource, UiEngine, ViewportId, VisualSpec,
        taffy::prelude::{Size, Style, length},
    };
    use lim_codecs::{SeekMode, VideoColorInfo, contract_tests, publish_frame_to_slot};

    fn make_cpu_img(shade: u8) -> sk::Image {
        let info = sk::ImageInfo::new(
            (16, 16),
            sk::ColorType::RGBA8888,
            sk::AlphaType::Opaque,
            sk::ColorSpace::new_srgb(),
        );
        let pixels = vec![shade; 16 * 16 * 4];
        sk::images::raster_from_data(&info, sk::Data::new_copy(&pixels), 16 * 4).unwrap()
    }

    #[test]
    fn web_video_output_passes_shared_contract_tests() {
        contract_tests::verify_playback_controller_contract();
        let mut output = WebVideoOutput::new_synthetic(SyntheticCinemaConfig::default())
            .expect("synthetic web video output");
        assert_eq!(output.capability(), ImportCapability::web_webgl2_route_b());
        assert!(!output.capability().zero_copy);
        assert!(output.capability().gpu_blit_owned);

        contract_tests::verify_sync_video_output_contract(&mut output, |frame| frame.info);
    }

    #[test]
    fn web_autoplay_blocked_and_cors_tainted_errors_are_explicit() {
        let mut output = WebVideoOutput::new();
        let tex = output.primary_texture_id();
        let released = Rc::new(RefCell::new(Vec::<u64>::new()));
        let released_cb = Rc::clone(&released);
        output.set_on_frame_released(move |tok| released_cb.borrow_mut().push(tok));

        // 1. Browser autoplay policy blocks Play explicitly.
        output.set_autoplay_blocked(true);
        assert_eq!(
            output.on_command(MediaCommand::Play),
            Err(CodecError::Unsupported(AUTOPLAY_BLOCKED_REASON))
        );
        assert_eq!(
            output.last_restriction(),
            Some(WebMediaRestriction::AutoplayBlocked)
        );
        assert_eq!(output.controller().state(), PlaybackState::Idle);

        // User gesture unlocks autoplay -> Play succeeds.
        output.set_autoplay_blocked(false);
        assert_eq!(output.last_restriction(), None);
        output.on_command(MediaCommand::Play).unwrap();
        assert_eq!(output.controller().state(), PlaybackState::Playing);

        // 2. CORS-tainted video rejects submission AND still closes the VideoFrame token!
        output.set_cors_tainted(true);
        let epoch = output.controller().stream_epoch();
        let tainted_frame = WebVideoFrame {
            info: FrameInfo {
                stream_epoch: epoch,
                serial: 1,
                pts: MediaTime::new(0, 30).unwrap(),
                duration: Some(MediaTime::new(1, 30).unwrap()),
                coded_size: [16, 16],
                display_size: [16, 16],
                color: VideoColorInfo::srgb_full(),
            },
            image: make_cpu_img(10),
            is_gpu_backed: true,
        };
        assert_eq!(
            output.submit_imported_frame(tex, tainted_frame, Some(101)),
            Err(CodecError::Unsupported(CORS_TAINTED_REASON))
        );
        assert_eq!(
            output.last_restriction(),
            Some(WebMediaRestriction::CorsTainted)
        );
        assert_eq!(*released.borrow(), vec![101]);
    }

    #[test]
    fn web_video_frame_release_callback_balances_all_paths_and_publishes_to_slot() {
        let mut output = WebVideoOutput::new();
        let tex = output.primary_texture_id();
        let released = Rc::new(RefCell::new(Vec::<u64>::new()));
        let released_cb = Rc::clone(&released);
        output.set_on_frame_released(move |tok| released_cb.borrow_mut().push(tok));

        output.on_command(MediaCommand::Play).unwrap();
        let epoch1 = output.controller().stream_epoch();

        let make_frame = |epoch: u64, serial: u64, pts_num: i64, shade: u8| WebVideoFrame {
            info: FrameInfo {
                stream_epoch: epoch,
                serial,
                pts: MediaTime::new(pts_num, 30).unwrap(),
                duration: Some(MediaTime::new(1, 30).unwrap()),
                coded_size: [16, 16],
                display_size: [16, 16],
                color: VideoColorInfo::srgb_full(),
            },
            image: make_cpu_img(shade),
            is_gpu_backed: true,
        };

        // Queue frames 1 and 2; acquiring at pts=1 coalesces frame 1 and presents frame 2 ->
        // BOTH tokens (10 and 11) must invoke `on_frame_released`!
        output
            .submit_imported_frame(tex, make_frame(epoch1, 1, 0, 20), Some(10))
            .unwrap();
        output
            .submit_imported_frame(tex, make_frame(epoch1, 2, 1, 80), Some(11))
            .unwrap();
        let acq = output
            .acquire_frame(MediaTime::new(1, 30).unwrap())
            .unwrap()
            .expect("frame 2");
        assert_eq!(acq.info.serial, 2);
        assert_eq!(*released.borrow(), vec![10, 11]);

        // Publish to lim-ui-core Slot.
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

        // Queue frame 3, then simulate WebGL context loss -> token 12 released!
        output
            .submit_imported_frame(tex, make_frame(epoch1, 3, 2, 120), Some(12))
            .unwrap();
        output.on_gpu_context_lost();
        assert_eq!(output.dropped_on_context_loss(), 2); // queued frame 3 + cached frame 2
        assert_eq!(*released.borrow(), vec![10, 11, 12]);

        // Seek advances epoch; stale frame from epoch1 is rejected AND token 13 is still released!
        output
            .on_command(MediaCommand::Seek {
                position: MediaTime::new(30, 30).unwrap(),
                mode: SeekMode::Exact,
            })
            .unwrap();
        assert_eq!(
            output.submit_imported_frame(tex, make_frame(epoch1, 4, 3, 160), Some(13)),
            Err(CodecError::StaleEpoch {
                expected: epoch1 + 1,
                actual: epoch1,
            })
        );
        assert_eq!(*released.borrow(), vec![10, 11, 12, 13]);

        // Queue a frame in epoch2 then Close -> token 14 released on Close!
        output
            .submit_imported_frame(tex, make_frame(epoch1 + 1, 5, 30, 200), Some(14))
            .unwrap();
        output.on_command(MediaCommand::Close).unwrap();
        assert_eq!(*released.borrow(), vec![10, 11, 12, 13, 14]);
        assert_eq!(output.released_frame_count(), 5);
    }
}
