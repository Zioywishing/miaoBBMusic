#[cfg(all(target_os = "macos", feature = "macos-metal"))]
fn main() -> Result<(), lim_host::HostError> {
    lim_host::macos::run_macos_app(
        lim_host::WindowConfig {
            title: "LIM".into(),
            logical_size: [860, 620],
            resizable: true,
            transparent: false,
            viewport: lim_ui_core::ViewportId(0),
            target_fps: 120.,
        },
        starter::App::default(),
    )
}

#[cfg(not(any(
    target_os = "emscripten",
    all(target_os = "macos", feature = "macos-metal")
)))]
fn main() -> Result<(), Box<dyn std::error::Error>> {
    use lim_host::{HeadlessHost, HostDriver, PlatformSettings, ViewMetrics};
    let vp = lim_ui_core::ViewportId(0);
    let metrics = ViewMetrics::new([400, 600], 1.);
    let mut host = HeadlessHost::new(vp, metrics, 2)?;
    let mut driver = HostDriver::new(vp, starter::App::default());
    driver.attach_view(host.view_token(), metrics, &PlatformSettings::default())?;
    driver.step_frame(1. / 60.)?;
    let bg = driver.background();
    host.draw_frame(driver.engine_mut(), bg)?;
    println!("LIM rendered 400 × 600");
    if let Some(file) = std::env::args_os().nth(1) {
        std::fs::write(file, host.read_presented_rgba()?)?;
    }
    driver.on_close_requested();
    Ok(())
}

#[cfg(target_os = "emscripten")]
mod web;
#[cfg(target_os = "emscripten")]
fn main() {}
