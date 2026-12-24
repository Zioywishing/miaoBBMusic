use lim_host::{PlatformSettings, ViewMetrics, web::WebAppDriver};
use lim_ui_core::ViewportId;
use starter::{App, pointer};
use std::cell::RefCell;

thread_local! {
 static HOST:RefCell<Option<WebAppDriver<App>>>=const { RefCell::new(None) };
}
fn with_host<T>(f: impl FnOnce(&mut WebAppDriver<App>) -> T) -> T {
    HOST.with_borrow_mut(|slot| f(slot.as_mut().expect("WebGL host not initialized")))
}
#[unsafe(no_mangle)]
pub extern "C" fn app_resize(w: u32, h: u32, dpr: f32, reduced: i32) {
    let m = ViewMetrics::new([w, h], dpr);
    let settings = PlatformSettings {
        reduced_motion: Some(reduced != 0),
        ..Default::default()
    };
    HOST.with_borrow_mut(|slot| match slot {
        None => {
            *slot = Some(
                WebAppDriver::new("#canvas", ViewportId(0), m, &settings, App::default())
                    .expect("WebGL initialization"),
            )
        }
        Some(host) => {
            host.resize(m).expect("WebGL resize");
            host.driver_mut()
                .on_platform_settings_changed(settings)
                .expect("WebGL settings");
        }
    })
}
#[unsafe(no_mangle)]
pub extern "C" fn app_frame(dt: f32) -> i32 {
    with_host(|host| {
        host.draw_frame(dt).expect("WebGL draw");
        host.driver().wants_continuous_redraw() as i32
    })
}
#[unsafe(no_mangle)]
pub extern "C" fn app_pointer(phase: i32, kind: i32, id: i32, x: f64, y: f64, ms: f64) {
    with_host(|host| {
        pointer(host.driver_mut(), phase, kind, id, x, y, ms).expect("pointer dispatch")
    })
}
#[unsafe(no_mangle)]
pub extern "C" fn app_context(lost: i32) {
    with_host(|host| {
        if lost != 0 {
            host.on_context_lost()
        } else {
            host.on_context_restored().expect("WebGL restore");
        }
    })
}
#[unsafe(no_mangle)]
pub extern "C" fn app_destroy() {
    HOST.with_borrow_mut(|slot| {
        if let Some(mut host) = slot.take() {
            host.destroy()
        }
    })
}
