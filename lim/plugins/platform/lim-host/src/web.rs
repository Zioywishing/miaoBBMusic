//! Web Emscripten WebGL2 GPU host driver (Blueprint §16.3, verified against Emscripten 7.0.2
//! `<emscripten/html5_webgl.h>` and `skia-safe 0.158`).
//!
//! Architecture (Blueprint §16.3):
//! - Creates a WebGL2 context via Emscripten C FFI (`emscripten_webgl_create_context` +
//!   `emscripten_webgl_make_context_current`).
//! - Creates a Skia Ganesh GL `DirectContext` via `sk::gpu::interfaces::make_web_gl()` (falling
//!   back to `sk::gpu::gl::Interface::new_native()`).
//! - Renders partial damage into a **persistent offscreen FBO (`age = 1`)** and blits
//!   (`BlendMode::Src`) to Canvas FBO `0`, avoiding fragile `preserveDrawingBuffer` assumptions!

use std::ffi::{CString, c_char, c_int, c_void};

use lim_ui_core::{UiEngine, ViewportId, skia_safe as sk};

use crate::pump::{FramePump, RenderSurface, SurfaceTarget};
use crate::types::{HostError, HostFrameStats, ViewMetrics, ViewToken};

/// WebGL2 `GL_RGBA8` internal format constant (`0x8058`).
const GL_RGBA8: u32 = 0x8058;

/// Emscripten `EMSCRIPTEN_RESULT_SUCCESS` (`0`).
const EMSCRIPTEN_RESULT_SUCCESS: c_int = 0;

/// Exact C ABI layout of `EmscriptenWebGLContextAttributes` from `<emscripten/html5_webgl.h>`.
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct EmscriptenWebGLContextAttributes {
    pub alpha: bool,
    pub depth: bool,
    pub stencil: bool,
    pub antialias: bool,
    pub premultiplied_alpha: bool,
    pub preserve_drawing_buffer: bool,
    pub power_preference: c_int,
    pub fail_if_major_performance_caveat: bool,
    pub major_version: c_int,
    pub minor_version: c_int,
    pub enable_extensions_by_default: bool,
    pub explicit_swap_control: bool,
    pub proxy_context_to_main_thread: c_int,
    pub render_via_offscreen_back_buffer: bool,
    pub desynchronized: bool,
}

impl Default for EmscriptenWebGLContextAttributes {
    fn default() -> Self {
        Self {
            alpha: true,
            depth: false,
            stencil: true,
            antialias: false,
            premultiplied_alpha: true,
            preserve_drawing_buffer: false,
            power_preference: 0,
            fail_if_major_performance_caveat: false,
            major_version: 2,
            minor_version: 0,
            enable_extensions_by_default: true,
            explicit_swap_control: false,
            proxy_context_to_main_thread: 0,
            render_via_offscreen_back_buffer: false,
            desynchronized: false,
        }
    }
}

/// Emscripten WebGL context handle (`EMSCRIPTEN_WEBGL_CONTEXT_HANDLE = uintptr_t`).
pub type EmscriptenWebGLContextHandle = usize;

unsafe extern "C" {
    fn emscripten_webgl_init_context_attributes(
        attributes: *mut EmscriptenWebGLContextAttributes,
    );
    fn emscripten_webgl_create_context(
        target: *const c_char,
        attributes: *const EmscriptenWebGLContextAttributes,
    ) -> EmscriptenWebGLContextHandle;
    fn emscripten_webgl_make_context_current(context: EmscriptenWebGLContextHandle) -> c_int;
    fn emscripten_webgl_destroy_context(context: EmscriptenWebGLContextHandle) -> c_int;
    fn emscripten_webgl_get_drawing_buffer_size(
        context: EmscriptenWebGLContextHandle,
        width: *mut c_int,
        height: *mut c_int,
    ) -> c_int;
    fn emscripten_set_main_loop_arg(
        func: extern "C" fn(*mut c_void),
        arg: *mut c_void,
        fps: c_int,
        simulate_infinite_loop: bool,
    );
    fn emscripten_cancel_main_loop();
}

