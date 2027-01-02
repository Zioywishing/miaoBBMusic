use super::*;

/// All device pixels, including the transparent pixels of antialiased contours.
pub(super) fn exact(name: &str, left: &[u8], right: &[u8]) {
    assert_eq!(left.len(), right.len());
    assert!(!left.is_empty());
    assert_eq!(left.len() % 4, 0);
    let mut changed = 0;
    let mut max = [0u8; 4];
    let mut range = [usize::MAX, 0];
    for (index, (a, b)) in left.chunks_exact(4).zip(right.chunks_exact(4)).enumerate() {
        if a == b {
            continue;
        }
        changed += 1;
        if changed <= 3 {
            eprintln!("RGBA {name} index={index} left={a:?} right={b:?}");
        }
        range[0] = range[0].min(index);
        range[1] = index;
        for i in 0..4 {
            max[i] = max[i].max(a[i].abs_diff(b[i]));
        }
    }
    eprintln!(
        "RGBA {name} pixels={} changed={changed} max={max:?}",
        left.len() / 4
    );
    assert_eq!((changed, max), (0, [0; 4]), "{name} pixel range {range:?}");
}
fn begin(b: &mut Bench, name: &str, action: impl FnOnce(&mut Bench)) -> Instant {
    let before = b.host.read_presented_rgba().unwrap();
    let t = Instant::now().max(b.app.last_tick) + Duration::from_millis(8);
    let _f = crate::motion::Frame::at(t);
    b.app.last_leave = None;
    action(b);
    let start = w7_step_draw(b, t);
    exact(&format!("{name} start"), &before, &start);
    t
}
// Replay without committing another display frame. Removing the actual search
// layer must change the pill pixels, even on the final active sample.
fn replay(b: &mut Bench) -> Vec<u8> {
    let size = (
        (b.app.w * b.app.dpr).round() as i32,
        (b.app.h * b.app.dpr).round() as i32,
    );
    let mut surface = sk::surfaces::raster_n32_premul(size).unwrap();
    let bg = b.app.background_color();
    let frame = b.engine.prepare_frame(VP).unwrap();
    frame
        .replay_frame(
            surface.canvas(),
            lim_ui_core::ReplayRequest {
                repaint: lim_ui_core::RepaintRegion::Full,
                background: lim_ui_core::Background::Clear(bg),
            },
        )
        .unwrap();
    frame.abort_frame();
    let info = sk::ImageInfo::new(size, sk::ColorType::RGBA8888, sk::AlphaType::Premul, None);
    let mut pixels = vec![0; info.min_row_bytes() * size.1 as usize];
    assert!(surface.image_snapshot().read_pixels(
        &info,
        &mut pixels,
        info.min_row_bytes(),
        (0, 0),
        sk::image::CachingHint::Disallow
    ));
    pixels
}

fn returning_layer(b: &Bench) -> lim_ui_core::Slot<sk::Matrix> {
    use lim_ui_core::{DrawOp, Prop, Reactive};
    let slot = b.slot_view().search_overlay_hide;
    let nodes = w6_collect_tree_with_parents(&b.engine, b.app.scene.root).0;
    let overlay = nodes.iter().copied().find(|&id| matches!(b.engine.visual(id).unwrap().transform, Prop::Slot(used) if used == slot)).expect("returning overlay mounted");
    assert!(
        nodes.iter().any(|&id| {
            let v = b.engine.visual(id).unwrap();
            matches!(v.shape, Reactive::Dynamic { .. })
                && matches!(v.transform, Prop::Slot(_))
                && v.underlay
                    .iter()
                    .any(|op| matches!(op, DrawOp::Backdrop { .. }))
                && is_node_descendant(&b.engine, overlay, id)
        }),
        "returning pill must draw its actual backdrop"
    );
    slot
}

fn search_drawn(b: &mut Bench) {
    let slots = b.slot_view();
    let returning = b.app.screen.route.name != "search";
    let visual = *b.engine.get_slot(slots.search_visual).unwrap();
    assert_eq!(visual[2], 1.);
    assert_eq!(visual[3], if returning { 1. } else { 0. });
    let hide = if returning {
        assert!(b.app.leaving_search_overlay.is_some());
        returning_layer(b)
    } else {
        b.app.scene.script.search_header_hide_slot().unwrap()
    };
    let original = *b.engine.get_slot(hide).unwrap();
    assert_eq!(original, sk::Matrix::new_identity());
    let rect = *b.engine.get_slot(slots.search_rect).unwrap();
    let serial = b.engine.committed_frames(VP).unwrap();
    let shown = replay(b);
    b.engine
        .set_slot(hide, crate::scene::hidden_shift())
        .unwrap();
    let hidden = replay(b);
    b.engine.set_slot(hide, original).unwrap();
    assert_eq!(b.engine.committed_frames(VP).unwrap(), serial);
    let diff = w7_diff_rgba_region(
        &shown,
        &hidden,
        (b.app.w * b.app.dpr).round() as usize,
        (b.app.h * b.app.dpr).round() as usize,
        rect,
        b.app.dpr,
    );
    eprintln!("SEARCH layer contribution {diff:?}");
    assert!(
        diff.changed_pixels_gt12 > 20,
        "invisible search layer {diff:?}"
    );
}

