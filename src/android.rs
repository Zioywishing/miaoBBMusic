// JNI calls are serialized by GLSurfaceView on its GL thread.
use crate::{App, pointer};
use lim_host::{HostError, PlatformSettings, ViewMetrics, android::AndroidAppDriver};
use lim_ui_core::ViewportId;
use std::{cell::RefCell, ffi::c_void};

thread_local! {
 static HOST:RefCell<Option<AndroidAppDriver<App>>>=const { RefCell::new(None) };
}
type Jni = *mut c_void;
fn status(result: Result<bool, HostError>) -> i32 {
    match result {
        Ok(active) => active as i32,
        Err(e) => {
            eprintln!("LIM Android: {e}");
            -1
        }
    }
}
#[unsafe(no_mangle)]
pub extern "system" fn Java_com_lim_starter_MainActivity_resize(
    _: Jni,
    _: Jni,
    w: i32,
    h: i32,
    dpr: f32,
    reduced: u8,
) -> i32 {
    let metrics = ViewMetrics::new([w as u32, h as u32], dpr);
    status(HOST.with_borrow_mut(|slot| {
        let host =
            slot.get_or_insert_with(|| AndroidAppDriver::new(ViewportId(0), true, App::default()));
        let settings = PlatformSettings {
            reduced_motion: Some(reduced != 0),
            ..Default::default()
        };
        if host.driver().active_token().is_some() {
            host.on_surface_changed(metrics)?;
            host.driver_mut().on_platform_settings_changed(settings)?;
        } else {
            host.on_surface_created(metrics, &settings)?;
        }
        Ok(true)
    }))
}
fn with_host(f: impl FnOnce(&mut AndroidAppDriver<App>) -> Result<bool, HostError>) -> i32 {
    status(HOST.with_borrow_mut(|slot| {
        f(slot
            .as_mut()
            .ok_or(HostError::InvalidConfig("missing Android surface"))?)
    }))
}
#[unsafe(no_mangle)]
pub extern "system" fn Java_com_lim_starter_MainActivity_draw(_: Jni, _: Jni, dt: f32) -> i32 {
    with_host(|host| {
        host.on_draw_frame(0, 0, dt)?;
        Ok(host.driver().wants_continuous_redraw())
    })
}
#[unsafe(no_mangle)]
pub extern "system" fn Java_com_lim_starter_MainActivity_pointer(
    _: Jni,
    _: Jni,
    phase: i32,
    kind: i32,
    id: i32,
    x: f64,
    y: f64,
    ms: f64,
) -> i32 {
    with_host(|host| {
        pointer(host.driver_mut(), phase, kind, id, x, y, ms)?;
        Ok(true)
    })
}
#[unsafe(no_mangle)]
pub extern "system" fn Java_com_lim_starter_MainActivity_reset(_: Jni, _: Jni, close: u8) -> i32 {
    status(HOST.with_borrow_mut(|slot| {
        if close != 0 {
            if let Some(mut host) = slot.take() {
                host.destroy(false)
            }
        } else if let Some(host) = slot {
            host.on_gpu_context_lost()?;
        }
        Ok(false)
    }))
}
