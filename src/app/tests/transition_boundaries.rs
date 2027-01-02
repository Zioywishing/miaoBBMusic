use super::*;

/// All device pixels, including the transparent pixels of antialiased contours.
fn exact(name: &str, left: &[u8], right: &[u8]) {
    assert_eq!(left.len(), right.len());
    assert!(!left.is_empty());
    let mut changed = 0;
    let mut max = [0u8; 4];
    let mut range = [usize::MAX, 0];
    for (index, (a, b)) in left.chunks_exact(4).zip(right.chunks_exact(4)).enumerate() {
        if a == b {
            continue;
        }
        changed += 1;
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
fn end(b: &mut Bench, t: Instant, name: &str, ms: u64) {
    let at = |n| t + Duration::from_millis(n);
    let mid = w7_step_draw(b, at(ms / 2));
    let slots = b.slot_view();
    let last = w7_step_draw(b, at(ms));
    assert!(mid != last, "missing motion in {name}");
    if ms == 280 {
        assert_eq!(*b.engine.get_slot(slots.search_progress).unwrap(), 1.);
        assert!(b.app.search_resources);
    } else {
        assert_eq!(*b.engine.get_slot(slots.page).unwrap(), 1.);
        assert!(b.app.animation.is_some());
    }
    let after = w7_step_draw(b, at(ms + 9));
    assert!(
        b.app.animation.is_none() && !b.app.search_resources,
        "{name} did not release"
    );
    exact(&format!("{name} end"), &last, &after);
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
        (390., 844., 1., false),
        (390., 844., 2., false),
        (390., 844., 2.25, true),
        (1280., 800., 2., false),
        (1280., 800., 2., true),
        (1138., 711., 2.25, false),
        (390., 844., 3., true),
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
        w7_step_draw(&mut b, t + Duration::from_millis(80));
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
        b.app.media.frame = live.then_some(img);
        b.app.player.status.video_ready = live;
        b.app.player.status.paused = !live;
        b.app.player.status.audio_only = false;
        b.app.tray_view["mirrorHorizontal"] = json!(mirror);
        b.app.media.visible = true;
        b.app.invalidate();
        end(&mut b, t, "cover in", 320);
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
    }
}

fn sample_run(b: &mut Bench, name: &str, start: Instant, hz: u32, duration: u64) {
    let initial = cost(b);
    let mut samples: Vec<_> = (1..)
        .map(|n| Duration::from_secs_f64(n as f64 / hz as f64))
        .take_while(|d| *d < Duration::from_millis(duration))
        .collect();
    for pct in [10, 25, 50, 75, 90] {
        let t = Duration::from_micros(duration * 10 * pct);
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
        assert_eq!(cost(b), initial, "{name} at {dt:?} {hz}Hz");
    }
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
            sample_run(&mut b, name, t, hz, ms);
            b.app.teardown(&mut b.engine);
        }
    }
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
    sample_run(&mut b, "sticky", start, 120, 90);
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
    sample_run(&mut b, "pull", t, 120, 72);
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
    sample_run(&mut b, "lens", start, 120, 156);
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
    sample_run(&mut b, "badge", t, 120, 156);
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