/// Web Emscripten WebGL2 host driver with persistent offscreen FBO (`age = 1`) → Canvas FBO 0 blit.
pub struct WebGlHost {
    canvas_selector: CString,
    gl_context: EmscriptenWebGLContextHandle,
    // Drop order: drop Skia GPU surface BEFORE its DirectContext, and both BEFORE destroying gl_context.
    offscreen: Option<sk::Surface>,
    direct_context: Option<sk::gpu::DirectContext>,
    offscreen_valid: bool,
    token: ViewToken,
    metrics: ViewMetrics,
    pump: FramePump,
}

impl WebGlHost {
    /// Creates a WebGL2 context on the target HTML canvas selector (e.g. `"#canvas"`), initializes
    /// Skia's Ganesh GL `DirectContext`, allocates the persistent offscreen FBO, and binds
    /// `viewport` in `engine`.
    pub fn new(
        engine: &mut UiEngine,
        canvas_selector: &str,
        viewport: ViewportId,
        metrics: ViewMetrics,
    ) -> Result<Self, HostError> {
        metrics.validate()?;
        let selector = CString::new(canvas_selector)
            .map_err(|_| HostError::InvalidConfig("canvas_selector contains interior NUL"))?;

        let (gl_context, mut direct_context) = init_webgl2_and_skia(&selector)?;
        let offscreen = match create_webgl_offscreen_surface(&mut direct_context, metrics.physical_size) {
            Ok(surface) => surface,
            Err(err) => {
                direct_context.abandon();
                drop(direct_context);
                // SAFETY: destroying newly created Emscripten WebGL handle on init failure.
                unsafe {
                    let _ = emscripten_webgl_destroy_context(gl_context);
                }
                return Err(err);
            }
        };

        let vp_res = if engine.viewport_root(viewport).is_ok() {
            engine.set_viewport_size(
                viewport,
                metrics.logical_sk_size(),
                metrics.device_pixel_ratio,
            )
        } else {
            engine
                .create_viewport(
                    viewport,
                    metrics.logical_sk_size(),
                    metrics.device_pixel_ratio,
                    lim_ui_core::taffy::Style::default(),
                )
                .map(|_| ())
        };
        if let Err(err) = vp_res {
            drop(offscreen);
            direct_context.abandon();
            drop(direct_context);
            // SAFETY: destroying newly created Emscripten WebGL handle on viewport setup failure.
            unsafe {
                let _ = emscripten_webgl_destroy_context(gl_context);
            }
            return Err(HostError::Engine(err));
        }

        Ok(Self {
            canvas_selector: selector,
            gl_context,
            offscreen: Some(offscreen),
            direct_context: Some(direct_context),
            offscreen_valid: false,
            token: ViewToken::new(viewport, 1),
            metrics,
            pump: FramePump::new(),
        })
    }

    /// Active [`ViewToken`] for this WebGL2 canvas view.
    #[inline]
    pub fn view_token(&self) -> ViewToken {
        self.token
    }

    /// Current validated [`ViewMetrics`].
    #[inline]
    pub fn metrics(&self) -> ViewMetrics {
        self.metrics
    }

    /// Queries the current WebGL drawing buffer dimensions `[width, height]` from Emscripten.
    pub fn drawing_buffer_size(&self) -> Result<[u32; 2], HostError> {
        let mut w: c_int = 0;
        let mut h: c_int = 0;
        // SAFETY: `self.gl_context` is an active handle owned by `Self`; `w` and `h` are valid
        // stack pointers.
        let rc = unsafe { emscripten_webgl_get_drawing_buffer_size(self.gl_context, &mut w, &mut h) };
        if rc != EMSCRIPTEN_RESULT_SUCCESS || w <= 0 || h <= 0 {
            return Err(HostError::GpuContext(format!(
                "emscripten_webgl_get_drawing_buffer_size failed (rc={rc}, size={w}x{h})"
            )));
        }
        Ok([w as u32, h as u32])
    }

