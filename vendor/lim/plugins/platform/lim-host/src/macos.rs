//! macOS Metal + native AppKit GPU host driver (Blueprint §16.1, verified on `skia-safe 0.158` +
//! Apple Silicon) with zero `winit` dependency.
//!
//! Architecture:
//! - Persistent offscreen Metal `sk::Surface` (`gpu::surfaces::render_target`) maintained by the
//!   host, providing deterministic `buffer_age = 1` partial repaint across frames.
//! - Final blit (`BlendMode::Src`) from the offscreen snapshot onto the current `CAMetalDrawable`
//!   wrapped via `gpu::surfaces::wrap_backend_render_target` + `mtl::TextureInfo`, followed by
//!   `flush_and_submit` and `cmd_buf.present_drawable(drawable); cmd_buf.commit();`.
//! - Real native AppKit `NSWindow` + `LimMacView: NSView<NSTextInputClient>` +
//!   `LimMacWindowDelegate: NSObject<NSWindowDelegate>` declared via `objc2::declare_class!`.
//! - Direct `lim-input` integration: `NSEvent` -> `PointerNormalizer` / `KeyboardState` and full
//!   bidirectional `NSTextInputClient` -> `lim_input::macos::MacImeBridge` with exact Flutter
//!   macOS `keyDown:` routing (`!handled && ime_open -> interpretKeyEvents:`).
//! - Native `NSWorkspace` / `NSAppearance` environment settings query (`brightness`,
//!   `reduced_transparency`, `reduced_motion`).

use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::ffi::c_void;
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Instant;

use core_graphics_types::geometry::CGSize;
use lim_input::macos::{
    MacImeBridge, logical_view_rect_to_appkit_view_rect, macos_modifier_flags_to_locks,
    nsevent_to_key_event, nsevent_to_pointer_data,
};
use lim_input::{
    ImeCloseReason, ImeConnectionId, InputRect, KeyPhase, KeyboardState, PointerNormalizer,
};
use lim_ui_core::{UiEngine, skia_safe as sk};
use metal::foreign_types::{ForeignType, ForeignTypeRef};
#[cfg(feature = "macos-a11y")]
use objc2::rc::Weak;
use objc2::rc::{Retained, autoreleasepool};
use objc2::runtime::{AnyClass, AnyObject, ProtocolObject, Sel};
use objc2::{ClassType, DeclaredClass, declare_class, msg_send, msg_send_id, mutability, sel};
use objc2_app_kit::{
    NSAppearanceCustomization, NSApplication, NSApplicationActivationPolicy, NSBackingStoreType,
    NSColor, NSCursor, NSEvent, NSEventModifierFlags, NSEventType, NSMenu, NSMenuItem, NSResponder,
    NSSharingServicePicker, NSTextInputClient, NSTrackingArea, NSTrackingAreaOptions, NSView,
    NSWindow, NSWindowDelegate, NSWindowOcclusionState, NSWindowStyleMask, NSWorkspace,
};
use objc2_foundation::{
    MainThreadMarker, NSArray, NSAttributedString, NSAttributedStringKey, NSNotification, NSObject,
    NSObjectProtocol, NSPoint, NSRange, NSRangePointer, NSRect, NSRectEdge, NSRunLoop,
    NSRunLoopCommonModes, NSSize, NSString, NSTimer, NSUInteger,
};
use objc2_quartz_core::CALayer;

use crate::gpu_scope::GpuImportContext;
use crate::pump::{FramePump, RenderSurface, SurfaceTarget};
use crate::schedule::HostWakeupController;
use crate::types::{
    Brightness, EventResult, FrameTiming, HostApp, HostCursor, HostError, HostEvent,
    HostFrameStats, HostImeCommand, HostTextMenuCommand, HostWindowCommand, OrientationLock,
    PlatformSettings, TextMenuAction, TextMenuActions, TextMenuEvent, TextMenuRequest,
    TextMenuToken, ViewMetrics, ViewToken, WindowCommandOutcome, WindowConfig, WindowStateSnapshot,
};

unsafe extern "C" {
    static _dispatch_main_q: c_void;
    fn dispatch_async_f(
        queue: *const c_void,
        context: *mut c_void,
        work: extern "C" fn(*mut c_void),
    );
}

struct MainQueueWake {
    alive: AtomicBool,
    view_ptr: usize,
}

extern "C" fn macos_main_queue_wake_trampoline(ctx: *mut c_void) {
    // SAFETY: `ctx` was produced via `Arc::into_raw` in the wakeup signal hook and is reclaimed
    // exactly once on the macOS main queue.
    let wake = unsafe { Arc::from_raw(ctx as *const MainQueueWake) };
    if !wake.alive.load(Ordering::Acquire) {
        return;
    }
    // SAFETY: Executes serially on the macOS main thread. `handle_window_will_close` and
    // `record_fatal_error` store `alive = false` on the main thread before `LimMacView` can be
    // released, so `view_ptr` is guaranteed to reference a live `LimMacView` for this call.
    let view = unsafe { &*(wake.view_ptr as *const LimMacView) };
    autoreleasepool(|_| {
        view.render_if_needed();
    });
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum MacTimerMode {
    Stopped,
    Repeating,
    OneShot(u64),
}

/// Persistent offscreen Metal GPU surface (`age = 1` partial repaint) with optional
/// `CAMetalLayer` presentation target (Blueprint §16.1).
pub struct MetalSurfaceDriver {
    device: metal::Device,
    command_queue: metal::CommandQueue,
    metal_layer: Option<metal::MetalLayer>,
    // Drop order: drop Skia GPU surface BEFORE its owning DirectContext.
    offscreen: sk::Surface,
    direct_context: sk::gpu::DirectContext,
    physical_size: [u32; 2],
    /// `true` once the persistent offscreen Metal texture contains the last committed frame
    /// (`buffer_age = 1`); `false` when virgin, resized, or invalidated (`buffer_age = 0`).
    offscreen_valid: bool,
}

impl MetalSurfaceDriver {
    /// Creates a headless/offscreen-only Metal GPU surface driver (no `CAMetalLayer` presentation;
    /// useful for GPU-accelerated offscreen rendering and Metal parity verification).
    pub fn new_offscreen(physical_size: [u32; 2]) -> Result<Self, HostError> {
        let device = metal::Device::system_default()
            .ok_or_else(|| HostError::GpuContext("no system default Metal device found".into()))?;
        let command_queue = device.new_command_queue();
        let mut direct_context = create_skia_metal_context(&device, &command_queue)?;
        let offscreen = create_offscreen_metal_surface(&mut direct_context, physical_size)?;
        Ok(Self {
            device,
            command_queue,
            metal_layer: None,
            direct_context,
            offscreen,
            physical_size,
            offscreen_valid: false,
        })
    }

    /// Creates a Metal GPU surface driver and attaches a `CAMetalLayer` directly to `ns_view`
    /// (`setWantsLayer(true)`, `setLayer(ca_layer)`, `setContentsScale(dpr)`).
    pub fn attach_to_nsview(
        ns_view: &NSView,
        physical_size: [u32; 2],
        dpr: f32,
        transparent: bool,
    ) -> Result<Self, HostError> {
        if physical_size[0] == 0 || physical_size[1] == 0 {
            return Err(HostError::InvalidConfig(
                "MetalSurfaceDriver::attach_to_nsview dimensions must be > 0",
            ));
        }
        if !dpr.is_finite() || dpr <= 0.0 {
            return Err(HostError::InvalidConfig(
                "MetalSurfaceDriver::attach_to_nsview dpr must be finite and > 0.0",
            ));
        }

        let device = metal::Device::system_default()
            .ok_or_else(|| HostError::GpuContext("no system default Metal device found".into()))?;
        let command_queue = device.new_command_queue();

        let metal_layer = metal::MetalLayer::new();
        metal_layer.set_device(&device);
        metal_layer.set_pixel_format(metal::MTLPixelFormat::BGRA8Unorm);
        metal_layer.set_presents_with_transaction(false);
        metal_layer.set_display_sync_enabled(true);
        // Per Blueprint §16.1: allow Skia blit / readback on drawable textures.
        metal_layer.set_framebuffer_only(false);
        metal_layer.set_opaque(!transparent);
        metal_layer.set_contents_scale(f64::from(dpr));
        metal_layer.set_drawable_size(CGSize::new(
            f64::from(physical_size[0].max(1)),
            f64::from(physical_size[1].max(1)),
        ));

        attach_metal_layer_to_nsview(ns_view, &metal_layer);

        let mut direct_context = create_skia_metal_context(&device, &command_queue)?;
        let offscreen = create_offscreen_metal_surface(&mut direct_context, physical_size)?;

        Ok(Self {
            device,
            command_queue,
            metal_layer: Some(metal_layer),
            direct_context,
            offscreen,
            physical_size,
            offscreen_valid: false,
        })
    }

    /// Reallocates the persistent offscreen Metal surface and updates `CAMetalLayer` drawable size
    /// and contents scale after a resize or DPR change.
    pub fn resize(&mut self, physical_size: [u32; 2], dpr: f32) -> Result<(), HostError> {
        if physical_size[0] == 0 || physical_size[1] == 0 {
            return Err(HostError::InvalidConfig(
                "MetalSurfaceDriver::resize dimensions must be > 0",
            ));
        }
        if !dpr.is_finite() || dpr <= 0.0 {
            return Err(HostError::InvalidConfig(
                "MetalSurfaceDriver::resize dpr must be finite and > 0.0",
            ));
        }
        if let Some(layer) = &self.metal_layer {
            layer.set_contents_scale(f64::from(dpr));
            layer.set_drawable_size(CGSize::new(
                f64::from(physical_size[0]),
                f64::from(physical_size[1]),
            ));
        }
        self.offscreen = create_offscreen_metal_surface(&mut self.direct_context, physical_size)?;
        self.physical_size = physical_size;
        self.offscreen_valid = false;
        Ok(())
    }

    /// Rebuilds the Skia Metal `DirectContext` and persistent offscreen surface after GPU context
    /// loss (Blueprint §16.4).
    pub fn recover_context(&mut self) -> Result<(), HostError> {
        let mut new_ctx = create_skia_metal_context(&self.device, &self.command_queue)?;
        let new_offscreen = create_offscreen_metal_surface(&mut new_ctx, self.physical_size)?;
        // Drop old offscreen surface while old direct_context is still alive, then replace context.
        self.offscreen = new_offscreen;
        self.direct_context = new_ctx;
        self.offscreen_valid = false;
        Ok(())
    }

    /// Underlying Metal device handle.
    #[inline]
    pub fn device(&self) -> &metal::Device {
        &self.device
    }

    /// Underlying Metal command queue (also shared with `lim-codecs-apple` FIFO fence completion
    /// handlers per Wave 0 Route B).
    #[inline]
    pub fn command_queue(&self) -> &metal::CommandQueue {
        &self.command_queue
    }

    /// Mutable access to the Skia Ganesh Metal `DirectContext`.
    #[inline]
    pub fn direct_context_mut(&mut self) -> &mut sk::gpu::DirectContext {
        &mut self.direct_context
    }

    /// Borrows the Skia Metal `DirectContext` and exact `metal::CommandQueue` inside a narrowly
    /// scoped [`GpuImportContext::Metal`] callback on the UI owner thread.
    pub fn with_gpu_import_context<R>(
        &mut self,
        gpu_generation: u64,
        f: impl FnOnce(&mut GpuImportContext<'_>) -> R,
    ) -> R {
        let mut gpu = GpuImportContext::Metal {
            direct_context: &mut self.direct_context,
            command_queue: &self.command_queue,
            gpu_generation,
        };
        f(&mut gpu)
    }

    /// Current physical framebuffer size `[width, height]`.
    #[inline]
    pub fn physical_size(&self) -> [u32; 2] {
        self.physical_size
    }

    /// Reads tightly-packed RGBA8888 premultiplied pixels from the persistent offscreen Metal
    /// surface (useful for GPU verification and screenshot readback).
    pub fn read_offscreen_rgba(&mut self) -> Result<Vec<u8>, HostError> {
        self.direct_context
            .flush_and_submit_surface(&mut self.offscreen, sk::gpu::SyncCpu::Yes)
            .map_err(|e| {
                HostError::GpuContext(format!("Metal flush_and_submit_surface: {e:?}"))
            })?;
        let w = self.physical_size[0] as usize;
        let h = self.physical_size[1] as usize;
        let row_bytes = w
            .checked_mul(4)
            .ok_or(HostError::InvalidConfig("Metal surface row_bytes overflow"))?;
        let total = row_bytes
            .checked_mul(h)
            .ok_or(HostError::InvalidConfig("Metal surface total size overflow"))?;
        let info = sk::ImageInfo::new(
            (w as i32, h as i32),
            sk::ColorType::RGBA8888,
            sk::AlphaType::Premul,
            None,
        );
        let mut pixels = vec![0u8; total];
        if !self
            .offscreen
            .read_pixels(&info, &mut pixels, row_bytes, (0, 0))
        {
            return Err(HostError::SurfaceCreation(
                "failed to read RGBA8888 pixels from Metal offscreen surface".into(),
            ));
        }
        Ok(pixels)
    }
}

/// Borrowed per-frame Metal render target acquired from [`MetalSurfaceDriver`].
pub struct MetalFrameTarget<'a> {
    command_queue: &'a metal::CommandQueue,
    metal_layer: Option<&'a metal::MetalLayer>,
    direct_context: &'a mut sk::gpu::DirectContext,
    offscreen: &'a mut sk::Surface,
    physical_size: [u32; 2],
    age: u8,
}

impl SurfaceTarget for MetalFrameTarget<'_> {
    #[inline]
    fn buffer_age(&self) -> u8 {
        self.age
    }

    #[inline]
    fn canvas(&mut self) -> &sk::Canvas {
        self.offscreen.canvas()
    }

    fn flush_and_submit(&mut self) -> Result<(), HostError> {
        self.direct_context
            .flush_surface(self.offscreen)
            .map_err(|e| HostError::PresentFailed(format!("Metal flush_surface failed: {e:?}")))?;
        if self.metal_layer.is_none() {
            // Offscreen-only mode: submit immediately without waiting for drawable blit.
            self.direct_context.submit(sk::gpu::SyncCpu::No);
        }
        Ok(())
    }

    fn present(&mut self) -> Result<(), HostError> {
        let Some(layer) = self.metal_layer else {
            return Ok(());
        };
        autoreleasepool(|_| {
            let drawable = layer.next_drawable().ok_or_else(|| {
                HostError::TransientUnavailable("CAMetalLayer::next_drawable returned None".into())
            })?;

            let w = self.physical_size[0] as i32;
            let h = self.physical_size[1] as i32;

            // SAFETY: `drawable.texture().as_ptr()` is a valid `id<MTLTexture>` alive for the
            // duration of the autoreleasepool and retained by `mtl::TextureInfo::new`.
            let mtl_info = unsafe {
                sk::gpu::mtl::TextureInfo::new(drawable.texture().as_ptr() as *const c_void)
            };
            let backend_rt = sk::gpu::backend_render_targets::make_mtl((w, h), &mtl_info);
            let mut drawable_surface = sk::gpu::surfaces::wrap_backend_render_target(
                self.direct_context,
                &backend_rt,
                sk::gpu::SurfaceOrigin::TopLeft,
                sk::ColorType::BGRA8888,
                None,
                None,
            )
            .ok_or_else(|| {
                HostError::SurfaceCreation(
                    "failed to wrap CAMetalDrawable as Skia Metal surface".into(),
                )
            })?;

            let snapshot = self.offscreen.image_snapshot();
            let mut blit_paint = sk::Paint::default();
            blit_paint.set_blend_mode(sk::BlendMode::Src);
            drawable_surface
                .canvas()
                .draw_image(&snapshot, (0.0, 0.0), Some(&blit_paint));

            self.direct_context
                .flush_and_submit()
                .map_err(|e| HostError::PresentFailed(format!("Metal flush_and_submit: {e:?}")))?;

            let cmd_buf = self.command_queue.new_command_buffer();
            cmd_buf.present_drawable(drawable);
            cmd_buf.commit();
            Ok(())
        })
    }
}

