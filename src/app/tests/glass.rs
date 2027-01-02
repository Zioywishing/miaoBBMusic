use super::*;
use lim_liquid_glass_rquickjs::LiquidGlassAdapterStore;
use lim_rquickjs::{EngineHandle, LimJsRuntime};
use std::{cell::RefCell, rc::Rc, sync::OnceLock};

fn fixture(dpr: f32, args: &str, background: sk::Color) -> Vec<u8> {
    static SOURCE: OnceLock<String> = OnceLock::new();
    let source = SOURCE.get_or_init(|| {
        let out = std::process::Command::new("bun")
            .args([
                "build",
                "app/layouts/glass.fixture.ts",
                "--format=iife",
                "--target=browser",
                "--minify",
            ])
            .output()
            .unwrap();
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        String::from_utf8(out.stdout).unwrap()
    });
    let engine = EngineHandle::new(UiEngine::new());
    let rt = LimJsRuntime::new(engine.clone()).unwrap();
    let store = Rc::new(RefCell::new(LiquidGlassAdapterStore::new()));
    rt.with_ctx(|ctx| lim_liquid_glass_rquickjs::install(&ctx, engine.clone(), store))
        .unwrap();
    let motion = Rc::new(RefCell::new(lim_motion_rquickjs::MotionAdapterStore::new()));
    rt.with_ctx(|ctx| lim_motion_rquickjs::install(&ctx, engine.clone(), motion.clone()))
        .unwrap();
    rt.eval::<()>(source).unwrap();
    rt.eval::<()>(&format!("mountGlass({dpr},{args})")).unwrap();
    let mut host =
        HeadlessHost::new(VP, ViewMetrics::new([(128. * dpr) as u32; 2], dpr), 2).unwrap();
    engine
        .with_engine(|e| {
            motion.borrow_mut().sync_mappings(e).unwrap();
            host.draw_frame(e, background.into()).unwrap();
            Ok(())
        })
        .unwrap();
    host.read_presented_rgba().unwrap()
}

fn pixel(image: &[u8], dpr: f32, x: f32, y: f32) -> [u8; 4] {
    let idx = 4 * ((128. * dpr) as usize * (y * dpr).floor() as usize + (x * dpr).floor() as usize);
    image[idx..idx + 4].try_into().unwrap()
}

#[derive(Default)]
struct Diff {
    max: [u8; 4],
    pixels: usize,
    changed: usize,
}
impl Diff {
    fn add(&mut self, a: &[u8], b: &[u8]) {
        self.pixels += 1;
        self.changed += usize::from(a != b);
        for k in 0..4 {
            self.max[k] = self.max[k].max(a[k].abs_diff(b[k]));
        }
    }
    fn check(&self, case: &str, dpr: f32) {
        eprintln!(
            "RGBA {case} @{dpr} pixels={} changed={} max={:?}",
            self.pixels, self.changed, self.max
        );
        assert!(self.pixels > 0);
        assert_eq!(self.max, [0; 4], "{case} @{dpr}");
    }
}

fn distances(dpr: f32, circle: bool) -> impl Iterator<Item = f32> {
    let stride = (128. * dpr) as usize;
    (0..stride * stride).map(move |i| {
        let dx = ((i % stride) as f32 + 0.5 - 64. * dpr).abs();
        let dy = ((i / stride) as f32 + 0.5 - 64. * dpr).abs();
        if circle {
            dx.hypot(dy) - 32. * dpr
        } else {
            (dx - 20. * dpr).max(0.).hypot(dy) - 20. * dpr
        }
    })
}

