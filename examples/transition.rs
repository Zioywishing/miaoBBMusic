//! Headless, fixed-input click-to-video timing on standard `HeadlessHost` + `HostDriver`.
//! The first CLI argument must be a synthetic fixture MP4, the second its cover.
use lim_host::{GpuImportContext, HeadlessHost, HostDriver, PlatformSettings, ViewMetrics};
use lim_input::{PointerData, PointerKind, PointerPhase, pointer_buttons};
use lim_ui_core::{ViewportId, skia_safe::ColorType};
use miaobili_lim::{
    LaunchOptions, MiaoBiliHostApp,
    platform::{HeadlessPlatform, PlatformEvent},
};
use std::{
    fs,
    path::Path,
    thread,
    time::{Duration, Instant},
};

fn draw_once(driver: &mut HostDriver<MiaoBiliHostApp>, host: &mut HeadlessHost, now_ns: u64) {
    driver.step_frame_at(now_ns).unwrap();
    let mut gpu = GpuImportContext::raster(host.pump().gpu_generation());
    driver.run_gpu_import(&mut gpu).unwrap();
    let bg = driver.background();
    host.draw_frame(driver.engine_mut(), bg).unwrap();
}

fn main() {
    let args = std::env::args().collect::<Vec<_>>();
    assert!(
        args.len() == 3 || (args.len() == 4 && args[3] == "--first-cover"),
        "transition <fixture.mp4> <fixture-cover.jpg> [--first-cover]"
    );
    for (width, height, density) in [(1280u32, 800u32, 1f32), (2560, 1600, 2.25), (780, 1688, 2.)] {
        let data = tempfile::tempdir().unwrap();
        for (f, label) in [
            (&args[1], "fixture-media.mp4"),
            (&args[2], "fixture-cover.jpg"),
        ] {
            fs::copy(Path::new(f), data.path().join(label)).unwrap();
        }
        let vp = ViewportId(0);
        let metrics = ViewMetrics::new([width, height], density);
        let opts = LaunchOptions {
            data_dir: data.path().to_owned(),
            fixture: true,
            coarse: density > 1.,
            reduced_motion: false,
            force_dark: false,
            initial_route: None,
            import_mbx: None,
            raster_color_type: Some(ColorType::RGBA8888),
            renderer_is_gpu: false,
            avif_decoder: None,
            build_info: Default::default(),
        };
        let platform = Box::new(HeadlessPlatform::new(data.path()));
        let mut host = HeadlessHost::new(vp, metrics, 2).unwrap();
        let mut driver = HostDriver::new(vp, MiaoBiliHostApp::new(opts, platform));
        driver
            .attach_view(host.view_token(), metrics, &PlatformSettings::default())
            .unwrap();

        let origin = Instant::now();
        let now_ns = || origin.elapsed().as_nanos().min(u64::MAX as u128) as u64;
        draw_once(&mut driver, &mut host, 0);

        for repeat in 0..3 {
            let until = Instant::now() + Duration::from_secs(7);
            while Instant::now() < until {
                let ns = now_ns();
                let mut hint = driver.schedule_hint();
                if hint.has_due_async_work(ns) {
                    let _ = driver.step_async_at(ns).unwrap();
                    hint = driver.schedule_hint();
                }
                if hint.continuous_redraw || hint.has_ready_work {
                    draw_once(&mut driver, &mut host, ns);
                }
                if driver.app().is_settled() {
                    break;
                }
                thread::sleep(Duration::from_millis(4));
            }
            assert!(driver.app().is_settled());
            // Keep the historical coordinate run independently reproducible.
            // The side rail in beta moved the first card on wide displays.
            let pos = if args.len() == 4 {
                let (engine, host_app) = driver.engine_and_app_mut();
                let (x, y) = host_app.app_mut().unwrap().fixture_video_center(engine);
                println!("cover {width}x{height} x={x} y={y}");
                [x, y]
            } else {
                [94.0 * f64::from(density), 106.0 * f64::from(density)]
            };
            let start = Instant::now();
            let elapsed = || start.elapsed().as_secs_f64() * 1000.;
            driver
                .push_pointer_data(PointerData::new(
                    now_ns(),
                    1,
                    0,
                    PointerKind::Mouse,
                    PointerPhase::Down,
                    pos,
                    pointer_buttons::PRIMARY,
                ))
                .unwrap();
            driver
                .push_pointer_data(PointerData::new(
                    now_ns(),
                    1,
                    0,
                    PointerKind::Mouse,
                    PointerPhase::Up,
                    pos,
                    0,
                ))
                .unwrap();
            let event = elapsed();
            let mut done = Vec::new();
            let mut draw_ms = Vec::new();
            let mut video = None;
            let mut next = 0.;
            while elapsed() < 850. {
                if elapsed() < next {
                    thread::sleep(Duration::from_secs_f64((next - elapsed()).max(0.) / 1000.));
                }
                let begin = elapsed();
                let ns = now_ns();
                let mut hint = driver.schedule_hint();
                let mut draw = hint.continuous_redraw || hint.has_ready_work;
                if hint.has_due_async_work(ns) {
                    draw |= driver.step_async_at(ns).unwrap();
                    hint = driver.schedule_hint();
                    draw |= hint.continuous_redraw || hint.has_ready_work;
                }
                if draw {
                    draw_once(&mut driver, &mut host, ns);
                    let end = elapsed();
                    if end <= 320. {
                        done.push(end);
                    }
                    if begin <= 320. {
                        draw_ms.push(end - begin);
                    }
                    if driver.app().video_rect().is_some() {
                        video.get_or_insert(end);
                    }
                }
                // A late paint misses the following frame deadline.
                next = (elapsed() * 0.06).ceil() / 0.06;
            }
            let mut deltas = done.windows(2).map(|p| p[1] - p[0]).collect::<Vec<_>>();
            deltas.sort_by(f64::total_cmp);
            draw_ms.sort_by(f64::total_cmp);
            println!(
                "{width}x{height} trial={} event_ms={event:.2} stage_ms={video:.2?} completed_320ms={} draw_p50_ms={:.2} draw_p95_ms={:.2} max_gap_ms={:.2} completions_ms={done:.1?}",
                repeat + 1,
                done.len(),
                draw_ms[draw_ms.len() / 2],
                draw_ms[draw_ms.len() * 95 / 100],
                deltas.last().unwrap_or(&0.)
            );
            assert!(video.is_some());
            driver
                .on_platform_settings_changed(PlatformSettings {
                    reduced_motion: Some(true),
                    ..Default::default()
                })
                .unwrap();
            assert!(driver.push_back_requested().unwrap().handled);
            {
                let (engine, host_app) = driver.engine_and_app_mut();
                // Use the host media stop key without drawing an extra mini-player frame.
                if host_app.playing() {
                    assert!(host_app.push_platform_event(
                        engine,
                        PlatformEvent::MediaSessionAction {
                            command: "stop".into(),
                            position_ms: 0
                        },
                    ));
                }
                assert!(
                    !host_app.playing(),
                    "media session still active after back and stop"
                );
            }
            draw_once(&mut driver, &mut host, now_ns());
            driver
                .on_platform_settings_changed(PlatformSettings {
                    reduced_motion: Some(false),
                    ..Default::default()
                })
                .unwrap();
        }
        driver.on_close_requested();
    }
}