impl RenderSurface for MetalSurfaceDriver {
    type Target<'a> = MetalFrameTarget<'a>;

    fn can_skip_empty_damage(&self) -> bool {
        self.offscreen_valid
    }

    fn acquire(&mut self) -> Result<Self::Target<'_>, HostError> {
        let age = if self.offscreen_valid { 1 } else { 0 };
        Ok(MetalFrameTarget {
            command_queue: &self.command_queue,
            metal_layer: self.metal_layer.as_ref(),
            direct_context: &mut self.direct_context,
            offscreen: &mut self.offscreen,
            physical_size: self.physical_size,
            age,
        })
    }

    fn invalidate_current_target(&mut self) {
        self.offscreen_valid = false;
    }

    fn on_present_committed(&mut self) {
        self.offscreen_valid = true;
    }
}

fn create_skia_metal_context(
    device: &metal::Device,
    queue: &metal::CommandQueue,
) -> Result<sk::gpu::DirectContext, HostError> {
    // SAFETY: `device` and `queue` are valid Metal Objective-C objects; `mtl::BackendContext::new`
    // retains both handles internally and releases them on Drop.
    let backend_ctx = unsafe {
        sk::gpu::mtl::BackendContext::new(
            device.as_ptr() as *const c_void,
            queue.as_ptr() as *const c_void,
        )
    };
    sk::gpu::direct_contexts::make_metal(&backend_ctx, None).ok_or_else(|| {
        HostError::GpuContext("skia_safe::gpu::direct_contexts::make_metal failed".into())
    })
}

fn create_offscreen_metal_surface(
    direct_context: &mut sk::gpu::DirectContext,
    physical_size: [u32; 2],
) -> Result<sk::Surface, HostError> {
    let w = i32::try_from(physical_size[0])
        .map_err(|_| HostError::InvalidConfig("Metal surface width exceeds i32::MAX"))?;
    let h = i32::try_from(physical_size[1])
        .map_err(|_| HostError::InvalidConfig("Metal surface height exceeds i32::MAX"))?;
    if w <= 0 || h <= 0 {
        return Err(HostError::InvalidConfig(
            "Metal surface dimensions must be > 0",
        ));
    }
    let info = sk::ImageInfo::new(
        (w, h),
        sk::ColorType::BGRA8888,
        sk::AlphaType::Premul,
        None,
    );
    sk::gpu::surfaces::render_target(
        direct_context,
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
            "failed to create persistent {w}x{h} offscreen Metal render_target"
        ))
    })
}

fn attach_metal_layer_to_nsview(ns_view: &NSView, metal_layer: &metal::MetalLayer) {
    // SAFETY: `ns_view` is a valid main-thread `NSView` reference; `metal_layer.as_ptr()` is a
    // valid `CAMetalLayer*` (subclass of `CALayer`).
    unsafe {
        let ca_layer: &CALayer = &*(metal_layer.as_ptr().cast::<CALayer>());
        ns_view.setWantsLayer(true);
        let _: () = msg_send![ns_view, setLayer: ca_layer];
    }
}

/// Queries macOS `NSWorkspace` accessibility settings (`reduced_transparency`, `reduced_motion`,
/// `high_contrast`) and optional `NSView` effective `NSAppearance` (`brightness`).
///
/// macOS AppKit does not expose a single global text-scaling multiplier comparable to Android
/// `fontScale` / iOS Dynamic Type, so `font_scale` honestly remains `None`.
pub fn query_platform_settings(view: Option<&NSView>) -> PlatformSettings {
    let (reduced_transparency, reduced_motion, high_contrast) = autoreleasepool(|_| {
        // SAFETY: `NSWorkspace::sharedWorkspace` is always valid on macOS; all three accessibility
        // selectors return `BOOL` (`bool` in `objc2`) since macOS 10.10 / 10.12.
        unsafe {
            let workspace = NSWorkspace::sharedWorkspace();
            let reduce_trans: bool =
                msg_send![&*workspace, accessibilityDisplayShouldReduceTransparency];
            let reduce_motion: bool =
                msg_send![&*workspace, accessibilityDisplayShouldReduceMotion];
            let increase_contrast: bool =
                msg_send![&*workspace, accessibilityDisplayShouldIncreaseContrast];
            (Some(reduce_trans), Some(reduce_motion), Some(increase_contrast))
        }
    });

    let brightness = view.map(query_view_brightness);

    PlatformSettings {
        brightness,
        reduced_transparency,
        reduced_motion,
        high_contrast,
        font_scale: None,
    }
}

fn query_view_brightness(ns_view: &NSView) -> Brightness {
    autoreleasepool(|_| {
        // SAFETY: `ns_view` is a valid main-thread `NSView`; `effectiveAppearance` and `name`
        // return valid AppKit objects.
        let name = unsafe {
            let appearance = ns_view.effectiveAppearance();
            appearance.name().to_string()
        };
        if name.contains("Dark") {
            Brightness::Dark
        } else {
            Brightness::Light
        }
    })
}

fn apply_macos_cursor(cursor: HostCursor) {
    let ns_cursor = match cursor {
        HostCursor::Default => NSCursor::arrowCursor(),
        HostCursor::IBeam => NSCursor::IBeamCursor(),
        HostCursor::Pointer => NSCursor::pointingHandCursor(),
    };
    // SAFETY: `LimMacView` is main-thread-only (`MainThreadOnly`), so setting the active
    // `NSCursor` always runs on the AppKit main thread.
    unsafe { ns_cursor.set() };
}

/// Internal runtime state owned by [`LimMacView`].
struct MacViewInner {
    app: Box<dyn HostApp>,
    engine: UiEngine,
    driver: MetalSurfaceDriver,
    pump: FramePump,
    token: ViewToken,
    metrics: ViewMetrics,
    settings: PlatformSettings,
    pointer_normalizer: PointerNormalizer,
    keyboard: KeyboardState,
    ime_bridge: MacImeBridge,
    active_ime_conn: Option<ImeConnectionId>,
    host_ime_connection: Option<ImeConnectionId>,
    last_cursor: HostCursor,
    start_instant: Instant,
    target_fps: f32,
    frame_interval_ns: u64,
    occluded: bool,
    needs_redraw: bool,
    transient_retry_count: u32,
    render_timer: Option<Retained<NSTimer>>,
    timer_mode: MacTimerMode,
    wakeup: HostWakeupController,
    main_wake: Arc<MainQueueWake>,
    keep_awake_activity: Option<Retained<AnyObject>>,
    window_state: WindowStateSnapshot,
    fatal_error: Rc<RefCell<Option<HostError>>>,
}

impl Drop for MacViewInner {
    fn drop(&mut self) {
        self.end_keep_awake_activity();
    }
}

impl MacViewInner {
    fn now_ns(&self) -> u64 {
        self.start_instant.elapsed().as_nanos() as u64
    }

    fn end_keep_awake_activity(&mut self) {
        if let Some(token) = self.keep_awake_activity.take()
            && let Some(cls) = AnyClass::get("NSProcessInfo")
        {
            // SAFETY: `NSProcessInfo.processInfo.endActivity:` releases the previously acquired
            // power assertion token on macOS.
            unsafe {
                let proc_info: *mut AnyObject = msg_send![cls, processInfo];
                if !proc_info.is_null() {
                    let _: () = msg_send![proc_info, endActivity: &*token];
                }
            }
        }
        self.window_state.keep_awake_actual = false;
    }

    fn record_fatal_error(&mut self, err: HostError) {
        {
            let mut slot = self.fatal_error.borrow_mut();
            if slot.is_none() {
                *slot = Some(err);
            }
        }
        self.end_keep_awake_activity();
        self.wakeup.invalidate();
        self.main_wake.alive.store(false, Ordering::Release);
        if let Some(timer) = self.render_timer.take() {
            // SAFETY: invalidating an owned `NSTimer` on the main thread.
            unsafe { timer.invalidate() };
        }
        self.timer_mode = MacTimerMode::Stopped;
    }
}

/// Pure specification of an entry in a macOS native text context `NSMenu`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum MacTextMenuItemSpec {
    /// macOS dictionary / knowledge popover (`NSView::showDefinitionForAttributedString:atPoint:`).
    LookUp { title: String },
    /// Visual menu separator (`NSMenuItem::separatorItem`).
    Separator,
    /// Standard editing action (`Cut`, `Copy`, `Paste`, `Select All`).
    Standard {
        title: &'static str,
        action: TextMenuAction,
    },
    /// macOS native share sheet (`NSSharingServicePicker`).
    Share { title: &'static str },
}

/// Truncates and normalizes selected text for the macOS `"Look Up \"...\""` menu item title.
fn format_lookup_preview(selected_text: &str) -> String {
    const MAX_PREVIEW_CHARS: usize = 24;
    let mut normalized = String::new();
    let mut prev_ws = false;
    for ch in selected_text.trim().chars() {
        if ch.is_whitespace() {
            if !prev_ws {
                normalized.push(' ');
                prev_ws = true;
            }
        } else {
            normalized.push(ch);
            prev_ws = false;
        }
    }
    let mut chars = normalized.chars();
    let preview: String = chars.by_ref().take(MAX_PREVIEW_CHARS).collect();
    if chars.next().is_some() {
        format!("{preview}…")
    } else {
        preview
    }
}