#[test]
fn clipped_rims_and_group_opacity() {
    for dpr in [1., 2.25, 3.] {
        let mut outside = Diff::default();
        let control = fixture(
            dpr,
            "'dynamic',1,false,false,false,'liquid',false,true",
            sk::Color::TRANSPARENT,
        );
        for variant in ["circle", "static", "dynamic"] {
            let mut full = None;
            let circle = variant == "circle";
            for &opacity in if circle {
                &[1., 0.5, 0.][..]
            } else {
                &[1.][..]
            } {
                let pixels = fixture(
                    dpr,
                    &format!("'{variant}',{opacity},false,false,false,'liquid',false"),
                    sk::Color::TRANSPARENT,
                );
                for ((d, rgba), bare) in distances(dpr, circle)
                    .zip(pixels.chunks_exact(4))
                    .zip(control.chunks_exact(4))
                {
                    // Skia analytic arc AA can cover a sub-pixel fringe even on a bare
                    // backdrop. Compare that fringe to the identical glass without a stroke.
                    if d >= 1. || opacity == 0. || (circle && d >= std::f32::consts::FRAC_1_SQRT_2)
                    {
                        outside.add(rgba, &[0; 4]);
                    } else if d >= std::f32::consts::FRAC_1_SQRT_2 {
                        outside.add(rgba, bare);
                    }
                }
                let radius = if circle { 32. } else { 20. };
                let center = pixel(&pixels, dpr, 64., 64.);
                let rim = pixel(&pixels, dpr, 64., 64. - radius + 0.5);
                let outer = pixel(&pixels, dpr, 64., 64. - radius - 0.5 / dpr);
                eprintln!(
                    "RGBA {variant} @{dpr} opacity={opacity} center={center:?} rim={rim:?} outside={outer:?}"
                );
                assert_eq!(outer, [0; 4]);
                if opacity == 1. {
                    assert!(rim[0] > center[0].saturating_add(60));
                    full = Some([center, rim]);
                } else {
                    for (a, b) in [center, rim]
                        .into_iter()
                        .flatten()
                        .zip(full.unwrap().into_iter().flatten())
                    {
                        assert!(a.abs_diff((b as f32 * opacity).round() as u8) <= 1);
                    }
                }
            }
        }
        outside.check("rim exterior", dpr);
    }
}

#[test]
fn elevation_respects_theme_and_preserves_sampling_and_content() {
    for dpr in [1., 2.25, 3.] {
        let mut clean = Diff::default();
        for variant in ["circle", "static", "dynamic"] {
            let mut shadow_samples = [[0; 4]; 2];
            for light in [false, true] {
                let shot = |shadow, dark| {
                    fixture(
                        dpr,
                        &format!("'{variant}',1,{shadow},{dark},{light},'liquid',true"),
                        sk::Color::from_rgb(177, 195, 220),
                    )
                };
                let base = shot(false, false);
                for dark in [false, true] {
                    let with = shot(true, dark);
                    for ((d, a), b) in distances(dpr, variant == "circle")
                        .zip(base.chunks_exact(4))
                        .zip(with.chunks_exact(4))
                    {
                        if d <= 0. || a == [0, 255, 0, 255] {
                            clean.add(a, b);
                        }
                    }
                    let bottom = if variant == "circle" { 96. } else { 84. };
                    assert_eq!(pixel(&with, dpr, 64., bottom + 3.), [0, 255, 0, 255]);
                    let px = pixel(&with, dpr, 70., bottom + 3.);
                    if light {
                        assert_eq!(
                            shadow_samples[dark as usize], px,
                            "material polarity must not affect elevation"
                        )
                    }
                    shadow_samples[dark as usize] = px;
                }
            }
            eprintln!("RGBA shadow {variant} @{dpr} light/dark {shadow_samples:?}");
            assert!(shadow_samples[0][0] < 177 && shadow_samples[0][0] > 152);
            assert!(shadow_samples[1][0] + 15 < shadow_samples[0][0]);
        }
        clean.check("backdrop + children", dpr);
    }
}

