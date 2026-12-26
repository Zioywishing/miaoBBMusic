//! Android GPU host drivers: GLES3/EGL (`android-gl`) and Vulkan (`android-vulkan`)
//! (Blueprint §16.2, verified against `docs/wave0-toolchain-probe.md`).
//!
//! Important Wave 0 finding honored here:
//! - On `aarch64-linux-android`, `skia-safe` with `features = ["ganesh", "gl"]` (WITHOUT `"egl"`)
//!   compiles `GrGLMakeNativeInterface_egl.cpp`, links `-lEGL -lGLESv2`, hits the official prebuilt
//!   `skia-binaries` cache, and exposes `sk::gpu::gl::Interface::new_native()`.

use lim_ui_core::{UiEngine, ViewportId, skia_safe as sk};

use crate::pump::{FramePump, RenderSurface, SurfaceTarget};
use crate::types::{HostError, HostFrameStats, ViewMetrics, ViewToken};

/// OpenGL ES `GL_RGBA8` internal format constant (`0x8058`).
#[cfg(feature = "android-gl")]
const GL_RGBA8: u32 = 0x8058;

/// Android EGL/GLES3 host driver wrapping the active EGL surface framebuffer (either direct
/// `EGL_EXT_buffer_age` partial repaint OR a persistent offscreen FBO `age = 1` backing store
/// blitted to the window FBO).
#[cfg(feature = "android-gl")]
pub struct AndroidGlHost {
    viewport: ViewportId,
    active_token: Option<ViewToken>,
    generation_counter: u64,
    metrics: Option<ViewMetrics>,
    // Field drop order: drop Skia GPU surface BEFORE its owning DirectContext.
    offscreen: Option<sk::Surface>,
    direct_context: Option<sk::gpu::DirectContext>,
    offscreen_valid: bool,
    use_offscreen_fallback: bool,
    stencil_bits: usize,
    sample_count: usize,
    pump: FramePump,
}

#[cfg(feature = "android-gl")]
impl AndroidGlHost {
    /// Creates an unattached `AndroidGlHost` bound to `viewport`.
    ///
    /// When `use_offscreen_fallback` is `true`, the host consistently renders partial updates into
    /// a persistent Skia-owned GPU offscreen surface (`age = 1`) and blits to the window FBO,
    /// avoiding alternating backing stores or stale offscreen pixels when `EGL_EXT_buffer_age`
    /// varies between frames. When `false`, the host renders directly into `fbo_id` using the
    /// caller-provided `buffer_age`.
    pub fn new(viewport: ViewportId, use_offscreen_fallback: bool) -> Self {
        Self {
            viewport,
            active_token: None,
            generation_counter: 0,
            metrics: None,
            offscreen: None,
            direct_context: None,
            offscreen_valid: false,
            use_offscreen_fallback,
            stencil_bits: 8,
            sample_count: 0,
            pump: FramePump::new(),
        }
    }

    /// Configures MSAA sample count and stencil bit depth of the wrapped Android EGL framebuffer.
    pub fn set_framebuffer_config(&mut self, sample_count: usize, stencil_bits: usize) {
        self.sample_count = sample_count;
        self.stencil_bits = stencil_bits;
    }

    /// Active [`ViewToken`] if a native Android surface is currently attached.
    #[inline]
    pub fn active_token(&self) -> Option<ViewToken> {
        self.active_token
    }

    /// Mutable access to the underlying [`FramePump`].
    #[inline]
    pub fn pump_mut(&mut self) -> &mut FramePump {
        &mut self.pump
    }

    /// Mutable access to the active Ganesh GL `DirectContext`, if initialized.
    #[inline]
    pub fn direct_context_mut(&mut self) -> Option<&mut sk::gpu::DirectContext> {
        self.direct_context.as_mut()
    }