fn cover_payload(b: &mut Bench) {
    use lim_ui_core::{DrawOp, ImageSource};
    let slots = b.app.scene.script.cover_overlay_slots().unwrap();
    let nodes = w6_collect_tree_with_parents(&b.engine, b.app.scene.root).0;
    assert!(
        [slots.start_image, slots.cover_image]
            .into_iter()
            .any(|slot| {
                b.engine.get_slot(slot).unwrap().is_some()
                    && nodes.iter().any(|&node| {
                        b.engine.visual(node).unwrap().content.iter().any(|op| {
                matches!(op, DrawOp::Image { image: ImageSource::Slot(id), .. } if *id == slot)
            })
                    })
            }),
        "cover has no mounted texture"
    );
    assert_eq!(*b.engine.get_slot(slots.frame_alpha).unwrap(), 1.);
    // Removing the actual image sources must affect the active frame. Comparing
    // two mounted snapshots also catches an overlay hidden behind the final tree.
    let serial = b.engine.committed_frames(VP).unwrap();
    let shown = replay(b);
    let sources = [slots.start_image, slots.cover_image].map(|slot| {
        let value = b.engine.get_slot(slot).unwrap().clone();
        b.engine.set_slot(slot, None).unwrap();
        (slot, value)
    });
    let blank = replay(b);
    for (slot, value) in sources {
        b.engine.set_slot(slot, value).unwrap();
    }
    assert_eq!(b.engine.committed_frames(VP).unwrap(), serial);
    let rect = *b.engine.get_slot(b.slot_view().rect).unwrap();
    let diff = w7_diff_rgba_region(
        &shown,
        &blank,
        (b.app.w * b.app.dpr).round() as usize,
        (b.app.h * b.app.dpr).round() as usize,
        rect,
        b.app.dpr,
    );
    eprintln!("COVER texture contribution {diff:?}");
    assert!(
        diff.changed_pixels_gt12 > 20,
        "invisible cover texture {diff:?}"
    );
}

fn distance(a: &[u8], b: &[u8]) -> u64 {
    assert_eq!(a.len(), b.len());
    a.iter()
        .zip(b)
        .map(|(x, y)| u64::from(x.abs_diff(*y)))
        .sum()
}

fn end(b: &mut Bench, t: Instant, name: &str, ms: u64) {
    end_with(b, t, name, ms, |_| {});
}

fn end_with(b: &mut Bench, t: Instant, name: &str, ms: u64, prepare: impl FnOnce(&mut Bench)) {
    let at = |n| t + Duration::from_millis(n);
    let frame = Duration::from_secs_f64(1. / 120.);
    let start = b.host.read_presented_rgba().unwrap();
    let slots = b.slot_view();
    let rect = if ms == 280 {
        slots.search_rect
    } else if name == "fullscreen" {
        slots.fullscreen_rect
    } else {
        slots.rect
    };
    if name.starts_with("cover") {
        cover_payload(b);
    }
    let origin = *b.engine.get_slot(rect).unwrap();
    let first = w7_step_draw(b, t + frame);
    let first_rect = *b.engine.get_slot(rect).unwrap();
    assert_ne!(origin, first_rect, "{name} geometry frozen at 8.33ms");
    assert!(start != first, "{name} frozen at 8.33ms");
    prepare(b);
    let mid = w7_step_draw(b, at(ms / 2));
    let mid_rect = *b.engine.get_slot(rect).unwrap();
    assert_ne!(first_rect, mid_rect, "{name} geometry cut at start");
    let penultimate = w7_step_draw(b, at(ms) - frame);
    let penultimate_rect = *b.engine.get_slot(rect).unwrap();
    assert_ne!(
        mid_rect, penultimate_rect,
        "{name} geometry cut at midpoint"
    );
    let progress = if ms == 280 {
        slots.search_progress
    } else {
        slots.page
    };
    let p = *b.engine.get_slot(progress).unwrap();
    assert!(p > 0. && p < 1., "{name} ended early: {p}");
    let last = w7_step_draw(b, at(ms));
    let full = distance(&start, &last);
    let head = distance(&start, &first);
    let tail = distance(&penultimate, &last);
    eprintln!("CONTINUITY {name} head={head} tail={tail} full={full}");
    assert!(head * 2 < full && tail * 2 < full, "{name} hard cut");
    assert!(
        first != mid && mid != penultimate,
        "{name} missing intermediate frames"
    );
    assert!(mid != last, "missing motion in {name}");
    if ms == 280 {
        assert_eq!(*b.engine.get_slot(slots.search_progress).unwrap(), 1.);
        assert!(b.app.search_resources);
        search_drawn(b);
    } else {
        assert_eq!(*b.engine.get_slot(slots.page).unwrap(), 1.);
        assert!(b.app.animation.is_some());
    }
    if name.starts_with("cover") {
        cover_payload(b);
    } else if name == "fullscreen" {
        let flight = b
            .app
            .animation
            .as_ref()
            .unwrap()
            .motion
            .fullscreen_frame()
            .unwrap();
        assert_eq!(flight.progress, 1.);
        assert_eq!(b.app.media.rect, Some(flight.rect));
        let stage = b.app.scene.script.stage_surface().borrow();
        assert_eq!(stage.last_flight_rect(), Some(flight.rect));
        assert!(stage.active_gesture_node(&b.engine).is_some());
    }
    let after = w7_step_draw(b, at(ms) + frame);
    if ms == 280 {
        assert_eq!(b.engine.get_slot(slots.search_visual).unwrap()[2], 0.);
        assert!(b.app.leaving_search_overlay.is_none());
    } else if let Some(images) = b.app.scene.script.cover_overlay_slots() {
        assert!(b.engine.get_slot(images.start_image).unwrap().is_none());
        assert!(b.engine.get_slot(images.cover_image).unwrap().is_none());
    }
    if name == "fullscreen" {
        assert_eq!(b.engine.get_slot(slots.fullscreen_state).unwrap()[2], 0.);
        assert!(
            b.app
                .scene
                .script
                .stage_surface()
                .borrow()
                .last_flight_rect()
                .is_none()
        );
    }
    assert!(
        b.app.animation.is_none() && !b.app.search_resources,
        "{name} did not release"
    );
    exact(&format!("{name} end"), &last, &after);
    let stable = w7_step_draw(b, at(ms + 9));
    exact(&format!("{name} stable"), &last, &stable);
}