#[test]
fn lens_directional_highlights_follow_one_lift() {
    let dpr = 8.;
    let mut diff = Diff::default();
    for lift in [0_f32, 0.5, 1.] {
        // Halfway between the two middle 56 dp buttons on a 236 dp track.
        let rx = 24. * (1.15 + 0.1 * lift);
        let ry = 24. * (0.96 + 0.1 * lift);
        let ax = rx * 0.48;
        let ay = ry * 0.87;
        for edge in [true, false] {
            let variant = if edge { "edge" } else { "shine" };
            let pixels = fixture(dpr, &format!("'{variant}',{lift}"), sk::Color::TRANSPARENT);
            let alpha = if edge {
                [255., 110., 54., 224.]
            } else {
                [100., 8., 0., 32.]
            };
            let projection = |x: f32, y: f32| {
                (0.5 + 0.5 * (x * ax + y * ay) / (ax * ax + ay * ay)).clamp(0., 1.)
            };
            let expected = |t: f32| {
                let i = if t < 0.32 {
                    0
                } else if t < 0.72 {
                    1
                } else {
                    2
                };
                let knots = [0., 0.32, 0.72, 1.];
                let value = alpha[i]
                    + (alpha[i + 1] - alpha[i]) * (t - knots[i]) / (knots[i + 1] - knots[i]);
                if !edge {
                    value * lift
                } else if lift == 0. {
                    70.
                } else {
                    (70. + 172. * lift).floor() * value / 255.
                }
            };
            if edge {
                assert_eq!(pixel(&pixels, dpr, 64., 64.), [0; 4]);
                let axes = [
                    (1_f32, 0_f32, rx),
                    (-1., 0., rx),
                    (0., 1., ry),
                    (0., -1., ry),
                ];
                for (dx, dy, radius) in axes {
                    let mut width = 0;
                    for j in 0..(32. * dpr) as i32 {
                        let r = (j as f32 + 0.5) / dpr;
                        let x = dx * r + dy.abs() * 0.5 / dpr;
                        let y = dy * r + dx.abs() * 0.5 / dpr;
                        let a = pixel(&pixels, dpr, 64. + x, 64. + y)[3] as f32;
                        if a > expected(projection(x, y)) * 0.5 {
                            width += 1;
                            assert!((radius - r - 0.5).abs() <= 0.5 + 0.5 / dpr);
                        }
                    }
                    assert_eq!(width, dpr as i32, "lift={lift} direction=({dx},{dy})");
                }
            }
            // Sample both slopes at the actual device centers, inside the fully
            // covered band. The two sides of the ellipse must agree at equal t.
            for stop in [0., 0.1, 0.31, 0.32, 0.33, 0.71, 0.72, 0.73, 0.9, 1.] {
                let center = |v: f32| ((v * dpr).floor() + 0.5) / dpr;
                if stop > 0. && stop < 1. {
                    let x = center(ax * (2. * stop - 1.));
                    let y = center(ay * (2. * stop - 1.));
                    let a = if edge { 0. } else { expected(projection(x, y)) };
                    diff.add(
                        &pixel(&pixels, dpr, 64. + x, 64. + y),
                        &[a.round() as u8; 4],
                    );
                }
                let mut nearest = [(f32::INFINITY, 0., 0.); 2];
                for j in 0..4096 {
                    let angle = std::f32::consts::TAU * j as f32 / 4096.;
                    let x = center((rx - 0.5) * angle.cos());
                    let y = center((ry - 0.5) * angle.sin());
                    let error = (projection(x, y) - stop).abs();
                    let best = &mut nearest[usize::from(x * ay > y * ax)];
                    if error < best.0 {
                        *best = (error, x, y);
                    }
                }
                for (error, x, y) in nearest {
                    assert!(error < 0.012, "unreachable stop {stop}");
                    let a = expected(projection(x, y));
                    diff.add(
                        &pixel(&pixels, dpr, 64. + x, 64. + y),
                        &[a.round() as u8; 4],
                    );
                }
            }
        }
    }
    eprintln!(
        "RGBA lens stops samples={} changed={} max={:?}",
        diff.pixels, diff.changed, diff.max
    );
    assert!(diff.max.iter().all(|v| *v <= 1), "8-bit shader rounding");
}

#[test]
fn navigation_places_the_single_lens_between_actual_buttons() {
    for (w, h) in [(390., 844.), (1138., 711.)] {
        let mut b = Bench::new();
        b.resize(w, h, 2.25);
        b.app.set_reduced_motion(true);
        b.app.set_coarse(true);
        w6_set_glass_mode(&mut b, "liquid");
        b.settled();
        let dock = b.dock();
        let a = dock.button(0).center();
        let mid = sk::Point::new(
            (dock.button(1).center_x() + dock.button(2).center_x()) / 2.,
            (dock.button(1).center_y() + dock.button(2).center_y()) / 2.,
        );
        b.app.pointer_down(&mut b.engine, a.x, a.y);
        b.draw();
        let before = b.host.read_presented_rgba().unwrap();
        b.app.pointer_move(&mut b.engine, mid.x, mid.y);
        b.draw();
        let after = b.host.read_presented_rgba().unwrap();
        let candidates = w6_collect_tree_with_parents(&b.engine, b.app.scene.root)
            .0
            .into_iter()
            .filter(|&n| {
                b.engine
                    .layout(n)
                    .is_ok_and(|l| l.size.width == 48. && l.size.height == 48.)
                    && b.engine.visual(n).is_ok_and(|v| {
                        matches!(v.transform, lim_ui_core::Prop::Slot(_))
                            && v.content.len() == 3
                            && v.content
                                .iter()
                                .all(|op| matches!(op, lim_ui_core::DrawOp::Shape { .. }))
                    })
            })
            .collect::<Vec<_>>();
        assert_eq!(candidates.len(), 1);
        let rect = b.app.scene.bounds(&mut b.engine, candidates[0]).unwrap();
        assert!(
            (rect.center_x() - mid.x).abs() < 0.001 && (rect.center_y() - mid.y).abs() < 0.001,
            "lens {rect:?} expected {mid:?}"
        );
        let diff = w7_diff_rgba_region(
            &before,
            &after,
            (w * 2.25).round() as usize,
            (h * 2.25).round() as usize,
            [mid.x - 6., mid.y - 6., 12., 12.],
            2.25,
        );
        eprintln!(
            "RGBA nav w={w} center={mid:?} changed>12={} max={}",
            diff.changed_pixels_gt12, diff.max_channel_diff
        );
        assert!(diff.changed_pixels_gt12 > 20);
        assert!(b.app.scene.script.motion_store().borrow().mapping_count() > 0);
        b.app.teardown(&mut b.engine);
        assert_eq!(
            b.app.scene.script.motion_store().borrow().mapping_count(),
            0
        );
    }
}