/// Builds the ordered list of native macOS text context menu items permitted for `req`.
///
/// Read-only targets (`req.editable == false`) NEVER include `Cut` or `Paste` even if those bits
/// are set in `req.actions`.
pub(crate) fn build_menu_items_spec(req: &TextMenuRequest) -> Vec<MacTextMenuItemSpec> {
    let mut items = Vec::with_capacity(8);

    let has_lookup = req.actions.contains(TextMenuActions::PROCESS_TEXT)
        && !req.selected_text.trim().is_empty();

    let mut standard = Vec::with_capacity(4);
    if req.editable && req.actions.contains(TextMenuActions::CUT) {
        standard.push(MacTextMenuItemSpec::Standard {
            title: "Cut",
            action: TextMenuAction::Cut,
        });
    }
    if req.actions.contains(TextMenuActions::COPY) {
        standard.push(MacTextMenuItemSpec::Standard {
            title: "Copy",
            action: TextMenuAction::Copy,
        });
    }
    if req.editable && req.actions.contains(TextMenuActions::PASTE) {
        standard.push(MacTextMenuItemSpec::Standard {
            title: "Paste",
            action: TextMenuAction::Paste,
        });
    }
    if req.actions.contains(TextMenuActions::SELECT_ALL) {
        standard.push(MacTextMenuItemSpec::Standard {
            title: "Select All",
            action: TextMenuAction::SelectAll,
        });
    }

    let has_share =
        req.actions.contains(TextMenuActions::SHARE) && !req.selected_text.is_empty();

    if has_lookup {
        items.push(MacTextMenuItemSpec::LookUp {
            title: format!("Look Up \"{}\"", format_lookup_preview(&req.selected_text)),
        });
        if !standard.is_empty() || has_share {
            items.push(MacTextMenuItemSpec::Separator);
        }
    }

    let had_standard = !standard.is_empty();
    items.extend(standard);

    if has_share {
        if had_standard {
            items.push(MacTextMenuItemSpec::Separator);
        }
        items.push(MacTextMenuItemSpec::Share { title: "Share..." });
    }

    items
}

/// Flips a LIM top-left logical anchor rectangle to standard AppKit bottom-left coordinates
/// `(x, y)` anchored at the selection's bottom-left corner, clamped to `[0.0, view_height]`.
pub(crate) fn flip_anchor_to_appkit(anchor: InputRect, view_height: f64) -> (f64, f64) {
    let h = if view_height.is_finite() && view_height > 0.0 {
        view_height
    } else {
        0.0
    };
    let x = if anchor.x.is_finite() {
        f64::from(anchor.x).max(0.0)
    } else {
        0.0
    };
    let bottom_y = f64::from(anchor.y) + f64::from(anchor.height);
    let flipped_y = if bottom_y.is_finite() {
        (h - bottom_y).clamp(0.0, h)
    } else {
        0.0
    };
    (x, flipped_y)
}

/// Resolves the AppKit view-local popup anchor point for `anchor`, respecting `is_flipped`.
fn anchor_point_for_view(
    anchor: InputRect,
    view_width: f64,
    view_height: f64,
    is_flipped: bool,
) -> NSPoint {
    let max_w = if view_width.is_finite() && view_width > 0.0 {
        view_width
    } else {
        0.0
    };
    let max_h = if view_height.is_finite() && view_height > 0.0 {
        view_height
    } else {
        0.0
    };
    if is_flipped {
        let x = f64::from(anchor.x).clamp(0.0, max_w);
        let y = (f64::from(anchor.y) + f64::from(anchor.height)).clamp(0.0, max_h);
        NSPoint::new(x, y)
    } else {
        let (x, y) = flip_anchor_to_appkit(anchor, max_h);
        NSPoint::new(x.clamp(0.0, max_w), y)
    }
}

/// Resolves an AppKit view-local `NSRect` for `anchor` (for `NSSharingServicePicker`), clamped
/// to view bounds with non-degenerate width and height.
fn anchor_rect_for_view(
    anchor: InputRect,
    view_width: f64,
    view_height: f64,
    is_flipped: bool,
) -> NSRect {
    let max_w = if view_width.is_finite() && view_width > 0.0 {
        view_width
    } else {
        1.0
    };
    let max_h = if view_height.is_finite() && view_height > 0.0 {
        view_height
    } else {
        1.0
    };
    let converted = logical_view_rect_to_appkit_view_rect(anchor, max_h, is_flipped);
    let x = converted.origin.x.clamp(0.0, (max_w - 1.0).max(0.0));
    let y = converted.origin.y.clamp(0.0, (max_h - 1.0).max(0.0));
    let w = converted.size.width.max(1.0).min((max_w - x).max(1.0));
    let h = converted.size.height.max(1.0).min((max_h - y).max(1.0));
    NSRect::new(NSPoint::new(x, y), NSSize::new(w, h))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum MenuSelectionOutcome {
    Standard(TextMenuAction),
    LookUp,
    Share,
}

struct TextMenuTargetIvars {
    selected: Cell<Option<MenuSelectionOutcome>>,
}

declare_class!(
    /// Dedicated AppKit target object receiving `NSMenuItem` action selectors for [`LimMacView`]
    /// native text context menus.
    struct LimMacTextMenuTarget;

    // SAFETY:
    // - `NSObject` has no special subclassing requirements.
    // - `MainThreadOnly` matches AppKit `NSMenu` main-thread tracking semantics.
    unsafe impl ClassType for LimMacTextMenuTarget {
        type Super = NSObject;
        type Mutability = mutability::MainThreadOnly;
        const NAME: &'static str = "LimMacTextMenuTarget";
    }

    impl DeclaredClass for LimMacTextMenuTarget {
        type Ivars = TextMenuTargetIvars;
    }

    unsafe impl NSObjectProtocol for LimMacTextMenuTarget {}

    unsafe impl LimMacTextMenuTarget {
        #[method(limTextMenuCut:)]
        fn on_cut(&self, _sender: Option<&AnyObject>) {
            self.ivars()
                .selected
                .set(Some(MenuSelectionOutcome::Standard(TextMenuAction::Cut)));
        }

        #[method(limTextMenuCopy:)]
        fn on_copy(&self, _sender: Option<&AnyObject>) {
            self.ivars()
                .selected
                .set(Some(MenuSelectionOutcome::Standard(TextMenuAction::Copy)));
        }

        #[method(limTextMenuPaste:)]
        fn on_paste(&self, _sender: Option<&AnyObject>) {
            self.ivars()
                .selected
                .set(Some(MenuSelectionOutcome::Standard(TextMenuAction::Paste)));
        }

        #[method(limTextMenuSelectAll:)]
        fn on_select_all(&self, _sender: Option<&AnyObject>) {
            self.ivars()
                .selected
                .set(Some(MenuSelectionOutcome::Standard(
                    TextMenuAction::SelectAll,
                )));
        }

        #[method(limTextMenuLookUp:)]
        fn on_look_up(&self, _sender: Option<&AnyObject>) {
            self.ivars().selected.set(Some(MenuSelectionOutcome::LookUp));
        }

        #[method(limTextMenuShare:)]
        fn on_share(&self, _sender: Option<&AnyObject>) {
            self.ivars().selected.set(Some(MenuSelectionOutcome::Share));
        }
    }
);

impl LimMacTextMenuTarget {
    fn new(mtm: MainThreadMarker) -> Retained<Self> {
        let this = mtm.alloc::<Self>();
        let this = this.set_ivars(TextMenuTargetIvars {
            selected: Cell::new(None),
        });
        // SAFETY: `init` is the designated initializer of `NSObject`.
        unsafe { msg_send_id![super(this), init] }
    }

    fn take_selected(&self) -> Option<MenuSelectionOutcome> {
        self.ivars().selected.take()
    }
}

struct ActiveMacTextMenu {
    token: TextMenuToken,
    anchor_rect: InputRect,
    menu: Retained<NSMenu>,
}

struct PresentingTextMenuGuard<'a>(&'a Cell<bool>);

impl Drop for PresentingTextMenuGuard<'_> {
    fn drop(&mut self) {
        self.0.set(false);
    }
}

/// Opaque instance variables stored on each [`LimMacView`] Objective-C instance.
pub struct MacViewIvars {
    /// Active runtime state (`None` only until `attach_runtime` runs after `initWithFrame:`).
    inner: RefCell<Option<MacViewInner>>,
    /// Currently installed `NSTrackingArea` for hover / enter / exit events.
    tracking_area: RefCell<Option<Retained<NSTrackingArea>>>,
    /// Currently tracking native `NSMenu` presentation, kept outside `inner` so AppKit tracking
    /// loops never hold a borrow on `MacViewInner`.
    active_text_menu: RefCell<Option<ActiveMacTextMenu>>,
    /// FIFO queue of drained text menu commands pending presentation.
    pending_text_menu_commands: RefCell<VecDeque<HostTextMenuCommand>>,
    /// Re-entrancy guard preventing nested `NSMenu::popUpMenuPositioningItem_atLocation_inView`.
    presenting_text_menu: Cell<bool>,
    /// Optional native `accesskit_macos::Adapter` (enabled strictly under feature `macos-a11y`).
    #[cfg(feature = "macos-a11y")]
    a11y_adapter: RefCell<Option<accesskit_macos::Adapter>>,
    /// Queue of `ActionRequest`s received from VoiceOver / NSAccessibility callbacks, drained
    /// non-reentrantly on the main AppKit run loop.
    #[cfg(feature = "macos-a11y")]
    pending_a11y_actions: Rc<RefCell<VecDeque<lim_a11y::accesskit::ActionRequest>>>,
    /// Re-entrancy guard preventing nested draining of queued accessibility actions.
    #[cfg(feature = "macos-a11y")]
    dispatching_a11y_actions: Cell<bool>,
}

#[cfg(feature = "macos-a11y")]
struct MacA11yActivationHandler<'a> {
    view: &'a LimMacView,
}

#[cfg(feature = "macos-a11y")]
impl lim_a11y::accesskit::ActivationHandler for MacA11yActivationHandler<'_> {
    fn request_initial_tree(&mut self) -> Option<lim_a11y::accesskit::TreeUpdate> {
        let outcome = {
            let mut guard = self.view.ivars().inner.borrow_mut();
            let inner = guard.as_mut()?;
            let token = inner.token;
            inner.app.on_a11y_activate(&mut inner.engine, token)
        };
        match outcome {
            Ok(update) => update,
            Err(err) => {
                self.view.fail_and_stop(err);
                None
            }
        }
    }
}

#[cfg(feature = "macos-a11y")]
struct MacA11yActionHandler {
    queue: Rc<RefCell<VecDeque<lim_a11y::accesskit::ActionRequest>>>,
    view: Weak<LimMacView>,
}

#[cfg(feature = "macos-a11y")]
impl lim_a11y::accesskit::ActionHandler for MacA11yActionHandler {
    fn do_action(&mut self, request: lim_a11y::accesskit::ActionRequest) {
        self.queue.borrow_mut().push_back(request);
        if let Some(view) = self.view.load() {
            // Schedule non-reentrant main-thread drain on the next run-loop turn so we never
            // re-enter `accesskit_macos::Adapter` while VoiceOver holds its internal context.
            // SAFETY: `LimMacView` implements `limDrainA11yActions:` on the main thread.
            unsafe {
                let _: () = msg_send![
                    &*view,
                    performSelector: sel!(limDrainA11yActions:),
                    withObject: std::ptr::null::<AnyObject>(),
                    afterDelay: 0.0_f64
                ];
            }
        }
    }
}

#[cfg(feature = "macos-a11y")]
declare_class!(
    /// Minimal `NSWindow` subclass forwarding `accessibilityFocusedUIElement` to its content view
    /// without mutating the global system `NSWindow` class.
    struct LimMacWindow;

    unsafe impl ClassType for LimMacWindow {
        #[inherits(NSResponder, NSObject)]
        type Super = NSWindow;
        type Mutability = mutability::MainThreadOnly;
        const NAME: &'static str = "LimMacWindow";
    }

    impl DeclaredClass for LimMacWindow {
        type Ivars = ();
    }

    unsafe impl NSObjectProtocol for LimMacWindow {}

    unsafe impl LimMacWindow {
        #[method(accessibilityFocusedUIElement)]
        fn accessibility_focused_ui_element(&self) -> *mut accesskit_macos::NSObject {
            if let Some(view) = self.contentView() {
                // SAFETY: forwarding NSAccessibility focus query to content view on main thread.
                unsafe { msg_send![&*view, accessibilityFocusedUIElement] }
            } else {
                std::ptr::null_mut()
            }
        }
    }
);