pub(super) fn home(w: f32, h: f32, dpr: f32) -> Bench {
    let mut b = Bench::new();
    b.resize(w, h, dpr);
    b.app.set_coarse(w <= 750.);
    b.app.set_reduced_motion(false);
    b.settled();
    b
}
fn open(b: &mut Bench) {
    let r = b.dock().search;
    b.tap(r.center_x(), r.center_y());
    assert_eq!(b.app.screen.route.name, "search");
}
fn close(b: &mut Bench) {
    if b.app.screen.route.name == "search" {
        b.app.dispatch(&mut b.engine, run("ui.cancelSearch"));
        assert_eq!(b.app.screen.route.name, "home");
    } else {
        assert!(b.app.back(&mut b.engine));
    }
}
#[test]
fn search_exact_endpoint_handoff() {
    for (w, h, dpr, dark) in [
        (1138., 711., 2.25, false),
        (390., 844., 3., true),
        (390., 844., 1., false),
        (390., 844., 2., false),
        (390., 844., 2.25, true),
        (1280., 800., 2., false),
        (1280., 800., 2., true),
    ] {
        for mode in ["idle", "draft", "results"] {
            let mut b = home(w, h, dpr);
            b.app.settings["themeMode"] = json!(if dark { "dark" } else { "light" });
            b.app.settings["showSearchDiscovery"] = json!(true);
            b.app.invalidate();
            b.settled();
            eprintln!("ENDPOINT {w}x{h} dpr={dpr} dark={dark} {mode}");
            let t = begin(&mut b, "open", open);
            end(&mut b, t, "open", 280);
            b.settled();
            if mode != "idle" {
                b.app.focus_search();
                b.draw();
                b.app.replace_text("rust");
                b.draw();
                if mode == "results" {
                    b.app.key(&mut b.engine, Key::Enter);
                    b.settled();
                }
            }
            let t = begin(&mut b, mode, close);
            assert_eq!(b.app.screen.route.name, "home");
            end(&mut b, t, mode, 280);
            b.app.teardown(&mut b.engine);
        }
    }
}

#[test]
fn search_reverse_preserves_displayed_state() {
    for ms in [0, 56, 140, 224] {
        let mut b = home(390., 844., 1.);
        let t = begin(&mut b, "open", open) + Duration::from_millis(ms);
        let _f = crate::motion::Frame::at(t);
        if ms != 0 {
            w7_step_draw(&mut b, t);
        }
        for change in [close as fn(&mut Bench), |b: &mut Bench| {
            b.app.navigate(&mut b.engine, Route::root("search"), false)
        }] {
            let before = b.host.read_presented_rgba().unwrap();
            let rect = b.flight().unwrap().current;
            change(&mut b);
            let reversed = w7_step_draw(&mut b, t);
            exact(&format!("reverse {ms}"), &before, &reversed);
            assert_eq!(rect, b.flight().unwrap().current);
        }
        b.app.teardown(&mut b.engine);
    }
}
fn enter_detail(b: &mut Bench) {
    let key = b
        .app
        .scene
        .script
        .media_images()
        .borrow()
        .first_media_key()
        .unwrap();
    let hit = b
        .app
        .scene
        .visible_media(&mut b.engine, &key, b.app.page_viewport())
        .unwrap();
    b.tap(hit.anchor.rect.center_x(), hit.anchor.rect.center_y());
}
#[test]
fn cover_exact_endpoint_handoff() {
    for (width, height, live, mirror) in [
        (320, 180, false, false),
        (180, 320, false, false),
        (320, 180, true, false),
        (180, 320, true, true),
    ] {
        let mut b = home(390., 844., 1.);
        eprintln!("TEXTURE {width}x{height} live={live} mirror={mirror}");
        let t = begin(&mut b, "cover in", enter_detail);
        end_with(&mut b, t, "cover in", 320, |b| {
            w7_step_draw(b, t + Duration::from_millis(80));
            // Pin decoded input for the entire handoff, including the incoming crop.
            // Asynchronous buffering indicators have an independent continuous clock.
            b.app.player.stop();
            b.app.player.status.loading = false;
            b.app.media.current = Some(Action::Play {
                video_id: s(&b.app.screen.route.params["videoId"]).into(),
                part_id: "1000".into(),
                title: "texture".into(),
                cover: String::new(),
                start_ms: 0,
            });
            let img = w7_synthetic_split_portrait(width, height, [200, 40, 40], [40, 200, 40]);
            b.app.media.poster = Some(img.clone());
            if mirror {
                // The first decoded frame has the same dimensions as the poster.
                b.app.player.status.video_ready = false;
                b.app.media.frame = None;
                b.app.tray_view["mirrorHorizontal"] = json!(true);
                b.app.invalidate();
                w7_step_draw(b, t + Duration::from_millis(120));
            }
            b.app.media.frame = live.then_some(img);
            b.app.player.status.video_ready = live;
            b.app.player.status.paused = !live;
            b.app.player.status.audio_only = false;
            b.app.tray_view["mirrorHorizontal"] = json!(mirror);
            b.app.media.visible = true;
            b.app.invalidate();
        });
        b.settled();
        let t = begin(&mut b, "cover out", close);
        end(&mut b, t, "cover out", 320);
        b.app.teardown(&mut b.engine);
    }
}
#[test]
fn cover_midflight_reversal() {
    for ms in [0, 64, 160, 256] {
        let mut b = home(390., 844., 1.);
        let t = begin(&mut b, "cover", enter_detail) + Duration::from_millis(ms);
        let before = if ms == 0 {
            b.host.read_presented_rgba().unwrap()
        } else {
            w7_step_draw(&mut b, t)
        };
        let source = b.app.animation.as_ref().unwrap().motion.clone();
        let _f = crate::motion::Frame::at(t);
        close(&mut b);
        let after = w7_step_draw(&mut b, t);
        let target = &b.app.animation.as_ref().unwrap().motion;
        assert_eq!(source.rect, target.rect);
        assert_eq!(source.clip, target.clip);
        assert_eq!(source.image, target.image);
        assert_eq!(source.alpha, target.alpha);
        assert_eq!(source.decor_alpha, target.decor_alpha);
        exact(&format!("cover reverse {ms}"), &before, &after);
        b.app.teardown(&mut b.engine);
    }
}
fn stage() -> Bench {
    let mut b = player_layout::paused_stage(390., 844., 1., "blur");
    b.app.set_reduced_motion(false);
    b.app.media.visible = true;
    b.app.invalidate();
    b.settled();
    b.app.player.stop();
    b.app.player.status.video_ready = true;
    b.app.player.status.paused = true;
    b.app.player.status.loading = false;
    b.app.player.status.duration_ms = 20000;
    b.app.player.status.position_ms = 5000;
    b.app.media.frame = Some(w6_synthetic_video_frame(0x28, 0x5c, 0x8e));
    b.app.invalidate();
    b.settled();
    b
}
#[test]
fn fullscreen_exact_endpoint_handoff() {
    let mut b = stage();
    for entering in [true, false] {
        let t = begin(&mut b, "fullscreen", |b| b.app.set_fullscreen(entering));
        end(&mut b, t, "fullscreen", 320);
        b.settled();
    }
    b.app.teardown(&mut b.engine);
}
#[test]
fn fullscreen_resize_continuity() {
    let mut b = stage();
    let t =
        begin(&mut b, "fullscreen", |b| b.app.set_fullscreen(true)) + Duration::from_millis(160);
    w7_step_draw(&mut b, t);
    let before = b
        .app
        .animation
        .as_ref()
        .unwrap()
        .motion
        .fullscreen_frame()
        .unwrap();
    let _f = crate::motion::Frame::at(t);
    b.resize(844., 390., 1.);
    b.draw_at(t);
    let after = b
        .app
        .animation
        .as_ref()
        .unwrap()
        .motion
        .fullscreen_frame()
        .unwrap();
    assert_eq!(before.progress, after.progress);
    assert_eq!(before.radius, after.radius);
    assert_eq!(before.rect, after.rect);
    b.app.teardown(&mut b.engine);
}

