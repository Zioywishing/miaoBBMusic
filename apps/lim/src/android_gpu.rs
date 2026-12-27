//! Ganesh bound to LimGpu's RGBA EGL window. All operations, including
//! destruction, run on the Activity looper that owns the current GLES context.
use std::{cell::RefCell, ffi::c_void};

use anyhow::{Context, Result, ensure};
use jni::{
    JNIEnv,
    objects::JClass,
    sys::{jboolean, jint},
};
use skia_safe::{Canvas, ColorType, Surface, gpu};

#[path = "android_gpu/fullscreen.rs"]
mod fullscreen;

#[link(name = "EGL")]
unsafe extern "C" {
    fn eglGetCurrentContext() -> *mut c_void;
}

struct Renderer {
    // Drop the borrowed framebuffer wrapper before its DirectContext.
    surface: Surface,
    context: gpu::DirectContext,
    egl: *mut c_void,
    fullscreen: fullscreen::Warmup,
    cover_warmed: bool,
}

thread_local! {
    static RENDERER: RefCell<Option<Renderer>> = const { RefCell::new(None) };
}

impl Renderer {
    fn new(width: i32, height: i32, samples: i32, stencil: i32) -> Result<Self> {
        ensure!(width > 0 && height > 0, "empty EGL window");
        // SAFETY: EGL returns a thread-local opaque handle. Never dereference it.
        let egl = unsafe { eglGetCurrentContext() };
        ensure!(!egl.is_null(), "EGL context missing");
        // Android's Skia binary supplies GrGLMakeNativeInterface_egl.
        let interface = gpu::gl::Interface::new_native()
            .filter(|gl| gl.validate())
            .context("GLES interface unavailable")?;
        let mut context =
            gpu::direct_contexts::make_gl(interface, None).context("Ganesh unavailable")?;
        let target = gpu::backend_render_targets::make_gl(
            (width, height),
            usize::try_from(samples)?,
            usize::try_from(stencil)?,
            gpu::gl::FramebufferInfo {
                fboid: 0,
                format: gpu::gl::Format::RGBA8.into(),
                ..Default::default()
            },
        );
        let surface = gpu::surfaces::wrap_backend_render_target(
            &mut context,
            &target,
            gpu::SurfaceOrigin::BottomLeft,
            ColorType::RGBA8888,
            None,
            Some(&crate::surface_props()),
        )
        .context("cannot wrap EGL framebuffer")?;
        Ok(Self {
            surface,
            context,
            egl,
            fullscreen: fullscreen::Warmup::new(samples),
            cover_warmed: samples > 1,
        })
    }