declare_class!(
    /// Native AppKit `NSView` subclass conforming to `NSTextInputClient`, directly wired to
    /// `MetalSurfaceDriver`, `UiEngine`, `FramePump`, and `lim-input`.
    pub struct LimMacView;

    // SAFETY:
    // - `NSView` is main-thread-only; `MainThreadOnly` mutability matches AppKit's contract.
    // - `LimMacView` does not implement `Drop`; ivars drop automatically via `declare_class!`.
    unsafe impl ClassType for LimMacView {
        #[inherits(NSResponder, NSObject)]
        type Super = NSView;
        type Mutability = mutability::MainThreadOnly;
        const NAME: &'static str = "LimMacView";
    }

    impl DeclaredClass for LimMacView {
        type Ivars = MacViewIvars;
    }

    unsafe impl NSObjectProtocol for LimMacView {}

    unsafe impl NSTextInputClient for LimMacView {
        #[method(insertText:replacementRange:)]
        fn insert_text_replacement_range(
            &self,
            string: &AnyObject,
            replacement_range: NSRange,
        ) {
            let mut had_error = None;
            {
                let mut guard = self.ivars().inner.borrow_mut();
                if let Some(inner) = guard.as_mut()
                    && inner.ime_bridge.session().is_open()
                    && let Err(err) = unsafe {
                        inner
                            .ime_bridge
                            .insert_text_replacement_range(string, replacement_range)
                    }
                {
                    had_error = Some(HostError::Window(format!(
                        "NSTextInputClient insertText failed: {err}"
                    )));
                }
            }
            if let Some(err) = had_error {
                self.fail_and_stop(err);
                return;
            }
            self.drain_and_dispatch_ime_events();
        }

        #[method(setMarkedText:selectedRange:replacementRange:)]
        fn set_marked_text_selected_range_replacement_range(
            &self,
            string: &AnyObject,
            selected_range: NSRange,
            replacement_range: NSRange,
        ) {
            let mut had_error = None;
            {
                let mut guard = self.ivars().inner.borrow_mut();
                if let Some(inner) = guard.as_mut()
                    && inner.ime_bridge.session().is_open()
                    && let Err(err) = unsafe {
                        inner
                            .ime_bridge
                            .set_marked_text_selected_range_replacement_range(
                                string,
                                selected_range,
                                replacement_range,
                            )
                    }
                {
                    had_error = Some(HostError::Window(format!(
                        "NSTextInputClient setMarkedText failed: {err}"
                    )));
                }
            }
            if let Some(err) = had_error {
                self.fail_and_stop(err);
                return;
            }
            self.drain_and_dispatch_ime_events();
        }

        #[method(unmarkText)]
        fn unmark_text(&self) {
            {
                let mut guard = self.ivars().inner.borrow_mut();
                if let Some(inner) = guard.as_mut() {
                    let _ = inner.ime_bridge.unmark_text();
                }
            }
            self.drain_and_dispatch_ime_events();
        }

        #[method(hasMarkedText)]
        fn has_marked_text(&self) -> bool {
            let guard = self.ivars().inner.borrow();
            guard
                .as_ref()
                .is_some_and(|inner| inner.ime_bridge.has_marked_text())
        }

        #[method(markedRange)]
        fn marked_range(&self) -> NSRange {
            let guard = self.ivars().inner.borrow();
            guard
                .as_ref()
                .map(|inner| inner.ime_bridge.marked_range())
                .unwrap_or_else(lim_input::macos::ns_not_found_range)
        }

        #[method(selectedRange)]
        fn selected_range(&self) -> NSRange {
            let guard = self.ivars().inner.borrow();
            guard
                .as_ref()
                .map(|inner| inner.ime_bridge.selected_range())
                .unwrap_or_else(lim_input::macos::ns_not_found_range)
        }

        #[method_id(attributedSubstringForProposedRange:actualRange:)]
        fn attributed_substring_for_proposed_range(
            &self,
            proposed_range: NSRange,
            actual_range: NSRangePointer,
        ) -> Option<Retained<NSAttributedString>> {
            let guard = self.ivars().inner.borrow();
            let (substr, actual) = guard
                .as_ref()
                .map(|inner| {
                    inner
                        .ime_bridge
                        .attributed_substring_for_proposed_range(proposed_range)
                })
                .unwrap_or_else(|| (None, lim_input::macos::ns_not_found_range()));
            if !actual_range.is_null() {
                // SAFETY: AppKit guarantees a valid writable `NSRangePointer` when non-null.
                unsafe {
                    *actual_range = actual;
                }
            }
            substr
        }

        #[method_id(validAttributesForMarkedText)]
        fn valid_attributes_for_marked_text(&self) -> Retained<NSArray<NSAttributedStringKey>> {
            let guard = self.ivars().inner.borrow();
            if let Some(inner) = guard.as_ref() {
                inner.ime_bridge.valid_attributes_for_marked_text()
            } else {
                NSArray::from_vec(Vec::new())
            }
        }

        #[method(firstRectForCharacterRange:actualRange:)]
        fn first_rect_for_character_range(
            &self,
            range: NSRange,
            actual_range: NSRangePointer,
        ) -> NSRect {
            let guard = self.ivars().inner.borrow();
            let (rect, actual) = guard
                .as_ref()
                .map(|inner| {
                    inner
                        .ime_bridge
                        .first_rect_for_character_range(range, Some(self), None)
                })
                .unwrap_or_else(|| (NSRect::ZERO, lim_input::macos::ns_not_found_range()));
            if !actual_range.is_null() {
                // SAFETY: AppKit guarantees a valid writable `NSRangePointer` when non-null.
                unsafe {
                    *actual_range = actual;
                }
            }
            rect
        }

        #[method(characterIndexForPoint:)]
        fn character_index_for_point(&self, screen_point: NSPoint) -> NSUInteger {
            let guard = self.ivars().inner.borrow();
            guard
                .as_ref()
                .map(|inner| inner.ime_bridge.character_index_for_point(screen_point))
                .unwrap_or(lim_input::macos::NS_NOT_FOUND_USIZE)
        }

        #[method(doCommandBySelector:)]
        fn do_command_by_selector(&self, selector: Sel) {
            {
                let mut guard = self.ivars().inner.borrow_mut();
                if let Some(inner) = guard.as_mut()
                    && inner.ime_bridge.session().is_open()
                {
                    let _ = inner.ime_bridge.do_command_by_selector(selector);
                }
            }
            self.drain_and_dispatch_ime_events();
        }
    }

    unsafe impl LimMacView {
        #[method(isFlipped)]
        fn is_flipped(&self) -> bool {
            true
        }

        #[method(acceptsFirstResponder)]
        fn accepts_first_responder(&self) -> bool {
            true
        }

        #[method(updateTrackingAreas)]
        fn update_tracking_areas(&self) {
            // SAFETY: forwarding to superclass `NSView::updateTrackingAreas`.
            unsafe {
                let _: () = msg_send![super(self), updateTrackingAreas];
            }
            if let Some(old) = self.ivars().tracking_area.borrow_mut().take() {
                // SAFETY: `old` was previously added to `self`.
                unsafe { self.removeTrackingArea(&old) };
            }
            let options = NSTrackingAreaOptions::NSTrackingMouseEnteredAndExited
                | NSTrackingAreaOptions::NSTrackingMouseMoved
                | NSTrackingAreaOptions::NSTrackingActiveInKeyWindow
                | NSTrackingAreaOptions::NSTrackingInVisibleRect;
            // SAFETY: `self` is a valid `NSView` on the main thread; owner is `self`.
            let area = unsafe {
                NSTrackingArea::initWithRect_options_owner_userInfo(
                    NSTrackingArea::alloc(),
                    NSRect::ZERO,
                    options,
                    Some(self),
                    None,
                )
            };
            // SAFETY: `area` is newly allocated and valid.
            unsafe { self.addTrackingArea(&area) };
            *self.ivars().tracking_area.borrow_mut() = Some(area);
        }

        #[method(viewDidChangeEffectiveAppearance)]
        fn view_did_change_effective_appearance(&self) {
            // SAFETY: forwarding to superclass `NSView::viewDidChangeEffectiveAppearance`.
            unsafe {
                let _: () = msg_send![super(self), viewDidChangeEffectiveAppearance];
            }
            self.refresh_platform_settings();
        }

        #[method(limRenderTick:)]
        fn lim_render_tick(&self, _timer: Option<&NSTimer>) {
            #[cfg(feature = "macos-a11y")]
            self.drain_a11y_actions();
            self.render_if_needed();
        }

        #[cfg(feature = "macos-a11y")]
        #[method(limDrainA11yActions:)]
        fn lim_drain_a11y_actions(&self, _sender: Option<&AnyObject>) {
            self.drain_a11y_actions();
            self.render_if_needed();
        }

        #[cfg(feature = "macos-a11y")]
        #[method(isAccessibilityElement)]
        fn is_accessibility_element(&self) -> bool {
            false
        }

        #[cfg(feature = "macos-a11y")]
        #[method(accessibilityChildren)]
        fn accessibility_children(&self) -> *mut accesskit_macos::NSArray<accesskit_macos::NSObject> {
            let mut adapter_guard = self.ivars().a11y_adapter.borrow_mut();
            let Some(adapter) = adapter_guard.as_mut() else {
                return std::ptr::null_mut();
            };
            let mut activation = MacA11yActivationHandler { view: self };
            adapter.view_children(&mut activation)
        }

        #[cfg(feature = "macos-a11y")]
        #[method(accessibilityFocusedUIElement)]
        fn accessibility_focused_ui_element(&self) -> *mut accesskit_macos::NSObject {
            let mut adapter_guard = self.ivars().a11y_adapter.borrow_mut();
            let Some(adapter) = adapter_guard.as_mut() else {
                return std::ptr::null_mut();
            };
            let mut activation = MacA11yActivationHandler { view: self };
            adapter.focus(&mut activation)
        }

        #[cfg(feature = "macos-a11y")]
        #[method(accessibilityHitTest:)]
        fn accessibility_hit_test(
            &self,
            point: accesskit_macos::NSPoint,
        ) -> *mut accesskit_macos::NSObject {
            let mut adapter_guard = self.ivars().a11y_adapter.borrow_mut();
            let Some(adapter) = adapter_guard.as_mut() else {
                return std::ptr::null_mut();
            };
            let mut activation = MacA11yActivationHandler { view: self };
            adapter.hit_test(point, &mut activation)
        }

        #[method(mouseDown:)]
        fn mouse_down(&self, event: &NSEvent) {
            self.handle_pointer_event(event);
        }

        #[method(mouseDragged:)]
        fn mouse_dragged(&self, event: &NSEvent) {
            self.handle_pointer_event(event);
        }

        #[method(mouseUp:)]
        fn mouse_up(&self, event: &NSEvent) {
            self.handle_pointer_event(event);
        }

        #[method(rightMouseDown:)]
        fn right_mouse_down(&self, event: &NSEvent) {
            self.handle_pointer_event(event);
        }

        #[method(rightMouseDragged:)]
        fn right_mouse_dragged(&self, event: &NSEvent) {
            self.handle_pointer_event(event);
        }

        #[method(rightMouseUp:)]
        fn right_mouse_up(&self, event: &NSEvent) {
            self.handle_pointer_event(event);
        }

        #[method(otherMouseDown:)]
        fn other_mouse_down(&self, event: &NSEvent) {
            self.handle_pointer_event(event);
        }

        #[method(otherMouseDragged:)]
        fn other_mouse_dragged(&self, event: &NSEvent) {
            self.handle_pointer_event(event);
        }

        #[method(otherMouseUp:)]
        fn other_mouse_up(&self, event: &NSEvent) {
            self.handle_pointer_event(event);
        }

        #[method(mouseMoved:)]
        fn mouse_moved(&self, event: &NSEvent) {
            self.handle_pointer_event(event);
        }

        #[method(mouseEntered:)]
        fn mouse_entered(&self, event: &NSEvent) {
            self.handle_pointer_event(event);
        }

        #[method(mouseExited:)]
        fn mouse_exited(&self, event: &NSEvent) {
            self.handle_pointer_event(event);
        }

        #[method(scrollWheel:)]
        fn scroll_wheel(&self, event: &NSEvent) {
            self.handle_pointer_event(event);
        }

        #[method(magnifyWithEvent:)]
        fn magnify_with_event(&self, event: &NSEvent) {
            self.handle_pointer_event(event);
        }

        #[method(rotateWithEvent:)]
        fn rotate_with_event(&self, event: &NSEvent) {
            self.handle_pointer_event(event);
        }

        #[method(beginGestureWithEvent:)]
        fn begin_gesture_with_event(&self, event: &NSEvent) {
            self.handle_pointer_event(event);
        }

        #[method(endGestureWithEvent:)]
        fn end_gesture_with_event(&self, event: &NSEvent) {
            self.handle_pointer_event(event);
        }

        #[method(keyDown:)]
        fn key_down(&self, event: &NSEvent) {
            self.handle_key_event(event, true);
        }

        #[method(keyUp:)]
        fn key_up(&self, event: &NSEvent) {
            self.handle_key_event(event, false);
        }

        #[method(flagsChanged:)]
        fn flags_changed(&self, event: &NSEvent) {
            self.handle_key_event(event, false);
        }
    }
);