    /// Handles browser canvas resize, DPR change, or insets/keyboard update.
    ///
    /// Only recreates the persistent offscreen FBO when physical framebuffer dimensions change so
    /// soft-keyboard or safe-area inset changes never cause GPU surface thrashing.
    pub fn resize(
        &mut self,
        engine: &mut UiEngine,
        metrics: ViewMetrics,
    ) -> Result<(), HostError> {
        metrics.validate()?;
        let size_changed = self.metrics.physical_size != metrics.physical_size
            || (self.metrics.device_pixel_ratio - metrics.device_pixel_ratio).abs() > 1e-5;
        self.metrics = metrics;
        engine.set_viewport_size(
            self.token.viewport,
            metrics.logical_sk_size(),
            metrics.device_pixel_ratio,
        )?;
        if size_changed {
            self.make_current()?;
            let ctx = self
                .direct_context
                .as_mut()
                .ok_or_else(|| HostError::GpuContext("WebGL2 DirectContext is not active".into()))?;
            self.offscreen = Some(create_webgl_offscreen_surface(ctx, metrics.physical_size)?);
            self.offscreen_valid = false;
            self.pump.on_surface_reset();
        }
        Ok(())
    }

    /// Borrows the active WebGL2 Skia `DirectContext` (making the WebGL2 context current first)
    /// inside a narrowly scoped [`crate::GpuImportContext`] callback on the browser main thread.
    pub fn with_gpu_import_context<R>(
        &mut self,
        f: impl FnOnce(&mut crate::GpuImportContext<'_>) -> R,
    ) -> Result<R, HostError> {
        self.make_current()?;
        let gpu_generation = self.pump.gpu_generation();
        let direct_context = self
            .direct_context
            .as_mut()
            .ok_or_else(|| HostError::GpuContext("WebGL2 DirectContext is not active".into()))?;
        let mut gpu = crate::GpuImportContext::WebGl {
            direct_context,
            gpu_generation,
        };
        Ok(f(&mut gpu))
    }

    /// Drives one 3-phase frame: partial replay into the persistent offscreen FBO (`age = 1`)
    /// followed by a full-frame `BlendMode::Src` blit onto Canvas FBO 0.
    pub fn draw_frame(
        &mut self,
        engine: &mut UiEngine,
        background: sk::Color4f,
    ) -> Result<HostFrameStats, HostError> {
        self.make_current()?;
        let ctx = self
            .direct_context
            .as_mut()
            .ok_or_else(|| HostError::GpuContext("WebGL2 DirectContext is not active".into()))?;
        let offscreen = self
            .offscreen
            .as_mut()
            .ok_or_else(|| HostError::SurfaceCreation("WebGL2 offscreen FBO is not active".into()))?;
        let mut adapter = WebGlOffscreenAdapter {
            direct_context: ctx,
            offscreen,
            offscreen_valid: &mut self.offscreen_valid,
            physical_size: self.metrics.physical_size,
        };
        self.pump
            .draw_frame(engine, self.token.viewport, &mut adapter, background)
    }

    /// Handles `webglcontextlost` + `webglcontextrestored` (Blueprint §16.4): tears down Skia GPU
    /// resources BEFORE destroying the lost WebGL2 context, invalidates engine GPU resources once,
    /// rebuilds the WebGL2 + Skia `DirectContext` and offscreen FBO, and returns the new
    /// `gpu_generation`.
    pub fn on_gpu_context_lost(&mut self, engine: &mut UiEngine) -> Result<u64, HostError> {
        // Mark DirectContext abandoned BEFORE dropping `offscreen` so Skia issues zero GL calls
        // on a lost WebGL2 context, then destroy the Emscripten context handle.
        if let Some(mut ctx) = self.direct_context.take() {
            ctx.abandon();
        }
        self.offscreen = None;
        self.offscreen_valid = false;
        let gpu_gen = self.pump.on_gpu_context_lost(engine);

        if self.gl_context != 0 {
            // SAFETY: destroying previously owned Emscripten WebGL context handle before recreate.
            unsafe {
                let _ = emscripten_webgl_destroy_context(self.gl_context);
            }
            self.gl_context = 0;
        }

        let (gl_context, mut direct_context) = init_webgl2_and_skia(&self.canvas_selector)?;
        let offscreen =
            match create_webgl_offscreen_surface(&mut direct_context, self.metrics.physical_size) {
                Ok(surface) => surface,
                Err(err) => {
                    direct_context.abandon();
                    drop(direct_context);
                    // SAFETY: destroying newly created Emscripten WebGL handle on surface failure.
                    unsafe {
                        let _ = emscripten_webgl_destroy_context(gl_context);
                    }
                    return Err(err);
                }
            };
        self.gl_context = gl_context;
        self.direct_context = Some(direct_context);
        self.offscreen = Some(offscreen);
        self.offscreen_valid = false;
        Ok(gpu_gen)
    }

    /// Registers a `requestAnimationFrame` main loop via `emscripten_set_main_loop_arg`.
    ///
    /// # Safety
    /// `arg` must remain valid for the entire lifetime of the Emscripten main loop until
    /// [`Self::cancel_main_loop`] is called.
    pub unsafe fn start_main_loop(
        callback: extern "C" fn(*mut c_void),
        arg: *mut c_void,
        simulate_infinite_loop: bool,
    ) {
        // SAFETY: delegated to caller's lifetime guarantee on `arg`; `fps = 0` selects browser
        // `requestAnimationFrame`.
        unsafe {
            emscripten_set_main_loop_arg(callback, arg, 0, simulate_infinite_loop);
        }
    }

    /// Cancels the active Emscripten `requestAnimationFrame` main loop.
    pub fn cancel_main_loop() {
        // SAFETY: safe Emscripten runtime call on the browser main thread.
        unsafe {
            emscripten_cancel_main_loop();
        }
    }

    fn make_current(&self) -> Result<(), HostError> {
        if self.gl_context == 0 {
            return Err(HostError::GpuContext(
                "WebGL2 context handle is not active".into(),
            ));
        }
        // SAFETY: `self.gl_context` is owned by `self` and non-zero while alive.
        let rc = unsafe { emscripten_webgl_make_context_current(self.gl_context) };
        if rc != EMSCRIPTEN_RESULT_SUCCESS {
            return Err(HostError::GpuContext(format!(
                "emscripten_webgl_make_context_current failed (rc={rc})"
            )));
        }
        Ok(())
    }
}

impl Drop for WebGlHost {
    fn drop(&mut self) {
        // Drop Skia GPU resources BEFORE destroying the WebGL2 context.
        self.offscreen = None;
        if let Some(mut ctx) = self.direct_context.take() {
            ctx.abandon();
        }
        if self.gl_context != 0 {
            // SAFETY: destroying owned Emscripten WebGL context handle on drop.
            unsafe {
                let _ = emscripten_webgl_destroy_context(self.gl_context);
            }
            self.gl_context = 0;
        }
    }
}

fn init_webgl2_and_skia(
    selector: &CString,
) -> Result<(EmscriptenWebGLContextHandle, sk::gpu::DirectContext), HostError> {
    let mut attrs = EmscriptenWebGLContextAttributes::default();
    // SAFETY: `attrs` is a valid C-layout struct matching `<emscripten/html5_webgl.h>`.
    unsafe {
        emscripten_webgl_init_context_attributes(&mut attrs);
    }
    attrs.major_version = 2;
    attrs.minor_version = 0;
    attrs.alpha = true;
    attrs.depth = false;
    attrs.stencil = true;
    attrs.antialias = false;
    attrs.preserve_drawing_buffer = false;

    // SAFETY: `selector` is NUL-terminated and `attrs` is initialized.
    let gl_context = unsafe { emscripten_webgl_create_context(selector.as_ptr(), &attrs) };
    if gl_context == 0 {
        return Err(HostError::GpuContext(
            "emscripten_webgl_create_context failed (WebGL2 unavailable)".into(),
        ));
    }

    // SAFETY: `gl_context` was just created and verified non-zero.
    let rc = unsafe { emscripten_webgl_make_context_current(gl_context) };
    if rc != EMSCRIPTEN_RESULT_SUCCESS {
        unsafe {
            let _ = emscripten_webgl_destroy_context(gl_context);
        }
        return Err(HostError::GpuContext(format!(
            "emscripten_webgl_make_context_current failed (rc={rc})"
        )));
    }

    let Some(interface) = sk::gpu::interfaces::make_web_gl()
        .or_else(sk::gpu::gl::Interface::new_native)
    else {
        // SAFETY: destroying newly created Emscripten WebGL handle on Skia interface failure.
        unsafe {
            let _ = emscripten_webgl_destroy_context(gl_context);
        }
        return Err(HostError::GpuContext(
            "Skia WebGL2 interface creation failed".into(),
        ));
    };
    let Some(direct_context) = sk::gpu::direct_contexts::make_gl(interface, None) else {
        // SAFETY: destroying newly created Emscripten WebGL handle on DirectContext failure.
        unsafe {
            let _ = emscripten_webgl_destroy_context(gl_context);
        }
        return Err(HostError::GpuContext(
            "skia_safe::gpu::direct_contexts::make_gl failed on WebGL2".into(),
        ));
    };
    Ok((gl_context, direct_context))
}

fn create_webgl_offscreen_surface(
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
        Some(sk::gpu::SurfaceOrigin::BottomLeft),
        None,
        false,
        false,
    )
    .ok_or_else(|| {
        HostError::SurfaceCreation(format!(
            "failed to create {w}x{h} WebGL2 persistent offscreen FBO"
        ))
    })
}