#[derive(Debug, PartialEq, Eq)]
struct Cost {
    calls: usize,
    encodings: usize,
    updates: u64,
    layouts: usize,
    plans: usize,
    pictures: usize,
    records: usize,
    shapes: usize,
    gallery_records: usize,
}
fn cost(b: &Bench) -> Cost {
    let view = b.engine.viewport_stats(VP).unwrap();
    let script = &b.app.scene.script;
    let stage = script.stage_surface().borrow();
    Cost {
        calls: crate::bindings::JS_ENTRIES.get(),
        encodings: crate::bindings::ENCODINGS.get(),
        updates: script.update_calls(),
        layouts: view.total_layout_passes,
        plans: view.total_plan_compiles,
        records: crate::bindings::RECORDINGS.get(),
        pictures: script.resource_stats().pictures + stage.picture_record_count(),
        shapes: stage.glyph_shape_count(),
        gallery_records: script.gallery_surface().borrow().picture_record_count(),
    }
}

fn checkpoints(duration: u64) -> [Duration; 5] {
    [10, 25, 50, 75, 90].map(|pct| Duration::from_micros(duration * 10 * pct))
}

fn sample_run<T: PartialEq>(
    b: &mut Bench,
    name: &str,
    start: Instant,
    hz: u32,
    duration: u64,
    mut measure: impl FnMut(&mut Bench, Duration) -> T,
) {
    let initial = cost(b);
    let mut previous = measure(b, Duration::ZERO);
    let mut frames = vec![b.host.read_presented_rgba().unwrap()];
    let checkpoints = checkpoints(duration);
    let mut samples: Vec<_> = (1..)
        .map(|n| Duration::from_secs_f64(n as f64 / hz as f64))
        .take_while(|d| *d < Duration::from_millis(duration))
        .collect();
    for t in checkpoints {
        let dt = Duration::from_secs_f64(1. / hz as f64);
        for d in [t.saturating_sub(dt), t, t + dt] {
            if !d.is_zero() && d < Duration::from_millis(duration) {
                samples.push(d);
            }
        }
    }
    samples.sort();
    samples.dedup();
    for &dt in &samples {
        let t = start + dt;
        let _f = crate::motion::Frame::at(t);
        b.app.advance_presentation(&mut b.engine, t);
        b.draw_at(t);
        let current = measure(b, dt);
        assert!(current != previous, "{name} stalled at {dt:?} {hz}Hz");
        previous = current;
        if checkpoints.contains(&dt) {
            let pixels = b.host.read_presented_rgba().unwrap();
            for (index, prior) in frames.iter().enumerate() {
                assert!(
                    prior != &pixels,
                    "{name} {hz}Hz at {dt:?} repeats frame {index}"
                );
            }
            frames.push(pixels);
        }
        assert_eq!(cost(b), initial, "{name} at {dt:?} {hz}Hz");
    }
    assert_eq!(frames.len(), checkpoints.len() + 1);
    eprintln!(
        "NATIVE {name} {hz}Hz samples={} js=0 update=0 json=0 layout=0 plans=0 pictures=0 shapes=0",
        samples.len()
    );
}