    /// Must be called on the Engine/GPU thread with a current EGLContext after Android's
    /// `SurfaceHolder.Callback.surfaceCreated`.
    pub fn on_surface_created(
        &mut self,
        engine: &mut UiEngine,
        metrics: ViewMetrics,
    ) -> Result<ViewToken, HostError> {
        metrics.validate()?;

        if self.direct_context.is_none() {
            let interface = sk::gpu::gl::Interface::new_native().ok_or_else(|| {
                HostError::GpuContext(
                    "skia_safe::gpu::gl::Interface::new_native() failed (is EGLContext current?)"
                        .into(),
                )
            })?;
            let ctx = sk::gpu::direct_contexts::make_gl(interface, None).ok_or_else(|| {
                HostError::GpuContext("skia_safe::gpu::direct_contexts::make_gl failed".into())
            })?;
            self.direct_context = Some(ctx);
        }

        if self.use_offscreen_fallback {
            let ctx = self
                .direct_context
                .as_mut()
                .ok_or_else(|| HostError::GpuContext("missing Android GL DirectContext".into()))?;
            self.offscreen = Some(create_gl_offscreen_surface(ctx, metrics.physical_size)?);
            self.offscreen_valid = false;
        }

        self.generation_counter = self.generation_counter.saturating_add(1);
        let token = ViewToken::new(self.viewport, self.generation_counter);
        self.active_token = Some(token);
        self.metrics = Some(metrics);
        self.pump.on_surface_reset();

        if engine.viewport_root(self.viewport).is_ok() {
            engine.set_viewport_size(
                self.viewport,
                metrics.logical_sk_size(),
                metrics.device_pixel_ratio,
            )?;
        } else {
            engine.create_viewport(
                self.viewport,
                metrics.logical_sk_size(),
                metrics.device_pixel_ratio,
                lim_ui_core::taffy::Style::default(),
            )?;
        }

        Ok(token)
    }

    /// Called on Android `SurfaceHolder.Callback.surfaceChanged` (size, DPR, or insets update).
    pub fn on_surface_changed(
        &mut self,
        engine: &mut UiEngine,
        token: ViewToken,
        metrics: ViewMetrics,
    ) -> Result<(), HostError> {
        let active = self.active_token.ok_or(HostError::StaleView(token))?;
        token.validate(active)?;
        metrics.validate()?;

        let prev = self.metrics;
        let size_or_dpr_changed = prev.is_none_or(|m| {
            m.physical_size != metrics.physical_size
                || (m.device_pixel_ratio - metrics.device_pixel_ratio).abs() > 1e-5
        });

        self.metrics = Some(metrics);
        engine.set_viewport_size(
            self.viewport,
            metrics.logical_sk_size(),
            metrics.device_pixel_ratio,
        )?;

        if size_or_dpr_changed {
            if self.use_offscreen_fallback {
                let ctx = self.direct_context.as_mut().ok_or_else(|| {
                    HostError::GpuContext("missing Android GL DirectContext".into())
                })?;
                self.offscreen = Some(create_gl_offscreen_surface(ctx, metrics.physical_size)?);
                self.offscreen_valid = false;
            }
            self.pump.on_surface_reset();
        }
        Ok(())
    }

