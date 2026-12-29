//! Repeatable CPU raster measurements on standard `HeadlessHost` + `HostDriver`,
//! without window presentation or network.
//! cargo run --release --features fixtures --example perf
use lim_host::{
    Brightness, GpuImportContext, HeadlessHost, HostDriver, PlatformSettings, ViewMetrics,
};
use lim_input::{PointerData, PointerKind, PointerPhase, PointerSignal, ScrollUnit};
use lim_ui_core::{ViewportId, skia_safe::ColorType};
use miaobili_lim::{LaunchOptions, MiaoBiliHostApp, model::Route, platform::HeadlessPlatform};
use std::{
    sync::{Arc, Condvar, Mutex},
    thread,
    time::{Duration, Instant},
};

fn measure(name: &str, n: usize, mut action: impl FnMut(usize)) {
    let mut samples = Vec::with_capacity(n);
    for i in 0..n {
        let t = Instant::now();
        action(i);
        samples.push(t.elapsed().as_secs_f64() * 1000.);
    }
    samples.sort_by(f64::total_cmp);
    println!(
        "{name:18} n={n:<4} p50={:.3} p95={:.3} p99={:.3} max={:.3} ms",
        samples[n / 2],
        samples[n * 95 / 100],
        samples[n * 99 / 100],
        samples[n - 1]
    );
}

fn draw_once(
    driver: &mut HostDriver<MiaoBiliHostApp>,
    host: &mut HeadlessHost,
    now_ns: u64,
) {
    driver.step_frame_at(now_ns).unwrap();
    let mut gpu = GpuImportContext::raster(host.pump().gpu_generation());
    driver.run_gpu_import(&mut gpu).unwrap();
    let bg = driver.background();
    host.draw_frame(driver.engine_mut(), bg).unwrap();
}

fn settle(
    driver: &mut HostDriver<MiaoBiliHostApp>,
    host: &mut HeadlessHost,
    wake: &Arc<(Mutex<bool>, Condvar)>,
    origin: Instant,
) {
    let until = Instant::now() + Duration::from_secs(8);
    while Instant::now() < until {
        let now_ns = origin.elapsed().as_nanos().min(u64::MAX as u128) as u64;
        let mut hint = driver.schedule_hint();
        if hint.has_due_async_work(now_ns) {
            let _ = driver.step_async_at(now_ns).unwrap();
            hint = driver.schedule_hint();
        }
        if hint.continuous_redraw || hint.has_ready_work {
            draw_once(driver, host, now_ns);
            continue;
        }
        if driver.app().is_settled()
            && !hint.continuous_redraw
            && !hint.has_ready_work
            && !hint.has_due_async_work(now_ns)
        {
            return;
        }
        let (lock, cvar) = &**wake;
        if let Ok(mut woken) = lock.lock() {
            if !*woken {
                let (mut guard, _) = cvar
                    .wait_timeout(woken, Duration::from_millis(8))
                    .unwrap_or_else(|e| e.into_inner());
                *guard = false;
            } else {
                *woken = false;
            }
        }
    }
    panic!("App did not settle")
}