impl LimMacView {
    /// Allocates and initializes a new [`LimMacView`] with `frame` on the main AppKit thread.
    pub fn new(frame: NSRect, mtm: MainThreadMarker) -> Retained<Self> {
        let this = mtm.alloc::<Self>();
        let this = this.set_ivars(MacViewIvars {
            inner: RefCell::new(None),
            tracking_area: RefCell::new(None),
            active_text_menu: RefCell::new(None),
            pending_text_menu_commands: RefCell::new(VecDeque::new()),
            presenting_text_menu: Cell::new(false),
            #[cfg(feature = "macos-a11y")]
            a11y_adapter: RefCell::new(None),
            #[cfg(feature = "macos-a11y")]
            pending_a11y_actions: Rc::new(RefCell::new(VecDeque::new())),
            #[cfg(feature = "macos-a11y")]
            dispatching_a11y_actions: Cell::new(false),
        });
        // SAFETY: `initWithFrame:` is the designated initializer of superclass `NSView`.
        unsafe { msg_send_id![super(this), initWithFrame: frame] }
    }

    fn attach_runtime(&self, inner: MacViewInner) {
        *self.ivars().inner.borrow_mut() = Some(inner);
    }

    fn rearm_scheduler(&self) {
        let desired = {
            let guard = self.ivars().inner.borrow();
            let Some(inner) = guard.as_ref() else {
                return;
            };
            let now_ns = inner.now_ns();
            let hint = inner.app.schedule_hint();
            let signalled = inner.wakeup.is_signalled();
            let want_vsync = !inner.occluded && (inner.needs_redraw || hint.continuous_redraw);
            let next_mode = if want_vsync {
                MacTimerMode::Repeating
            } else if signalled || hint.has_ready_work {
                MacTimerMode::OneShot(now_ns)
            } else if let Some(deadline_ns) = hint.next_deadline_ns {
                MacTimerMode::OneShot(deadline_ns)
            } else {
                MacTimerMode::Stopped
            };
            if next_mode == inner.timer_mode && inner.render_timer.is_some() {
                return;
            }
            if next_mode == MacTimerMode::Stopped && inner.timer_mode == MacTimerMode::Stopped {
                return;
            }
            (next_mode, inner.target_fps, now_ns)
        };

        let (next_mode, target_fps, now_ns) = desired;
        let new_timer = match next_mode {
            MacTimerMode::Stopped => None,
            MacTimerMode::Repeating => {
                let interval = (1.0 / f64::from(target_fps.max(1.0))).max(1.0 / 240.0);
                // SAFETY: `self` implements `limRenderTick:` and lives on the main thread; the
                // timer is invalidated on mode change, window close, or fatal error.
                let timer = unsafe {
                    NSTimer::timerWithTimeInterval_target_selector_userInfo_repeats(
                        interval,
                        self,
                        sel!(limRenderTick:),
                        None,
                        true,
                    )
                };
                // SAFETY: scheduling on `NSRunLoop::mainRunLoop()` in `NSRunLoopCommonModes`.
                unsafe {
                    NSRunLoop::mainRunLoop().addTimer_forMode(&timer, NSRunLoopCommonModes);
                }
                Some(timer)
            }
            MacTimerMode::OneShot(deadline_ns) => {
                let delay_secs = (deadline_ns.saturating_sub(now_ns) as f64 * 1e-9).max(0.0005);
                // SAFETY: one-shot `NSTimer` targeting main-thread `LimMacView::limRenderTick:`.
                let timer = unsafe {
                    NSTimer::timerWithTimeInterval_target_selector_userInfo_repeats(
                        delay_secs,
                        self,
                        sel!(limRenderTick:),
                        None,
                        false,
                    )
                };
                // SAFETY: scheduling on `NSRunLoop::mainRunLoop()` in `NSRunLoopCommonModes`.
                unsafe {
                    NSRunLoop::mainRunLoop().addTimer_forMode(&timer, NSRunLoopCommonModes);
                }
                Some(timer)
            }
        };

        if let Some(inner) = self.ivars().inner.borrow_mut().as_mut() {
            if let Some(old) = std::mem::replace(&mut inner.render_timer, new_timer) {
                // SAFETY: invalidating superseded main-thread `NSTimer`.
                unsafe { old.invalidate() };
            }
            inner.timer_mode = next_mode;
        } else if let Some(timer) = new_timer {
            // SAFETY: view already torn down; immediately invalidate newly created timer.
            unsafe { timer.invalidate() };
        }
    }

    fn fail_and_stop(&self, err: HostError) {
        if let Some(inner) = self.ivars().inner.borrow_mut().as_mut() {
            inner.record_fatal_error(err);
        }
        if let Some(mtm) = MainThreadMarker::new() {
            stop_application(mtm);
        }
    }

    fn dispatch_event(&self, event: HostEvent) -> Option<EventResult> {
        let outcome = {
            let mut guard = self.ivars().inner.borrow_mut();
            let inner = guard.as_mut()?;
            let token = inner.token;
            match inner.app.on_event(&mut inner.engine, token, event) {
                Ok(res) => {
                    if res.needs_redraw {
                        inner.needs_redraw = true;
                    }
                    Ok(res)
                }
                Err(err) => Err(err),
            }
        };
        match outcome {
            Ok(res) => {
                self.apply_ime_commands();
                self.apply_text_menu_commands();
                self.apply_window_commands();
                self.sync_cursor();
                #[cfg(feature = "macos-a11y")]
                self.sync_a11y_tree();
                self.rearm_scheduler();
                Some(res)
            }
            Err(err) => {
                self.fail_and_stop(err);
                None
            }
        }
    }

    fn sync_cursor(&self) {
        let next = {
            let mut guard = self.ivars().inner.borrow_mut();
            let Some(inner) = guard.as_mut() else {
                return;
            };
            let desired = inner.app.cursor();
            if desired == inner.last_cursor {
                return;
            }
            inner.last_cursor = desired;
            desired
        };
        apply_macos_cursor(next);
    }

    fn handle_pointer_event(&self, event: &NSEvent) {
        let bounds = self.bounds();
        let view_in_window = self.convertRect_toView(bounds, None);
        let view_origin = [view_in_window.origin.x, view_in_window.origin.y];
        let view_height_pt = bounds.size.height;

        let normalized = {
            let mut guard = self.ivars().inner.borrow_mut();
            let Some(inner) = guard.as_mut() else {
                return;
            };
            let dpr = f64::from(inner.metrics.device_pixel_ratio);
            // `NSEvent::locationInWindow` is ALWAYS in AppKit's bottom-left window coordinate
            // space regardless of `NSView::isFlipped`, so pass `is_flipped = false` to convert
            // cleanly into top-left physical coordinates.
            // SAFETY: `event` is a live AppKit `NSEvent` passed by the responder chain.
            let Some(sample) = (unsafe {
                nsevent_to_pointer_data(event, view_height_pt, dpr, view_origin, false)
            }) else {
                return;
            };
            let view_token = inner.token.to_input_view_token();
            let mut events = Vec::with_capacity(2);
            match inner
                .pointer_normalizer
                .push(view_token, dpr, sample, &mut events)
            {
                Ok(()) => Ok(events),
                Err(err) => Err(HostError::Window(format!(
                    "pointer normalization failed: {err}"
                ))),
            }
        };

        match normalized {
            Ok(events) => {
                for ev in events {
                    if self.dispatch_event(HostEvent::Pointer(ev)).is_none() {
                        return;
                    }
                }
            }
            Err(err) => self.fail_and_stop(err),
        }
    }

    fn handle_key_event(&self, event: &NSEvent, is_key_down: bool) {
        // SAFETY: `event` is a live AppKit `NSEvent` delivered to `keyDown:`/`keyUp:`/`flagsChanged:`.
        let flags = unsafe { event.modifierFlags() };
        let locks = macos_modifier_flags_to_locks(flags);
        let raw_key = unsafe { nsevent_to_key_event(event, 0) };

        let normalized = {
            let mut guard = self.ivars().inner.borrow_mut();
            let Some(inner) = guard.as_mut() else {
                return;
            };
            inner.keyboard.set_locks(locks);
            if let Some(mut key_ev) = raw_key {
                // If an OS key-repeat arrives before a fresh `Down` was observed (e.g. key held
                // across window activation), promote it to `Down` so `KeyboardState` stays valid.
                if key_ev.phase == KeyPhase::Repeat
                    && !inner.keyboard.is_physical_pressed(key_ev.physical)
                {
                    key_ev.phase = KeyPhase::Down;
                }
                match inner.keyboard.process(key_ev) {
                    Ok(events) => Ok(events),
                    Err(err) => Err(HostError::Window(format!(
                        "keyboard state normalization failed: {err}"
                    ))),
                }
            } else {
                Ok(Default::default())
            }
        };

        let events = match normalized {
            Ok(ev) => ev,
            Err(err) => {
                self.fail_and_stop(err);
                return;
            }
        };

        let mut any_handled = false;
        for kev in events {
            let Some(res) = self.dispatch_event(HostEvent::Key(kev)) else {
                return;
            };
            any_handled |= res.handled;
        }

        // Exact Flutter macOS `keyDown:` routing:
        // If the app did NOT consume the key event (e.g. shortcut) and an IME session is open,
        // forward the `NSEvent` into AppKit's `interpretKeyEvents:` with zero active `RefCell`
        // borrows so `NSTextInputClient` callbacks execute re-entrantly without panicking.
        if is_key_down && !any_handled {
            let ime_open = {
                let guard = self.ivars().inner.borrow();
                guard
                    .as_ref()
                    .is_some_and(|inner| inner.ime_bridge.session().is_open())
            };
            if ime_open {
                let event_array = NSArray::from_slice(&[event]);
                // SAFETY: `self` is a valid `NSView` conforming to `NSTextInputClient` and
                // `event_array` contains a valid `NSEvent`.
                unsafe { self.interpretKeyEvents(&event_array) };
                self.drain_and_dispatch_ime_events();
            }
        }
    }

    fn drain_and_dispatch_ime_events(&self) {
        loop {
            let drained = {
                let mut guard = self.ivars().inner.borrow_mut();
                let Some(inner) = guard.as_mut() else {
                    return;
                };
                inner.ime_bridge.drain_events()
            };
            if drained.is_empty() {
                break;
            }
            for ev in drained {
                if self.dispatch_event(HostEvent::Ime(ev)).is_none() {
                    return;
                }
            }
        }
    }

    /// Drains pending [`HostImeCommand`]s from `HostApp::take_ime_commands` and applies them to
    /// [`MacImeBridge`] and AppKit's `NSTextInputContext`.
    pub(crate) fn apply_ime_commands(&self) {
        let outcome = {
            let mut guard = self.ivars().inner.borrow_mut();
            let Some(inner) = guard.as_mut() else {
                return;
            };
            let commands = inner.app.take_ime_commands();
            apply_ime_command_batch(
                &mut inner.ime_bridge,
                &mut inner.active_ime_conn,
                &mut inner.host_ime_connection,
                commands,
            )
        };

        let (need_discard_marked, need_invalidate_coords) = match outcome {
            Ok(flags) => flags,
            Err(err) => {
                self.fail_and_stop(err);
                return;
            }
        };

        // Notify AppKit's `NSTextInputContext` AFTER dropping `RefCell` borrow so synchronous
        // re-entrant `NSTextInputClient` queries (e.g. `firstRectForCharacterRange:`) succeed.
        if (need_discard_marked || need_invalidate_coords)
            && let Some(ctx) = self.inputContext()
        {
            if need_discard_marked {
                ctx.discardMarkedText();
            }
            if need_invalidate_coords {
                ctx.invalidateCharacterCoordinates();
            }
        }
    }