    /// Borrows the active Android GLES3 `DirectContext` inside a narrowly scoped
    /// [`crate::GpuImportContext`] callback on the GL owner thread.
    pub fn with_gpu_import_context<R>(
        &mut self,
        f: impl FnOnce(&mut crate::GpuImportContext<'_>) -> R,
    ) -> Result<R, HostError> {
        let gpu_generation = self.pump.gpu_generation();
        let direct_context = self.direct_context.as_mut().ok_or_else(|| {
            HostError::GpuContext("Android GL DirectContext is not initialized".into())
        })?;
        let mut gpu = crate::GpuImportContext::AndroidGl {
            direct_context,
            gpu_generation,
        };
        Ok(f(&mut gpu))
    }

    /// Executes one 3-phase frame into the active Android GLES3 FBO `fbo_id` using `buffer_age`
    /// queried by the Kotlin/C++ shell via `EGL_EXT_buffer_age` (`0` if unsupported/virgin).
    ///
    /// After returning `Ok(stats)`, if `!stats.skipped_empty`, the Android shell invokes
    /// `eglSwapBuffers` (or `eglSwapBuffersWithDamageKHR` when appropriate).
    pub fn on_draw_frame(
        &mut self,
        engine: &mut UiEngine,
        token: ViewToken,
        background: sk::Color4f,
        buffer_age: u8,
        fbo_id: u32,
    ) -> Result<HostFrameStats, HostError> {
        let active = self.active_token.ok_or(HostError::StaleView(token))?;
        token.validate(active)?;
        let metrics = self
            .metrics
            .ok_or(HostError::InvalidConfig("AndroidGlHost has no active metrics"))?;
        let ctx = self
            .direct_context
            .as_mut()
            .ok_or_else(|| HostError::GpuContext("Android GL DirectContext is not initialized".into()))?;

        // When persistent offscreen FBO mode is enabled, ALWAYS render through the single
        // authoritative offscreen backing store (`age = 1`) and blit to `fbo_id`. Never alternate
        // between offscreen and direct-FBO modes across frames, which would leave offscreen stale.
        if self.use_offscreen_fallback {
            if self.offscreen.is_none() {
                self.offscreen = Some(create_gl_offscreen_surface(ctx, metrics.physical_size)?);
                self.offscreen_valid = false;
            }
            let offscreen = self
                .offscreen
                .as_mut()
                .ok_or_else(|| HostError::SurfaceCreation("missing offscreen GL surface".into()))?;
            let mut adapter = AndroidGlOffscreenAdapter {
                direct_context: ctx,
                offscreen,
                offscreen_valid: &mut self.offscreen_valid,
                physical_size: metrics.physical_size,
                sample_count: self.sample_count,
                stencil_bits: self.stencil_bits,
                fbo_id,
            };
            self.pump
                .draw_frame(engine, self.viewport, &mut adapter, background)
        } else {
            let mut adapter = AndroidGlDirectFboAdapter {
                direct_context: ctx,
                physical_size: metrics.physical_size,
                sample_count: self.sample_count,
                stencil_bits: self.stencil_bits,
                fbo_id,
                buffer_age,
                surface: None,
                can_skip_empty: buffer_age > 0,
            };
            self.pump
                .draw_frame(engine, self.viewport, &mut adapter, background)
        }
    }

    /// Notifies the host that the native Android shell's `eglSwapBuffers` failed after
    /// [`Self::on_draw_frame`] returned `!skipped_empty`.
    ///
    /// Invalidates the offscreen/swapchain baseline and resets damage history so the next frame
    /// reconstructs the entire surface cleanly instead of trusting unpresented swapchain age.
    pub fn on_present_failed(&mut self) {
        self.offscreen_valid = false;
        self.pump.on_surface_reset();
    }

    /// Called on Android `SurfaceHolder.Callback.surfaceDestroyed`.
    ///
    /// Invalidates the current [`ViewToken`] and clears damage history while keeping `DirectContext`
    /// alive if the EGLContext remains valid (Blueprint §16.4).
    pub fn on_surface_destroyed(&mut self, token: ViewToken) -> Result<(), HostError> {
        let active = self.active_token.ok_or(HostError::StaleView(token))?;
        token.validate(active)?;
        self.active_token = None;
        self.offscreen = None;
        self.offscreen_valid = false;
        self.pump.on_surface_reset();
        Ok(())
    }

    /// Called when the Android EGLContext itself is lost/destroyed (Blueprint §16.4).
    ///
    /// Tears down Skia GPU state, calls `engine.on_gpu_context_lost()`, resets damage history, and
    /// returns the incremented host `gpu_generation`.
    pub fn on_gpu_context_lost(&mut self, engine: &mut UiEngine) -> u64 {
        // Abandon DirectContext BEFORE dropping `offscreen` so Skia issues zero GPU calls
        // on a lost or detached context.
        if let Some(mut ctx) = self.direct_context.take() {
            ctx.abandon();
        }
        self.offscreen = None;
        self.offscreen_valid = false;
        self.active_token = None;
        self.pump.on_gpu_context_lost(engine)
    }

    /// Safely abandons owned Skia GPU objects WITHOUT issuing any OpenGL ES calls.
    ///
    /// Call this before dropping [`AndroidGlHost`] during Activity teardown when the window
    /// surface is already gone and no EGLContext could be made current (for instance, when
    /// `surfaceDestroyed` fired prior to `onDestroy` and PBuffer fallback was unavailable or
    /// the EGL context was already lost).
    pub fn abandon_gpu_resources(&mut self) {
        // Mark DirectContext abandoned BEFORE releasing Skia surfaces so dropping `offscreen`
        // cannot invoke GLES destructors without a current EGL context.
        if let Some(mut ctx) = self.direct_context.take() {
            ctx.abandon();
        }
        self.offscreen = None;
        self.offscreen_valid = false;
        self.active_token = None;
        self.pump.on_surface_reset();
    }
}

#[cfg(feature = "android-gl")]
fn create_gl_offscreen_surface(
    ctx: &mut sk::gpu::DirectContext,
    physical_size: [u32; 2],
) -> Result<sk::Surface, HostError> {
    let w = i32::try_from(physical_size[0])
        .map_err(|_| HostError::InvalidConfig("Android GL width exceeds i32::MAX"))?;
    let h = i32::try_from(physical_size[1])
        .map_err(|_| HostError::InvalidConfig("Android GL height exceeds i32::MAX"))?;
    let info = sk::ImageInfo::new(
        (w, h),
        sk::ColorType::RGBA8888,
        sk::AlphaType::Premul,
        None,
    );
    sk::gpu::surfaces::render_target(
        ctx,
        sk::gpu::Budgeted::No,
        &info,
        None,
        Some(sk::gpu::SurfaceOrigin::BottomLeft),
        None,
        false,
        false,
    )
    .ok_or_else(|| {
        HostError::SurfaceCreation(format!(
            "failed to create {w}x{h} Android GL persistent offscreen surface"
        ))
    })
}

#[cfg(feature = "android-gl")]
fn wrap_android_fbo(
    ctx: &mut sk::gpu::DirectContext,
    physical_size: [u32; 2],
    sample_count: usize,
    stencil_bits: usize,
    fbo_id: u32,
) -> Result<sk::Surface, HostError> {
    let w = physical_size[0] as i32;
    let h = physical_size[1] as i32;
    let fb_info = sk::gpu::gl::FramebufferInfo {
        fboid: fbo_id,
        format: GL_RGBA8,
        protected: sk::gpu::Protected::No,
    };
    let backend_rt = sk::gpu::backend_render_targets::make_gl(
        (w, h),
        (sample_count > 0).then_some(sample_count),
        stencil_bits,
        fb_info,
    );
    sk::gpu::surfaces::wrap_backend_render_target(
        ctx,
        &backend_rt,
        sk::gpu::SurfaceOrigin::BottomLeft,
        sk::ColorType::RGBA8888,
        None,
        None,
    )
    .ok_or_else(|| {
        HostError::SurfaceCreation(format!(
            "failed to wrap Android GL FBO {fbo_id} ({w}x{h}) as Skia surface"
        ))
    })
}

#[cfg(feature = "android-gl")]
struct AndroidGlDirectFboAdapter<'a> {
    direct_context: &'a mut sk::gpu::DirectContext,
    physical_size: [u32; 2],
    sample_count: usize,
    stencil_bits: usize,
    fbo_id: u32,
    buffer_age: u8,
    surface: Option<sk::Surface>,
    can_skip_empty: bool,
}