fn rgba(image: &sk::Image) -> Vec<u8> {
    let info = sk::ImageInfo::new(
        (image.width(), image.height()),
        sk::ColorType::RGBA8888,
        sk::AlphaType::Premul,
        None,
    );
    let mut bytes = vec![0; info.min_row_bytes() * image.height() as usize];
    assert!(image.read_pixels(
        &info,
        &mut bytes,
        info.min_row_bytes(),
        (0, 0),
        sk::image::CachingHint::Disallow
    ));
    bytes
}

#[test]
fn search_snapshot_excludes_the_whole_header_shadow() {
    let mut b = Bench::new();
    let (w, h, dpr) = (390., 844., 2.);
    b.resize(w, h, dpr);
    b.app.set_coarse(true);
    b.app.set_reduced_motion(true);
    b.app.settings["themeMode"] = json!("dark");
    w6_set_glass_mode(&mut b, "liquid");
    b.settled();
    b.app.navigate(&mut b.engine, Route::root("search"), false);
    b.settled();
    let bar = b.app.scene.search_rect.unwrap();
    let slot = b.app.scene.script.search_header_hide_slot().unwrap();
    let original = *b.engine.get_slot(slot).unwrap();
    assert_eq!(original, sk::Matrix::new_identity());
    let pw = (w * dpr) as i32;
    let ph = (h * dpr) as i32;
    let bg = sk::Color::TRANSPARENT;
    let actual = rgba(
        &b.app
            .scene
            .capture_page_image_offscreen(&mut b.engine, w, h, dpr, bg, true)
            .unwrap()
            .unwrap(),
    );
    assert_eq!(
        *b.engine.get_slot(slot).unwrap(),
        original,
        "capture restored header"
    );
    let backdrop = b.app.scene.script.page_backdrop_hide_slot().unwrap();
    for hide in [backdrop, b.app.scene.backdrop_capture_hide] {
        b.engine
            .set_slot(hide, crate::scene::hidden_shift())
            .unwrap();
    }
    let mut capture = |hide: bool| {
        b.engine
            .set_slot(
                slot,
                if hide {
                    crate::scene::hidden_shift()
                } else {
                    original
                },
            )
            .unwrap();
        let mut s = sk::surfaces::raster_n32_premul((pw, ph)).unwrap();
        b.app
            .scene
            .capture_page_offscreen(&mut b.engine, s.canvas(), bg)
            .unwrap();
        rgba(&s.image_snapshot())
    };
    let shown = capture(false);
    let clean = capture(true);
    let mut control = Diff::default();
    let mut body = Diff::default();
    for y in ((bar.bottom + 1.) * dpr) as usize..((bar.bottom + 32.) * dpr) as usize {
        for x in 0..pw as usize {
            let j = 4 * (y * pw as usize + x);
            control.add(&shown[j..j + 4], &clean[j..j + 4]);
            body.add(&actual[j..j + 4], &clean[j..j + 4]);
        }
    }
    eprintln!(
        "RGBA search shadow positive control changed={} max={:?}",
        control.changed, control.max
    );
    assert!(control.changed > 100);
    body.check("clean search strip", dpr);
    b.app.teardown(&mut b.engine);
}