#[test]
fn native_animation_sampling() {
    for hz in [120, 60] {
        for (name, ms) in [("search", 280), ("cover", 320), ("fullscreen", 320)] {
            let mut b = if name == "fullscreen" {
                stage()
            } else {
                home(390., 844., 1.)
            };
            let t = begin(&mut b, name, |b| match name {
                "search" => open(b),
                "cover" => enter_detail(b),
                _ => b.app.set_fullscreen(true),
            });
            let sample = |b: &mut Bench, label: &str, t: Instant| {
                let slots = b.slot_view();
                let (clock, rect) = match name {
                    "search" => (slots.search_clock, slots.search_rect),
                    "cover" => (slots.page, slots.rect),
                    _ => (slots.page, slots.fullscreen_rect),
                };
                let origin = *b.engine.get_slot(rect).unwrap();
                let mut previous_distance = 0.;
                sample_run(b, label, t, hz, ms, |b, dt| {
                    let value = *b.engine.get_slot(clock).unwrap();
                    let expected = dt.as_secs_f32() * 1000. / ms as f32;
                    assert!(
                        (value - expected).abs() < 1e-5,
                        "{label} {dt:?}: {value} vs {expected}"
                    );
                    // Late subpixel samples may round to the same physical rect.
                    // Each screenshot must nevertheless show a farther point on the path.
                    let current = *b.engine.get_slot(rect).unwrap();
                    let distance = current
                        .iter()
                        .zip(origin)
                        .map(|(x, start)| (x - start).abs())
                        .sum::<f32>();
                    assert!(distance >= previous_distance, "{label} reversed at {dt:?}");
                    if checkpoints(ms).contains(&dt) {
                        assert!(
                            distance > previous_distance,
                            "{label} geometry stalled at {dt:?}"
                        );
                    }
                    previous_distance = distance;
                    value
                });
            };
            sample(&mut b, name, t);
            let finish = t + Duration::from_millis(ms);
            w7_step_draw(&mut b, finish);
            w7_step_draw(&mut b, finish + Duration::from_secs_f64(1. / hz as f64));
            b.settled();
            let reverse = match name {
                "search" => "search-close",
                "cover" => "cover-out",
                _ => "fullscreen-out",
            };
            let t = begin(&mut b, reverse, |b| {
                if name == "fullscreen" {
                    b.app.set_fullscreen(false);
                } else {
                    close(b);
                }
            });
            if name == "search" {
                assert_eq!(
                    b.engine.get_slot(b.slot_view().search_visual).unwrap()[3],
                    1.
                );
            } else {
                assert_eq!(b.app.animation.as_ref().unwrap().motion.kind, reverse);
            }
            sample(&mut b, reverse, t);
            b.app.teardown(&mut b.engine);
        }
    }
}

fn start_motion(b: &mut Bench, action: impl FnOnce(&mut Bench)) -> Instant {
    let t = Instant::now().max(b.app.last_tick) + Duration::from_millis(8);
    let _f = crate::motion::Frame::at(t);
    b.app.last_leave = None;
    action(b);
    w7_step_draw(b, t);
    t
}

fn focus_target(b: &mut Bench, id: NodeId) -> [f32; 4] {
    let r = b.app.scene.bounds(&mut b.engine, id).unwrap();
    assert_eq!(
        *b.engine.get_slot(b.slot_view().focus_rect).unwrap(),
        [r.left, r.top, r.width(), r.height()]
    );
    [r.left - 3., r.top - 3., r.width() + 6., r.height() + 6.]
}

#[test]
fn focus_ring_native_only() {
    let mut b = home(390., 844., 1.);
    let focusable = b.app.focusable_nodes(&mut b.engine);
    let (card, rect) = b
        .ts_clickable_nodes()
        .into_iter()
        .find(|(id, r)| {
            focusable.contains(id) && r.top > 120. && r.bottom < 650. && r.width() > 100.
        })
        .expect("visible focusable card");
    let other = focusable
        .into_iter()
        .find(|&id| {
            b.app.scene.bounds(&mut b.engine, id).is_some_and(|r| {
                r != rect && r.top > 0. && r.bottom < 844. && r.width() > 0. && r.height() > 0.
            })
        })
        .expect("another visible focus target");
    let outline = b.slot_view().focus_outline;
    let t = start_motion(&mut b, |b| b.app.focus = Some(card));
    let opacity = w6_collect_tree_with_parents(&b.engine, b.app.scene.root)
        .0
        .into_iter()
        .find_map(|node| {
            let v = b.engine.visual(node).ok()?;
            if v.z_index == 200
                && matches!(v.shape, lim_ui_core::Reactive::Dynamic { .. })
                && let lim_ui_core::Prop::Slot(slot) = v.layer.as_ref()?.opacity
            {
                return Some(slot);
            }
            None
        })
        .expect("focus ring opacity");
    sample_run(&mut b, "focus-fade", t, 120, 120, |b, _| {
        *b.engine.get_slot(opacity).unwrap()
    });
    w7_step_draw(&mut b, t + Duration::from_millis(130));
    let t = start_motion(&mut b, |b| b.ts_page_scroll_animate_to(24., 180., 26.));
    sample_run(&mut b, "focus-scroll", t, 120, 120, |b, _| {
        let expected = focus_target(b, card);
        assert_eq!(*b.engine.get_slot(outline).unwrap(), expected);
        expected
    });
    assert!(b.ts_page_scroll_offset()[1] > 0.);
    b.ts_page_scroll_cancel();
    let t = start_motion(&mut b, |b| b.app.focus = Some(other));
    let origin = *b.engine.get_slot(outline).unwrap();
    sample_run(&mut b, "focus-move", t, 120, 120, |b, _| {
        *b.engine.get_slot(outline).unwrap()
    });
    w7_step_draw(&mut b, t + Duration::from_millis(130));
    let target = focus_target(&mut b, other);
    assert_ne!(origin, target);
    assert_eq!(*b.engine.get_slot(outline).unwrap(), target);
    let t = start_motion(&mut b, |b| b.app.focus = Some(card));
    sample_run(&mut b, "focus-interrupt", t, 120, 60, |b, _| {
        *b.engine.get_slot(outline).unwrap()
    });
    let mid = *b.engine.get_slot(outline).unwrap();
    let expected = focus_target(&mut b, card);
    assert_ne!(mid, target);
    assert_ne!(mid, expected);
    let t = t + Duration::from_millis(60);
    let _f = crate::motion::Frame::at(t);
    b.app.set_reduced_motion(true);
    let snapped = w7_step_draw(&mut b, t);
    assert_eq!(
        *b.engine.get_slot(b.slot_view().focus_outline).unwrap(),
        expected
    );
    let later = w7_step_draw(&mut b, t + Duration::from_millis(120));
    exact("focus reduced", &snapped, &later);
    b.app.teardown(&mut b.engine);
}