#[cfg(feature = "android-gl")]
struct AndroidGlDirectTarget<'a> {
    direct_context: &'a mut sk::gpu::DirectContext,
    surface: &'a mut sk::Surface,
    age: u8,
}

#[cfg(feature = "android-gl")]
impl SurfaceTarget for AndroidGlDirectTarget<'_> {
    fn buffer_age(&self) -> u8 {
        self.age
    }

    fn canvas(&mut self) -> &sk::Canvas {
        self.surface.canvas()
    }

    fn flush_and_submit(&mut self) -> Result<(), HostError> {
        self.direct_context
            .flush_and_submit_surface(self.surface, sk::gpu::SyncCpu::No)
            .map_err(|e| HostError::PresentFailed(format!("Android GL flush_and_submit: {e:?}")))?;
        Ok(())
    }

    fn present(&mut self) -> Result<(), HostError> {
        // Actual `eglSwapBuffers` is executed by the Android native shell after `on_draw_frame`.
        Ok(())
    }
}

#[cfg(feature = "android-gl")]
impl RenderSurface for AndroidGlDirectFboAdapter<'_> {
    type Target<'a>
        = AndroidGlDirectTarget<'a>
    where
        Self: 'a;

    fn can_skip_empty_damage(&self) -> bool {
        self.can_skip_empty
    }

    fn acquire(&mut self) -> Result<Self::Target<'_>, HostError> {
        let wrapped = wrap_android_fbo(
            self.direct_context,
            self.physical_size,
            self.sample_count,
            self.stencil_bits,
            self.fbo_id,
        )?;
        self.surface = Some(wrapped);
        let surface = self.surface.as_mut().expect("just inserted");
        Ok(AndroidGlDirectTarget {
            direct_context: self.direct_context,
            surface,
            age: self.buffer_age,
        })
    }

    fn invalidate_current_target(&mut self) {
        self.surface = None;
    }

    fn on_present_committed(&mut self) {
        self.surface = None;
    }
}

#[cfg(feature = "android-gl")]
struct AndroidGlOffscreenAdapter<'a> {
    direct_context: &'a mut sk::gpu::DirectContext,
    offscreen: &'a mut sk::Surface,
    offscreen_valid: &'a mut bool,
    physical_size: [u32; 2],
    sample_count: usize,
    stencil_bits: usize,
    fbo_id: u32,
}

#[cfg(feature = "android-gl")]
struct AndroidGlOffscreenTarget<'a> {
    direct_context: &'a mut sk::gpu::DirectContext,
    offscreen: &'a mut sk::Surface,
    physical_size: [u32; 2],
    sample_count: usize,
    stencil_bits: usize,
    fbo_id: u32,
    age: u8,
}