    /// Drains pending [`HostWindowCommand`]s and applies them natively on macOS:
    /// - `SetFullscreen`: idempotently checks `NSWindowStyleMaskFullScreen` before `toggleFullScreen:`
    /// - `SetKeepAwake`: acquires/releases `NSProcessInfo` idle display sleep assertion strictly
    /// - `SetOrientation`: honestly rejects on macOS desktop
    pub(crate) fn apply_window_commands(&self) {
        let commands = {
            let mut guard = self.ivars().inner.borrow_mut();
            let Some(inner) = guard.as_mut() else {
                return;
            };
            inner.app.take_window_commands()
        };
        if commands.is_empty() {
            return;
        }

        const NS_WINDOW_STYLE_MASK_FULL_SCREEN: usize = 1 << 14;
        const NS_ACTIVITY_IDLE_DISPLAY_SLEEP_DISABLED: u64 = 1u64 << 40;
        const NS_ACTIVITY_USER_INITIATED_ALLOWING_IDLE_SYSTEM_SLEEP: u64 = 0x00ff_ffff;

        for cmd in commands {
            let (outcome, updated_state) = match cmd {
                HostWindowCommand::SetFullscreen {
                    request_id,
                    enabled,
                } => {
                    let win = self.window();
                    if let Some(window) = win {
                        let currently_fs =
                            (window.styleMask().0 & NS_WINDOW_STYLE_MASK_FULL_SCREEN) != 0;
                        if currently_fs != enabled {
                            window.toggleFullScreen(None);
                        }
                        let mut guard = self.ivars().inner.borrow_mut();
                        if let Some(inner) = guard.as_mut() {
                            inner.window_state.fullscreen_requested = enabled;
                            inner.window_state.fullscreen_actual = enabled;
                            (
                                WindowCommandOutcome {
                                    request_id,
                                    accepted: true,
                                    reason: None,
                                },
                                Some(inner.window_state),
                            )
                        } else {
                            (
                                WindowCommandOutcome {
                                    request_id,
                                    accepted: false,
                                    reason: Some("view detached".into()),
                                },
                                None,
                            )
                        }
                    } else {
                        (
                            WindowCommandOutcome {
                                request_id,
                                accepted: false,
                                reason: Some("no attached NSWindow".into()),
                            },
                            None,
                        )
                    }
                }
                HostWindowCommand::SetKeepAwake {
                    request_id,
                    enabled,
                } => {
                    let mut guard = self.ivars().inner.borrow_mut();
                    if let Some(inner) = guard.as_mut() {
                        inner.window_state.keep_awake_requested = enabled;
                        if enabled {
                            if inner.keep_awake_activity.is_none()
                                && let Some(cls) = AnyClass::get("NSProcessInfo")
                            {
                                let reason = NSString::from_str("LIM media playback keep-awake");
                                let opts = NS_ACTIVITY_IDLE_DISPLAY_SLEEP_DISABLED
                                    | NS_ACTIVITY_USER_INITIATED_ALLOWING_IDLE_SYSTEM_SLEEP;
                                // SAFETY: acquiring a retained activity token from shared NSProcessInfo.
                                let tok: Option<Retained<AnyObject>> = unsafe {
                                    let proc_info: *mut AnyObject = msg_send![cls, processInfo];
                                    if proc_info.is_null() {
                                        None
                                    } else {
                                        msg_send_id![
                                            proc_info,
                                            beginActivityWithOptions: opts,
                                            reason: &*reason
                                        ]
                                    }
                                };
                                inner.keep_awake_activity = tok;
                            }
                            let ok = inner.keep_awake_activity.is_some();
                            inner.window_state.keep_awake_actual = ok;
                            (
                                WindowCommandOutcome {
                                    request_id,
                                    accepted: ok,
                                    reason: (!ok)
                                        .then(|| "NSProcessInfo beginActivityWithOptions failed".into()),
                                },
                                Some(inner.window_state),
                            )
                        } else {
                            inner.end_keep_awake_activity();
                            (
                                WindowCommandOutcome {
                                    request_id,
                                    accepted: true,
                                    reason: None,
                                },
                                Some(inner.window_state),
                            )
                        }
                    } else {
                        (
                            WindowCommandOutcome {
                                request_id,
                                accepted: false,
                                reason: Some("view detached".into()),
                            },
                            None,
                        )
                    }
                }
                HostWindowCommand::SetOrientation { request_id, lock } => {
                    let mut guard = self.ivars().inner.borrow_mut();
                    let accepted = lock == OrientationLock::Auto;
                    if let Some(inner) = guard.as_mut() {
                        inner.window_state.orientation_requested = lock;
                        inner.window_state.orientation_actual = OrientationLock::Auto;
                    }
                    (
                        WindowCommandOutcome {
                            request_id,
                            accepted,
                            reason: (!accepted)
                                .then(|| "orientation lock unsupported on macOS desktop".into()),
                        },
                        None,
                    )
                }
            };

            let _ = self.dispatch_event(HostEvent::WindowCommandResult(outcome));
            if let Some(st) = updated_state {
                let _ = self.dispatch_event(HostEvent::WindowStateChanged(st));
            }
        }
    }

    /// Drains pending [`HostTextMenuCommand`]s from `HostApp::take_text_menu_commands` with ZERO
    /// active `MacViewInner` borrow before presenting synchronous AppKit `NSMenu` tracking loops.
    pub(crate) fn apply_text_menu_commands(&self) {
        let commands = {
            let mut guard = self.ivars().inner.borrow_mut();
            let Some(inner) = guard.as_mut() else {
                return;
            };
            inner.app.take_text_menu_commands()
        };
        if commands.is_empty() {
            return;
        }

        {
            let mut queue = self.ivars().pending_text_menu_commands.borrow_mut();
            queue.extend(commands);
        }

        // If a synchronous `NSMenu` tracking loop is already on the call stack, apply live
        // `Hide` / `UpdateAnchor` commands immediately and cancel the active menu when a new
        // `Show` supersedes it; the outer drain loop will present queued `Show`s once tracking
        // unwinds.
        if self.ivars().presenting_text_menu.get() {
            loop {
                let next = {
                    let mut queue = self.ivars().pending_text_menu_commands.borrow_mut();
                    match queue.front() {
                        Some(HostTextMenuCommand::Hide { .. })
                        | Some(HostTextMenuCommand::UpdateAnchor { .. }) => queue.pop_front(),
                        Some(HostTextMenuCommand::Show(_)) => {
                            drop(queue);
                            self.cancel_active_text_menu(TextMenuToken(0));
                            return;
                        }
                        None => return,
                    }
                };
                match next {
                    Some(HostTextMenuCommand::Hide { token }) => {
                        self.cancel_active_text_menu(token);
                    }
                    Some(HostTextMenuCommand::UpdateAnchor { token, anchor_rect }) => {
                        if !self.update_active_text_menu_anchor(token, anchor_rect) {
                            return;
                        }
                    }
                    _ => return,
                }
            }
        }

        self.ivars().presenting_text_menu.set(true);
        let _guard = PresentingTextMenuGuard(&self.ivars().presenting_text_menu);

        loop {
            let cmd = {
                let mut queue = self.ivars().pending_text_menu_commands.borrow_mut();
                queue.pop_front()
            };
            let Some(cmd) = cmd else {
                break;
            };
            match cmd {
                HostTextMenuCommand::Show(req) => {
                    self.present_text_menu(req);
                }
                HostTextMenuCommand::UpdateAnchor { token, anchor_rect } => {
                    if !self.update_active_text_menu_anchor(token, anchor_rect) {
                        break;
                    }
                }
                HostTextMenuCommand::Hide { token } => {
                    self.cancel_active_text_menu(token);
                }
            }
        }
    }

    fn cancel_active_text_menu(&self, token: TextMenuToken) {
        let menu_to_cancel = {
            let guard = self.ivars().active_text_menu.borrow();
            guard.as_ref().and_then(|active| {
                if token.0 == 0 || active.token == token {
                    Some(active.menu.clone())
                } else {
                    None
                }
            })
        };
        if let Some(menu) = menu_to_cancel {
            // SAFETY: cancelling an owned `NSMenu` on the AppKit main thread with no active borrows.
            unsafe { menu.cancelTracking() };
        }
    }

    fn update_active_text_menu_anchor(&self, token: TextMenuToken, anchor_rect: InputRect) -> bool {
        if !anchor_rect.is_valid() {
            self.fail_and_stop(HostError::InvalidConfig(
                "HostTextMenuCommand::UpdateAnchor anchor_rect must be finite with non-negative width and height",
            ));
            return false;
        }
        let mut guard = self.ivars().active_text_menu.borrow_mut();
        if let Some(active) = guard.as_mut()
            && active.token == token
        {
            active.anchor_rect = anchor_rect;
        }
        true
    }

    fn present_text_menu(&self, req: TextMenuRequest) {
        if let Err(err) = req.validate() {
            self.fail_and_stop(err);
            return;
        }

        let specs = build_menu_items_spec(&req);
        if specs.is_empty() {
            let _ = self.dispatch_event(HostEvent::TextMenu(TextMenuEvent::Dismissed {
                token: req.token,
            }));
            return;
        }

        let Some(mtm) = MainThreadMarker::new() else {
            return;
        };

        let target = LimMacTextMenuTarget::new(mtm);
        let menu = NSMenu::new(mtm);
        // SAFETY: configuring a newly created main-thread `NSMenu`.
        unsafe { menu.setAutoenablesItems(false) };

        let empty_key = NSString::from_str("");
        for spec in &specs {
            match spec {
                MacTextMenuItemSpec::Separator => {
                    menu.addItem(&NSMenuItem::separatorItem(mtm));
                }
                MacTextMenuItemSpec::LookUp { title } => {
                    let item = create_menu_item(
                        mtm,
                        title,
                        sel!(limTextMenuLookUp:),
                        &empty_key,
                        &target,
                    );
                    menu.addItem(&item);
                }
                MacTextMenuItemSpec::Standard { title, action } => {
                    let selector = match action {
                        TextMenuAction::Cut => sel!(limTextMenuCut:),
                        TextMenuAction::Copy => sel!(limTextMenuCopy:),
                        TextMenuAction::Paste => sel!(limTextMenuPaste:),
                        TextMenuAction::SelectAll => sel!(limTextMenuSelectAll:),
                    };
                    let item = create_menu_item(mtm, title, selector, &empty_key, &target);
                    menu.addItem(&item);
                }
                MacTextMenuItemSpec::Share { title } => {
                    let item =
                        create_menu_item(mtm, title, sel!(limTextMenuShare:), &empty_key, &target);
                    menu.addItem(&item);
                }
            }
        }

        let bounds = self.bounds();
        let is_flipped = self.isFlipped();
        let popup_pt =
            anchor_point_for_view(req.anchor_rect, bounds.size.width, bounds.size.height, is_flipped);

        *self.ivars().active_text_menu.borrow_mut() = Some(ActiveMacTextMenu {
            token: req.token,
            anchor_rect: req.anchor_rect,
            menu: menu.clone(),
        });

        // SAFETY: `self` is a valid main-thread `NSView`, `menu` is a valid `NSMenu`, and NO
        // `RefCell` borrows on `MacViewInner` or `active_text_menu` are held across the nested
        // AppKit menu tracking loop.
        unsafe {
            let _ = menu.popUpMenuPositioningItem_atLocation_inView(None, popup_pt, Some(self));
        }

        let latest_anchor = self
            .ivars()
            .active_text_menu
            .borrow_mut()
            .take()
            .map(|active| active.anchor_rect)
            .unwrap_or(req.anchor_rect);

        match target.take_selected() {
            Some(MenuSelectionOutcome::Standard(action)) => {
                let _ = self.dispatch_event(HostEvent::TextMenu(TextMenuEvent::Action {
                    token: req.token,
                    action,
                }));
            }
            Some(MenuSelectionOutcome::LookUp) => {
                let ns_str = NSString::from_str(&req.selected_text);
                let attr_str = NSAttributedString::from_nsstring(&ns_str);
                let cur_bounds = self.bounds();
                let lookup_pt = anchor_point_for_view(
                    latest_anchor,
                    cur_bounds.size.width,
                    cur_bounds.size.height,
                    self.isFlipped(),
                );
                // SAFETY: `self` is a valid main-thread `NSView` and `attr_str` is a valid
                // `NSAttributedString`.
                unsafe {
                    self.showDefinitionForAttributedString_atPoint(Some(&attr_str), lookup_pt);
                }
                let _ = self.dispatch_event(HostEvent::TextMenu(TextMenuEvent::Dismissed {
                    token: req.token,
                }));
            }
            Some(MenuSelectionOutcome::Share) => {
                let ns_str = NSString::from_str(&req.selected_text);
                let item_obj: Retained<AnyObject> =
                    Retained::into_super(Retained::into_super(ns_str));
                let items: Retained<NSArray<AnyObject>> = NSArray::from_vec(vec![item_obj]);
                // SAFETY: `NSSharingServicePicker` is initialized with an `NSArray` of shareable
                // `NSString` items and presented relative to `self` on the main thread.
                let picker = unsafe {
                    NSSharingServicePicker::initWithItems(NSSharingServicePicker::alloc(), &items)
                };
                let cur_bounds = self.bounds();
                let cur_flipped = self.isFlipped();
                let share_rect = anchor_rect_for_view(
                    latest_anchor,
                    cur_bounds.size.width,
                    cur_bounds.size.height,
                    cur_flipped,
                );
                let edge = if cur_flipped {
                    NSRectEdge::MaxY
                } else {
                    NSRectEdge::MinY
                };
                unsafe {
                    picker.showRelativeToRect_ofView_preferredEdge(share_rect, self, edge);
                }
                let _ = self.dispatch_event(HostEvent::TextMenu(TextMenuEvent::Dismissed {
                    token: req.token,
                }));
            }
            None => {
                let _ = self.dispatch_event(HostEvent::TextMenu(TextMenuEvent::Dismissed {
                    token: req.token,
                }));
            }
        }
    }

    fn refresh_platform_settings(&self) {
        let settings = query_platform_settings(Some(self));
        let changed = {
            let mut guard = self.ivars().inner.borrow_mut();
            let Some(inner) = guard.as_mut() else {
                return;
            };
            if settings == inner.settings {
                return;
            }
            inner.settings = settings;
            let token = inner.token;
            match inner
                .app
                .on_platform_settings_changed(&mut inner.engine, token, &settings)
            {
                Ok(()) => {
                    inner.needs_redraw = true;
                    Ok(())
                }
                Err(err) => Err(err),
            }
        };
        if let Err(err) = changed {
            self.fail_and_stop(err);
            return;
        }
        let _ = self.dispatch_event(HostEvent::PlatformSettingsChanged(settings));
    }

