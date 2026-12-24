// JNI calls are serialized by GLSurfaceView on its GL thread.
use crate::{App, pointer};
use lim_host::{
    HostApp, HostError, HostEvent, Insets, PlatformSettings, ViewMetrics, android::AndroidAppDriver,
};
use lim_ui_core::ViewportId;
use std::{cell::RefCell, ffi::c_void};

thread_local! {
    static HOST: RefCell<Option<AndroidAppDriver<App>>> = const { RefCell::new(None) };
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

fn with_host(f: impl FnOnce(&mut AndroidAppDriver<App>) -> Result<bool, HostError>) -> i32 {
    status(HOST.with_borrow_mut(|slot| {
        f(slot
            .as_mut()
            .ok_or(HostError::InvalidConfig("missing Android surface"))?)
    }))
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
    let mut metrics = ViewMetrics::new([w.max(1) as u32, h.max(1) as u32], dpr);
    status(HOST.with_borrow_mut(|slot| {
        let host =
            slot.get_or_insert_with(|| AndroidAppDriver::new(ViewportId(0), true, App::default()));
        if let Some(prev) = host.driver().metrics() {
            metrics.view_padding = prev.view_padding;
            metrics.view_insets = prev.view_insets;
        }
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

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_lim_starter_MainActivity_setInsets(
    _: Jni,
    _: Jni,
    pad_top: f32,
    pad_right: f32,
    pad_bottom: f32,
    pad_left: f32,
    ime_bottom: f32,
) -> i32 {
    with_host(|host| {
        let Some(mut metrics) = host.driver().metrics() else {
            return Ok(false);
        };
        metrics.view_padding = Insets::new(pad_top, pad_right, pad_bottom, pad_left);
        metrics.view_insets = Insets::new(0.0, 0.0, ime_bottom.max(0.0), 0.0);
        host.on_surface_changed(metrics)?;
        Ok(true)
    })
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_lim_starter_MainActivity_draw(_: Jni, _: Jni, dt: f32) -> i32 {
    with_host(|host| {
        host.on_draw_frame(0, 0, dt)?;
        Ok(host.driver().wants_continuous_redraw())
    })
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_lim_starter_MainActivity_asyncTick(
    _: Jni,
    _: Jni,
    now_ns: i64,
) -> i32 {
    with_host(|host| host.step_async_at(now_ns.max(0) as u64))
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_lim_starter_MainActivity_nextWakeupMs(_: Jni, _: Jni) -> i64 {
    HOST.with_borrow(|slot| {
        let Some(host) = slot.as_ref() else {
            return -1;
        };
        match host.next_wakeup_delay_ms() {
            Some(ms) => ms.min(i64::MAX as u64) as i64,
            None => -1,
        }
    })
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_lim_starter_MainActivity_ownsBack(_: Jni, _: Jni) -> i32 {
    HOST.with_borrow(|slot| {
        slot.as_ref()
            .is_some_and(|host| host.driver().app().owns_back_navigation()) as i32
    })
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_lim_starter_MainActivity_backRequested(_: Jni, _: Jni) -> i32 {
    with_host(|host| {
        let res = host.driver_mut().on_event(HostEvent::BackRequested)?;
        Ok(res.handled)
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