#[cfg(feature = "android-gl")]
impl SurfaceTarget for AndroidGlOffscreenTarget<'_> {
    fn buffer_age(&self) -> u8 {
        self.age
    }

    fn canvas(&mut self) -> &sk::Canvas {
        self.offscreen.canvas()
    }

    fn flush_and_submit(&mut self) -> Result<(), HostError> {
        self.direct_context
            .flush_surface(self.offscreen)
            .map_err(|e| HostError::PresentFailed(format!("Android GL offscreen flush: {e:?}")))?;
        Ok(())
    }

    fn present(&mut self) -> Result<(), HostError> {
        let mut window_surface = wrap_android_fbo(
            self.direct_context,
            self.physical_size,
            self.sample_count,
            self.stencil_bits,
            self.fbo_id,
        )?;
        let snapshot = self.offscreen.image_snapshot();
        let mut paint = sk::Paint::default();
        paint.set_blend_mode(sk::BlendMode::Src);
        window_surface
            .canvas()
            .draw_image(&snapshot, (0.0, 0.0), Some(&paint));
        self.direct_context
            .flush_and_submit_surface(&mut window_surface, sk::gpu::SyncCpu::No)
            .map_err(|e| HostError::PresentFailed(format!("Android GL blit flush: {e:?}")))?;
        Ok(())
    }
}

#[cfg(feature = "android-gl")]
impl RenderSurface for AndroidGlOffscreenAdapter<'_> {
    type Target<'a>
        = AndroidGlOffscreenTarget<'a>
    where
        Self: 'a;

    fn can_skip_empty_damage(&self) -> bool {
        *self.offscreen_valid
    }

    fn acquire(&mut self) -> Result<Self::Target<'_>, HostError> {
        let age = if *self.offscreen_valid { 1 } else { 0 };
        Ok(AndroidGlOffscreenTarget {
            direct_context: self.direct_context,
            offscreen: self.offscreen,
            physical_size: self.physical_size,
            sample_count: self.sample_count,
            stencil_bits: self.stencil_bits,
            fbo_id: self.fbo_id,
            age,
        })
    }

    fn invalidate_current_target(&mut self) {
        *self.offscreen_valid = false;
    }

    fn on_present_committed(&mut self) {
        *self.offscreen_valid = true;
    }
}

/// Android Vulkan host driver using a persistent offscreen Vulkan surface (`age = 1` partial
/// repaint) blitted onto the acquired swapchain `VkImage` (Blueprint §16.2).
#[cfg(feature = "android-vulkan")]
pub struct AndroidVulkanHost {
    viewport: ViewportId,
    active_token: Option<ViewToken>,
    generation_counter: u64,
    metrics: Option<ViewMetrics>,
    // Field drop order: drop Skia GPU surface BEFORE its owning DirectContext.
    offscreen: Option<sk::Surface>,
    direct_context: Option<sk::gpu::DirectContext>,
    offscreen_valid: bool,
    pump: FramePump,
}

#[cfg(feature = "android-vulkan")]
impl AndroidVulkanHost {
    /// Creates a new `AndroidVulkanHost` bound to `viewport`.
    pub fn new(viewport: ViewportId) -> Self {
        Self {
            viewport,
            active_token: None,
            generation_counter: 0,
            metrics: None,
            offscreen: None,
            direct_context: None,
            offscreen_valid: false,
            pump: FramePump::new(),
        }
    }

    /// Initializes the Skia Ganesh Vulkan `DirectContext` from a caller-owned `vk::BackendContext`
    /// and binds an Android surface with `metrics`.
    pub fn on_surface_created(
        &mut self,
        engine: &mut UiEngine,
        backend_context: &sk::gpu::vk::BackendContext,
        metrics: ViewMetrics,
    ) -> Result<ViewToken, HostError> {
        metrics.validate()?;
        if self.direct_context.is_none() {
            let ctx = sk::gpu::direct_contexts::make_vulkan(backend_context, None).ok_or_else(
                || {
                    HostError::GpuContext(
                        "skia_safe::gpu::direct_contexts::make_vulkan failed".into(),
                    )
                },
            )?;
            self.direct_context = Some(ctx);
        }
        let ctx = self
            .direct_context
            .as_mut()
            .ok_or_else(|| HostError::GpuContext("missing Vulkan DirectContext".into()))?;
        self.offscreen = Some(create_vk_offscreen_surface(ctx, metrics.physical_size)?);
        self.offscreen_valid = false;

        self.generation_counter = self.generation_counter.saturating_add(1);
        let token = ViewToken::new(self.viewport, self.generation_counter);
        self.active_token = Some(token);
        self.metrics = Some(metrics);
        self.pump.on_surface_reset();

        if engine.viewport_root(self.viewport).is_ok() {
            engine.set_viewport_size(
                self.viewport,
                metrics.logical_sk_size(),
                metrics.device_pixel_ratio,
            )?;
        } else {
            engine.create_viewport(
                self.viewport,
                metrics.logical_sk_size(),
                metrics.device_pixel_ratio,
                lim_ui_core::taffy::Style::default(),
            )?;
        }
        Ok(token)
    }