struct WebGlOffscreenAdapter<'a> {
    direct_context: &'a mut sk::gpu::DirectContext,
    offscreen: &'a mut sk::Surface,
    offscreen_valid: &'a mut bool,
    physical_size: [u32; 2],
}

struct WebGlOffscreenTarget<'a> {
    direct_context: &'a mut sk::gpu::DirectContext,
    offscreen: &'a mut sk::Surface,
    physical_size: [u32; 2],
    age: u8,
}

impl SurfaceTarget for WebGlOffscreenTarget<'_> {
    fn buffer_age(&self) -> u8 {
        self.age
    }

    fn canvas(&mut self) -> &sk::Canvas {
        self.offscreen.canvas()
    }

    fn flush_and_submit(&mut self) -> Result<(), HostError> {
        self.direct_context
            .flush_surface(self.offscreen)
            .map_err(|e| HostError::PresentFailed(format!("WebGL2 offscreen flush: {e:?}")))?;
        Ok(())
    }

    fn present(&mut self) -> Result<(), HostError> {
        let w = self.physical_size[0] as i32;
        let h = self.physical_size[1] as i32;
        let fb_info = sk::gpu::gl::FramebufferInfo {
            fboid: 0,
            format: GL_RGBA8,
            protected: sk::gpu::Protected::No,
        };
        let backend_rt = sk::gpu::backend_render_targets::make_gl((w, h), None, 8, fb_info);
        let mut canvas_surface = sk::gpu::surfaces::wrap_backend_render_target(
            self.direct_context,
            &backend_rt,
            sk::gpu::SurfaceOrigin::BottomLeft,
            sk::ColorType::RGBA8888,
            None,
            None,
        )
        .ok_or_else(|| {
            HostError::SurfaceCreation("failed to wrap WebGL2 Canvas FBO 0".into())
        })?;

        let snapshot = self.offscreen.image_snapshot();
        let mut paint = sk::Paint::default();
        paint.set_blend_mode(sk::BlendMode::Src);
        canvas_surface
            .canvas()
            .draw_image(&snapshot, (0.0, 0.0), Some(&paint));

        self.direct_context
            .flush_and_submit_surface(&mut canvas_surface, sk::gpu::SyncCpu::No)
            .map_err(|e| HostError::PresentFailed(format!("WebGL2 Canvas blit flush: {e:?}")))?;
        Ok(())
    }
}