#[test]
fn route_sheets_native_only() {
    for (w, h) in [(390., 844.), (1138., 711.)] {
        let mut b = home(w, h, 1.);
        for entering in [true, false] {
            let t = start_motion(&mut b, |b| {
                if entering {
                    b.app.navigate(
                        &mut b.engine,
                        Route::new("space", json!({"mid":"10001","tab":"followers"})),
                        false,
                    );
                } else {
                    close(b);
                }
            });
            let s = b.app.scene.script.sheet_slots().unwrap();
            let (name, matrix, opacity) = if entering {
                ("sheet-in", s.enter_matrix, s.enter_opacity)
            } else {
                ("sheet-out", s.leave_matrix, s.leave_opacity)
            };
            let offset = |b: &Bench| {
                let m = b.engine.get_slot(matrix).unwrap();
                if w <= 600. {
                    assert_eq!(m.translate_x(), 0.);
                    m.translate_y()
                } else {
                    assert_eq!(m.translate_y(), 0.);
                    m.translate_x()
                }
            };
            let from = offset(&b);
            let mut previous = from;
            sample_run(&mut b, name, t, 120, 160, |b, dt| {
                let current = offset(b);
                assert!(if entering {
                    current <= previous
                } else {
                    current >= previous
                });
                previous = current;
                if dt == Duration::from_millis(80) {
                    let alpha = *b.engine.get_slot(opacity).unwrap();
                    assert!(alpha > 0. && alpha < 1. && current > 0.);
                }
                current
            });
            assert!((previous - from).abs() > 100.);
            w7_step_draw(&mut b, t + Duration::from_millis(160));
            b.settled();
        }
        assert!(b.app.leaving_dialog.is_none());
        b.app.teardown(&mut b.engine);
    }
}

#[test]
fn image_viewer_native_only() {
    let mut b = home(1280., 800., 1.);
    b.app.navigate(
        &mut b.engine,
        Route::new("dynamic", json!({"dynamicId":"9876543210123456789"})),
        false,
    );
    b.settled();
    let alpha = |b: &Bench| {
        b.app
            .scene
            .script
            .gallery_surface()
            .borrow()
            .alpha(&b.engine)
            .unwrap()
    };
    for entering in [true, false] {
        let label = if entering {
            "排练室拾音机位实拍"
        } else {
            "关闭"
        };
        let (_, r) = find_ts_clickable_by_label(&mut b, label).unwrap();
        let t = start_motion(&mut b, |b| b.tap(r.center_x(), r.center_y()));
        assert!(b.app.viewer_anchored);
        assert_eq!(
            b.app.screen.route.name,
            if entering { "image" } else { "dynamic" }
        );
        let name = if entering { "viewer-in" } else { "viewer-out" };
        let mut prev = alpha(&b);
        assert_eq!(prev, if entering { 0. } else { 1. });
        sample_run(&mut b, name, t, 120, 320, |b, dt| {
            let current = alpha(b);
            assert!(if entering {
                current >= prev
            } else {
                current <= prev
            });
            if !dt.is_zero() {
                assert!(current > 0. && current < 1., "{name} at {dt:?}: {current}");
            }
            prev = current;
            current
        });
        // Read the terminal slot before prepare_scene removes the outgoing gallery.
        let end = t + Duration::from_millis(320);
        {
            let _frame = crate::motion::Frame::at(end);
            b.app.tick_frame(&mut b.engine, end);
            assert_eq!(alpha(&b), if entering { 1. } else { 0. });
            b.draw_at(end);
        }
        w7_step_draw(&mut b, t + Duration::from_millis(329));
        // The mounted viewer keeps a loader clock even when its shader is transparent.
        // Check the actual handoff instead of waiting for every UI clock to stop.
        assert!(b.app.previous.is_none() && b.app.leaving_dialog.is_none());
        assert!(b.app.error.is_none(), "{:?}", b.app.error);
        assert!(b.app.scene.error.is_none(), "{:?}", b.app.scene.error);
        assert_eq!(b.app.viewer_anchored, entering);
        if entering {
            assert_eq!(b.app.scene.script.gallery_surface().borrow().len(), 1);
            assert_eq!(alpha(&b), 1.);
        } else {
            b.settled();
        }
    }
    assert_eq!(b.app.scene.script.gallery_surface().borrow().len(), 0);
    b.app.teardown(&mut b.engine);
}