    /// Handles swapchain resize / DPR changes, recreating the persistent offscreen Vulkan surface.
    pub fn on_surface_changed(
        &mut self,
        engine: &mut UiEngine,
        token: ViewToken,
        metrics: ViewMetrics,
    ) -> Result<(), HostError> {
        let active = self.active_token.ok_or(HostError::StaleView(token))?;
        token.validate(active)?;
        metrics.validate()?;
        let ctx = self
            .direct_context
            .as_mut()
            .ok_or_else(|| HostError::GpuContext("missing Vulkan DirectContext".into()))?;
        self.offscreen = Some(create_vk_offscreen_surface(ctx, metrics.physical_size)?);
        self.offscreen_valid = false;
        self.metrics = Some(metrics);
        self.pump.on_surface_reset();
        engine.set_viewport_size(
            self.viewport,
            metrics.logical_sk_size(),
            metrics.device_pixel_ratio,
        )?;
        Ok(())
    }

    /// Replays partial damage into the persistent offscreen Vulkan surface and blits onto the
    /// acquired swapchain `VkImage` (`swapchain_image_info`).
    pub fn on_draw_frame(
        &mut self,
        engine: &mut UiEngine,
        token: ViewToken,
        background: sk::Color4f,
        swapchain_image_info: &sk::gpu::vk::ImageInfo,
    ) -> Result<HostFrameStats, HostError> {
        let active = self.active_token.ok_or(HostError::StaleView(token))?;
        token.validate(active)?;
        let metrics = self.metrics.ok_or(HostError::InvalidConfig(
            "AndroidVulkanHost has no active metrics",
        ))?;
        let ctx = self
            .direct_context
            .as_mut()
            .ok_or_else(|| HostError::GpuContext("missing Vulkan DirectContext".into()))?;
        let offscreen = self.offscreen.as_mut().ok_or_else(|| {
            HostError::SurfaceCreation("missing Vulkan offscreen surface".into())
        })?;
        let mut adapter = AndroidVkAdapter {
            direct_context: ctx,
            offscreen,
            offscreen_valid: &mut self.offscreen_valid,
            physical_size: metrics.physical_size,
            swapchain_image_info,
        };
        self.pump
            .draw_frame(engine, self.viewport, &mut adapter, background)
    }

    /// Notifies the host that Vulkan swapchain presentation failed after [`Self::on_draw_frame`].
    pub fn on_present_failed(&mut self) {
        self.offscreen_valid = false;
        self.pump.on_surface_reset();
    }

    /// Detaches the current Vulkan swapchain surface while keeping `DirectContext` intact.
    pub fn on_surface_destroyed(&mut self, token: ViewToken) -> Result<(), HostError> {
        let active = self.active_token.ok_or(HostError::StaleView(token))?;
        token.validate(active)?;
        self.active_token = None;
        self.offscreen = None;
        self.offscreen_valid = false;
        self.pump.on_surface_reset();
        Ok(())
    }

    /// Tears down the Vulkan `DirectContext` after `VK_ERROR_DEVICE_LOST` (Blueprint §16.4).
    pub fn on_gpu_context_lost(&mut self, engine: &mut UiEngine) -> u64 {
        // Abandon DirectContext BEFORE dropping `offscreen` so Skia issues zero GPU calls
        // on a lost or detached context.
        if let Some(mut ctx) = self.direct_context.take() {
            ctx.abandon();
        }
        self.offscreen = None;
        self.offscreen_valid = false;
        self.active_token = None;
        self.pump.on_gpu_context_lost(engine)
    }
}

#[cfg(feature = "android-vulkan")]
fn create_vk_offscreen_surface(
    ctx: &mut sk::gpu::DirectContext,
    physical_size: [u32; 2],
) -> Result<sk::Surface, HostError> {
    let w = physical_size[0] as i32;
    let h = physical_size[1] as i32;
    let info = sk::ImageInfo::new(
        (w, h),
        sk::ColorType::RGBA8888,
        sk::AlphaType::Premul,
        None,
    );
    sk::gpu::surfaces::render_target(
        ctx,
        sk::gpu::Budgeted::No,
        &info,
        None,
        Some(sk::gpu::SurfaceOrigin::TopLeft),
        None,
        false,
        false,
    )
    .ok_or_else(|| {
        HostError::SurfaceCreation(format!(
            "failed to create {w}x{h} Android Vulkan offscreen surface"
        ))
    })
}