fn run(w: u32, h: u32, dpr: f32, coarse: bool) {
    let dir = std::env::temp_dir().join(format!("miaobili-perf-{}-{w}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let vp = ViewportId(0);
    let metrics = ViewMetrics::new([w, h], dpr);
    let start = Instant::now();
    let opts = LaunchOptions {
        data_dir: dir.clone(),
        fixture: true,
        coarse,
        reduced_motion: false,
        force_dark: false,
        initial_route: None,
        import_mbx: None,
        raster_color_type: Some(ColorType::RGBA8888),
        renderer_is_gpu: false,
        avif_decoder: None,
        build_info: Default::default(),
    };
    let platform = Box::new(HeadlessPlatform::new(&dir));
    let mut host = HeadlessHost::new(vp, metrics, 2).unwrap();
    let mut driver = HostDriver::new(vp, MiaoBiliHostApp::new(opts, platform));
    let wake = Arc::new((Mutex::new(false), Condvar::new()));
    let wake_cb = Arc::clone(&wake);
    driver
        .attach_view_with_wakeup(
            host.view_token(),
            metrics,
            &PlatformSettings::default(),
            Some(Arc::new(move || {
                let (lock, cvar) = &*wake_cb;
                if let Ok(mut woken) = lock.lock() {
                    *woken = true;
                    cvar.notify_one();
                }
            })),
        )
        .unwrap();
    let host_elapsed = start.elapsed();
    draw_once(&mut driver, &mut host, 0);
    let initial = start.elapsed();
    settle(&mut driver, &mut host, &wake, start);
    println!(
        "{w}x{h} dpr {dpr} host+runtime={:.2} first frame={:.2} home settled={:.2} ms",
        host_elapsed.as_secs_f64() * 1000.,
        initial.as_secs_f64() * 1000.,
        start.elapsed().as_secs_f64() * 1000.
    );
    measure("idle tick", 200, |_| {
        let now_ns = start.elapsed().as_nanos().min(u64::MAX as u128) as u64;
        std::hint::black_box(driver.step_async_at(now_ns).unwrap());
    });
    measure("home replay", 80, |_| {
        host.pump_mut().on_surface_reset();
        let now_ns = start.elapsed().as_nanos().min(u64::MAX as u128) as u64;
        draw_once(&mut driver, &mut host, now_ns);
    });
    {
        let (engine, host_app) = driver.engine_and_app_mut();
        host_app
            .app_mut()
            .unwrap()
            .navigate(engine, Route::root("settings"), false);
    }
    settle(&mut driver, &mut host, &wake, start);
    let hover_pos = [200.0 * f64::from(dpr), 310.0 * f64::from(dpr)];
    measure("settings scroll", 120, |i| {
        let now_ns = start.elapsed().as_nanos().min(u64::MAX as u128) as u64;
        let mut datum = PointerData::new(
            now_ns,
            1,
            0,
            PointerKind::Mouse,
            PointerPhase::Hover,
            hover_pos,
            0,
        );
        datum.signal = PointerSignal::Scroll {
            delta: [0.0, if i % 40 < 20 { 28.0 } else { -28.0 }],
            unit: ScrollUnit::LogicalPixel,
        };
        driver.push_pointer_data(datum).unwrap();
        draw_once(&mut driver, &mut host, now_ns);
    });
    measure("theme rebuild", 20, |i| {
        driver
            .on_platform_settings_changed(PlatformSettings {
                brightness: Some(if i % 2 == 0 {
                    Brightness::Dark
                } else {
                    Brightness::Light
                }),
                ..Default::default()
            })
            .unwrap();
        let now_ns = start.elapsed().as_nanos().min(u64::MAX as u128) as u64;
        draw_once(&mut driver, &mut host, now_ns);
    });
    {
        let (engine, host_app) = driver.engine_and_app_mut();
        host_app
            .app_mut()
            .unwrap()
            .navigate(engine, Route::root("search"), false);
    }
    let mut n = 0;
    let t = Instant::now();
    while t.elapsed() < Duration::from_millis(160) {
        let now_ns = start.elapsed().as_nanos().min(u64::MAX as u128) as u64;
        let hint = driver.schedule_hint();
        if hint.continuous_redraw || hint.has_ready_work {
            draw_once(&mut driver, &mut host, now_ns);
            n += 1;
        }
        thread::sleep(Duration::from_millis(1));
    }
    println!(
        "settings to search, {n} frames requested and drawn in {:.2} ms",
        t.elapsed().as_secs_f64() * 1000.
    );
    driver.on_close_requested();
    drop(driver);
    let _ = std::fs::remove_dir_all(dir);
}

fn main() {
    run(1280, 800, 1., false);
    run(2560, 1600, 2.25, true);
    run(390, 844, 1., true);
}