impl RenderSurface for WebGlOffscreenAdapter<'_> {
    type Target<'a>
        = WebGlOffscreenTarget<'a>
    where
        Self: 'a;

    fn can_skip_empty_damage(&self) -> bool {
        *self.offscreen_valid
    }

    fn acquire(&mut self) -> Result<Self::Target<'_>, HostError> {
        let age = if *self.offscreen_valid { 1 } else { 0 };
        Ok(WebGlOffscreenTarget {
            direct_context: self.direct_context,
            offscreen: self.offscreen,
            physical_size: self.physical_size,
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

/// Event-driven Web Emscripten WebGL2 [`crate::HostApp`] driver pairing [`WebGlHost`] with
/// [`crate::HostDriver`] so Web C ABI shells do not duplicate canvas, input, clock, or command
/// boilerplate across applications.
pub struct WebAppDriver<A: crate::HostApp> {
    driver: crate::HostDriver<A>,
    gl_host: WebGlHost,
    context_lost: bool,
}

impl<A: crate::HostApp> WebAppDriver<A> {
    /// Creates a WebGL2 canvas host and initializes `app` via [`crate::HostApp::on_init`].
    pub fn new(
        canvas_selector: &str,
        viewport: ViewportId,
        metrics: ViewMetrics,
        settings: &crate::PlatformSettings,
        app: A,
    ) -> Result<Self, HostError> {
        let mut driver = crate::HostDriver::new(viewport, app);
        let gl_host = WebGlHost::new(driver.engine_mut(), canvas_selector, viewport, metrics)?;
        let token = gl_host.view_token();
        driver.attach_view(token, metrics, settings)?;
        Ok(Self {
            driver,
            gl_host,
            context_lost: false,
        })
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

    /// Whether the WebGL2 context is currently paused due to `webglcontextlost`.
    #[inline]
    #[must_use]
    pub const fn is_context_lost(&self) -> bool {
        self.context_lost
    }

    /// Resizes the WebGL2 offscreen FBO and notifies [`crate::HostApp::on_metrics_changed`].
    pub fn resize(&mut self, metrics: ViewMetrics) -> Result<(), HostError> {
        if !self.context_lost {
            self.gl_host.resize(self.driver.engine_mut(), metrics)?;
        }
        self.driver.on_metrics_changed(metrics)
    }

    /// Advances the app frame tick by `dt_secs`, runs scoped GPU texture imports before
    /// `prepare_frame`, and draws one 3-phase WebGL2 frame.
    ///
    /// Returns `Ok(None)` when drawing is paused because of `webglcontextlost`.
    pub fn draw_frame(&mut self, dt_secs: f32) -> Result<Option<HostFrameStats>, HostError> {
        if self.context_lost {
            return Ok(None);
        }
        self.driver.step_frame(dt_secs)?;
        self.gl_host
            .with_gpu_import_context(|gpu| self.driver.run_gpu_import(gpu))??;
        let bg = self.driver.background();
        let stats = self.gl_host.draw_frame(self.driver.engine_mut(), bg)?;
        Ok(Some(stats))
    }

    /// Processes ready async completions and due timers at unclamped timestamp `now_ns` without
    /// drawing a WebGL2 frame (works even while `context_lost` is `true`).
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

    /// Pauses drawing cleanly on `webglcontextlost` without double-bumping `gpu_generation`.
    pub fn on_context_lost(&mut self) {
        self.context_lost = true;
    }

    /// Rebuilds the WebGL2 + Skia Ganesh context on `webglcontextrestored`, invalidates engine
    /// GPU resources once, and invokes [`crate::HostApp::on_gpu_context_lost`].
    pub fn on_context_restored(&mut self) -> Result<u64, HostError> {
        let gpu_gen = self.gl_host.on_gpu_context_lost(self.driver.engine_mut())?;
        self.driver.on_gpu_context_lost(gpu_gen)?;
        self.context_lost = false;
        Ok(gpu_gen)
    }

    /// Delivers [`crate::HostEvent::CloseRequested`] to unmount the app cleanly before drop.
    pub fn destroy(&mut self) {
        self.driver.on_close_requested();
    }
}