#[cfg(feature = "android-vulkan")]
struct AndroidVkAdapter<'a> {
    direct_context: &'a mut sk::gpu::DirectContext,
    offscreen: &'a mut sk::Surface,
    offscreen_valid: &'a mut bool,
    physical_size: [u32; 2],
    swapchain_image_info: &'a sk::gpu::vk::ImageInfo,
}

#[cfg(feature = "android-vulkan")]
struct AndroidVkTarget<'a> {
    direct_context: &'a mut sk::gpu::DirectContext,
    offscreen: &'a mut sk::Surface,
    physical_size: [u32; 2],
    swapchain_image_info: &'a sk::gpu::vk::ImageInfo,
    age: u8,
}

#[cfg(feature = "android-vulkan")]
impl SurfaceTarget for AndroidVkTarget<'_> {
    fn buffer_age(&self) -> u8 {
        self.age
    }

    fn canvas(&mut self) -> &sk::Canvas {
        self.offscreen.canvas()
    }

    fn flush_and_submit(&mut self) -> Result<(), HostError> {
        self.direct_context
            .flush_surface(self.offscreen)
            .map_err(|e| HostError::PresentFailed(format!("Vulkan offscreen flush: {e:?}")))?;
        Ok(())
    }

    fn present(&mut self) -> Result<(), HostError> {
        let w = self.physical_size[0] as i32;
        let h = self.physical_size[1] as i32;
        let backend_rt =
            sk::gpu::backend_render_targets::make_vk((w, h), self.swapchain_image_info);
        let mut swapchain_surface = sk::gpu::surfaces::wrap_backend_render_target(
            self.direct_context,
            &backend_rt,
            sk::gpu::SurfaceOrigin::TopLeft,
            sk::ColorType::RGBA8888,
            None,
            None,
        )
        .ok_or_else(|| {
            HostError::SurfaceCreation("failed to wrap Vulkan swapchain VkImage".into())
        })?;

        let snapshot = self.offscreen.image_snapshot();
        let mut paint = sk::Paint::default();
        paint.set_blend_mode(sk::BlendMode::Src);
        swapchain_surface
            .canvas()
            .draw_image(&snapshot, (0.0, 0.0), Some(&paint));

        self.direct_context
            .flush_and_submit_surface(&mut swapchain_surface, sk::gpu::SyncCpu::No)
            .map_err(|e| HostError::PresentFailed(format!("Vulkan swapchain flush: {e:?}")))?;
        Ok(())
    }
}

#[cfg(feature = "android-vulkan")]
impl RenderSurface for AndroidVkAdapter<'_> {
    type Target<'a>
        = AndroidVkTarget<'a>
    where
        Self: 'a;

    fn can_skip_empty_damage(&self) -> bool {
        *self.offscreen_valid
    }

    fn acquire(&mut self) -> Result<Self::Target<'_>, HostError> {
        let age = if *self.offscreen_valid { 1 } else { 0 };
        Ok(AndroidVkTarget {
            direct_context: self.direct_context,
            offscreen: self.offscreen,
            physical_size: self.physical_size,
            swapchain_image_info: self.swapchain_image_info,
            age,
        })
    }

    fn invalidate_current_target(&mut self) {
        *self.offscreen_valid = false;
    }

    fn on_present_committed(&mut self) {
        *self.offscreen_valid = true;
    }
}

/// Event-driven Android GLES3 [`crate::HostApp`] driver pairing [`AndroidGlHost`] with
/// [`crate::HostDriver`] so Android JNI shells do not duplicate surface, input, frame-clock, or
/// command-queue boilerplate across applications.
#[cfg(feature = "android-gl")]
pub struct AndroidAppDriver<A: crate::HostApp> {
    driver: crate::HostDriver<A>,
    gl_host: AndroidGlHost,
}

#[cfg(feature = "android-gl")]
impl<A: crate::HostApp> AndroidAppDriver<A> {
    /// Creates an unattached [`AndroidAppDriver`] bound to `viewport`.
    #[must_use]
    pub fn new(viewport: ViewportId, use_offscreen_fallback: bool, app: A) -> Self {
        Self {
            driver: crate::HostDriver::new(viewport, app),
            gl_host: AndroidGlHost::new(viewport, use_offscreen_fallback),
        }
    }

    /// Read-only access to the underlying [`crate::HostDriver`].
    #[inline]
    #[must_use]
    pub fn driver(&self) -> &crate::HostDriver<A> {
        &self.driver
    }

