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

#[link(name = "EGL")]
unsafe extern "C" {
    fn eglGetCurrentContext() -> *mut c_void;
}

struct Renderer {
    // Drop the borrowed framebuffer wrapper before its DirectContext.
    surface: Surface,
    context: gpu::DirectContext,
    egl: *mut c_void,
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
                app.previous = None;
                app.leaving_dialog = None;
                app.invalidate();
            }
        });
        Ok(())
    });
}

/// Prepare just the last stable page once, outside the tap and fling paths.
/// No CPU readback. Every visual mutation, scroll or context change drops it.
pub(super) fn prepare_page(app: &mut super::App) {
    if app.prepared_page.is_some()
        || app.pointer.is_some()
        || app.reduced
        || app.media.playing()
        || app.modal.is_some()
        || app.toast.is_some()
        || app.notice.is_some()
        || !app.settled()
        || !matches!(
            app.screen.route.name,
            "home" | "ranking" | "search" | "favorites" | "later" | "history"
        )
        || !app.scene.images.iter().any(|i| i.card.is_some())
        || app
            .scene
            .lanes
            .values()
            .any(|lane| lane.state.is_dragging() || lane.state.is_animating())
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
        if app.scene.render(page.canvas(), palette.bg).is_ok()
            && renderer
                .context
                .flush_and_submit_surface(&mut page, gpu::SyncCpu::No)
                .is_ok()
        {
            app.prepared_page = Some(page);
        }
    });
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
        renderer
            .context
            .flush_and_submit_surface(&mut renderer.surface, gpu::SyncCpu::No)
            .map_err(|_| anyhow::anyhow!("Ganesh submission failed"))?;
        ensure!(!renderer.context.is_device_lost(), "GPU context lost");
        Ok(true)
    })
}