    fn handle_metrics_update(&self, physical_size: [u32; 2], dpr: f32) {
        if physical_size[0] == 0 || physical_size[1] == 0 || !dpr.is_finite() || dpr <= 0.0 {
            return;
        }
        let updated = {
            let mut guard = self.ivars().inner.borrow_mut();
            let Some(inner) = guard.as_mut() else {
                return;
            };
            if inner.metrics.physical_size == physical_size
                && (inner.metrics.device_pixel_ratio - dpr).abs() <= 1e-5
            {
                return;
            }
            let mut metrics = inner.metrics;
            metrics.physical_size = physical_size;
            metrics.device_pixel_ratio = dpr;
            inner.metrics = metrics;
            if let Err(err) = inner
                .driver
                .resize(metrics.physical_size, metrics.device_pixel_ratio)
            {
                Err(err)
            } else {
                inner.pump.on_surface_reset();
                let token = inner.token;
                match inner
                    .app
                    .on_metrics_changed(&mut inner.engine, token, &metrics)
                {
                    Ok(()) => {
                        inner.needs_redraw = true;
                        Ok(metrics)
                    }
                    Err(err) => Err(err),
                }
            }
        };
        match updated {
            Ok(metrics) => {
                if self
                    .dispatch_event(HostEvent::MetricsChanged(metrics))
                    .is_some()
                {
                    self.render_now();
                }
            }
            Err(err) => self.fail_and_stop(err),
        }
    }

    fn handle_focus_change(&self, focused: bool) {
        #[cfg(feature = "macos-a11y")]
        self.update_a11y_focus_state(focused);

        if focused {
            if let Some(inner) = self.ivars().inner.borrow_mut().as_mut() {
                inner.occluded = false;
                inner.transient_retry_count = 0;
            }
            let _ = self.dispatch_event(HostEvent::Focused(true));
            return;
        }

        // On focus loss, flush all held keys and active pointer contacts so zero inputs stick.
        let (released_keys, cancelled_pointers) = {
            let mut guard = self.ivars().inner.borrow_mut();
            let Some(inner) = guard.as_mut() else {
                return;
            };
            let now_ns = inner.now_ns();
            let view_token = inner.token.to_input_view_token();
            let keys = inner.keyboard.release_all(now_ns);
            let pointers = inner.pointer_normalizer.cancel_all(view_token, now_ns);
            (keys, pointers)
        };

        for kev in released_keys {
            if self.dispatch_event(HostEvent::Key(kev)).is_none() {
                return;
            }
        }
        for pev in cancelled_pointers {
            if self.dispatch_event(HostEvent::Pointer(pev)).is_none() {
                return;
            }
        }
        let _ = self.dispatch_event(HostEvent::Focused(false));
    }

    fn handle_occlusion_change(&self, occluded: bool) {
        {
            let mut guard = self.ivars().inner.borrow_mut();
            let Some(inner) = guard.as_mut() else {
                return;
            };
            inner.occluded = occluded;
            if !occluded {
                inner.transient_retry_count = 0;
                inner.pump.on_surface_reset();
                inner.needs_redraw = true;
            }
        }
        let _ = self.dispatch_event(HostEvent::Occluded(occluded));
    }

    fn handle_window_will_close(&self) {
        #[cfg(feature = "macos-a11y")]
        {
            self.ivars().pending_a11y_actions.borrow_mut().clear();
            *self.ivars().a11y_adapter.borrow_mut() = None;
        }
        self.ivars().pending_text_menu_commands.borrow_mut().clear();
        self.cancel_active_text_menu(TextMenuToken(0));
        let closed_ime = {
            let mut guard = self.ivars().inner.borrow_mut();
            if let Some(inner) = guard.as_mut() {
                inner.wakeup.invalidate();
                inner.main_wake.alive.store(false, Ordering::Release);
                if let Some(timer) = inner.render_timer.take() {
                    // SAFETY: invalidating owned `NSTimer` on main thread.
                    unsafe { timer.invalidate() };
                }
                inner.timer_mode = MacTimerMode::Stopped;
                inner.active_ime_conn = None;
                inner.host_ime_connection = None;
                inner
                    .ime_bridge
                    .session_mut()
                    .close(ImeCloseReason::ViewDestroyed)
            } else {
                None
            }
        };
        if let Some(ev) = closed_ime {
            let _ = self.dispatch_event(HostEvent::Ime(ev));
        }
        let _ = self.dispatch_event(HostEvent::CloseRequested);
    }

    fn render_if_needed(&self) {
        // Step 1: Process due async completions / timers WITHOUT acquiring a GPU drawable
        // (even when the window is idle or occluded!).
        let async_outcome = {
            let mut guard = self.ivars().inner.borrow_mut();
            let Some(inner) = guard.as_mut() else {
                return;
            };
            let now_ns = inner.now_ns();
            let hint = inner.app.schedule_hint();
            if inner.wakeup.is_signalled() || hint.has_due_async_work(now_ns) {
                inner.wakeup.clear_signal();
                let token = inner.token;
                match inner.app.on_async_tick(&mut inner.engine, token, now_ns) {
                    Ok(needs_redraw) => {
                        if needs_redraw {
                            inner.needs_redraw = true;
                        }
                        Some(Ok(()))
                    }
                    Err(err) => Some(Err(err)),
                }
            } else {
                None
            }
        };
        match async_outcome {
            Some(Ok(())) => {
                self.apply_ime_commands();
                self.apply_text_menu_commands();
                self.apply_window_commands();
                self.sync_cursor();
                #[cfg(feature = "macos-a11y")]
                self.sync_a11y_tree();
            }
            Some(Err(err)) => {
                self.fail_and_stop(err);
                return;
            }
            None => {}
        }

        // Step 2: Acquire Metal drawable and draw ONLY when visible and dirty/continuous.
        let should_render = {
            let guard = self.ivars().inner.borrow();
            let Some(inner) = guard.as_ref() else {
                return;
            };
            if inner.occluded {
                false
            } else {
                inner.needs_redraw || inner.app.schedule_hint().continuous_redraw
            }
        };
        if should_render {
            self.render_now();
        } else {
            self.rearm_scheduler();
        }
    }

    fn render_now(&self) {
        let draw_outcome = {
            let mut guard = self.ivars().inner.borrow_mut();
            let Some(inner) = guard.as_mut() else {
                return;
            };
            if inner.occluded {
                return;
            }
            let now_ns = inner.now_ns();
            let timing = FrameTiming {
                frame_time_ns: now_ns,
                target_time_ns: now_ns.saturating_add(inner.frame_interval_ns),
            };
            let token = inner.token;
            if let Err(err) = inner.app.on_frame(&mut inner.engine, token, timing) {
                Err(err)
            } else {
                let gpu_gen = inner.pump.gpu_generation();
                let import_res = inner.driver.with_gpu_import_context(gpu_gen, |gpu| {
                    inner.app.on_gpu_import(&mut inner.engine, token, gpu)
                });
                if let Err(err) = import_res {
                    Err(err)
                } else {
                    let frame_start = Instant::now();
                    let bg = inner.app.background();
                    let draw_res: Result<HostFrameStats, HostError> = inner.pump.draw_frame(
                        &mut inner.engine,
                        token.viewport,
                        &mut inner.driver,
                        bg,
                    );
                    let elapsed_ms = frame_start.elapsed().as_secs_f64() as f32 * 1000.0;
                    inner.pump.budget_mut().record_frame_ms(elapsed_ms);

                    match draw_res {
                        Ok(_) => {
                            inner.needs_redraw = false;
                            inner.transient_retry_count = 0;
                            Ok(())
                        }
                        Err(HostError::TransientUnavailable(_)) => {
                            inner.transient_retry_count =
                                inner.transient_retry_count.saturating_add(1);
                            inner.needs_redraw = inner.transient_retry_count < 60;
                            Ok(())
                        }
                        Err(err) => Err(err),
                    }
                }
            }
        };

        match draw_outcome {
            Ok(()) => {
                self.apply_ime_commands();
                self.apply_text_menu_commands();
                self.apply_window_commands();
                self.sync_cursor();
                #[cfg(feature = "macos-a11y")]
                self.sync_a11y_tree();
                self.rearm_scheduler();
            }
            Err(err) => self.fail_and_stop(err),
        }
    }

    #[cfg(feature = "macos-a11y")]
    fn attach_a11y_adapter(&self, is_view_focused: bool) {
        let view_ptr = (self as *const Self) as *mut c_void;
        let handler = MacA11yActionHandler {
            queue: Rc::clone(&self.ivars().pending_a11y_actions),
            view: Weak::from_retained(&self.retain()),
        };
        // SAFETY: `self` is a live main-thread `LimMacView` (subclass of `NSView`) whose
        // `a11y_adapter` ivar is cleared on `windowWillClose:`.
        let adapter = unsafe { accesskit_macos::Adapter::new(view_ptr, is_view_focused, handler) };
        *self.ivars().a11y_adapter.borrow_mut() = Some(adapter);
    }

    #[cfg(feature = "macos-a11y")]
    fn update_a11y_focus_state(&self, focused: bool) {
        let queued = self
            .ivars()
            .a11y_adapter
            .borrow_mut()
            .as_mut()
            .and_then(|adapter| adapter.update_view_focus_state(focused));
        if let Some(events) = queued {
            events.raise();
        }
    }

    #[cfg(feature = "macos-a11y")]
    fn sync_a11y_tree(&self) {
        let update_outcome = {
            let mut guard = self.ivars().inner.borrow_mut();
            let Some(inner) = guard.as_mut() else {
                return;
            };
            let token = inner.token;
            inner.app.take_a11y_update(&mut inner.engine, token)
        };
        let update = match update_outcome {
            Ok(Some(update)) => update,
            Ok(None) => return,
            Err(err) => {
                self.fail_and_stop(err);
                return;
            }
        };
        let queued = {
            let mut adapter_guard = self.ivars().a11y_adapter.borrow_mut();
            let Some(adapter) = adapter_guard.as_mut() else {
                return;
            };
            let mut slot = Some(update);
            adapter.update_if_active(|| slot.take().expect("accesskit_macos called update_factory once"))
        };
        if let Some(events) = queued {
            events.raise();
        }
    }

    #[cfg(feature = "macos-a11y")]
    fn drain_a11y_actions(&self) {
        if self.ivars().dispatching_a11y_actions.replace(true) {
            return;
        }
        loop {
            let next = self.ivars().pending_a11y_actions.borrow_mut().pop_front();
            let Some(req) = next else {
                break;
            };
            if self.dispatch_event(HostEvent::A11yAction(req)).is_none() {
                break;
            }
        }
        self.ivars().dispatching_a11y_actions.set(false);
    }
}

struct WindowDelegateIvars {
    view: Retained<LimMacView>,
}

declare_class!(
    /// Native AppKit `NSWindowDelegate` forwarding resize, backing-scale, focus, occlusion, and
    /// close events directly into [`LimMacView`].
    struct LimMacWindowDelegate;

    // SAFETY:
    // - `NSObject` has no special subclassing requirements.
    // - `MainThreadOnly` matches `NSWindowDelegate`'s `IsMainThreadOnly` requirement.
    unsafe impl ClassType for LimMacWindowDelegate {
        type Super = NSObject;
        type Mutability = mutability::MainThreadOnly;
        const NAME: &'static str = "LimMacWindowDelegate";
    }

    impl DeclaredClass for LimMacWindowDelegate {
        type Ivars = WindowDelegateIvars;
    }

    unsafe impl NSObjectProtocol for LimMacWindowDelegate {}

    unsafe impl NSWindowDelegate for LimMacWindowDelegate {
        #[method(windowDidResize:)]
        fn window_did_resize(&self, notification: &NSNotification) {
            self.sync_window_metrics(notification);
        }

        #[method(windowDidChangeBackingProperties:)]
        fn window_did_change_backing_properties(&self, notification: &NSNotification) {
            self.sync_window_metrics(notification);
        }

        #[method(windowDidBecomeKey:)]
        fn window_did_become_key(&self, _notification: &NSNotification) {
            self.ivars().view.handle_focus_change(true);
        }

        #[method(windowDidResignKey:)]
        fn window_did_resign_key(&self, _notification: &NSNotification) {
            self.ivars().view.handle_focus_change(false);
        }

        #[method(windowDidChangeOcclusionState:)]
        fn window_did_change_occlusion_state(&self, notification: &NSNotification) {
            if let Some(window) = notification_window(notification) {
                let occluded = !window
                    .occlusionState()
                    .contains(NSWindowOcclusionState::Visible);
                self.ivars().view.handle_occlusion_change(occluded);
            }
        }

        #[method(windowWillClose:)]
        fn window_will_close(&self, _notification: &NSNotification) {
            self.ivars().view.handle_window_will_close();
            if let Some(mtm) = MainThreadMarker::new() {
                stop_application(mtm);
            }
        }
    }
);