    /// Mutable access to the underlying [`crate::HostDriver`].
    #[inline]
    pub fn driver_mut(&mut self) -> &mut crate::HostDriver<A> {
        &mut self.driver
    }

    /// Mutable access to the underlying [`AndroidGlHost`].
    #[inline]
    pub fn gl_host_mut(&mut self) -> &mut AndroidGlHost {
        &mut self.gl_host
    }

    /// Attaches a newly created Android EGL surface, initializes Skia Ganesh GL, and calls
    /// [`crate::HostApp::on_init`] (first time) or [`crate::HostApp::on_metrics_changed`] (re-attach).
    pub fn on_surface_created(
        &mut self,
        metrics: ViewMetrics,
        settings: &crate::PlatformSettings,
    ) -> Result<ViewToken, HostError> {
        let token = self
            .gl_host
            .on_surface_created(self.driver.engine_mut(), metrics)?;
        self.driver.attach_view(token, metrics, settings)?;
        Ok(token)
    }

    /// Updates surface dimensions, DPR, safe-area padding, and IME insets.
    pub fn on_surface_changed(&mut self, metrics: ViewMetrics) -> Result<(), HostError> {
        let token = self
            .driver
            .active_token()
            .ok_or(HostError::InvalidConfig("AndroidAppDriver has no active surface"))?;
        self.gl_host
            .on_surface_changed(self.driver.engine_mut(), token, metrics)?;
        self.driver.on_metrics_changed(metrics)
    }

    /// Advances the app frame tick by `dt_secs`, runs scoped GPU texture imports before
    /// `prepare_frame`, and renders one 3-phase frame into `fbo_id`.
    pub fn on_draw_frame(
        &mut self,
        fbo_id: u32,
        buffer_age: u8,
        dt_secs: f32,
    ) -> Result<HostFrameStats, HostError> {
        let token = self
            .driver
            .active_token()
            .ok_or(HostError::InvalidConfig("AndroidAppDriver has no active surface"))?;
        self.driver.step_frame(dt_secs)?;
        self.gl_host
            .with_gpu_import_context(|gpu| self.driver.run_gpu_import(gpu))??;
        let bg = self.driver.background();
        self.gl_host
            .on_draw_frame(self.driver.engine_mut(), token, bg, buffer_age, fbo_id)
    }

    /// Processes ready async completions and due timers at unclamped timestamp `now_ns` without
    /// drawing a frame. Returns `Ok(true)` if the Android shell should request a render pass.
    pub fn step_async_at(&mut self, now_ns: u64) -> Result<bool, HostError> {
        self.driver.step_async_at(now_ns)
    }

    /// Returns the app's combined [`crate::HostScheduleHint`].
    #[inline]
    #[must_use]
    pub fn schedule_hint(&self) -> crate::HostScheduleHint {
        self.driver.schedule_hint()
    }

    /// Returns the delay in milliseconds until the next scheduled wakeup (`None` when idle).
    #[inline]
    #[must_use]
    pub fn next_wakeup_delay_ms(&self) -> Option<u64> {
        self.driver.next_wakeup_delay_ms()
    }

    /// Detaches the active Android surface while keeping the initialized app alive.
    pub fn on_surface_destroyed(&mut self) {
        if let Some(token) = self.driver.active_token() {
            let _ = self.gl_host.on_surface_destroyed(token);
        }
        self.driver.detach_view();
    }

    /// Handles Android `EGL_CONTEXT_LOST`: tears down Skia GPU state, invalidates engine GPU
    /// resources once, and invokes [`crate::HostApp::on_gpu_context_lost`].
    pub fn on_gpu_context_lost(&mut self) -> Result<u64, HostError> {
        let gpu_gen = self.gl_host.on_gpu_context_lost(self.driver.engine_mut());
        self.driver.detach_view();
        self.driver.on_gpu_context_lost(gpu_gen)?;
        Ok(gpu_gen)
    }

    /// Notifies the swapchain damage tracker that `eglSwapBuffers` failed.
    pub fn on_present_failed(&mut self) {
        self.gl_host.on_present_failed();
    }

    /// Tears down GPU resources safely (honoring `gl_current`) and delivers
    /// [`crate::HostEvent::CloseRequested`] to the app.
    pub fn destroy(&mut self, gl_current: bool) {
        if !gl_current {
            self.gl_host.abandon_gpu_resources();
        } else if let Some(token) = self.driver.active_token() {
            let _ = self.gl_host.on_surface_destroyed(token);
        }
        self.driver.on_close_requested();
    }
}
