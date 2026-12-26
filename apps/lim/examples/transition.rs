//! Headless, fixed-input click-to-video timing. Rendering is synchronous here.
//! The first CLI argument must be a synthetic fixture MP4, the second its cover.
use miaobili_lim::app::App;
use skia_safe::{self as sk, surfaces};
use std::{
    fs,
    path::Path,
    thread,
    time::{Duration, Instant},
};
fn main() {
    let args = std::env::args().collect::<Vec<_>>();
    assert!(
        args.len() == 3,
        "transition <fixture.mp4> <fixture-cover.jpg>"
    );
    for (width, height, density) in [(1280, 800, 1f32), (2560, 1600, 2.25), (780, 1688, 2.)] {
        let data = tempfile::tempdir().unwrap();
        for (f, label) in [
            (&args[1], "fixture-media.mp4"),
            (&args[2], "fixture-cover.jpg"),
        ] {
            fs::copy(Path::new(f), data.path().join(label)).unwrap();
        }
        let mut app = App::new(data.path().to_owned(), true).unwrap();
        app.set_coarse(density > 1.);
        app.resize(width as f32 / density, height as f32 / density, density);
        let info = sk::ImageInfo::new_n32_premul((width, height), None);
        let mut raster =
            surfaces::raster(&info, None, Some(&miaobili_lim::surface_props())).unwrap();
        let canvas = raster.canvas();
        for repeat in 0..3 {
            let until = Instant::now() + Duration::from_secs(7);
            while Instant::now() < until {
                if app.tick() {
                    app.draw(canvas).unwrap()
                }
                if app.settled() {
                    break;
                }
                thread::sleep(Duration::from_millis(4));
            }
            assert!(app.settled());
            let start = Instant::now();
            let elapsed = || start.elapsed().as_secs_f64() * 1000.;
            app.pointer_down(94., 106.);
            app.pointer_up(94., 106.);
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
                if app.tick() {
                    app.draw(canvas).unwrap();
                    let end = elapsed();
                    if end <= 320. {
                        done.push(end);
                    }
                    if begin <= 320. {
                        draw_ms.push(end - begin);
                    }
                    if app.video_rect().is_some() {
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
            app.set_reduced_motion(true);
            assert!(app.key(miaobili_lim::app::Key::Back));
            app.dispatch(miaobili_lim::model::Action::Run(
                "player.close",
                serde_json::Value::Null,
            ));
            app.draw(canvas).unwrap();
            app.set_reduced_motion(false);
        }
    }
}