#[test]
fn scroll_sticky_native_only() {
    let mut b = home(390., 844., 1.);
    b.resize(390., 320., 1.);
    b.app.auth = json!({"status":"authenticated","user":{"id":"42"}});
    b.app
        .navigate(&mut b.engine, Route::root("following"), false);
    b.settled();
    let before = find_ts_clickable_by_label(&mut b, "视频").unwrap().1;
    assert!(b.ts_page_scroll_max_offset()[1] > 24.);
    b.ts_page_scroll_animate_to(24., 180., 26.);
    let start = b.app.last_tick + Duration::from_millis(10);
    w7_step_draw(&mut b, start);
    sample_run(&mut b, "sticky", start, 120, 90, |b, _| {
        b.ts_page_scroll_offset()[1]
    });
    assert!(b.ts_page_scroll_offset()[1] > 0.);
    let after = find_ts_clickable_by_label(&mut b, "视频").unwrap().1;
    assert_eq!(before, after);
    b.app.teardown(&mut b.engine);
    let mut b = home(390., 844., 1.);
    let mut t = b.app.last_tick + Duration::from_millis(10);
    {
        let _f = crate::motion::Frame::at(t);
        b.app.pointer_down(&mut b.engine, 195., 260.);
    }
    for n in 1..=6 {
        t += Duration::from_millis(16);
        let _f = crate::motion::Frame::at(t);
        b.app
            .pointer_move(&mut b.engine, 195., 260. + n as f32 * 30.);
    }
    w7_step_draw(&mut b, t);
    t += Duration::from_millis(16);
    {
        let _f = crate::motion::Frame::at(t);
        b.app.pointer_move(&mut b.engine, 195., 350.);
    }
    w7_step_draw(&mut b, t);
    t += Duration::from_millis(16);
    let _f = crate::motion::Frame::at(t);
    b.app.pointer_up(&mut b.engine, 195., 350.);
    w7_step_draw(&mut b, t);
    let sid = b.ts_page_scroll_id();
    let pull = |b: &Bench| {
        b.app
            .scene
            .script
            .scroll_store()
            .borrow()
            .state_snapshot(sid)
            .unwrap()
            .pull_offset
    };
    let offset = pull(&b);
    assert!(offset > 0.);
    let before = b.host.read_presented_rgba().unwrap();
    // The recognizer holds the release distance until reset. The visible
    // retraction is a separate native transform on the indicator's parent.
    let (nodes, parents) = w6_collect_tree_with_parents(&b.engine, b.app.scene.root);
    let retract = nodes
        .into_iter()
        .find_map(|node| {
            let pos = b.engine.visual(node).ok()?;
            let lim_ui_core::Prop::Slot(translation) = pos.transform else {
                return None;
            };
            if *b.engine.get_slot(translation).ok()? != sk::Matrix::translate((0., offset)) {
                return None;
            }
            let wrapper = b.engine.visual(*parents.get(&node)?).ok()?;
            let lim_ui_core::Prop::Slot(retract) = wrapper.transform else {
                return None;
            };
            let lim_ui_core::Prop::Slot(alpha) = wrapper.layer.as_ref()?.opacity else {
                return None;
            };
            Some((retract, alpha))
        })
        .expect("mounted pull indicator with motion and fade");
    sample_run(&mut b, "pull", t, 120, 72, |b, _| {
        (
            b.engine.get_slot(retract.0).unwrap().translate_y(),
            *b.engine.get_slot(retract.1).unwrap(),
        )
    });
    assert!(b.engine.get_slot(retract.0).unwrap().translate_y() < 0.);
    assert!(*b.engine.get_slot(retract.1).unwrap() < 1.);
    let after = b.host.read_presented_rgba().unwrap();
    let diff = w7_diff_rgba_region(&before, &after, 390, 844, [160., 0., 70., 310.], 1.);
    assert!(
        diff.changed_pixels_gt12 > 20,
        "release did not move {diff:?}"
    );
    b.app.teardown(&mut b.engine);
}

#[test]
fn animation_endpoint_resource_lifetime() {
    for name in ["cover", "search", "fullscreen"] {
        let mut b = if name == "fullscreen" {
            stage()
        } else {
            home(390., 844., 1.)
        };
        let start = begin(&mut b, name, |b| match name {
            "cover" => enter_detail(b),
            "search" => open(b),
            _ => b.app.set_fullscreen(true),
        });
        w7_step_draw(&mut b, start + Duration::from_millis(130));
        let t = start + Duration::from_millis(if name == "search" { 280 } else { 320 });
        let serial = b.engine.committed_frames(VP).unwrap();
        {
            let _f = crate::motion::Frame::at(t);
            b.app.tick_frame(&mut b.engine, t);
            b.app.prepare_scene(&mut b.engine, true).unwrap();
            b.engine.prepare_frame(VP).unwrap().abort_frame();
        }
        assert_eq!(b.engine.committed_frames(VP).unwrap(), serial);
        w7_step_draw(&mut b, t + Duration::from_millis(8));
        assert!(b.app.animation.is_some(), "{name} released on abort");
        w7_step_draw(&mut b, t + Duration::from_millis(16));
        assert!(
            b.app.animation.is_none() && !b.app.search_resources,
            "{name} lease retained"
        );
        b.app.teardown(&mut b.engine);
    }
}

