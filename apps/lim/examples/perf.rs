//! Repeatable CPU raster measurements, without window presentation or network.
//! cargo run --release --features fixtures --example perf
use miaobili_lim::{app::App, model::Route};
use skia_safe::{Canvas, surfaces};
use std::{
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
fn settle(app: &mut App, c: &Canvas) {
    let until = Instant::now() + Duration::from_secs(8);
    while Instant::now() < until {
        if app.tick() {
            app.draw(c).unwrap()
        }
        if app.settled() && !app.tick() {
            return;
        }
        thread::sleep(Duration::from_millis(8));
    }
    panic!("App did not settle")
}
fn run(w: i32, h: i32, dpr: f32, coarse: bool) {
    let dir = std::env::temp_dir().join(format!("miaobili-perf-{}-{w}", std::process::id()));
    std::fs::create_dir(&dir).unwrap();
    let mut surface = surfaces::raster_n32_premul((w, h)).unwrap();
    let canvas = surface.canvas();
    let start = Instant::now();
    let mut app = App::new(dir.clone(), true).unwrap();
    let host = start.elapsed();
    app.set_coarse(coarse);
    app.resize(w as f32 / dpr, h as f32 / dpr, dpr);
    app.tick();
    app.draw(canvas).unwrap();
    let initial = start.elapsed();
    settle(&mut app, canvas);
    println!(
        "{w}x{h} dpr {dpr} host+runtime={:.2} first frame={:.2} home settled={:.2} ms",
        host.as_secs_f64() * 1000.,
        initial.as_secs_f64() * 1000.,
        start.elapsed().as_secs_f64() * 1000.
    );
    measure("idle tick", 200, |_| {
        std::hint::black_box(app.tick());
    });
    measure("home replay", 80, |_| app.draw(canvas).unwrap());
    app.navigate(Route::root("settings"), false);
    settle(&mut app, canvas);
    app.pointer_move(200., 310.);
    measure("settings scroll", 120, |i| {
        app.wheel(if i % 40 < 20 { 28. } else { -28. });
        app.tick();
        app.draw(canvas).unwrap()
    });
    measure("theme rebuild", 20, |i| {
        app.set_dark(i % 2 == 0);
        app.tick();
        app.draw(canvas).unwrap()
    });
    app.navigate(Route::root("search"), false);
    let mut n = 0;
    let t = Instant::now();
    while t.elapsed() < Duration::from_millis(160) {
        if app.tick() {
            app.draw(canvas).unwrap();
            n += 1
        }
        thread::sleep(Duration::from_millis(1));
    }
    println!(
        "settings to search, {n} frames requested and drawn in {:.2} ms",
        t.elapsed().as_secs_f64() * 1000.
    );
    drop(app);
    std::fs::remove_dir_all(dir).unwrap();
}
fn main() {
    run(1280, 800, 1., false);
    run(2560, 1600, 2.25, true);
    run(390, 844, 1., true);
}