impl LimMacWindowDelegate {
    fn new(view: Retained<LimMacView>, mtm: MainThreadMarker) -> Retained<Self> {
        let this = mtm.alloc::<Self>();
        let this = this.set_ivars(WindowDelegateIvars { view });
        // SAFETY: `init` is the designated initializer of `NSObject`.
        unsafe { msg_send_id![super(this), init] }
    }

    fn sync_window_metrics(&self, notification: &NSNotification) {
        let Some(window) = notification_window(notification) else {
            return;
        };
        let dpr = window.backingScaleFactor();
        let bounds = self.ivars().view.bounds();
        let phys_w = (bounds.size.width * dpr).round().max(1.0) as u32;
        let phys_h = (bounds.size.height * dpr).round().max(1.0) as u32;
        self.ivars()
            .view
            .handle_metrics_update([phys_w, phys_h], dpr as f32);
    }
}

fn notification_window(notification: &NSNotification) -> Option<Retained<NSWindow>> {
    // SAFETY: `NSWindow` delegate notifications pass the posting `NSWindow` as `object`; verify
    // runtime class with `isKindOfClass:` before casting `Retained<AnyObject>` to `NSWindow`.
    unsafe {
        let obj = notification.object()?;
        let is_window: bool = msg_send![&*obj, isKindOfClass: NSWindow::class()];
        if is_window {
            Some(Retained::cast::<NSWindow>(obj))
        } else {
            None
        }
    }
}

/// Cleanly exits `NSApplication::run()` without calling C `exit(0)` by stopping the run loop and
/// posting an `ApplicationDefined` wakeup event.
fn stop_application(mtm: MainThreadMarker) {
    let app = NSApplication::sharedApplication(mtm);
    app.stop(None);
    // SAFETY: constructing a dummy `ApplicationDefined` event wakes up `NSApplication::run()` so
    // it returns cleanly to Rust instead of waiting for the next user event.
    let wakeup = unsafe {
        NSEvent::otherEventWithType_location_modifierFlags_timestamp_windowNumber_context_subtype_data1_data2(
            NSEventType::ApplicationDefined,
            NSPoint::ZERO,
            NSEventModifierFlags::empty(),
            0.0,
            0,
            None,
            0,
            0,
            0,
        )
    };
    if let Some(ev) = wakeup {
        app.postEvent_atStart(&ev, true);
    }
}

/// Runs a native macOS AppKit + Metal windowed LIM application on the main UI thread with zero
/// `winit` dependency and full `NSTextInputClient` IME support.
pub fn run_macos_app<A: HostApp + 'static>(
    config: WindowConfig,
    mut app: A,
) -> Result<(), HostError> {
    config.validate()?;
    let mtm = MainThreadMarker::new().ok_or_else(|| {
        HostError::Window("run_macos_app must be called on the macOS main thread".into())
    })?;

    autoreleasepool(|_| {
        let ns_app = NSApplication::sharedApplication(mtm);
        ns_app.setActivationPolicy(NSApplicationActivationPolicy::Regular);

        let content_rect = NSRect::new(
            NSPoint::new(0.0, 0.0),
            NSSize::new(
                f64::from(config.logical_size[0]),
                f64::from(config.logical_size[1]),
            ),
        );
        let mut style_mask = NSWindowStyleMask::Titled
            | NSWindowStyleMask::Closable
            | NSWindowStyleMask::Miniaturizable;
        if config.resizable {
            style_mask |= NSWindowStyleMask::Resizable;
        }

        // SAFETY: creating an `NSWindow` (or `LimMacWindow` when `macos-a11y` is enabled) on the
        // main thread with valid content rect and style mask.
        #[cfg(feature = "macos-a11y")]
        let window: Retained<NSWindow> = {
            let alloc = mtm.alloc::<LimMacWindow>().set_ivars(());
            let win: Retained<LimMacWindow> = unsafe {
                msg_send_id![
                    super(alloc),
                    initWithContentRect: content_rect,
                    styleMask: style_mask,
                    backing: NSBackingStoreType::NSBackingStoreBuffered,
                    defer: false
                ]
            };
            Retained::into_super(win)
        };
        #[cfg(not(feature = "macos-a11y"))]
        let window = unsafe {
            NSWindow::initWithContentRect_styleMask_backing_defer(
                mtm.alloc::<NSWindow>(),
                content_rect,
                style_mask,
                NSBackingStoreType::NSBackingStoreBuffered,
                false,
            )
        };
        // SAFETY: `Retained<NSWindow>` manages the window's lifetime; disable double-release on close.
        unsafe { window.setReleasedWhenClosed(false) };
        window.setTitle(&NSString::from_str(&config.title));
        if config.transparent {
            // SAFETY: setting transparency on main-thread `NSWindow`.
            unsafe {
                window.setOpaque(false);
                window.setBackgroundColor(Some(&NSColor::clearColor()));
            }
        }
        window.center();

        let view = LimMacView::new(content_rect, mtm);
        window.setContentView(Some(&view));

        let dpr = window.backingScaleFactor().max(1.0) as f32;
        let bounds = view.bounds();
        let phys_w = (bounds.size.width * f64::from(dpr)).round().max(1.0) as u32;
        let phys_h = (bounds.size.height * f64::from(dpr)).round().max(1.0) as u32;
        let metrics = ViewMetrics::new([phys_w, phys_h], dpr);
        metrics.validate()?;

        let driver = MetalSurfaceDriver::attach_to_nsview(
            &view,
            metrics.physical_size,
            metrics.device_pixel_ratio,
            config.transparent,
        )?;

        let token = ViewToken::new(config.viewport, 1);
        let settings = query_platform_settings(Some(&view));

        let mut engine = UiEngine::new();
        let root_style = lim_ui_core::taffy::Style {
            size: lim_ui_core::taffy::Size {
                width: lim_ui_core::taffy::Dimension::percent(1.0),
                height: lim_ui_core::taffy::Dimension::percent(1.0),
            },
            ..Default::default()
        };
        engine.create_viewport(
            token.viewport,
            metrics.logical_sk_size(),
            metrics.device_pixel_ratio,
            root_style,
        )?;

        let main_wake = Arc::new(MainQueueWake {
            alive: AtomicBool::new(true),
            view_ptr: Retained::as_ptr(&view) as usize,
        });
        let wake_for_hook = Arc::clone(&main_wake);
        let wakeup = HostWakeupController::new(
            token,
            Some(Arc::new(move || {
                if !wake_for_hook.alive.load(Ordering::Acquire) {
                    return;
                }
                let raw = Arc::into_raw(Arc::clone(&wake_for_hook)) as *mut c_void;
                // SAFETY: `dispatch_async_f` executes `macos_main_queue_wake_trampoline` on the
                // macOS main queue with ownership of the cloned `Arc<MainQueueWake>`.
                unsafe {
                    dispatch_async_f(
                        std::ptr::addr_of!(_dispatch_main_q),
                        raw,
                        macos_main_queue_wake_trampoline,
                    );
                }
            })),
        );
        app.on_wakeup_attached(token, wakeup.handle());
        app.on_init(&mut engine, token, &metrics, &settings)?;

        let target_ms = 1000.0 / config.target_fps;
        let pump = FramePump::with_config(crate::DamageHistory::DEFAULT_MAX_ENTRIES, target_ms)?;
        let frame_interval_ns = (1_000_000_000.0_f64 / f64::from(config.target_fps)) as u64;
        let fatal_error: Rc<RefCell<Option<HostError>>> = Rc::new(RefCell::new(None));

        let inner = MacViewInner {
            app: Box::new(app),
            engine,
            driver,
            pump,
            token,
            metrics,
            settings,
            pointer_normalizer: PointerNormalizer::new(),
            keyboard: KeyboardState::new(),
            ime_bridge: MacImeBridge::new(token.to_input_view_token()),
            active_ime_conn: None,
            host_ime_connection: None,
            last_cursor: HostCursor::Default,
            start_instant: Instant::now(),
            target_fps: config.target_fps,
            frame_interval_ns,
            occluded: false,
            needs_redraw: true,
            transient_retry_count: 0,
            render_timer: None,
            timer_mode: MacTimerMode::Stopped,
            wakeup,
            main_wake,
            keep_awake_activity: None,
            window_state: WindowStateSnapshot::default(),
            fatal_error: Rc::clone(&fatal_error),
        };
        view.attach_runtime(inner);
        #[cfg(feature = "macos-a11y")]
        view.attach_a11y_adapter(true);
        view.apply_ime_commands();

        let delegate = LimMacWindowDelegate::new(view.clone(), mtm);
        let delegate_proto = ProtocolObject::from_ref(&*delegate);
        window.setDelegate(Some(delegate_proto));

        window.makeKeyAndOrderFront(None);
        let _ = window.makeFirstResponder(Some(&view));
        // SAFETY: activating the application on the main thread.
        unsafe { ns_app.activate() };

        view.render_now();
        view.rearm_scheduler();

        // SAFETY: running the main AppKit event loop on the main thread.
        unsafe { ns_app.run() };

        window.setDelegate(None);

        let err = fatal_error.borrow_mut().take();
        if let Some(err) = err {
            return Err(err);
        }
        Ok(())
    })
}

/// Applies a batch of connection-scoped [`HostImeCommand`]s to `ime_bridge`, dropping stale
/// `SetState`/`SetGeometry`/`Close` commands whose `connection` does not match the currently open
/// `host_ime_connection`.
///
/// Returns `(need_discard_marked, need_invalidate_coords)` for `NSTextInputContext` updates.
pub(crate) fn apply_ime_command_batch(
    ime_bridge: &mut MacImeBridge,
    active_ime_conn: &mut Option<ImeConnectionId>,
    host_ime_connection: &mut Option<ImeConnectionId>,
    commands: impl IntoIterator<Item = HostImeCommand>,
) -> Result<(bool, bool), HostError> {
    let mut need_discard_marked = false;
    let mut need_invalidate_coords = false;

    for cmd in commands {
        match cmd {
            HostImeCommand::Open {
                connection,
                config,
                state,
                geometry,
            } => {
                let had_marked = ime_bridge.has_marked_text();
                let session_conn = ime_bridge
                    .session_mut()
                    .open(config, state)
                    .map_err(|err| HostError::Window(format!("IME Open failed: {err}")))?;
                *active_ime_conn = Some(session_conn);
                *host_ime_connection = Some(connection);
                if had_marked {
                    need_discard_marked = true;
                }
                if let Some(geom) = geometry {
                    ime_bridge
                        .session_mut()
                        .set_geometry(session_conn, geom)
                        .map_err(|err| {
                            HostError::Window(format!("IME Open set_geometry failed: {err}"))
                        })?;
                    need_invalidate_coords = true;
                }
            }
            HostImeCommand::SetState { connection, state } => {
                if *host_ime_connection != Some(connection) {
                    continue;
                }
                if let Some(session_conn) = *active_ime_conn {
                    ime_bridge
                        .session_mut()
                        .set_state(session_conn, state)
                        .map_err(|err| HostError::Window(format!("IME SetState failed: {err}")))?;
                }
            }
            HostImeCommand::SetGeometry {
                connection,
                geometry,
            } => {
                if *host_ime_connection != Some(connection) {
                    continue;
                }
                if let Some(session_conn) = *active_ime_conn {
                    ime_bridge
                        .session_mut()
                        .set_geometry(session_conn, geometry)
                        .map_err(|err| {
                            HostError::Window(format!("IME SetGeometry failed: {err}"))
                        })?;
                    need_invalidate_coords = true;
                }
            }
            HostImeCommand::Close { connection } => {
                if *host_ime_connection != Some(connection) {
                    continue;
                }
                *active_ime_conn = None;
                *host_ime_connection = None;
                let _ = ime_bridge
                    .session_mut()
                    .close(ImeCloseReason::AppClosed);
                need_discard_marked = true;
            }
        }
    }

    Ok((need_discard_marked, need_invalidate_coords))
}

#[cfg(test)]
pub(crate) fn window_delegate_class() -> &'static objc2::runtime::AnyClass {
    LimMacWindowDelegate::class()
}

#[cfg(test)]
pub(crate) fn text_menu_target_class() -> &'static objc2::runtime::AnyClass {
    LimMacTextMenuTarget::class()
}

fn create_menu_item(
    mtm: MainThreadMarker,
    title: &str,
    action: Sel,
    key_equivalent: &NSString,
    target: &LimMacTextMenuTarget,
) -> Retained<NSMenuItem> {
    let ns_title = NSString::from_str(title);
    // SAFETY: `initWithTitle:action:keyEquivalent:` is the designated initializer of `NSMenuItem`,
    // and `target` implements `action` on the main thread.
    let item = unsafe {
        NSMenuItem::initWithTitle_action_keyEquivalent(
            mtm.alloc::<NSMenuItem>(),
            &ns_title,
            Some(action),
            key_equivalent,
        )
    };
    let target_obj: &AnyObject = target.as_ref();
    unsafe {
        item.setTarget(Some(target_obj));
        item.setEnabled(true);
    }
    item
}