    fn current(&self) -> bool {
        // SAFETY: this only compares the calling thread's opaque EGL handle.
        unsafe { eglGetCurrentContext() == self.egl }
    }
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_miaobili_lim_LimGpu_nativeAttach(
    env: JNIEnv,
    _: JClass,
    width: jint,
    height: jint,
    samples: jint,
    stencil: jint,
) {
    super::entry(env, |_| {
        ensure!(
            RENDERER.with_borrow(Option::is_none),
            "EGL window already attached"
        );
        RENDERER.set(Some(Renderer::new(width, height, samples, stencil)?));
        Ok(())
    });
}

pub(super) fn release(current: bool) {
    if let Some(mut renderer) = RENDERER.take() {
        if current && renderer.current() {
            drop(renderer.surface);
            renderer.context.release_resources_and_abandon();
        } else {
            // No GL calls are legal after EGL_CONTEXT_LOST.
            renderer.context.abandon();
        }
    }
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_miaobili_lim_LimGpu_nativeDetach(
    env: JNIEnv,
    _: JClass,
    current: jboolean,
) {
    super::entry(env, |_| {
        // A retained cover can own snapshots in this exact GL context.
        // Never re-use those textures after a detach, even at the same size.
        release(current != 0);
        super::APP.with_borrow_mut(|slot| {
            if let Some(app) = slot {
                app.return_page = None;
                app.animation = None;
                app.media.transition = None;
                app.outgoing = None;
                app.search_background = None;
                app.previous = None;
                app.leaving_dialog = None;
                app.invalidate();
            }
        });
        Ok(())
    });
}

/// Called only on an existing GPU tick with no frame to paint. Video uses
/// this opportunity for a single offscreen draw instead of a page snapshot.
pub(super) fn prepare_page(app: &mut super::App) {
    if app.pointer.is_some()
        || app.reduced
        || app.modal.is_some()
        || app.toast.is_some()
        || app.notice.is_some()
        || !app.settled()
        || app
            .scene
            .lanes
            .values()
            .any(|lane| lane.state.is_dragging() || lane.state.is_animating())
    {
        return;
    }
    if let Some((page, blurred)) = &mut app.prepared_page {
        // Use the next idle callback, not the input or page capture callback.
        // Rendering a texture with alpha and a rounded clip otherwise first
        // happens on the first cover transition. Never touch the window here.
        RENDERER.with_borrow_mut(|slot| {
            if let Some(renderer) = slot
                && !renderer.cover_warmed
                && renderer.current()
            {
                renderer.cover_warmed = true;
                warm_cover(&mut renderer.context, page);
            } else if let Some(renderer) = slot
                && renderer.current()
                && blurred.is_none()
                && app.screen.route.name == "home"
                && matches!(
                    app.settings["glassMode"].as_str(),
                    None | Some("auto" | "liquid")
                )
            {
                // Reuse the existing full-resolution surface directly. Warm
                // blur pipelines in an idle callback, off the search tap.
                let source = page.image_snapshot();
                *blurred = crate::search_ui::soften_image(page.canvas(), source, app.dpr);
                if renderer.context.flush_and_submit().is_err() {
                    *blurred = None;
                }
            }
        });
        return;
    }
    if app.media.playing() {
        let status = &app.player.status;
        let full = app.fullscreen();
        if app.w > 750.
            && app.in_stage()
            && !app.pip
            && app.media.rect.is_some()
            && status.video_ready
            && !status.live
            && !status.audio_only
            && !status.loading
            && status.error.is_none()
        {
            RENDERER.with_borrow_mut(|slot| {
                if let Some(renderer) = slot
                    && renderer.fullscreen.pending(full)
                    && renderer.current()
                {
                    renderer.fullscreen.step(&mut renderer.context, full);
                }
            });
        }
        return;
    }
    if !matches!(
        app.screen.route.name,
        "home" | "ranking" | "search" | "favorites" | "later" | "history"
    ) || !app.scene.images.iter().any(|i| i.card.is_some())
    {
        return;
    }
    let Some((palette, _)) = app.retained else {
        return;
    };
    RENDERER.with_borrow_mut(|slot| {
        let Some(renderer) = slot else { return };
        if !renderer.current() {
            return;
        }
        let info = renderer.surface.image_info();
        if i64::from(info.width()) * i64::from(info.height()) > crate::app::cover::MAX_PIXELS {
            return;
        }
        let Some(mut page) = renderer
            .surface
            .canvas()
            .new_surface(&info, Some(&crate::surface_props()))
        else {
            return;
        };
        if app.scene.render_page(page.canvas(), palette.bg).is_ok()
            && renderer
                .context
                .flush_and_submit_surface(&mut page, gpu::SyncCpu::No)
                .is_ok()
        {
            app.prepared_page = Some((page, None));
        }
    });
}

fn warm_cover(context: &mut gpu::DirectContext, page: &mut Surface) {
    use skia_safe::{AlphaType, ClipOp, FilterMode, ImageInfo, Paint, RRect, Rect};
    if context.abandoned()
        || context.is_device_lost()
        || context
            .resource_cache_limit()
            .saturating_sub(context.resource_cache_usage().resource_bytes)
            < 64 * 64 * 4
    {
        return;
    }
    let _scope = lim_ui_core::profile::scope("WarmCover");
    let info = ImageInfo::new((64, 64), ColorType::RGBA8888, AlphaType::Premul, None);
    let Some(mut tile) = gpu::surfaces::render_target(
        context,
        gpu::Budgeted::Yes,
        &info,
        0,
        gpu::SurfaceOrigin::BottomLeft,
        Some(&crate::surface_props()),
        false,
        false,
    ) else {
        return;
    };
    let image = page.image_snapshot();
    let canvas = tile.canvas();
    canvas.draw_image(&image, (0., 0.), None);
    let mut paint = Paint::default();
    paint.set_alpha_f(0.6);
    canvas.draw_image(&image, (0., 0.), Some(&paint));
    let bounds = Rect::from_xywh(3.25, 8., 55.5, 38.);
    canvas.clip_rrect(RRect::new_rect_xy(bounds, 7., 7.), ClipOp::Intersect, true);
    canvas.draw_image_rect_with_sampling_options(&image, None, bounds, FilterMode::Linear, &paint);
    let _ = context.flush_and_submit_surface(&mut tile, gpu::SyncCpu::No);
}

/// A TextureView can be between surfaces during the first layout or rotation.
/// Keep ticking, and force a full paint when its new window attaches.
pub(super) fn draw(render: impl FnOnce(&Canvas) -> Result<()>) -> Result<bool> {
    RENDERER.with_borrow_mut(|slot| {
        let Some(renderer) = slot else {
            return Ok(false);
        };
        ensure!(renderer.current(), "EGL context changed");
        render(renderer.surface.canvas())?;
        let _scope = lim_ui_core::profile::scope("GpuSubmit");
        // Keep the original flush_and_submit_surface order and async mode.
        // The flush includes program creation and recording GL draw calls.
        let flushed = {
            let _scope = lim_ui_core::profile::scope("GpuFlush");
            renderer.context.flush_surface(&mut renderer.surface)
        };
        let submitted = {
            let _scope = lim_ui_core::profile::scope("GpuSend");
            renderer.context.submit(gpu::SyncCpu::No)
        };
        ensure!(flushed.is_ok() && submitted, "Ganesh submission failed");
        ensure!(!renderer.context.is_device_lost(), "GPU context lost");
        Ok(true)
    })
}
