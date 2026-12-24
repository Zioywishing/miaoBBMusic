//! Web Emscripten C ABI entrypoints (panic-free under `-C panic=abort`).
use lim_host::{HostError, PlatformSettings, ViewMetrics, web::WebAppDriver};
use lim_ui_core::ViewportId;
use starter::{App, pointer};
use std::cell::RefCell;

thread_local! {
    static HOST: RefCell<Option<WebAppDriver<App>>> = const { RefCell::new(None) };
}

fn status(result: Result<i32, HostError>) -> i32 {
    match result {
        Ok(code) => code,
        Err(e) => {
            eprintln!("LIM Web: {e}");
            -1
        }
    }
}

fn with_host(f: impl FnOnce(&mut WebAppDriver<App>) -> Result<i32, HostError>) -> i32 {
    status(HOST.with_borrow_mut(|slot| {
        f(slot
            .as_mut()
            .ok_or(HostError::InvalidConfig("WebGL host not initialized"))?)
    }))
}

#[unsafe(no_mangle)]
pub extern "C" fn app_resize(w: u32, h: u32, dpr: f32, reduced: i32) -> i32 {
    let m = ViewMetrics::new([w.max(1), h.max(1)], dpr);
    let settings = PlatformSettings {
        reduced_motion: Some(reduced != 0),
        ..Default::default()
    };
    status(HOST.with_borrow_mut(|slot| match slot {
        None => {
            let host = WebAppDriver::new("#canvas", ViewportId(0), m, &settings, App::default())?;
            *slot = Some(host);
            Ok(1)
        }
        Some(host) => {
            host.resize(m)?;
            host.driver_mut().on_platform_settings_changed(settings)?;
            Ok(1)
        }
    }))
}

#[unsafe(no_mangle)]
pub extern "C" fn app_frame(dt: f32) -> i32 {
    with_host(|host| {
        let _ = host.draw_frame(dt)?;
        Ok(host.driver().wants_continuous_redraw() as i32)
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn app_async_tick(now_ms: f64) -> i32 {
    let now_ns = if now_ms.is_finite() && now_ms > 0.0 {
        (now_ms * 1e6) as u64
    } else {
        0
    };
    with_host(|host| Ok(host.step_async_at(now_ns)? as i32))
}

#[unsafe(no_mangle)]
pub extern "C" fn app_next_wakeup_ms() -> i32 {
    HOST.with_borrow(|slot| {
        let Some(host) = slot.as_ref() else {
            return -1;
        };
        match host.next_wakeup_delay_ms() {
            Some(ms) => ms.min(i32::MAX as u64) as i32,
            None => -1,
        }
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn app_pointer(phase: i32, kind: i32, id: i32, x: f64, y: f64, ms: f64) -> i32 {
    with_host(|host| {
        pointer(host.driver_mut(), phase, kind, id, x, y, ms)?;
        Ok(1)
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn app_context(lost: i32) -> i32 {
    with_host(|host| {
        if lost != 0 {
            host.on_context_lost();
            Ok(0)
        } else {
            let _ = host.on_context_restored()?;
            Ok(1)
        }
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn app_destroy() -> i32 {
    HOST.with_borrow_mut(|slot| {
        if let Some(mut host) = slot.take() {
            host.destroy();
        }
    });
    0
}