#[test]
fn lens_badge_and_clock_native_only() {
    let mut b = home(390., 844., 1.);
    let dock = b.dock();
    let a = dock.button(0).center();
    let c = dock.button(2).center();
    let start = Instant::now().max(b.app.last_tick);
    {
        let _f = crate::motion::Frame::at(start);
        b.app.pointer_down(&mut b.engine, a.x, a.y);
        b.app.pointer_move(&mut b.engine, c.x, c.y);
        b.draw_at(start);
        b.app.pointer_cancel(&mut b.engine);
        b.draw_at(start);
    }
    assert!(
        b.app
            .scene
            .script
            .motion_store()
            .borrow()
            .has_active_animations()
    );
    let lens = w6_collect_tree_with_parents(&b.engine, b.app.scene.root)
        .0
        .into_iter()
        .find_map(|node| {
            let v = b.engine.visual(node).ok()?;
            let size = b.engine.layout(node).ok()?.size;
            if size.width == 48.
                && size.height == 48.
                && v.content.len() == 3
                && v.content
                    .iter()
                    .all(|op| matches!(op, lim_ui_core::DrawOp::Shape { .. }))
                && let lim_ui_core::Prop::Slot(slot) = v.transform
            {
                return Some(slot);
            }
            None
        })
        .expect("navigation lens transform");
    sample_run(&mut b, "lens", start, 120, 156, |b, _| {
        *b.engine.get_slot(lens).unwrap()
    });
    b.app.teardown(&mut b.engine);
    let mut b = stage();
    let t = b.app.last_tick.max(Instant::now()) + Duration::from_millis(8);
    b.app.player.status.paused = false;
    b.app.invalidate();
    b.draw_at(t);
    assert!(
        b.app
            .scene
            .script
            .motion_store()
            .borrow()
            .has_active_animations()
    );
    let nodes = w6_collect_tree_with_parents(&b.engine, b.app.scene.root).0;
    let opacity = nodes
        .iter()
        .find_map(|&node| {
            let v = b.engine.visual(node).ok()?;
            let layer = v.layer.as_ref()?;
            if layer.backdrop.is_some()
                && matches!(v.shape, lim_ui_core::Reactive::Dynamic { .. })
                && let lim_ui_core::Prop::Slot(slot) = layer.opacity
            {
                return Some(slot);
            }
            None
        })
        .expect("pause badge glass opacity");
    let icon = nodes
        .iter()
        .find_map(|&node| {
            let v = b.engine.visual(node).ok()?;
            let layer = v.layer.as_ref()?;
            if layer.backdrop.is_none()
                && layer.opacity == lim_ui_core::Prop::Slot(opacity)
                && !matches!(v.shape, lim_ui_core::Reactive::Dynamic { .. })
                && b.engine.children(node).is_ok_and(|c| !c.is_empty())
                && let lim_ui_core::Prop::Slot(slot) = v.transform
            {
                return Some(slot);
            }
            None
        })
        .expect("pause badge icon transform");
    sample_run(&mut b, "badge", t, 120, 156, |b, _| {
        *b.engine.get_slot(icon).unwrap()
    });
    b.settled();
    let start = b.app.last_tick.max(Instant::now());
    let before = cost(&b);
    let mut frames = Vec::new();
    for n in 1..=120 {
        let time = start + Duration::from_secs_f64(n as f64 / 120.);
        let _frame = crate::motion::Frame::at(time);
        b.app.player.status.position_ms = 5_500 + n * 10;
        b.app.advance_presentation(&mut b.engine, time);
        b.draw_at(time);
        assert_eq!(before, cost(&b), "clock frame {n}");
        if n == 49 || n == 50 {
            frames.push(b.host.read_presented_rgba().unwrap());
        }
    }
    let diff = w7_diff_rgba_region(&frames[0], &frames[1], 390, 844, [48., 178., 125., 30.], 1.);
    assert!(
        diff.changed_pixels_gt12 > 4,
        "elapsed digit did not advance: {diff:?}"
    );
    eprintln!(
        "NATIVE timeline 120Hz samples=120 js=0 update=0 json=0 layout=0 plans=0 pictures=0 shapes=0 digit_changes={}",
        diff.changed_pixels_gt12
    );
    b.app.teardown(&mut b.engine);
}

#[test]
fn motion_settings_interrupt_cleanly() {
    let mut b = stage();
    let t = begin(&mut b, "fullscreen", |b| b.app.set_fullscreen(true));
    w7_step_draw(&mut b, t + Duration::from_millis(80));
    b.app.override_dark = true;
    b.app.set_safe_area(&mut b.engine, 24., 5., 17., 5.);
    b.app.invalidate();
    w7_step_draw(&mut b, t + Duration::from_millis(160));
    assert!(b.app.animation.is_some());
    b.app.set_reduced_motion(true);
    w7_step_draw(&mut b, t + Duration::from_millis(170));
    assert!(b.app.animation.is_none() && b.app.media.transition.is_none());
    b.app.set_reduced_motion(false);
    b.app.set_fullscreen(false);
    b.settled();
    assert!(!b.app.fullscreen() && b.app.animation.is_none());
    b.app.teardown(&mut b.engine);
}

#[test]
fn fullscreen_reverse_preserves_displayed_state() {
    for ms in [0, 64, 160, 256] {
        let mut b = stage();
        let start = begin(&mut b, "fullscreen", |b| b.app.set_fullscreen(true));
        let t = start + Duration::from_millis(ms);
        let before = if ms == 0 {
            b.host.read_presented_rgba().unwrap()
        } else {
            w7_step_draw(&mut b, t)
        };
        let first = b
            .app
            .animation
            .as_ref()
            .unwrap()
            .motion
            .fullscreen_frame()
            .unwrap();
        let _f = crate::motion::Frame::at(t);
        b.app.set_fullscreen(false);
        let after = w7_step_draw(&mut b, t);
        let second = b
            .app
            .animation
            .as_ref()
            .unwrap()
            .motion
            .fullscreen_frame()
            .unwrap();
        assert_eq!(first.rect, second.rect);
        assert_eq!(first.radius, second.radius);
        exact(&format!("fullscreen reverse {ms}"), &before, &after);
        b.app.teardown(&mut b.engine);
    }
}
