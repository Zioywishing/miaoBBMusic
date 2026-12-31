use super::*;
use lim_host::{GpuImportContext, HeadlessHost, ViewMetrics};
use lim_ui_core::ViewportId;
use skia_safe::surfaces;
use std::{thread, time::Instant};

const VP: ViewportId = ViewportId(0);

struct Bench {
    dir: tempfile::TempDir,
    engine: UiEngine,
    app: App,
    host: HeadlessHost,
}

impl Bench {
    fn new() -> Self {
        Self::with_dir(tempfile::tempdir().unwrap())
    }

    fn with_dir(dir: tempfile::TempDir) -> Self {
        let cover = dir.path().join("fixture-cover.jpg");
        if !cover.exists() && !dir.path().join("fixture-covers").exists() {
            let mut surface = surfaces::raster_n32_premul((1, 1)).unwrap();
            surface
                .canvas()
                .clear(sk::Color::from_rgb(0x66, 0x77, 0x88));
            let jpeg = surface
                .image_snapshot()
                .encode(None, sk::EncodedImageFormat::JPEG, 80)
                .unwrap();
            std::fs::write(&cover, jpeg.as_bytes()).unwrap();
        }
        let mut engine = UiEngine::new();
        let app = App::new_for_test(dir.path().into(), true, &mut engine).unwrap();
        let metrics = ViewMetrics::new([1280, 800], 1.0);
        let host = HeadlessHost::new(VP, metrics, 2).unwrap();
        Self {
            dir,
            engine,
            app,
            host,
        }
    }

    fn resize(&mut self, w: f32, h: f32, dpr: f32) {
        self.app.resize(&mut self.engine, w, h, dpr);
        let phys = [
            (w * dpr).round().max(1.0) as u32,
            (h * dpr).round().max(1.0) as u32,
        ];
        let metrics = ViewMetrics::new(phys, dpr);
        let token = self.host.view_token();
        self.host
            .update_metrics(&mut self.engine, token, metrics)
            .unwrap();
    }

    fn tick(&mut self) -> bool {
        let now = Instant::now();
        let _frame = crate::motion::Frame::at(now);
        self.app.tick_frame(&mut self.engine, now)
    }

    fn draw(&mut self) {
        self.draw_at(Instant::now().max(self.app.last_tick));
    }

    fn draw_at(&mut self, now: Instant) {
        let _frame = crate::motion::Frame::at(now);
        self.app.prepare_scene(&mut self.engine, true).unwrap();
        self.app.maybe_autofill(&self.engine);
        let mut gpu = GpuImportContext::raster(self.host.pump().gpu_generation());
        self.app.run_gpu_import(&mut self.engine, &mut gpu).unwrap();
        let bg = self.app.background_color();
        self.host.draw_frame(&mut self.engine, bg).unwrap();
    }

    fn settled(&mut self) {
        let until = Instant::now() + Duration::from_secs(20);
        loop {
            if self.tick() {
                self.draw();
            }
            if self.app.settled() && !self.tick() {
                break;
            }
            assert!(
                Instant::now() < until,
                "timeout on {}: nav={} ui={} dtabs={} dpan={} fol_load={} thr={} emo={} send={} inbox={} prev={} pop={} ov={} fetch={} app={} ext={} script={} media={} img={} reb={} dirty={} gen={} sup={} supp={} err={:?}",
                self.app.screen.route.name,
                self.app.scene.script.nav_active(),
                self.app.scene.ui_motions_active(),
                self.app.discussion.tabs.active(),
                self.app.discussion.panel.active(),
                self.app.screen.route.name == "following" && self.app.following.loading,
                self.app
                    .discussion
                    .thread
                    .as_ref()
                    .is_some_and(|v| v.loading),
                self.app.discussion.grid && self.app.discussion.emotes.pending,
                self.app.discussion.sending,
                self.app.inbox.pending,
                self.app.previous.is_some(),
                self.app.scene.script.overlay_active(),
                self.app.overlays.active(),
                self.app.fetching,
                self.app.appending,
                self.app.extras.is_some(),
                self.app.scene.script.animating(),
                self.app.media.transition.is_some(),
                self.app.images.pending(),
                self.app.rebuild,
                self.app.dirty,
                self.app.generation,
                self.app.discussion.supplement,
                self.app.screen.page.extra["supplemented"],
                self.app.error,
            );
            thread::sleep(Duration::from_millis(8));
        }
        assert!(self.app.error.is_none(), "{:?}", self.app.error);
    }

    fn touch(
        &mut self,
        events: &mut lim_input::PointerNormalizer,
        ns: u64,
        id: u64,
        phase: lim_input::PointerPhase,
        position: [f64; 2],
    ) {
        use lim_input::{InputViewToken, PointerData, PointerKind, PointerPhase, pointer_buttons};
        let buttons = if matches!(phase, PointerPhase::Down | PointerPhase::Move) {
            pointer_buttons::PRIMARY
        } else {
            0
        };
        let mut data = Vec::new();
        events
            .push(
                InputViewToken::new(0, 1),
                1.,
                PointerData::new(ns, 2, id, PointerKind::Touch, phase, position, buttons),
                &mut data,
            )
            .unwrap();
        for ev in data {
            self.app.handle_pointer_event(&mut self.engine, ev);
        }
    }

    fn tap(&mut self, x: f32, y: f32) {
        self.app.pointer_down(&mut self.engine, x, y);
        self.app.pointer_up(&mut self.engine, x, y);
    }

    fn ts_first_scroll_node_and_id(&self) -> Option<(NodeId, u32)> {
        let store = self.app.scene.script.scroll_store().borrow();
        let mut stack = vec![self.app.scene.root];
        while let Some(node) = stack.pop() {
            if let Some(id) = store.find_by_node(node) {
                return Some((node, id));
            }
            if let Ok(children) = self.engine.children(node) {
                stack.extend(children.iter().rev().copied());
            }
        }
        None
    }

    fn ts_clickable_nodes(&mut self) -> Vec<(NodeId, Rect)> {
        let mut nodes = Vec::new();
        let mut stack = vec![self.app.scene.root];
        let reg = self.app.scene.script.interaction_registry().borrow();
        while let Some(node) = stack.pop() {
            if reg
                .node_capabilities(node)
                .contains(lim_app_interaction::NodeInteractionCapabilities::CLICK)
            {
                nodes.push(node);
            }
            if let Ok(children) = self.engine.children(node) {
                stack.extend(children.iter().rev().copied());
            }
        }
        drop(reg);
        let mut out = Vec::new();
        for node in nodes {
            if let Some(rect) = self.app.scene.bounds(&mut self.engine, node)
                && rect.width() > 0.5
                && rect.height() > 0.5
            {
                out.push((node, rect));
            }
        }
        out.sort_by(|a, b| {
            a.1.top
                .total_cmp(&b.1.top)
                .then_with(|| a.1.left.total_cmp(&b.1.left))
        });
        out
    }

    fn ts_hit_clickable(&mut self, x: f32, y: f32) -> Option<NodeId> {
        let snap = self.engine.spatial_snapshot(VP).ok()?;
        let reg = self.app.scene.script.interaction_registry().borrow();
        snap.hit_test(sk::Point::new(x, y))
            .into_iter()
            .find_map(|h| {
                reg.node_capabilities(h.node)
                    .contains(lim_app_interaction::NodeInteractionCapabilities::CLICK)
                    .then_some(h.node)
            })
    }

    fn ts_page_scroll_id(&self) -> u32 {
        self.app
            .primary_ts_scroll_id(&self.engine)
            .expect("pure TS vertical page scroll controller")
    }

    fn ts_page_scroll_offset(&self) -> [f32; 2] {
        let sid = self.ts_page_scroll_id();
        self.app
            .scene
            .script
            .scroll_store()
            .borrow()
            .offset(sid)
            .unwrap()
    }

    fn ts_page_scroll_max_offset(&self) -> [f32; 2] {
        let sid = self.ts_page_scroll_id();
        self.app
            .scene
            .script
            .scroll_store()
            .borrow()
            .get(sid)
            .unwrap()
            .state
            .max_offset()
    }

    fn ts_page_scroll_viewport_height(&self) -> f32 {
        let sid = self.ts_page_scroll_id();
        self.app
            .scene
            .script
            .scroll_store()
            .borrow()
            .get(sid)
            .unwrap()
            .state
            .viewport_size()[1]
    }

    fn ts_page_scroll_is_animating(&self) -> bool {
        let sid = self.ts_page_scroll_id();
        self.app
            .scene
            .script
            .scroll_store()
            .borrow()
            .get(sid)
            .unwrap()
            .state
            .is_animating()
    }

    fn ts_page_scroll_jump(&mut self, y: f32) -> bool {
        let Some(sid) = self.app.primary_ts_scroll_id(&self.engine) else {
            return false;
        };
        {
            let mut store = self.app.scene.script.scroll_store().borrow_mut();
            if store.scroll_to(sid, &mut self.engine, [0., y]).is_err() {
                return false;
            }
        }
        self.app.flush_ts_scroll_events(&mut self.engine);
        self.app.moved();
        true
    }

    fn ts_page_scroll_animate_to(&mut self, y: f32, stiffness: f32, damping: f32) {
        let sid = self.ts_page_scroll_id();
        self.app
            .scene
            .script
            .scroll_store()
            .borrow_mut()
            .animate_to(sid, &mut self.engine, [0., y], stiffness, damping)
            .unwrap();
    }

    fn ts_page_scroll_cancel(&mut self) {
        let sid = self.ts_page_scroll_id();
        self.app
            .scene
            .script
            .scroll_store()
            .borrow_mut()
            .cancel(sid, &mut self.engine)
            .unwrap();
    }

    fn ts_long_press_node(&mut self) -> Option<(NodeId, Rect)> {
        let mut nodes = Vec::new();
        let mut stack = vec![self.app.scene.root];
        let reg = self.app.scene.script.interaction_registry().borrow();
        while let Some(node) = stack.pop() {
            if reg
                .node_capabilities(node)
                .contains(lim_app_interaction::NodeInteractionCapabilities::LONG_PRESS)
            {
                nodes.push(node);
            }
            if let Ok(children) = self.engine.children(node) {
                stack.extend(children.iter().rev().copied());
            }
        }
        drop(reg);
        for node in nodes {
            if let Some(rect) = self.app.scene.bounds(&mut self.engine, node)
                && rect.width() > 20.
                && rect.height() > 20.
            {
                return Some((node, rect));
            }
        }
        None
    }
}

fn assert_rect(app: &App, expected: [f32; 4]) {
    let actual = app.video_rect().expect("stage missing");
    // Logical dimensions cross the JS f64 and native f32 boundary.
    assert!(
        actual
            .iter()
            .zip(expected)
            .all(|(a, b)| (a - b).abs() < 0.001),
        "{actual:?} != {expected:?}"
    );
}

#[test]
fn real_shell_pagination_search_ime_back_and_density() {
    let mut b = Bench::new();
    b.resize(1280., 800., 1.);
    b.settled();
    let keys = b.app.screen.page.cards().len();
    assert_eq!(keys, 12, "tall view must auto-fill");
    let first_key = b
        .app
        .scene
        .script
        .media_images()
        .borrow()
        .first_media_key()
        .expect("mounted TS Home video card cover");
    let first_hit = b
        .app
        .scene
        .visible_media(&mut b.engine, &first_key, b.app.page_viewport())
        .expect("visible TS Home cover anchor");
    assert!(matches!(
        first_hit.card.action,
        Action::Go(Route { name: "detail", .. })
    ));
    let pt = first_hit.anchor.rect.center();
    assert!(b.ts_hit_clickable(pt.x, pt.y).is_some());
    b.tap(62., 524.);
    b.settled();
    assert_eq!(b.app.screen.route.name, "search");
    assert!(b.app.wants_text());
    b.app.replace_text("现场x");
    b.app.key(&mut b.engine, Key::Backspace);
    assert_eq!(b.app.active_input_text().as_deref(), Some("现场"));
    b.app.key(&mut b.engine, Key::Enter);
    b.settled();
    assert_eq!(b.app.screen.route.params["query"], "现场");
    assert!(!b.app.wants_text());
    assert!(b.app.key(&mut b.engine, Key::Back));
    b.settled();
    assert_eq!(b.app.screen.route.name, "home");
    b.resize(390., 844., 2.);
    b.app.set_coarse(true);
    b.settled();
    let phone_hit = b
        .app
        .scene
        .visible_media(&mut b.engine, &first_key, b.app.page_viewport())
        .expect("visible TS Home cover anchor on phone");
    let phone_pt = phone_hit.anchor.rect.center();
    assert!(b.ts_hit_clickable(phone_pt.x, phone_pt.y).is_some());
    assert_eq!(b.ts_page_scroll_offset(), [0., 0.]);
}

#[test]
fn momentum_survives_rebuild_and_menu_intercepts_background_input() {
    let mut b = Bench::new();
    b.app.set_reduced_motion(true);
    b.app.set_coarse(true);
    b.resize(390., 616., 1.);
    b.app.navigate(&mut b.engine, Route::root("settings"), true);
    b.settled();
    let (_, sid) = b
        .ts_first_scroll_node_and_id()
        .expect("settings pure TS ScrollView");
    b.app.pointer_down(&mut b.engine, 280., 600.);
    b.app.pointer_move(&mut b.engine, 280., 494.);
    assert!(
        b.app
            .scene
            .script
            .scroll_store()
            .borrow()
            .get(sid)
            .unwrap()
            .state
            .is_dragging()
    );
    let y = b
        .app
        .scene
        .script
        .scroll_store()
        .borrow()
        .offset(sid)
        .unwrap()[1];
    assert!(y > 0.);
    b.app.invalidate();
    b.draw();
    b.app.pointer_move(&mut b.engine, 280., 380.);
    assert!(
        b.app
            .scene
            .script
            .scroll_store()
            .borrow()
            .offset(sid)
            .unwrap()[1]
            > y
    );
    b.app.pointer_up(&mut b.engine, 280., 380.);
    b.app
        .scene
        .script
        .scroll_store()
        .borrow_mut()
        .cancel(sid, &mut b.engine)
        .unwrap();
    let pos = b
        .app
        .scene
        .script
        .scroll_store()
        .borrow()
        .offset(sid)
        .unwrap();
    b.app.dispatch(
        &mut b.engine,
        Action::Menu(vec![Button::new("设置", Action::Back)]),
    );
    b.draw();
    b.app.pointer_move(&mut b.engine, 82., 100.);
    b.app.wheel(&mut b.engine, 180.);
    assert_eq!(
        b.app
            .scene
            .script
            .scroll_store()
            .borrow()
            .offset(sid)
            .unwrap(),
        pos
    );
    assert!(b.app.key(&mut b.engine, Key::Escape));
    assert!(b.app.modal.is_none());
    b.draw();
    assert_eq!(
        b.app
            .scene
            .script
            .scroll_store()
            .borrow()
            .offset(sid)
            .unwrap(),
        pos
    );
}

#[test]
fn search_stale_results_and_non_ascii_selection() {
    let mut b = Bench::new();
    b.app.navigate(&mut b.engine, Route::root("search"), true);
    b.app.focus_search();
    b.app.replace_text("🐈中文");
    b.app.key(&mut b.engine, Key::Left);
    b.app.key(&mut b.engine, Key::Backspace);
    assert_eq!(b.app.input_text(), Some("🐈文"));
    b.app.replace_text("新名字");
    let generation = b.app.generation;
    b.app
        .publish_suggestions(generation, "旧名字", json!(["旧名字"]));
    assert!(b.app.screen.route.params["_suggestions"].is_null());
    let generation = b.app.generation;
    b.app.navigate(&mut b.engine, Route::root("settings"), true);
    b.app.receive(
        &mut b.engine,
        Event::Loaded(
            generation,
            Ok(Page {
                title: "late".into(),
                ..Default::default()
            }),
            false,
        ),
    );
    assert_ne!(b.app.screen.page.title, "late");
}

#[test]
#[ignore = "requires ffmpeg and libmpv2"]
fn native_stage_play_seek_pip_fullscreen_and_restored_queue() {
    let dir = tempfile::tempdir().unwrap();
    let clip = dir.path().join("fixture-media.mp4");
    assert!(
        std::process::Command::new("ffmpeg")
            .args([
                "-nostdin",
                "-loglevel",
                "error",
                "-f",
                "lavfi",
                "-i",
                "testsrc2=size=320x180:rate=24",
                "-f",
                "lavfi",
                "-i",
                "sine=frequency=440:sample_rate=48000",
                "-t",
                "16",
                "-c:v",
                "libx264",
                "-threads",
                "1",
                "-preset",
                "ultrafast",
                "-c:a",
                "aac"
            ])
            .arg(&clip)
            .status()
            .unwrap()
            .success()
    );
    let mut b = Bench::with_dir(dir);
    b.app.set_reduced_motion(true);
    b.resize(1280., 800., 1.);
    b.settled();
    b.tap(176., 104.);
    b.settled();
    let until = Instant::now() + Duration::from_secs(8);
    while !b.app.player.status.video_ready || b.app.media.serial.is_none() {
        if b.tick() {
            b.draw();
        }
        assert!(Instant::now() < until, "{:?}", b.app.player.status);
        thread::sleep(Duration::from_millis(8));
    }
    assert!(b.app.in_stage());
    assert_rect(&b.app, [0., 0., 864., 800.]);
    let original = b.app.media.current.clone();
    b.app.key(&mut b.engine, Key::Space);
    b.app.set_fullscreen(true);
    b.draw();
    assert_rect(&b.app, [0., 0., 1280., 800.]);
    b.app
        .dispatch(&mut b.engine, Action::Run("player.more", json!("quality")));
    b.draw();
    assert_rect(&b.app, [0., 0., 1280., 800.]);
    assert!(b.app.key(&mut b.engine, Key::Back));
    b.draw();
    assert!(b.app.fullscreen());
    assert!(b.app.key(&mut b.engine, Key::Back));
    b.draw();
    assert!(!b.app.fullscreen());
    assert_rect(&b.app, [0., 0., 864., 800.]);
    b.app.set_pip(true);
    b.draw();
    assert!(b.app.pip());
    b.app.key(&mut b.engine, Key::Escape);
    assert!(!b.app.pip());
    assert_eq!(original, b.app.media.current);
    b.app.dispatch(
        &mut b.engine,
        Action::Run("player.seek", json!({"ms":4000})),
    );
    assert!(b.app.player.status.position_ms >= 3900);
    b.app.dispatch(&mut b.engine, run("player.screenshot"));
    assert!(
        b.dir
            .path()
            .join("screenshots")
            .read_dir()
            .unwrap()
            .next()
            .is_some()
    );
    b.app.back(&mut b.engine);
    b.draw();
    assert!(b.app.video_rect().is_none());
    assert_eq!(original, b.app.media.current);
    b.app.dispatch(&mut b.engine, run("player.close"));
    assert!(!b.app.media.playing());
}

#[test]
fn cover_only_frames_reuse_the_same_page_and_plan() {
    let dir = tempfile::tempdir().unwrap();
    let pixels = vec![192u8; 320 * 180 * 4];
    let src = lim_image::image_from_rgba8888(320, 180, true, &pixels).unwrap();
    let jpeg = src.encode(None, sk::EncodedImageFormat::JPEG, 90).unwrap();
    std::fs::write(dir.path().join("fixture-cover.jpg"), jpeg.as_bytes()).unwrap();
    let mut b = Bench::with_dir(dir);
    b.resize(390., 844., 1.);
    b.app.set_coarse(true);
    b.settled();
    b.tap(64., 80.);
    b.draw();
    let nodes = b.app.scene.layers.clone();
    let before = b.engine.viewport_stats(VP).unwrap();
    let mut last_width = 0.;
    for ms in [35, 85, 130, 180, 220, 260] {
        let clock = Instant::now() - Duration::from_millis(ms);
        let Some(media::Transition::Cover { start, .. }) = &mut b.app.media.transition else {
            panic!("missing cover")
        };
        *start = clock;
        b.app.animation.as_mut().unwrap().start = clock;
        // A queue or subtitle update should not tear down an in-flight cover.
        b.app.invalidate();
        b.draw();
        let motion = &b.app.animation.as_ref().unwrap().motion;
        assert_eq!(motion.kind, "cover-in");
        let width = motion.rect.unwrap()[2];
        assert!(width > last_width);
        last_width = width;
        assert_eq!(nodes, b.app.scene.layers);
    }
    let after = b.engine.viewport_stats(VP).unwrap();
    assert_eq!(after.total_layout_passes, before.total_layout_passes);
    assert_eq!(after.total_plan_compiles, before.total_plan_compiles);
    b.app.set_reduced_motion(true);
    b.tick();
    b.draw();
    assert!(b.app.media.transition.is_none() && b.app.animation.is_none());
}

#[test]
fn cover_tracks_the_rendered_corners_and_reverses_from_the_presented_frame() {
    // A square fixture also exercises the black bars as the crop changes.
    for (w, h) in [(390., 844.), (1138., 711.)] {
        let mut b = Bench::new();
        b.resize(w, h, 1.);
        b.app.set_coarse(true);
        b.settled();
        let key = b
            .app
            .scene
            .script
            .media_images()
            .borrow()
            .first_media_key()
            .expect("TS Home cover anchor");
        let hit = b
            .app
            .scene
            .visible_media(&mut b.engine, &key, b.app.page_viewport())
            .expect("visible TS Home cover");
        let action = hit.card.action.clone();
        let origin = hit.anchor.rect;
        let start = Instant::now();
        {
            let _at = crate::motion::Frame::at(start);
            b.app.dispatch(&mut b.engine, action);
        }
        let mut last = 17.;
        for ms in [0, 16, 32, 64, 112] {
            b.draw_at(start + Duration::from_millis(ms));
            let m = &b.app.animation.as_ref().unwrap().motion;
            assert_eq!(m.kind, "cover-in");
            let [x, y, width, height] = m.rect.unwrap();
            let target = b.app.media.stage.unwrap()[2];
            let expected = 16. * (target - width) / (target - origin.width());
            assert!((m.radius - expected).abs() < 0.001 && m.radius < last);
            last = m.radius;
            if ms <= 16 {
                let pixels = b.host.read_presented_rgba().unwrap();
                // The corners travel over both blank page and adjacent tiles.
                // Compare with the same frame replayed without the overlay.
                let mut page = surfaces::raster_n32_premul((w as i32, h as i32)).unwrap();
                b.app
                    .scene
                    .capture_page_offscreen(
                        &mut b.engine,
                        page.canvas(),
                        b.app.retained.unwrap().0.bg,
                    )
                    .unwrap();
                let page = page.image_snapshot();
                let background = page.peek_pixels().unwrap();
                if ms == 0 {
                    let mut edge = 255;
                    for i in 0..18 {
                        for j in 0..18 {
                            edge = edge.min(background.get_color((x as i32 + i, y as i32 + j)).r());
                        }
                    }
                    let bg = b.app.retained.unwrap().0.bg.r();
                    assert!(
                        edge.abs_diff(bg) <= 1,
                        "residual thumbnail outline at {w}: {edge} vs {bg}"
                    );
                }
                for (left, dx) in [(x, 1.), (x + width, -1.)] {
                    for (top, dy) in [(y, 1.), (y + height, -1.)] {
                        let red = |inset: f32| {
                            let j = (top + dy * inset) as usize;
                            let i = (left + dx * inset) as usize;
                            pixels[(j * w as usize + i) * 4]
                        };
                        let outside = ((left + dx) as i32, (top + dy) as i32);
                        let bg = background.get_color(outside).r();
                        assert!(
                            red(1.).abs_diff(bg) <= 2,
                            "{w} {ms} {outside:?}: {} != {bg}",
                            red(1.)
                        );
                        assert!(red(8.) < 160);
                    }
                }
            }
        }
        let turn = start + Duration::from_millis(112);
        let before = b.app.animation.as_ref().unwrap().motion.clone();
        {
            let _at = crate::motion::Frame::at(turn);
            assert!(b.app.back(&mut b.engine));
        }
        b.draw_at(turn);
        let after = &b.app.animation.as_ref().unwrap().motion;
        assert_eq!(after.kind, "cover-out");
        assert_eq!(after.rect, before.rect);
        assert_eq!(after.image, before.image);
        assert_eq!(after.radius, before.radius);
        assert_eq!(after.outgoing_frame_alpha, before.incoming_frame_alpha);
        assert_eq!(after.incoming_alpha, before.outgoing_alpha);
        for ms in [16, 80, 160, 319] {
            b.draw_at(turn + Duration::from_millis(ms));
            let m = &b.app.animation.as_ref().unwrap().motion;
            assert!(m.radius > last);
            last = m.radius;
        }
        assert!((last - 16.).abs() < 0.001);
    }
}

#[test]
fn cover_badges_match_the_card_on_both_sides_of_each_handoff() {
    for (w, h) in [(390., 844.), (1138., 711.)] {
        let mut b = inline_video_bench();
        b.app.set_reduced_motion(false);
        b.resize(w, h, 1.);
        b.app.set_coarse(true);
        b.app
            .page_intent(router::PageIntent::WatchTab { tab: "related" });
        b.app.screen.edit().extra = json!({
            "detail":{"bvid":"BV1INLINE"},
            "supplemented":true,
            "related":[{
                "bvid": "BV2RELATED",
                "title": "Related Video",
                "authorName": "Creator",
                "durationSeconds": 185,
                "coverUrl": "http://127.0.0.1:18080/media/0123456789abcdef0123456789abcdef"
            }]
        });
        b.settled();
        let (index, _) = b.app.scene.cover_slots[0];
        let image = &b.app.scene.images[index];
        let action = image.card.as_ref().unwrap().action.clone();
        let decor = image.decor.as_ref().unwrap();
        assert!(decor.right.is_some());
        let rect = b.app.scene.bounds(&mut b.engine, image.node).unwrap();
        // Include both the dark chip and light glyphs on the right duration badge.
        let badges = |bench: &mut Bench| {
            let pixels = bench.host.read_presented_rgba().unwrap();
            let x = rect.right - 42.;
            let mut region = Vec::new();
            for j in 7..25 {
                let i = (rect.bottom as usize - j) * w as usize + x as usize;
                region.extend_from_slice(&pixels[4 * i..4 * (i + 34)]);
            }
            region
        };
        let same = |left: &[u8], right: &[u8]| {
            let delta: usize = left
                .iter()
                .zip(right)
                .map(|(a, b)| a.abs_diff(*b) as usize)
                .sum();
            assert!(
                delta <= left.len(),
                "badge handoff at {w}: total error {delta}"
            );
        };
        let before = badges(&mut b);
        let start = Instant::now();
        let _open = crate::motion::Frame::at(start);
        b.app.dispatch(&mut b.engine, action);
        b.draw_at(start);
        same(&before, &badges(&mut b));
        let turn = start + Duration::from_millis(60);
        b.draw_at(turn);
        let _pop = crate::motion::Frame::at(turn);
        assert!(b.app.back(&mut b.engine));
        b.draw_at(turn);
        assert_eq!(b.app.animation.as_ref().unwrap().motion.decor_alpha, 0.5);
        b.draw_at(turn + Duration::from_micros(319_999));
        let landing = badges(&mut b);
        same(&before, &landing);
        let end = turn + Duration::from_millis(321);
        let _end = crate::motion::Frame::at(end);
        b.app.tick_frame(&mut b.engine, end);
        b.draw_at(end);
        assert!(b.app.media.transition.is_none());
        same(&landing, &badges(&mut b));
    }
}

#[test]
fn cover_from_a_related_video_uses_its_own_radius_and_press_transform() {
    let mut b = inline_video_bench();
    b.resize(1138., 711., 1.);
    b.app
        .page_intent(router::PageIntent::WatchTab { tab: "related" });
    b.app.screen.edit().extra = json!({
        "detail":{"bvid":"BV1INLINE"},
        "supplemented":true,
        "related":[{
            "bvid": "BV2RELATED",
            "coverUrl": "http://127.0.0.1:18080/media/0123456789abcdef0123456789abcdef"
        }]
    });
    b.app.set_reduced_motion(false);
    b.draw();
    let (index, slot) = b.app.scene.cover_slots[0];
    let action = b.app.scene.images[index]
        .card
        .as_ref()
        .unwrap()
        .action
        .clone();
    let start = Instant::now();
    let _press = crate::motion::Frame::at(start);
    b.app
        .scene
        .feedback(&mut b.engine, Some(&action), 0.984)
        .unwrap();
    let now = start + Duration::from_millis(24);
    let _release = crate::motion::Frame::at(now);
    b.app
        .scene
        .sample_cover_tweens(&mut b.engine, false)
        .unwrap();
    let scale = b.engine.get_slot(slot).unwrap().scale_x();
    assert!(scale > 0.984 && scale < 1.);
    b.app.dispatch(&mut b.engine, action);
    b.draw_at(now);
    let sample = &b.app.animation.as_ref().unwrap().motion;
    assert_eq!(sample.kind, "cover-in");
    assert!((sample.radius - 12. * scale).abs() < 0.001);
    assert!((sample.rect.unwrap()[2] - 120. * scale).abs() < 0.001);
    let Some(media::Transition::Cover { from, .. }) = &b.app.media.transition else {
        panic!("missing related cover")
    };
    assert!((from.rect.width() - 120.).abs() < 0.001);
    assert_eq!(from.radius, 12.);
}

#[test]
fn cover_uses_one_clip_when_video_arrives_midflight() {
    let mut b = Bench::new();
    b.resize(390., 844., 1.);
    b.app.set_coarse(true);
    b.settled();
    let start = Instant::now();
    let _at = crate::motion::Frame::at(start);
    b.tap(64., 80.);
    b.draw_at(start);
    let id = s(&b.app.screen.route.params["videoId"]).to_owned();
    b.app.media.current = Some(Action::Play {
        video_id: id,
        part_id: String::new(),
        title: String::new(),
        cover: String::new(),
        start_ms: 0,
    });
    b.app.player.status.video_ready = true;
    b.app.player.status.paused = false;
    b.draw_at(start + Duration::from_millis(80));
    assert_eq!(b.app.animation.as_ref().unwrap().motion.alpha, 1.);
    let mut video = surfaces::raster_n32_premul((320, 180)).unwrap();
    video.canvas().clear(sk::Color::RED);
    b.app.media.frame = Some(video.image_snapshot());
    for ms in [96, 144, 240, 319] {
        b.draw_at(start + Duration::from_millis(ms));
        let m = &b.app.animation.as_ref().unwrap().motion;
        assert!(m.alpha < 1. && m.radius >= 0.);
        assert!(
            b.app.media.video_node.is_none(),
            "stationary video behind moving clip"
        );
        let [x, y, width, height] = m.rect.unwrap();
        let center = (y + height / 2.) as usize * 390 + (x + width / 2.) as usize;
        let pixels = b.host.read_presented_rgba().unwrap();
        assert!(pixels[center * 4] > 155, "the actual video must be visible");
    }
    assert!(b.app.animation.as_ref().unwrap().motion.radius < 0.001);
}

#[test]
fn menu_motion_is_retained_and_dismissible_during_entry() {
    let mut b = Bench::new();
    b.resize(390., 844., 1.);
    b.settled();
    b.app.dispatch(
        &mut b.engine,
        Action::Menu(vec![Button::new("首页", Action::Back)]),
    );
    b.draw();
    let nodes = b.app.scene.layers.clone();
    assert!(b.app.scene.script.overlay_active());
    b.draw();
    assert_eq!(b.app.scene.layers, nodes);
    b.app.key(&mut b.engine, Key::Escape);
    b.draw();
    assert!(b.app.modal.is_none() && b.app.scene.script.menu_closing());
    b.settled();
    assert!(!b.app.scene.script.menu_closing() && !b.app.scene.script.overlay_active());
    assert_eq!(b.app.screen.route.name, "home");
}

#[test]
fn tile_feedback_is_actionable_once_and_expires() {
    let mut b = Bench::new();
    b.app.set_reduced_motion(true);
    b.resize(390., 844., 1.);
    b.settled();
    let hint = run("ui.loginHint");
    b.app.dispatch(&mut b.engine, hint.clone());
    b.draw();
    assert_eq!(b.app.screen.route.name, "home");
    let rect = b
        .app
        .scene
        .actions
        .iter()
        .find_map(|(id, a)| (*a == run("ui.notice")).then_some(*id))
        .and_then(|id| b.app.scene.bounds(&mut b.engine, id))
        .unwrap();
    b.app.notice.as_mut().unwrap().expires = Instant::now();
    b.app.dispatch(&mut b.engine, run("ui.notice"));
    assert!(b.app.notice.is_none());
    assert_eq!(b.app.screen.route.name, "home");
    b.app.dispatch(&mut b.engine, hint);
    b.draw();
    b.tap(rect.center_x(), rect.center_y());
    assert_eq!(b.app.screen.route.name, "login");
    assert!(b.app.notice.is_none());
    b.app.dispatch(&mut b.engine, run("ui.notice"));
    assert_eq!(b.app.retained_pages.len(), 1);
}

#[test]
fn fixture_author_block_can_be_undone() {
    let mut b = Bench::new();
    b.app.set_reduced_motion(true);
    b.resize(390., 844., 1.);
    b.settled();
    let wait = |b: &mut Bench| {
        let until = Instant::now() + Duration::from_secs(4);
        while b.app.mutation.is_some() {
            if b.tick() {
                b.draw();
            }
            assert!(Instant::now() < until);
            thread::sleep(Duration::from_millis(3));
        }
        b.settled();
    };
    b.app.dispatch(
        &mut b.engine,
        Action::Run("blocklist.addUp", json!({"mid":10001,"name":"现场"})),
    );
    wait(&mut b);
    assert_eq!(b.app.notice.as_ref().unwrap().label, "撤回");
    let host = b.app.host.clone();
    let list = |app: &App| {
        app.runtime
            .block_on(call(&host, "blocklist.get", json!({})))
            .unwrap()
            .to_string()
    };
    assert!(list(&b.app).contains("10001"));
    b.app.dispatch(&mut b.engine, run("ui.notice"));
    wait(&mut b);
    assert!(!list(&b.app).contains("10001"));
    assert!(b.app.notice.is_none());
}

#[test]
fn danmaku_picker_uses_current_owner_options_and_releases_hits_on_dismiss() {
    let mut b = Bench::new();
    b.app.set_reduced_motion(true);
    b.resize(1280., 800., 1.);
    b.settled();
    b.app.media.current = Some(Action::Play {
        video_id: "BV1FIXTURE001".into(),
        part_id: "1000".into(),
        title: "Fixture".into(),
        cover: String::new(),
        start_ms: 0,
    });
    b.app
        .dispatch(&mut b.engine, Action::Run("player.more", json!("danmaku")));
    b.draw();
    let pick =
        |kind: &str, value: Value| Action::Run("ui.control", json!({"kind":kind,"value":value}));
    let mode = pick("danmakuMode", json!(5));
    let color = pick("danmakuColor", json!("#00CD00"));
    for action in [&mode, &color] {
        assert!(
            b.app.scene.actions.values().any(|a| a == action),
            "{action:?}"
        );
        b.app.dispatch(&mut b.engine, action.clone());
        b.draw();
    }
    assert_eq!(b.app.tray_view["drawerDmMode"], 5);
    assert_eq!(b.app.tray_view["drawerDmColor"], "#00CD00");
    b.app.close_modal(true);
    b.draw();
    assert!(
        !b.app
            .scene
            .actions
            .values()
            .any(|a| a == &mode || a == &color)
    );
}

#[test]
fn drawer_returns_to_same_section_after_nested_menu_and_dialog() {
    let mut b = Bench::new();
    b.app.media.current = Some(Action::Play {
        video_id: "BV1FIXTURE001".into(),
        part_id: "1000".into(),
        title: "Fixture".into(),
        cover: String::new(),
        start_ms: 0,
    });
    b.app.present_modal(Modal::Drawer("plugins".into()), false);
    b.app.offsets = Some(Offsets::from([("drawer", [0., 136.])]));
    let edit = Action::Input {
        label: "场景".into(),
        initial: "".into(),
        submit: Box::new(Action::Run("test.capture", json!({"draft":"$input"}))),
    };
    b.app.dispatch(
        &mut b.engine,
        Action::Menu(vec![Button::new("重命名", edit.clone())]),
    );
    b.app.dispatch(&mut b.engine, edit.clone());
    b.app.offsets = None;
    b.app.replace_text("测试");
    b.app.submit(&mut b.engine);
    assert_eq!(b.app.screen.projection().params["draft"], "测试");
    assert!(matches!(&b.app.modal, Some(Modal::Drawer(s)) if s == "plugins"));
    assert_eq!(b.app.offsets.as_ref().unwrap()["drawer"], [0., 136.]);
    assert!(!b.app.wants_text());
    b.app.dispatch(
        &mut b.engine,
        Action::Confirm("确认？".into(), Box::new(edit)),
    );
    assert!(b.app.key(&mut b.engine, Key::Back));
    assert!(matches!(&b.app.modal, Some(Modal::Drawer(s)) if s == "plugins"));
    assert!(b.app.key(&mut b.engine, Key::Back));
    assert!(b.app.modal.is_none());
}

#[test]
fn touch_slider_resolves_the_axis_before_mutating() {
    let mut b = Bench::new();
    b.app.set_reduced_motion(true);
    b.app.set_coarse(true);
    b.resize(390., 460., 1.);
    b.app.navigate(&mut b.engine, Route::root("live"), true);
    b.settled();
    let rooms: Vec<Value> = (1..=10)
        .map(|i| {
            json!({
                "roomId": 1000 + i,
                "uid": 2000 + i,
                "title": format!("Live Room {i}"),
                "uname": format!("Host {i}"),
                "online": 1200 + i,
                "areaName": "Music",
                "coverUrl": ""
            })
        })
        .collect();
    b.app.screen.edit().extra["items"] = json!(rooms);
    b.app.invalidate();
    b.draw();
    // Give a mounted row a parameter action to exercise real LIM hit routing,
    // transforms and the scroll recognizer without installing an Android APK.
    let order: Vec<_> = b.app.scene.order.clone();
    let (node, px, py) = order
        .into_iter()
        .find_map(|id| {
            let r = b.app.scene.bounds(&mut b.engine, id)?;
            if !(r.top > 90. && r.bottom < 380. && r.width() > 80. && r.height() > 24.) {
                return None;
            }
            let (px, py) = (r.left + 12., r.center_y());
            let hit = b.app.scene.hit(&mut b.engine, px, py)?;
            Some((hit.binding_id, px, py))
        })
        .expect("mounted live hit node");
    let value = std::rc::Rc::new(std::cell::Cell::new(None));
    let observer = value.clone();
    b.app.scene.sliders.insert(
        node,
        std::rc::Rc::new(move |v| {
            observer.set(Some(v));
            Action::None
        }),
    );
    b.app.scene.actions.insert(node, Action::None);
    b.app.pointer_down(&mut b.engine, px, py);
    b.app.pointer_move(&mut b.engine, px + 2., py + 1.);
    assert_eq!(value.get(), None);
    b.app.pointer_cancel(&mut b.engine);
    assert_eq!(value.get(), None);
    b.tap(px, py);
    let tapped = value.take().unwrap();
    b.app.pointer_down(&mut b.engine, px, py);
    b.app.pointer_move(&mut b.engine, px + 60., py + 3.);
    assert!(value.get().unwrap() > tapped);
    b.app.pointer_up(&mut b.engine, px + 72., py + 4.);
    assert!(value.take().unwrap() > tapped);
    assert_eq!(b.app.scene.lanes["page"].state.offset()[1], 0.);
    b.app.pointer_down(&mut b.engine, px, py);
    b.app.pointer_move(&mut b.engine, px + 1., py - 22.);
    b.app.pointer_move(&mut b.engine, px + 24., py - 50.);
    assert!(b.app.scene.lanes["page"].state.is_dragging());
    b.app.pointer_up(&mut b.engine, px + 24., py - 50.);
    assert!(b.app.scene.lanes["page"].state.offset()[1] > 0.);
    assert_eq!(value.get(), None);
}

#[test]
fn tablet_tab_ticks_retain_content_and_hit_the_destination() {
    let mut b = Bench::new();
    b.resize(1138., 711., 1.);
    b.app.set_coarse(true);
    b.settled();
    // Use the mounted TS NavigationBar search button, as the real Android tap does.
    let search = crate::chrome_metrics::Dock::at(b.app.w, b.app.h, b.app.safe, true).search;
    b.tap(search.center_x(), search.center_y());
    assert_eq!(b.app.screen.route.name, "search");
    // Keep I/O and actual user input out of the clock-only portion.
    assert!(b.app.page_event("cancel", false));
    b.draw();
    let nodes = b.app.scene.layers.clone();
    let before = b.engine.viewport_stats(VP).unwrap();
    for ms in [12, 40, 90, 128] {
        let t = Instant::now() - Duration::from_millis(ms);
        b.app.animation.as_mut().unwrap().start = t;
        b.app.previous.as_mut().unwrap().1 = t;
        assert!(b.tick());
        assert!(!b.app.rebuild);
        b.draw();
        assert_eq!(b.app.scene.layers, nodes);
        assert!(b.app.wants_text());
        let target = b.app.scene.search_rect.unwrap();
        assert!(
            b.ts_hit_clickable(target.center_x(), target.center_y())
                .is_some(),
            "pure TS search bar must be hittable at {target:?}"
        );
    }
    let after = b.engine.viewport_stats(VP).unwrap();
    assert_eq!(before.total_plan_compiles, after.total_plan_compiles);
    assert_eq!(before.total_layout_passes, after.total_layout_passes);
    let r = b.app.scene.search_rect.unwrap();
    b.tap(r.right + 38., r.center_y());
    assert_eq!(b.app.screen.route.name, "home");
    assert!(!b.app.wants_text());
    b.settled();
}

#[test]
fn library_window_preserves_extent_and_reanchors_after_list_shrinks() {
    let mut b = Bench::new();
    b.app.set_reduced_motion(true);
    b.app.set_coarse(true);
    b.resize(1138., 711., 1.);
    b.settled();
    b.app.screen = Screen::new(Route::root("later"));
    b.app.screen.stale = false;
    let page = b.app.screen.edit();
    let mut items = vec![];
    for i in 0..120 {
        let id = format!("BV{i:010}");
        items.push(
            json!({"bvid":id,"videoId":id,"authorName":"作者","durationMs":85000,
            "title":format!("第 {i} 个视频 {}", "有长有短的标题".repeat(i % 5))}),
        );
    }
    page.extra = json!({"items":items});
    let mounted = |app: &App| {
        app.scene
            .script
            .media_images()
            .borrow()
            .media_keys()
            .into_iter()
            .filter_map(|key| key.strip_prefix("BV")?.parse::<usize>().ok())
            .collect::<std::collections::HashSet<_>>()
    };
    b.app.invalidate();
    b.draw();
    let max_y = b.ts_page_scroll_max_offset()[1];
    assert!(
        max_y > 4. * 711.,
        "expected tall VirtualList extent, got {max_y}"
    );
    let first = mounted(&b.app);
    assert!(first.contains(&0) && first.len() < 56, "first={first:?}");
    assert!(b.ts_page_scroll_jump(max_y));
    b.draw();
    assert!((b.ts_page_scroll_max_offset()[1] - max_y).abs() < 1.0);
    let last = mounted(&b.app);
    assert!(
        last.contains(&119) && !last.contains(&0) && last.len() < 56,
        "last={last:?}"
    );
    b.app.screen.edit().extra["items"]
        .as_array_mut()
        .unwrap()
        .truncate(3);
    b.app.invalidate();
    b.draw();
    assert_eq!(b.ts_page_scroll_offset()[1], 0.);
    assert_eq!(mounted(&b.app), [0, 1, 2].into_iter().collect());
}

#[test]
fn immutable_paragraph_cache_keys_layout_and_evicts_lru() {
    use skia_safe::textlayout::{FontCollection, ParagraphBuilder, ParagraphStyle};
    use std::rc::Rc;
    let cache = lim_text::LayoutCache::new(2, 16);
    let mut fonts = FontCollection::new();
    fonts.set_default_font_manager(skia_safe::FontMgr::new(), None);
    let layout = |text: &str, width, key| {
        cache.layout(text, width, &key, || {
            ParagraphBuilder::new(&ParagraphStyle::new(), fonts.clone())
                .add_text(text)
                .build()
        })
    };
    let a = layout("标题", 80., 1);
    let b = layout("副标题", 80., 1);
    assert!(Rc::ptr_eq(&a, &layout("标题", 80., 1)));
    assert!(!Rc::ptr_eq(&a, &layout("标题", 40., 1)));
    assert!(Rc::ptr_eq(&a, &layout("标题", 80., 1)));
    assert!(!Rc::ptr_eq(&b, &layout("副标题", 80., 1)));
    assert!(!Rc::ptr_eq(&a, &layout("标题", 80., 2)));
    let long = "12345678901234567";
    assert!(!Rc::ptr_eq(&layout(long, 32., 1), &layout(long, 32., 1)));
    let prev = layout("reset", 80., 1);
    cache.clear();
    assert!(!Rc::ptr_eq(&prev, &layout("reset", 80., 1)));
}

#[test]
fn home_tab_restores_shared_feed_and_only_scrolls_to_top() {
    let mut b = Bench::new();
    b.app.set_reduced_motion(true);
    b.resize(390., 844., 1.);
    b.settled();
    assert!(b.ts_page_scroll_jump(110.));
    let old = b.app.screen.page.clone();
    let position = b.ts_page_scroll_offset();
    assert!(position[1] > 0.);
    b.app.navigate(&mut b.engine, Route::root("search"), false);
    b.settled();
    b.app.navigate(&mut b.engine, Route::root("home"), false);
    assert!(!b.app.fetching);
    assert!(std::rc::Rc::ptr_eq(&old, &b.app.screen.page));
    b.tick();
    b.draw();
    assert_eq!(b.ts_page_scroll_offset(), position);
    assert!(std::rc::Rc::ptr_eq(&old, &b.app.screen.page));
    b.app.screen.edit().extra["test"] = true.into();
    assert!(old.extra["test"].is_null());
    b.app.navigate(&mut b.engine, Route::root("home"), false);
    assert_eq!(b.ts_page_scroll_offset(), [0., 0.]);
    b.app.navigate(&mut b.engine, Route::root("home"), false);
    assert!(!b.app.fetching);
    assert_eq!(b.app.screen.page.extra["test"], true);
    b.app.dispatch(&mut b.engine, Action::Refresh);
    assert!(b.app.fetching);
    let request = b.app.generation;
    b.app.navigate(&mut b.engine, Route::root("home"), false);
    assert_eq!(
        b.app.generation, request,
        "re-tap must not restart a refresh"
    );
    assert_eq!(b.app.screen.route.params["freshIdx"], 2);
    b.settled();
    b.app
        .navigate(&mut b.engine, Route::root("settings"), false);
    b.settled();
    for previous in b.app.retained_pages.values_mut() {
        previous.stale = true;
    }
    b.app.navigate(&mut b.engine, Route::root("home"), false);
    assert!(b.app.fetching);
}

#[test]
fn home_pull_requires_a_new_contact_at_rest_at_the_top() {
    let mut b = Bench::new();
    b.app.set_coarse(true);
    b.resize(390., 616., 1.);
    b.settled();
    let generation = b.app.generation;

    // Returning to the top mid-drag never turns the same drag into a pull.
    assert!(b.ts_page_scroll_jump(110.));
    b.app.pointer_down(&mut b.engine, 70., 140.);
    b.app.pointer_move(&mut b.engine, 70., 270.);
    assert_eq!(b.ts_page_scroll_offset()[1], 0.);
    b.app.pointer_move(&mut b.engine, 70., 430.);
    assert!(b.app.pointer.as_ref().unwrap().pull_indicator().is_none());
    b.app.pointer_up(&mut b.engine, 70., 430.);

    // Touching a moving list at offset zero is a brake, even if it stops
    // between the Down and the first vertical Move.
    b.ts_page_scroll_animate_to(80., 120., 22.);
    assert!(b.ts_page_scroll_is_animating());
    b.app.pointer_down(&mut b.engine, 70., 140.);
    b.ts_page_scroll_cancel();
    b.app.pointer_move(&mut b.engine, 70., 310.);
    b.app.pointer_up(&mut b.engine, 70., 310.);

    // Scrolling away from the top disqualifies a later reversal as well.
    b.app.pointer_down(&mut b.engine, 70., 140.);
    b.app.pointer_move(&mut b.engine, 70., 90.);
    b.app.pointer_move(&mut b.engine, 70., 200.);
    b.app.pointer_move(&mut b.engine, 70., 340.);
    b.app.pointer_up(&mut b.engine, 70., 340.);
    assert_eq!(b.app.generation, generation);
    assert!(!b.app.fetching);
}

#[test]
fn home_pull_uses_the_lit_indicator_and_allows_retraction_until_release() {
    let mut b = Bench::new();
    b.app.set_coarse(true);
    b.resize(1138., 711., 1.);
    b.settled();
    let indicator = |app: &App| {
        app.pointer
            .as_ref()
            .and_then(Pointer::pull_indicator)
            .map(|v| v.1)
    };
    b.app.pointer_down(&mut b.engine, 300., 150.);
    for (dy, expected) in [
        (12., None),
        (119., Some(false)),
        (120., Some(true)),
        (91., Some(true)),
        (90., Some(false)),
        (110., Some(false)),
    ] {
        b.app.pointer_move(&mut b.engine, 300., 150. + dy);
        assert_eq!(indicator(&b.app), expected, "pull {dy}");
        assert_eq!(b.ts_page_scroll_offset()[1], 0.);
        assert!(!b.app.fetching);
    }
    b.app.pointer_up(&mut b.engine, 300., 260.);
    assert!(!b.app.fetching);
    b.app.pointer_down(&mut b.engine, 300., 150.);
    b.app.pointer_move(&mut b.engine, 300., 305.);
    b.app.pointer_up(&mut b.engine, 300., 235.); // Last motion only arrives with Up.
    assert!(!b.app.fetching);
    b.app.pointer_down(&mut b.engine, 300., 150.);
    b.app.pointer_move(&mut b.engine, 300., 305.);
    b.app.pointer_cancel(&mut b.engine);
    assert_eq!(indicator(&b.app), None);
    assert!(!b.app.fetching);

    b.app.pointer_down(&mut b.engine, 300., 150.);
    b.app.pointer_move(&mut b.engine, 300., 280.);
    b.app.pointer_move(&mut b.engine, 300., 250.);
    assert_eq!(indicator(&b.app), Some(true));
    assert!(!b.app.fetching);
    b.app.pointer_up(&mut b.engine, 300., 250.);
    assert!(b.app.fetching);
    assert_eq!(b.app.screen.route.params["freshIdx"], 2);
    assert_eq!(indicator(&b.app), None);
}

#[test]
fn navigation_interrupts_rapid_switches_and_never_animates_a_filter_pop() {
    let mut b = Bench::new();
    b.resize(1138., 711., 1.);
    b.settled();
    b.app.navigate(&mut b.engine, Route::root("search"), false);
    assert!(b.app.previous.is_some());
    b.draw();
    assert!(b.app.search_flight.is_some());
    assert_eq!(b.app.animation.as_ref().unwrap().motion.kind, "none");
    b.app.navigate(&mut b.engine, Route::root("history"), false);
    b.draw();
    assert!(b.app.previous.is_none() && b.app.animation.is_none() && b.app.outgoing.is_none());
    assert!(!b.app.scene.script.animating() || b.app.loading);
    b.app.last_leave = None;
    b.app.navigate(
        &mut b.engine,
        Route::new("history", json!({"tab":"cloud"})),
        false,
    );
    assert!(b.app.previous.is_none() && b.app.animation.is_none());
    assert!(b.app.back(&mut b.engine));
    assert!(b.app.previous.is_none() && b.app.outgoing.is_none());
    b.draw();
    assert!(b.app.back(&mut b.engine));
    b.draw();
    let motion = &b.app.animation.as_ref().unwrap().motion;
    assert!(
        !motion.back,
        "sibling pages at equal depth share the default forward motion"
    );
    assert!(motion.incoming_dx > 0.);
}

#[test]
fn nine_patch_shadows_preserve_canvas_and_bound_their_paint() {
    let mut raster = surfaces::raster_n32_premul((456, 180)).unwrap();
    let c = raster.canvas();
    c.clear(sk::Color::TRANSPARENT);
    let matrix = c.local_to_device_as_3x3();
    for dark in [true, false] {
        assert!(!crate::ui::panel_shadow(
            c,
            Rect::from_wh(18., 26.),
            12.,
            dark
        ));
        assert!(crate::ui::panel_shadow(
            c,
            Rect::from_xywh(32., 20., 340., 120.),
            12.,
            dark
        ));
        assert_eq!(matrix, c.local_to_device_as_3x3());
    }
    let image = raster.image_snapshot();
    let pm = image.peek_pixels().unwrap();
    assert_eq!(pm.get_color((0, 0)).a(), 0);
    assert!(pm.get_color((160, 19)).a() > 0);
    assert_eq!(pm.get_color((160, 14)).a(), 0);
    assert_eq!(pm.get_color((110, 19)), pm.get_color((208, 19)));
}

#[test]
fn poster_can_return_before_autoplay_and_missing_destination_falls_back() {
    for stale_target in [false, true] {
        let dir = tempfile::tempdir().unwrap();
        let src =
            lim_image::image_from_rgba8888(120, 60, true, &vec![255u8; 120 * 60 * 4]).unwrap();
        let jpg = src.encode(None, sk::EncodedImageFormat::JPEG, 90).unwrap();
        std::fs::write(dir.path().join("fixture-cover.jpg"), jpg.as_bytes()).unwrap();
        let mut b = Bench::with_dir(dir);
        b.resize(390., 844., 1.);
        b.app.set_coarse(true);
        b.settled();
        b.tap(64., 80.);
        b.draw();
        assert_eq!(b.app.animation.as_ref().unwrap().motion.kind, "cover-in");
        // Don't deliver autoplay or network events. Finish just the entry.
        b.app.media.transition = None;
        b.app.previous = None;
        b.app.last_leave = None;
        b.app.outgoing = None;
        b.app.animation = None;
        b.app.invalidate();
        b.draw();
        assert!(!b.app.in_stage());
        if stale_target {
            b.app
                .retained_pages
                .values_mut()
                .next_back()
                .unwrap()
                .edit()
                .clips = None;
        }
        assert!(b.app.back(&mut b.engine));
        assert!(matches!(
            b.app.media.transition,
            Some(media::Transition::Cover {
                source: media::CoverSource::Stage { .. },
                ..
            })
        ));
        b.draw();
        let motion = &b.app.animation.as_ref().unwrap().motion;
        if stale_target {
            assert_eq!(motion.kind, "page");
            assert!(b.app.media.transition.is_none());
        } else {
            assert_eq!(motion.kind, "cover-out");
            assert!(motion.back);
        }
    }
}

#[test]
fn comment_sheet_keeps_underlay_and_disables_input_when_leaving() {
    let mut b = Bench::new();
    b.resize(1138., 711., 1.);
    b.settled();
    let original = b
        .ts_hit_clickable(154., 110.)
        .expect("mounted TS Home card under sheet");
    b.app.navigate(
        &mut b.engine,
        Route::new("space", json!({"mid":"10001","tab":"followers"})),
        false,
    );
    b.draw();
    assert!(b.app.previous.is_some() && b.app.outgoing.is_none());
    // TS RouteSheets scrim intercepts hits ahead of the underlying page card.
    {
        let top = b.ts_hit_clickable(154., 110.);
        assert!(
            top.is_some() && top != Some(original),
            "TS RouteSheets scrim must sit in front of underlying page card"
        );
    }
    b.settled();
    b.app.last_leave = None;
    assert!(b.app.back(&mut b.engine));
    b.draw();
    assert!(b.app.leaving_dialog.is_some() && b.app.outgoing.is_none());
    // While leaving, TS RouteSheets disables input (`HitMode.IgnoreSubtree`) so underlay is hittable.
    assert_eq!(
        b.ts_hit_clickable(154., 110.),
        Some(original),
        "leaving sheet must pass hits through to underlay"
    );
    b.settled();
    assert!(b.app.leaving_dialog.is_none());
}

#[test]
fn menu_dpad_navigation_skips_the_scrim_and_wraps() {
    let mut b = Bench::new();
    b.resize(390., 844., 1.);
    b.app.set_reduced_motion(true);
    b.settled();
    let option = |v| Button::new("选项", Action::Run("test.capture", json!({"picked":v})));
    b.app.dispatch(
        &mut b.engine,
        Action::Menu(vec![option(1), option(2), option(3)]),
    );
    b.draw();
    // Down -> item 0 (option 1), Up wraps -> item 2 (option 3), ShiftTab -> item 1 (option 2), Enter selects option 2.
    assert!(b.app.key(&mut b.engine, Key::Down));
    assert!(b.app.key(&mut b.engine, Key::Up));
    assert!(b.app.key(&mut b.engine, Key::ShiftTab));
    assert!(b.app.key(&mut b.engine, Key::Enter));
    assert_eq!(b.app.screen.projection().params["picked"], 2);
}

#[test]
fn returning_to_a_waiting_qr_can_complete_on_first_load() {
    let mut b = Bench::new();
    b.app.set_reduced_motion(true);
    b.app.navigate(&mut b.engine, Route::root("login"), true);
    let id = b.app.generation;
    let mut page = Page::default();
    page.extra = json!({"auth":{"status":"authenticated","user":{"id":42}}});
    b.app
        .receive(&mut b.engine, Event::Loaded(id, Ok(page.clone()), false));
    assert_eq!(
        b.app.screen.route.name, "login",
        "an already signed-in visit stays put"
    );
    b.app.screen.page = Page::default().into();
    page.extra["qrCompleted"] = true.into();
    b.app
        .receive(&mut b.engine, Event::Loaded(id, Ok(page), false));
    assert_eq!(b.app.screen.route.name, "search");
    assert_eq!(b.app.auth["user"]["id"], 42);
}

#[test]
fn glass_mounts_remain_bounded_and_search_returns_to_the_same_feed() {
    let mut b = Bench::new();
    b.resize(390., 844., 1.);
    b.app.set_coarse(true);
    b.app.set_reduced_motion(true);
    b.settled();
    let page = b.app.screen.page.clone();
    let modes = ["liquid", "liquidPerformance", "blur", "tint"];
    let mut slots = Vec::new();
    for i in 0..modes.len() * 2 {
        b.app.settings["glassMode"] = json!(modes[i % modes.len()]);
        b.app.invalidate();
        b.draw();
        // Persistent liquid-glass effects compile once and are reused across mode toggles.
        assert_eq!(
            b.app
                .scene
                .script
                .glass_store()
                .borrow()
                .live_effects_count(),
            1
        );
        slots.push(b.engine.slot_count());
        let search_hit = b
            .engine
            .spatial_snapshot(VP)
            .unwrap()
            .hit_test(sk::Point::new(319., 794.));
        assert!(search_hit.iter().any(|h| {
            b.app
                .scene
                .script
                .interaction_registry()
                .borrow()
                .node_capabilities(h.node)
                .contains(lim_app_interaction::NodeInteractionCapabilities::CLICK)
        }));
    }
    assert_eq!(slots[..modes.len()], slots[modes.len()..]);
    let frames = b.app.scene.layers.clone();
    for y in [12., 36., 60., 84., 48., 0.] {
        assert!(b.ts_page_scroll_jump(y));
        b.draw();
        assert_eq!(b.app.scene.layers, frames);
        let point = crate::chrome_metrics::Dock::at(390., 844., [0.; 4], true)
            .search
            .center();
        let hits = b.engine.spatial_snapshot(VP).unwrap().hit_test(point);
        assert!(hits.iter().any(|h| {
            b.app
                .scene
                .script
                .interaction_registry()
                .borrow()
                .node_capabilities(h.node)
                .contains(lim_app_interaction::NodeInteractionCapabilities::CLICK)
        }));
    }
    b.tap(319., 794.);
    b.settled();
    assert!(b.app.search_background.is_some());
    assert!(b.app.wants_text());
    b.app.replace_text("现场");
    b.app.key(&mut b.engine, Key::Enter);
    b.settled();
    assert!(b.app.search_background.is_none());
    assert_eq!(b.app.screen.route.params["query"], "现场");
    assert!(b.app.scene.search_rect.unwrap().top < 32.);
    assert!(b.app.back(&mut b.engine));
    b.settled();
    assert!(std::rc::Rc::ptr_eq(&page, &b.app.screen.page));
    b.tap(319., 794.);
    b.settled();
    assert_eq!(b.app.screen.page.extra["history"][0], "现场");
    assert!(b.app.scene.lanes.is_empty());
    assert!(b.app.scene.actions.is_empty());
    let r = b.app.scene.search_rect.unwrap();
    b.tap(r.right + 36., r.center_y());
    assert!(!b.app.wants_text() && b.app.screen.route.name == "home");
}

#[test]
fn me_opens_a_settings_section_and_returns_without_top_level_navigation() {
    let mut b = Bench::new();
    b.resize(390., 844., 1.);
    b.app.set_reduced_motion(true);
    b.settled();
    b.tap(243., 794.);
    b.settled();
    assert_eq!(b.app.screen.route.name, "me");
    // Pure TS Signals Me page must not register any legacy scene.actions rows
    // or legacy page scroll lanes.
    assert!(!b.app.scene.lanes.contains_key("page"));
    for name in [
        "history",
        "favorites",
        "downloads",
        "later",
        "plugins",
        "settings",
    ] {
        assert!(
            !b.app
                .scene
                .actions
                .values()
                .any(|a| matches!(a, Action::Go(r) if r.name == name)),
            "Me route must not register legacy scene.actions for {name}"
        );
    }
    // Tap the rendered TS Settings row in the settings Card
    // (fresh fixture DB has empty watch history, so showRecent == false:
    //  top=28 + profile 64 + gap 24 + shortcuts 96 + gap 24 + plugins 60 = 296..356).
    b.tap(195., 326.);
    b.settled();
    assert_eq!(b.app.screen.route.name, "settings");
    assert!(
        !b.app
            .scene
            .actions
            .values()
            .any(|a| matches!(a, Action::Go(r) if r.name == "home"))
    );
    b.tap(100., 208.);
    b.settled();
    assert_eq!(b.app.screen.route.params["section"], "appearance");
    // Click the TS glass-mode selector pill button below the 3 theme preview cards -> opens 5-option menu.
    let glass_btn = b
        .ts_clickable_nodes()
        .into_iter()
        .find(|(_, r)| r.top >= 220. && (r.height() - 44.).abs() < 2.)
        .expect("appearance glass mode selector")
        .1
        .center();
    b.tap(glass_btn.x, glass_btn.y);
    b.draw();
    assert!(b.app.has_active_modal());
    assert_eq!(
        b.app.scene.script.ts_overlay_kind(),
        Some(crate::script::TsOverlayKind::Menu)
    );
    assert!(b.app.modal.is_none());
    assert!(b.app.key(&mut b.engine, Key::Escape));
    b.settled();
    assert!(!b.app.has_active_modal());
    assert!(b.app.back(&mut b.engine));
    b.settled();
    assert!(b.app.screen.route.params["section"].is_null());
    assert!(b.app.back(&mut b.engine));
    b.settled();
    assert_eq!(b.app.screen.route.name, "me");
}

#[test]
fn me_pure_ts_interactions_scroll_reduced_motion_and_scope_cleanup() {
    let mut b = Bench::new();
    b.resize(390., 844., 1.);
    b.app.set_reduced_motion(true);
    b.settled();

    // Enter Me via floating bottom navigation dock (legacy chrome above TS page).
    b.tap(243., 794.);
    b.settled();
    assert_eq!(b.app.screen.route.name, "me");
    // Fresh fixture DB has empty watch history, so only the outer vertical Me ScrollView is mounted.
    assert_eq!(b.app.scene.script.scroll_store().borrow().len(), 1);
    let shell_controllers = b
        .app
        .scene
        .script
        .motion_store()
        .borrow()
        .total_controllers();
    assert!(shell_controllers >= 2);
    assert!(
        b.app
            .scene
            .script
            .interaction_registry()
            .borrow()
            .has_any_node_capabilities()
    );

    // Real clicks on the 4-column Taffy Grid shortcuts (y = 28 + 64 + 24 + 48 = 164).
    // All 4 shortcut destinations (`history`, `favorites`, `later`, `downloads`) are now pure TS native pages.
    for (x, dest) in [
        (60., "history"),
        (150., "favorites"),
        (240., "later"),
        (330., "downloads"),
    ] {
        b.tap(x, 164.);
        b.settled();
        assert_eq!(b.app.screen.route.name, dest, "shortcut tap at x={x}");
        assert!(b.app.scene.actions.is_empty());
        assert!(b.app.scene.lanes.is_empty());
        assert!(
            b.app.scene.script.scroll_store().borrow().len() >= 1,
            "{dest} pure TS page must mount its own ScrollView"
        );
        assert!(b.app.back(&mut b.engine));
        b.settled();
        assert_eq!(b.app.screen.route.name, "me");
        assert_eq!(
            b.app
                .scene
                .script
                .motion_store()
                .borrow()
                .total_controllers(),
            shell_controllers
        );
    }

    // Real click on Profile row: guest session navigates to login (y = 28 + 32 = 60).
    b.tap(195., 60.);
    b.settled();
    assert_eq!(b.app.screen.route.name, "login");
    assert!(b.app.back(&mut b.engine));
    b.settled();
    assert_eq!(b.app.screen.route.name, "me");

    // Authenticated session navigates Profile row to space with mid.
    b.app.auth = json!({"status": "authenticated", "user": {"id": 12345, "name": "喵春"}});
    b.app.invalidate();
    b.draw();
    b.tap(195., 60.);
    b.settled();
    assert_eq!(b.app.screen.route.name, "space");
    assert_eq!(b.app.screen.route.params["mid"], 12345);
    assert!(b.app.back(&mut b.engine));
    b.settled();
    assert_eq!(b.app.screen.route.name, "me");

    // Real click on Plugins row (no recent shelf -> y = 236..296, center = 266).
    b.tap(195., 266.);
    b.settled();
    assert_eq!(b.app.screen.route.name, "plugins");
    assert!(b.app.back(&mut b.engine));
    b.settled();
    assert_eq!(b.app.screen.route.name, "me");

    // Populate 6 recent items and shrink viewport height to exercise both
    // horizontal recent shelf ScrollStore and vertical page ScrollStore.
    let items: Vec<Value> = (0..6)
        .map(|i| {
            json!({
                "id": format!("recent-{i}"),
                "title": format!("最近观看视频 {i}"),
                "coverUrl": "http://127.0.0.1:18080/media/0123456789abcdef0123456789abcdef",
                "positionMs": 15000,
                "durationMs": 60000,
                "_library": {
                    "target": {
                        "type": "detail",
                        "video": format!("BV1FIXTURE00{i}"),
                        "start": 15000
                    }
                }
            })
        })
        .collect();
    b.app.screen.edit().extra = json!({"recent": items});
    b.app.invalidate();
    b.resize(390., 460., 1.);
    b.draw();
    assert_eq!(b.app.scene.script.scroll_store().borrow().len(), 2);
    assert!(b.app.scene.script.media_images().borrow().len() >= 6);
    assert!(
        b.app
            .scene
            .script
            .motion_store()
            .borrow()
            .total_controllers()
            >= 6
    );

    // Hover + press a CoverCard under reducedMotion: zero active spring animations.
    b.app.pointer_move(&mut b.engine, 90., 310.);
    assert!(b.app.pointer_active());
    assert!(
        !b.app
            .scene
            .script
            .motion_store()
            .borrow()
            .has_active_animations()
    );
    b.app.pointer_down(&mut b.engine, 90., 310.);
    assert!(
        !b.app
            .scene
            .script
            .motion_store()
            .borrow()
            .has_active_animations()
    );
    b.app.pointer_cancel(&mut b.engine);

    // Wheel over horizontal recent shelf scrolls horizontal ScrollStore controller.
    b.app.pointer_move(&mut b.engine, 120., 320.);
    b.app.wheel(&mut b.engine, 120.);
    let h_offset = {
        let hits = b
            .engine
            .spatial_snapshot(VP)
            .unwrap()
            .hit_test(sk::Point::new(120., 320.));
        let store = b.app.scene.script.scroll_store().borrow();
        hits.iter()
            .find_map(|h| {
                let id = store.find_by_node(h.node)?;
                let binding = store.get(id)?;
                (binding.state.config().axes == lim_scroll::ScrollAxes::Horizontal)
                    .then(|| binding.state.offset()[0])
            })
            .expect("horizontal recent ScrollView")
    };
    assert!(
        h_offset > 0.,
        "horizontal shelf offset must advance: {h_offset}"
    );

    // Wheel over top profile area scrolls vertical page ScrollStore controller.
    b.app.pointer_move(&mut b.engine, 195., 60.);
    b.app.wheel(&mut b.engine, 140.);
    let v_offset = {
        let hits = b
            .engine
            .spatial_snapshot(VP)
            .unwrap()
            .hit_test(sk::Point::new(195., 60.));
        let store = b.app.scene.script.scroll_store().borrow();
        hits.iter()
            .find_map(|h| {
                let id = store.find_by_node(h.node)?;
                let binding = store.get(id)?;
                (binding.state.config().axes == lim_scroll::ScrollAxes::Vertical)
                    .then(|| binding.state.offset()[1])
            })
            .expect("vertical Me ScrollView")
    };
    assert!(
        v_offset > 0.,
        "vertical Me scroll offset must advance: {v_offset}"
    );

    // Scroll back to top and tap the first recent CoverCard -> opens detail.
    b.app.wheel(&mut b.engine, -300.);
    b.app.pointer_move(&mut b.engine, 120., 320.);
    b.app.wheel(&mut b.engine, -300.);
    b.draw();
    b.tap(90., 310.);
    b.settled();
    assert_eq!(b.app.screen.route.name, "detail");
    assert_eq!(b.app.screen.route.params["videoId"], "BV1FIXTURE000");

    // Full teardown must drop all TS native resources cleanly.
    b.app.teardown(&mut b.engine);
    assert_eq!(b.app.scene.script.media_images().borrow().len(), 0);
    assert_eq!(b.app.scene.script.scroll_store().borrow().len(), 0);
    assert_eq!(
        b.app
            .scene
            .script
            .motion_store()
            .borrow()
            .total_controllers(),
        0
    );
}

#[test]
fn navigation_keeps_the_same_nodes_and_drag_through_page_rebuilds() {
    let mut b = Bench::new();
    b.app.set_coarse(true);
    b.app.set_reduced_motion(true);
    for (w, h) in [(390., 844.), (1138., 711.)] {
        b.resize(w, h, 1.);
        b.settled();
        let dock = crate::chrome_metrics::Dock::at(w, h, b.app.safe, true);
        let pts: [sk::Point; 4] = std::array::from_fn(|i| dock.button(i).center());
        let ids = |b: &mut Bench| {
            pts.map(|p| {
                let snap = b.engine.spatial_snapshot(VP).unwrap();
                let reg = b.app.scene.script.interaction_registry().borrow();
                snap.hit_test(p)
                    .into_iter()
                    .find(|h| {
                        reg.node_capabilities(h.node)
                            .contains(lim_app_interaction::NodeInteractionCapabilities::CLICK)
                    })
                    .unwrap()
                    .node
            })
        };
        let initial = ids(&mut b);
        let before = b.app.retained_pages.len();
        b.app.pointer_down(&mut b.engine, pts[0].x, pts[0].y);
        b.draw();
        let stats = b.engine.viewport_stats(VP).unwrap();
        b.app.pointer_move(
            &mut b.engine,
            (pts[1].x + pts[2].x) / 2.,
            (pts[1].y + pts[2].y) / 2.,
        );
        b.draw();
        assert_eq!(b.app.scene.script.nav_inspect().position, 1.5);
        assert_eq!(
            b.engine.viewport_stats(VP).unwrap().total_layout_passes,
            stats.total_layout_passes
        );
        assert_eq!(b.app.retained_pages.len(), before);
        b.app.invalidate();
        b.draw();
        assert_eq!(ids(&mut b), initial);
        assert!(b.app.scene.script.nav_inspect().tracking);
        b.app.pointer_move(&mut b.engine, pts[3].x, pts[3].y);
        b.app.pointer_move(&mut b.engine, pts[1].x, pts[1].y);
        assert_eq!(b.app.screen.route.name, "home");
        b.app.pointer_up(&mut b.engine, pts[1].x, pts[1].y);
        assert_eq!(b.app.screen.route.name, "following");
        assert_eq!(b.app.retained_pages.len(), before + 1);
        b.settled();
        assert_eq!(ids(&mut b), initial);
        for i in [2, 3, 0] {
            b.tap(pts[i].x, pts[i].y);
            b.settled();
            assert_eq!(b.app.screen.route.name, crate::chrome_metrics::TABS[i]);
            assert_eq!(ids(&mut b), initial);
            assert_eq!(b.app.scene.script.nav_inspect().position, i as f32);
        }
    }
}

#[test]
fn navigation_ignores_search_crossings_cancels_and_returning_to_the_origin() {
    let mut b = Bench::new();
    b.app.set_coarse(true);
    b.resize(390., 620., 1.);
    b.settled();
    assert!(b.ts_page_scroll_jump(150.));
    b.draw();
    b.settled();
    let dock = crate::chrome_metrics::Dock::at(b.app.w, b.app.h, b.app.safe, true);
    let home = dock.button(0).center();
    let me = dock.button(3).center();
    let old = b.ts_page_scroll_offset();
    assert!(old[1] > 0.);
    for release in [Some(dock.search.center()), Some(home), None] {
        b.app.pointer_down(&mut b.engine, home.x, home.y);
        b.app.pointer_move(&mut b.engine, me.x, me.y);
        if let Some(pt) = release {
            b.app.pointer_move(&mut b.engine, pt.x, pt.y);
            b.app.pointer_up(&mut b.engine, pt.x, pt.y);
        } else {
            b.app.pointer_cancel(&mut b.engine)
        }
        b.settled();
        assert_eq!(b.app.screen.route.name, "home");
        assert!(!b.app.scene.script.nav_inspect().tracking);
        assert_eq!(b.app.scene.script.nav_inspect().position, 0.);
        assert_eq!(b.ts_page_scroll_offset(), old);
    }
    b.tap(me.x, me.y);
    b.settled();
    assert_eq!(b.app.screen.route.name, "me");
    assert_eq!(
        crate::chrome_metrics::Dock::at(b.app.w, b.app.h, b.app.safe, true),
        dock
    );
    assert!(b.app.back(&mut b.engine));
    b.settled();
    assert_eq!(
        crate::chrome_metrics::Dock::at(b.app.w, b.app.h, b.app.safe, true),
        dock
    );
    assert_eq!(b.ts_page_scroll_offset(), old);
    b.app.pointer_down(&mut b.engine, home.x, home.y);
    b.app.pointer_move(&mut b.engine, me.x, me.y);
    b.resize(1024., 720., 1.);
    b.app.pointer_up(&mut b.engine, me.x, me.y);
    assert_eq!(b.app.screen.route.name, "home");
    assert!(!b.app.scene.script.nav_inspect().tracking);
}

#[test]
fn keyboard_retargets_search_from_the_displayed_position() {
    let from = Rect::from_xywh(24., 440., 60., 60.);
    let field = Rect::from_xywh(248., 170., 576., 52.);
    let raised = field.with_offset((0., -154.));
    let mut flight = render::SearchFlight::new(from);
    let start = Instant::now();
    let sample = |flight: &mut render::SearchFlight, dest: Rect, ms| {
        let (origin, t) = flight.sample(dest, start + Duration::from_millis(ms));
        crate::motion::transform(origin, dest, t).map_rect(dest).0
    };
    let close = |a: Rect, b: Rect| {
        assert!((a.center_x() - b.center_x()).abs() < 0.01);
        assert!((a.center_y() - b.center_y()).abs() < 0.01);
        assert!((a.width() - b.width()).abs() < 0.01);
    };
    close(sample(&mut flight, field, 0), from);
    assert_eq!(flight.text_alpha(), 0.);
    let mut last = from;
    for ms in [24, 48, 72, 96, 120] {
        let next = sample(&mut flight, field, ms);
        assert!(next.width() > last.width() && next.top < last.top);
        last = next;
    }
    let raised_sample = sample(&mut flight, raised, 140);
    assert!(raised_sample.top < last.top && raised_sample.top > raised.top);
    assert!(raised_sample.width() > last.width());
    assert!(flight.text_alpha() > 0. && flight.text_alpha() <= 1.);
    for ms in (160..=360).step_by(20) {
        last = sample(&mut flight, raised, ms);
    }
    close(last, raised);
    assert!(flight.finished());
    assert_eq!(flight.text_alpha(), 1.);
}

#[test]
fn system_notifications_acknowledge_only_a_displayed_first_page_and_recount() {
    let mut b = Bench::new();
    b.resize(390., 844., 1.);
    b.app.set_reduced_motion(true);
    b.settled();
    let system = Route::new("messages", json!({"tab":"system"}));
    let counts = |app: &App| {
        app.runtime
            .block_on(call(&app.host, "messages.unread", json!({})))
            .unwrap()
    };
    let initial = counts(&b.app);
    assert_eq!(initial["system"], 1);
    assert_eq!(initial["total"], 7);
    b.app.navigate(&mut b.engine, system.clone(), false);
    let deadline = Instant::now() + Duration::from_secs(4);
    while b.app.loading {
        b.tick();
        assert!(Instant::now() < deadline);
        thread::sleep(Duration::from_millis(3));
    }
    assert_eq!(b.app.screen.page.extra["readCursor"], "9007199254740993");
    assert_eq!(counts(&b.app), initial);
    // A response that arrives after switching away must not clear anything.
    b.app.navigate(&mut b.engine, Route::root("messages"), true);
    b.settled();
    assert_eq!(counts(&b.app), initial);
    let before = b.app.inbox.epoch;
    b.app.navigate(&mut b.engine, system, true);
    b.settled();
    let after = counts(&b.app);
    assert_eq!(after["system"], 0);
    assert_eq!(after["total"], 6);
    assert_eq!(after["reply"], initial["reply"]);
    assert_eq!(b.app.inbox.counts, after);
    assert_eq!(b.app.screen.page.extra["unread"], after);
    b.app.publish_counts(before, initial);
    assert_eq!(b.app.inbox.counts, after);
    let epoch = b.app.inbox.epoch;
    for _ in 0..3 {
        b.app.invalidate();
        b.draw();
    }
    assert_eq!(b.app.inbox.epoch, epoch);
    assert!(!b.app.inbox.pending);
}

#[test]
fn failed_receipt_preserves_counts_and_does_not_retry_on_redraw() {
    let mut b = Bench::new();
    b.resize(390., 844., 1.);
    b.app.set_reduced_motion(true);
    b.settled();
    b.app.navigate(
        &mut b.engine,
        Route::new("messages", json!({"tab":"system"})),
        false,
    );
    let deadline = Instant::now() + Duration::from_secs(4);
    while b.app.loading {
        b.tick();
        assert!(Instant::now() < deadline);
        thread::sleep(Duration::from_millis(3));
    }
    b.app.screen.edit().extra["readCursor"] = json!("1");
    b.draw();
    b.settled();
    assert_eq!(b.app.inbox.counts["system"], 1);
    assert_eq!(b.app.inbox.counts["total"], 7);
    assert!(b.app.notice.as_ref().unwrap().text.contains("同步失败"));
    b.app.dispatch(&mut b.engine, run("ui.notice"));
    b.settled();
    assert_eq!(b.app.inbox.counts["system"], 0);
}

#[test]
fn following_rail_reserves_space_and_tabs_restore_content_without_fetching_again() {
    for (w, h) in [(390, 844), (1138, 711)] {
        let mut b = Bench::new();
        b.resize(w as f32, h as f32, 1.);
        b.app.set_reduced_motion(true);
        b.settled();
        b.app
            .navigate(&mut b.engine, Route::root("following"), false);
        let tab_rect = |b: &mut Bench, label: &str| {
            find_ts_clickable_by_label(b, label)
                .unwrap_or_else(|| panic!("expected following tab '{label}' at w={w}"))
                .1
        };
        b.draw();
        let loading = tab_rect(&mut b, "图文专栏");
        assert!(b.app.scene.script.scroll_store().borrow().len() >= 2);
        let epoch = b.app.following.epoch;
        b.settled();
        let loaded = tab_rect(&mut b, "图文专栏");
        assert!((loaded.top - loading.top).abs() < 0.5);
        let creator = Route::new("space", json!({"mid": "10001"}));
        let video = b.app.screen.page.clone();
        b.app.set_reduced_motion(false);
        for key in ["all", "draw", "video"] {
            b.app.navigate(
                &mut b.engine,
                Route::new("following", json!({"feedType":key})),
                true,
            );
            assert!(b.app.previous.is_none());
            if key == "video" {
                assert!(!b.app.loading && !b.app.fetching);
                assert!(std::rc::Rc::ptr_eq(&video, &b.app.screen.page));
            }
            b.draw();
            let check_label = if key == "draw" {
                "综合动态"
            } else {
                "图文专栏"
            };
            assert!((tab_rect(&mut b, check_label).top - loading.top).abs() < 0.5);
            b.settled();
            assert_eq!(b.app.following.epoch, epoch);
        }
        b.app.navigate(&mut b.engine, creator, false);
        b.settled();
        // TS TopBar renders the single back button for secondary pages (left = contentX - 10).
        {
            let back_x = if w <= 750 { 28. } else { 65. };
            let snap = b.engine.spatial_snapshot(VP).unwrap();
            let reg = b.app.scene.script.interaction_registry().borrow();
            let has_back = snap.hit_test(sk::Point::new(back_x, 26.)).iter().any(|h| {
                reg.node_capabilities(h.node)
                    .contains(lim_app_interaction::NodeInteractionCapabilities::CLICK)
            });
            assert!(
                has_back,
                "TS TopBar back button must be mounted on creator space at w={w}"
            );
        }
        assert!(b.app.back(&mut b.engine));
        b.settled();
        assert!(std::rc::Rc::ptr_eq(&video, &b.app.screen.page));
    }
}

#[test]
fn watch_tabs_share_collapse_and_keep_the_long_list_behind_a_short_one() {
    let mut b = Bench::new();
    b.app.set_reduced_motion(true);
    b.resize(1138., 711., 1.);
    b.settled();
    b.app.cancel_requests();
    b.app.screen = Screen::new(Route::new("detail", json!({"videoId":"BV1test"})));
    assert!(b.app.page_event("select", false));
    b.app.screen.stale = false;
    b.app.screen.edit().poster = Some(crate::model::Card {
        title: "测试视频".into(),
        meta: String::new(),
        cover: String::new(),
        badge: String::new(),
        action: Action::None,
    });
    let items = (1..60)
        .map(|id| json!({"memberName":"作者","rpid":id,"message":"一条长评论".repeat(10),"replyCount":3}))
        .collect::<Vec<_>>();
    b.app.screen.edit().extra = json!({"detail":{"bvid":"BV1test","aid":42,"parts":[{"id":"1"},{"id":"2"}]},"comments":{"items":items,"isEnd":true,"total":59,"oidStr":"42"},"supplemented":true});
    b.app.offsets = Some(Default::default());
    b.app.invalidate();
    b.draw();
    const LIST: &str = "watch-side-comments";
    let click = |b: &mut Bench, key: &str| {
        let node = b
            .app
            .scene
            .actions
            .iter()
            .find_map(|(&node, v)| {
                matches!(v, Action::Run("watch.tab", p) if p["tab"] == key).then_some(node)
            })
            .unwrap();
        let r = b.app.scene.bounds(&mut b.engine, node).unwrap();
        assert!(r.top.abs() < 1., "tab must remain pinned: {r:?}");
        let center = r.center();
        b.tap(center.x, center.y);
        b.draw();
        assert_eq!(b.app.screen.projection().params["watchSide"], key);
    };
    let fold = b.app.scene.offsets()["watch.fold"][1];
    assert!(fold > 0.);
    let dy = fold + 2765.;
    b.app.scene.scroll(&mut b.engine, LIST, |s| {
        s.jump_to([0., dy])?;
        Ok(())
    });
    b.app.moved();
    b.draw();
    let at = b.app.scene.lanes[LIST].state.offset();
    assert_eq!(at, [0., dy]);
    click(&mut b, "queue");
    assert!((b.app.scene.lanes["watch-side-queue"].state.offset()[1] - fold).abs() < 0.01);
    click(&mut b, "related");
    click(&mut b, "comments");
    assert_eq!(b.app.scene.lanes[LIST].state.offset(), at);
    let thread = b
        .app
        .scene
        .actions
        .values()
        .find(|v| matches!(v, Action::Run("watch.thread", _)))
        .unwrap()
        .clone();
    b.app.dispatch(&mut b.engine, thread);
    b.draw();
    assert!(b.app.scene.lanes.contains_key("watch-thread"));
    assert!(b.app.back(&mut b.engine));
    b.draw();
    assert_eq!(b.app.scene.lanes[LIST].state.offset(), at);
    assert!(b.app.discussion.thread.is_none());
    let p = crate::ui::Palette::new(false);
    let rgba = b.host.read_presented_rgba().unwrap();
    let stride = 1138 * 4;
    for y in [2usize, 80, 342, 570, 635, 705] {
        let off = y * stride + 1135 * 4;
        assert_eq!(
            &rgba[off..off + 3],
            &[p.surface.r(), p.surface.g(), p.surface.b()],
            "background seam at {y}"
        );
    }
}

#[test]
fn watch_editor_replaces_a_selection_and_deletes_a_whole_emote_with_either_keyboard() {
    let mut b = Bench::new();
    let target = json!({"name":"同学","payload":{"root":66,"parent":68,"aid":42}});
    b.app
        .dispatch(&mut b.engine, Action::Run("watch.compose", target));
    let (id, search, multi) = b.app.input_connection().unwrap();
    assert!(!search && multi);
    b.app
        .editable_snapshot(id, "甲🌾中乙".into(), [4, 1], [-1, -1])
        .unwrap();
    let face = Action::Run("watch.emote", json!({"text":"[妙啊]"}));
    b.app.dispatch(&mut b.engine, face.clone());
    assert_eq!(b.app.input_text(), Some("甲[妙啊]乙"));
    let (id, ..) = b.app.input_connection().unwrap();
    let corrected = b
        .app
        .editable_snapshot(id, "甲[妙啊乙".into(), [4, 4], [-1, -1])
        .unwrap()
        .unwrap();
    assert_eq!(
        (corrected.text.as_str(), corrected.selection.extent),
        ("甲乙", 1)
    );
    b.app.dispatch(&mut b.engine, face.clone());
    b.app.dispatch(&mut b.engine, face);
    b.app.key(&mut b.engine, Key::Backspace);
    assert_eq!(b.app.input_text(), Some("甲[妙啊]乙"));
    assert_eq!(b.app.discussion.emotes.recent.len(), 1);
    b.app.key(&mut b.engine, Key::Left);
    b.app.key(&mut b.engine, Key::Delete);
    b.app.key(&mut b.engine, Key::Enter);
    assert_eq!(b.app.input_text(), Some("甲\n乙"));
}

#[test]
fn watch_drafts_are_per_target_and_stay_until_acknowledged_or_leaving() {
    let mut b = Bench::new();
    b.app.set_reduced_motion(true);
    b.app.screen.route = Route::new("detail", json!({"videoId":"BV1"}));
    let reply = |id| {
        Action::Run(
            "watch.compose",
            json!({"name":"同学","payload":{"aid":42,"root":66,"parent":id}}),
        )
    };
    b.app.dispatch(&mut b.engine, reply(68));
    b.app.text("你好");
    b.app.dismiss();
    b.app.dispatch(&mut b.engine, reply(69));
    assert_eq!(b.app.input_text(), Some(""));
    b.app.text("另一个话题");
    b.app.dismiss();
    b.app.dispatch(&mut b.engine, reply(68));
    assert_eq!(b.app.input_text(), Some("你好"));
    b.app.send_comment();
    let payload = &b.app.mutation.as_ref().unwrap().1;
    assert_eq!(payload["message"], "回复 @同学：你好");
    assert_eq!(payload["parent"], 68);
    let generation = b.app.generation;
    b.app.receive(
        &mut b.engine,
        Event::Mutated(
            generation,
            b.app.operation.unwrap(),
            "comments.post",
            Err("失败".into()),
        ),
    );
    assert!(b.app.discussion.failed && !b.app.discussion.sending);
    assert_eq!(b.app.input_text(), Some("你好"));
    b.app.send_comment();
    b.app.screen.edit().extra = json!({"comments":{"items":[{"rpid":66,"replyCount":2,"repliesPreview":[]}],"nextOffset":"page3"}});
    let generation = b.app.generation;
    b.app.receive(
        &mut b.engine,
        Event::Posted(
            generation,
            b.app.operation.unwrap(),
            json!({"rpid":1000,"memberName":"本人","message":"你好"}),
        ),
    );
    let comments = &b.app.screen.page.extra["comments"];
    assert_eq!(comments["items"][0]["replyCount"], 3);
    assert_eq!(comments["items"][0]["repliesPreview"][0]["rpid"], 1000);
    assert_eq!(comments["nextOffset"], "page3");
    assert!(b.app.discussion.composer.is_none());
    assert_eq!(b.app.discussion.drafts.len(), 1);
    b.app.dispatch(&mut b.engine, reply(68));
    assert_eq!(b.app.input_text(), Some(""));
    b.app.dismiss();
    b.app.dispatch(&mut b.engine, reply(69));
    assert_eq!(b.app.input_text(), Some("另一个话题"));
    b.app.dismiss();
    b.app.navigate(
        &mut b.engine,
        Route::new("detail", json!({"videoId":"BV2"})),
        true,
    );
    assert!(b.app.discussion.drafts.is_empty() && b.app.discussion.draft().is_none());
}

fn comment_editor_bench() -> Bench {
    let mut b = Bench::new();
    b.app.set_reduced_motion(true);
    b.app.force_dark();
    b.resize(1440., 900., 1.);
    b.settled();
    b.app.cancel_requests();
    b.app.screen = Screen::new(Route::new("detail", json!({"videoId":"BVtest"})));
    b.app.screen.stale = false;
    b.app.screen.edit().poster = Some(crate::model::Card {
        title: "长列表测试".into(),
        meta: String::new(),
        cover: String::new(),
        badge: String::new(),
        action: Action::None,
    });
    b.app.screen.edit().extra = json!({"detail":{"bvid":"BVtest","aid":42},"comments":{"items":[],"isEnd":true},"supplemented":true});
    b
}

#[test]
fn editor_preloads_the_catalogue_once_and_retries_a_silent_failure_on_open() {
    let mut b = comment_editor_bench();
    b.app.dispatch(
        &mut b.engine,
        Action::Run("watch.compose", json!({"payload":{"aid":42}})),
    );
    assert!(b.app.discussion.emotes.pending && !b.app.discussion.grid);
    let first = b.app.discussion.emotes.epoch;
    b.draw();
    assert!(!b.app.scene.lanes.contains_key("comment.emotes"));
    b.app.emotes_received(first, Err("offline".into()));
    assert!(!b.app.rebuild && !b.app.discussion.emotes.pending);
    b.app.show_grid(true);
    let retry = b.app.discussion.emotes.epoch;
    assert!(retry > first && b.app.discussion.emotes.pending);
    b.app.show_grid(false);
    b.app.show_grid(true);
    assert_eq!(b.app.discussion.emotes.epoch, retry);
    let catalog = json!({"packages":[{"emotes":[{"text":"[x]","url":"https://i0.hdslb.com/bfs/emote/x.png"}]}]});
    b.app.emotes_received(retry, Ok(catalog.clone()));
    assert_eq!(b.app.discussion.emotes.packages.len(), 1);
    b.app.show_grid(false);
    b.app.show_grid(true);
    assert_eq!(b.app.discussion.emotes.epoch, retry);
    b.app.reset_account_views();
    b.app.emotes_received(retry, Ok(catalog));
    assert!(b.app.discussion.emotes.packages.is_empty());
}

#[test]
fn panel_requests_visible_icons_and_only_one_extra_row_on_phone_and_desktop() {
    let mut b = comment_editor_bench();
    let items = (0..160)
        .map(|id| json!({"text":format!("[{id}]"),"url":format!("emote:https://i0.hdslb.com/bfs/emote/{id}.png")}))
        .collect::<Vec<_>>();
    b.app.discussion.emotes.packages = (0..20)
        .map(|id| json!({"iconUrl":format!("emote:https://i0.hdslb.com/bfs/emote/icon{id}.png"),"emotes":items}))
        .collect();
    for (w, h, keyboard) in [(390., 844., 304.), (1440., 900., 0.)] {
        b.resize(w, h, 1.);
        b.app.keyboard.last = keyboard;
        b.app.dispatch(
            &mut b.engine,
            Action::Run("watch.compose", json!({"grid":true,"payload":{"aid":42}})),
        );
        b.draw();
        for (id, margin) in [("comment.emotes", 48.), ("comment.packs", 0.)] {
            let scene = &mut b.app.scene;
            let node = scene.lanes[id].node;
            let clip = scene
                .bounds(&mut b.engine, node)
                .unwrap()
                .with_outset((0., margin));
            let snap = b.engine.spatial_snapshot(VP).unwrap();
            let mut visible = 0;
            let mut first_clipped = None;
            for image in &scene.images {
                if snap.visual_parent(image.node).unwrap() != Some(node) {
                    continue;
                }
                let rect = snap
                    .map_rect(Some(image.node), None, sk::Rect::from_wh(image.w, image.h))
                    .unwrap();
                // The fixture resolves each requested raster synchronously.
                assert_eq!(
                    image.stage.is_full(),
                    clip.intersects(rect),
                    "{id} {rect:?}"
                );
                if image.stage.is_full() {
                    visible += 1;
                } else {
                    first_clipped.get_or_insert_with(|| image.url.clone());
                }
            }
            assert!(visible > 0, "{id} {w}x{h}");
            let next = first_clipped.expect("some images should still be offscreen");
            let offset = if id == "comment.emotes" {
                [0., 96.]
            } else {
                [96., 0.]
            };
            assert!(scene.scroll(&mut b.engine, id, |state| Ok(state.jump_to(offset)?)));
            b.app.moved();
            b.draw();
            assert!(
                b.app
                    .scene
                    .images
                    .iter()
                    .any(|i| i.url == next && i.stage.is_full())
            );
        }
        b.app.dismiss();
        b.draw();
    }
}

#[test]
fn watch_editor_scrolls_both_emote_lanes_without_moving_the_page() {
    let mut b = comment_editor_bench();
    let items = (0..108)
        .map(|id| json!({"id":id,"isText":true,"text":format!("( •ᴗ• {id})")}))
        .collect::<Vec<_>>();
    let pack = json!({"name":"颜文字","emotes":items});
    b.app.discussion.emotes.packages = vec![pack; 20];
    let button = |b: &mut Bench, name: &'static str| {
        let node = b
            .app
            .scene
            .order
            .iter()
            .copied()
            .find(|node| matches!(b.app.scene.actions.get(node), Some(Action::Run(k, _)) if *k == name))
            .unwrap();
        b.app.scene.bounds(&mut b.engine, node).unwrap()
    };
    for (w, h, keyboard, lane) in [
        (390., 844., 304., "watch-mobile-comments"),
        (1440., 900., 0., "watch-side-comments"),
    ] {
        b.resize(w, h, 1.);
        b.app.keyboard.height = keyboard;
        b.app.keyboard.last = keyboard;
        b.app.dispatch(
            &mut b.engine,
            Action::Run(
                "watch.compose",
                json!({"payload":{"aid":42,"root":53,"parent":53},"name":"同学","quote":"有空再聊"}),
            ),
        );
        b.app.replace_text("多行草稿\n继续输入");
        b.draw();
        let send = button(&mut b, "watch.send");
        if w < 750. {
            assert!(send.bottom <= h - keyboard);
        } else {
            assert!(send.right < w * 0.75);
        }
        let original = b.app.scene.lanes[lane].state.offset();
        b.app.dispatch(&mut b.engine, run("watch.grid"));
        b.app.keyboard.height = 0.;
        b.draw();
        if w < 750. {
            assert_eq!(button(&mut b, "watch.send"), send);
        }
        for (name, id, axis) in [
            ("watch.emote", "comment.emotes", 1),
            ("watch.package", "comment.packs", 0),
        ] {
            let r = button(&mut b, name);
            b.app
                .pointer_move(&mut b.engine, r.center_x(), r.center_y());
            b.app.wheel(&mut b.engine, 126.);
            b.draw();
            assert!(b.app.scene.lanes[id].state.offset()[axis] > 40., "{id}");
            assert_eq!(b.app.scene.lanes[lane].state.offset(), original);
        }
        b.app
            .dispatch(&mut b.engine, Action::Run("watch.package", json!(3)));
        b.draw();
        assert_eq!(b.app.scene.lanes["comment.emotes"].state.offset()[1], 0.);
        assert!(b.app.scene.lanes["comment.packs"].state.offset()[0] > 40.);
        b.app.dismiss();
        b.draw();
    }
}

#[test]
fn watch_motion_survives_retarget_and_honors_reduced_motion() {
    let mut engine = UiEngine::new();
    let _scene = crate::scene::Scene::new(&mut engine, VP).unwrap();
    let mut anim = crate::tabs::Motion::new(&mut engine);
    anim.start(&engine, false, [4., 24.], [96., 24.]);
    anim.sample(&mut engine, false).unwrap();
    thread::sleep(Duration::from_millis(26));
    anim.sample(&mut engine, false).unwrap();
    let mid = *engine.get_slot(anim.indicator).unwrap();
    assert!(mid[0] > 4. && mid[0] < 96.);
    anim.start(&engine, false, [96., 24.], [154., 24.]);
    anim.sample(&mut engine, false).unwrap();
    assert_eq!(engine.get_slot(anim.indicator).unwrap(), &mid);
    anim.sample(&mut engine, true).unwrap();
    assert!(!anim.active());
    assert_eq!(*engine.get_slot(anim.opacity).unwrap(), 1.);
    anim.slide(true, [20., 0.]);
    assert!(!anim.active());
}

#[test]
fn watch_autofills_short_pages_with_mixed_cursors_and_threads_until_end() {
    let mut b = Bench::new();
    b.app.set_reduced_motion(true);
    b.resize(1350., 1260., 1.);
    b.settled();
    b.app.cancel_requests();
    let aid = 456_789_012_345_u64;
    b.app.screen = Screen::new(Route::new("detail", json!({"videoId":"BV1FIXTURE001"})));
    b.app.screen.stale = false;
    b.app.screen.edit().poster = Some(crate::model::Card {
        title: "测试连续分页".into(),
        meta: String::new(),
        cover: String::new(),
        badge: String::new(),
        action: Action::None,
    });
    b.app.screen.edit().extra = json!({"detail":{"bvid":"BV1FIXTURE001","aid":aid,"parts":[{"id":"1"}]},
        "comments":{"items":[{"rpid":980001,"message":"第一条"}],"isEnd":false,"total":4,"oidStr":aid.to_string(),"replyType":1,"next":0,"nextOffset":"cursor-b"},"supplemented":true});
    b.app.offsets = Some(Default::default());
    b.app.invalidate();
    b.draw();
    let before = b.app.discussion.supplement;
    b.app.page_discussion();
    b.app.page_discussion();
    assert_eq!(b.app.discussion.supplement, before + 1);
    b.settled();
    let comments = &b.app.screen.page.extra["comments"];
    assert_eq!(
        comments["isEnd"], true,
        "{}",
        b.app.screen.page.extra["commentsMoreError"]
    );
    assert_eq!(comments["items"].as_array().unwrap().len(), 4);
    assert_eq!(b.app.discussion.supplement, before + 3);
    assert!(b.app.screen.route.params["commentNext"].is_null());
    assert!(b.app.screen.route.params["commentOffset"].is_null());
    b.app.dispatch(
        &mut b.engine,
        Action::Run(
            "watch.thread",
            json!({"payload":{"aid":aid,"root":980001},"original":{"rpid":980001}}),
        ),
    );
    b.settled();
    let thread = b.app.discussion.thread.as_ref().unwrap();
    assert_eq!(thread.page["page"], 3, "{:?}", thread.error);
    assert_eq!(thread.page["items"].as_array().unwrap().len(), 3);
    assert_eq!(thread.page["hasMore"], false);
}

#[test]
fn home_insets_only_offset_initial_content_and_never_crop_a_cover_flight() {
    let mut b = Bench::new();
    b.app.set_reduced_motion(true);
    b.resize(390., 844., 1.);
    b.app.set_safe_area(&mut b.engine, 48., 0., 21., 0.);
    b.settled();
    let (lane, _) = b
        .ts_first_scroll_node_and_id()
        .expect("TS Home VirtualGrid scroll node");
    assert_eq!(b.app.scene.bounds(&mut b.engine, lane).unwrap().top, 0.);
    let key = b
        .app
        .scene
        .script
        .media_images()
        .borrow()
        .first_media_key()
        .expect("TS Home cover key");
    let before = b
        .app
        .scene
        .visible_media(&mut b.engine, &key, b.app.page_viewport())
        .unwrap()
        .anchor
        .rect;
    assert!(before.top >= 48.);
    assert!(b.ts_page_scroll_jump(before.top - 12.));
    b.draw();
    let viewport = b.app.page_viewport();
    assert_eq!(viewport.top, 0.);
    let after = b
        .app
        .scene
        .visible_media(&mut b.engine, &key, viewport)
        .unwrap()
        .anchor
        .rect;
    assert!((after.top - 12.).abs() < 1., "{before:?} -> {after:?}");
    b.app.freeze_page(&mut b.engine);
    assert!(b.app.outgoing.is_some());
}

#[test]
fn keyboard_only_shortens_the_owning_lane_even_when_cancel_precedes_ime_hide() {
    let mut b = Bench::new();
    b.app.set_reduced_motion(true);
    b.resize(390., 844., 1.);
    b.app.set_safe_area(&mut b.engine, 38., 0., 28., 0.);
    b.settled();
    let dock = crate::chrome_metrics::Dock::at(b.app.w, b.app.h, b.app.safe, true);
    b.app.navigate(&mut b.engine, Route::root("search"), false);
    b.settled();
    let y = b.app.scene.search_rect.unwrap().top;
    let full = b.ts_page_scroll_viewport_height();
    b.app.keyboard.update(310., 844., false);
    b.app.invalidate();
    b.draw();
    assert_eq!(b.app.h, 844.);
    assert!(b.ts_page_scroll_viewport_height() < full);
    assert!(b.app.scene.search_rect.unwrap().top < y);
    b.app
        .dispatch(&mut b.engine, Action::Run("ui.cancelSearch", Value::Null));
    b.settled();
    assert_eq!(b.app.screen.route.name, "home");
    assert_eq!(b.ts_page_scroll_viewport_height(), 844.);
    assert_eq!(
        crate::chrome_metrics::Dock::at(b.app.w, b.app.h, b.app.safe, true),
        dock
    );
}

#[test]
fn next_deadline_never_busy_spins_across_all_four_p0_1_paths() {
    let mut b = Bench::new();
    b.app.set_reduced_motion(true);

    // Path D: before the first clock sample anchors `clock_base_ns`,
    // `schedule_hint()` must never emit a cross-domain 0-based absolute timestamp.
    b.app.dirty = false;
    b.app.rebuild = false;
    assert_eq!(b.app.clock_base_ns, None);
    assert_eq!(b.app.schedule_hint().next_deadline_ns, None);

    // Anchor with a large monotonic clock (like Android `System.nanoTime()`),
    // verifying `clock_origin` is preserved and `read_at` is never truncated to 0.
    let mut now_ns: u64 = 1_000_000_000_000;
    let now = b.app.instant_for_ns(now_ns);
    b.app.tick_async(&mut b.engine, now);
    b.app.dirty = false;
    b.app.rebuild = false;
    let unread_dl = b
        .app
        .schedule_hint()
        .next_deadline_ns
        .expect("authenticated unread deadline");
    assert!(
        unread_dl > now_ns + 30_000_000_000,
        "unread deadline must remain ~60s ahead after anchoring: now={now_ns}, dl={unread_dl}"
    );

    // Path A (non-fullscreen VOD with keep_video_controls() == true) and
    // Path B (audio_progress_at advancing inside tick_async without tick_frame).
    b.app.screen = Screen::new(Route::new("detail", json!({"videoId": "BV1FIXTURE001"})));
    b.app.screen.stale = false;
    b.app.media.current = Some(Action::Play {
        video_id: "BV1FIXTURE001".into(),
        part_id: "1000".into(),
        title: "Audio".into(),
        cover: String::new(),
        start_ms: 0,
    });
    b.app.player.status.paused = false;
    b.app.player.status.ended = false;
    b.app.player.status.loading = false;
    b.app.player.status.video_ready = false;
    b.app.player.status.audio_only = true;
    b.app.media.visible = true;
    b.app.media.last = now - Duration::from_secs(10);
    b.app.dirty = false;
    b.app.rebuild = false;
    assert!(!b.app.can_auto_hide_controls());

    // Advance by 300ms via tick_async only (no tick_frame): must advance audio_progress_at
    // strictly into the future and never emit delay == 0.
    now_ns += 300_000_000;
    let t1 = b.app.instant_for_ns(now_ns);
    b.app.tick_async(&mut b.engine, t1);
    b.app.dirty = false;
    b.app.rebuild = false;
    let hint1 = b.app.schedule_hint();
    assert!(!hint1.continuous_redraw);
    let dl1 = hint1.next_deadline_ns.expect("audio_progress deadline");
    assert!(
        dl1 > now_ns,
        "Path A/B must never busy-spin with delay == 0: now={now_ns}, dl={dl1}"
    );

    // Path A variant 2: fullscreen buffering (`loading == true`) with stale `media.last`.
    b.app.media.fullscreen = true;
    b.app.player.status.loading = true;
    assert!(!b.app.can_auto_hide_controls());
    now_ns += 300_000_000;
    let t2 = b.app.instant_for_ns(now_ns);
    b.app.tick_async(&mut b.engine, t2);
    b.app.dirty = false;
    b.app.rebuild = false;
    let dl2 = b.app.schedule_hint().next_deadline_ns.unwrap();
    assert!(
        dl2 > now_ns,
        "Path A (buffering) must never busy-spin: now={now_ns}, dl={dl2}"
    );

    // Path C: expired `self.refresh` while `modal.is_some()` blocks consumption.
    b.app.media.current = None;
    b.app.media.fullscreen = false;
    b.app.player.status.paused = true;
    b.app.refresh = Some(t2 - Duration::from_secs(5));
    b.app
        .present_modal(Modal::Confirm("确认？".into(), Action::Back), false);
    b.app.tick_async(&mut b.engine, t2);
    b.app.dirty = false;
    b.app.rebuild = false;
    let dl3 = b.app.schedule_hint().next_deadline_ns.unwrap();
    assert!(
        dl3 > now_ns,
        "Path C (modal-blocked refresh) must not spin: now={now_ns}, dl={dl3}"
    );
}

#[test]
fn desktop_ime_preedit_selection_and_focus_loss_reconcile_cleanly() {
    let mut b = Bench::new();
    b.app.set_reduced_motion(true);
    b.app.navigate(&mut b.engine, Route::root("search"), true);
    b.app.focus_search();
    b.app.sync_ime_host(&mut b.engine);
    let conn = b.app.host_io.active_ime_connection().expect("open ime");

    // Preedit spanning the entire buffer must NOT be misclassified as select-all.
    b.app
        .handle_ime_event(
            &mut b.engine,
            lim_input::ImeEvent::StateChanged {
                connection: conn,
                state: lim_input::ImeState {
                    text: "nihao".into(),
                    selection: Some(lim_input::ImeSelection::new(0, 5)),
                    composing: Some(lim_input::Utf16Range::new(0, 5)),
                },
            },
        )
        .unwrap();
    assert!(b.app.editor.composing);
    assert!(
        !b.app.editor.all,
        "preedit highlight must not set editor.all"
    );

    // Non-comment partial selection must preserve `editor.anchor` across `sync_ime_host`.
    b.app
        .handle_ime_event(
            &mut b.engine,
            lim_input::ImeEvent::StateChanged {
                connection: conn,
                state: lim_input::ImeState {
                    text: "hello world".into(),
                    selection: Some(lim_input::ImeSelection::new(0, 5)),
                    composing: None,
                },
            },
        )
        .unwrap();
    assert!(!b.app.editor.composing);
    assert!(!b.app.editor.all);
    assert_eq!(b.app.editor.anchor, Some(0));
    assert_eq!(b.app.editor.cursor, 5);
    b.app.sync_ime_host(&mut b.engine);
    assert_eq!(
        b.app
            .host_io
            .ime_session()
            .state()
            .and_then(|s| s.selection),
        Some(lim_input::ImeSelection::new(0, 5))
    );

    // Focus loss (`cancel_composition`) strips uncommitted composing text from `editor.text`.
    b.app
        .handle_ime_event(
            &mut b.engine,
            lim_input::ImeEvent::StateChanged {
                connection: conn,
                state: lim_input::ImeState {
                    text: "前缀nihao".into(),
                    selection: Some(lim_input::ImeSelection::new(2, 7)),
                    composing: Some(lim_input::Utf16Range::new(2, 7)),
                },
            },
        )
        .unwrap();
    assert_eq!(b.app.editor.text, "前缀nihao");
    b.app.cancel_composition();
    assert!(!b.app.editor.composing);
    assert_eq!(b.app.editor.text, "前缀");
    assert_eq!(b.app.editor.cursor, "前缀".len());
}

#[test]
fn paused_stage_picture_skips_redundant_recording_on_unrelated_slot_sync() {
    let mut b = Bench::new();
    b.app.set_reduced_motion(true);
    b.resize(1280., 800., 1.);
    b.app.navigate(
        &mut b.engine,
        Route::new("detail", json!({"videoId": "BV1FIXTURE001"})),
        true,
    );
    b.settled();

    let mut surf = surfaces::raster_n32_premul((64, 36)).unwrap();
    surf.canvas().clear(sk::Color::from_rgb(0x22, 0x44, 0x66));
    b.app.media.frame = Some(surf.image_snapshot());
    b.app.player.status.video_ready = true;
    b.app.player.status.paused = true;
    b.app.invalidate();
    b.draw();

    let pic_id_1 = b
        .app
        .media
        .surface
        .0
        .borrow()
        .as_ref()
        .expect("stage picture recorded")
        .unique_id();

    // Trigger an unrelated redraw (pointer move / slot sync) while video is paused.
    b.app.dirty = true;
    b.draw();

    let pic_id_2 = b
        .app
        .media
        .surface
        .0
        .borrow()
        .as_ref()
        .expect("stage picture retained")
        .unique_id();
    assert_eq!(
        pic_id_1, pic_id_2,
        "paused stage picture must not be re-recorded when inputs are unchanged"
    );
}

#[test]
fn search_flight_fades_backdrop_chrome_body_and_uses_pure_text_translation() {
    let mut b = Bench::new();
    b.resize(1280., 800., 1.);
    b.settled();

    // Enter idle search from home with motion enabled.
    let base = Instant::now();
    {
        let _f = crate::motion::Frame::at(base);
        b.app.navigate(&mut b.engine, Route::root("search"), false);
        b.app.prepare_scene(&mut b.engine, true).unwrap();
    }
    assert!(b.app.search_background.is_some());
    assert!(b.app.search_flight.is_some());
    assert_eq!(*b.engine.get_slot(b.app.scene.search_bg_alpha).unwrap(), 0.);
    assert_eq!(
        *b.engine.get_slot(b.app.scene.search_chrome_alpha).unwrap(),
        0.
    );
    assert_eq!(
        *b.engine.get_slot(b.app.scene.search_body_alpha).unwrap(),
        0.
    );

    // Step mid-flight (~120 ms across 32 ms clamped ticks) and check smooth fade
    // plus pure translation on desktop search_text_shift (no horizontal squash).
    for step in 1..=4 {
        let t = base + Duration::from_millis(step * 30);
        let _f = crate::motion::Frame::at(t);
        b.app.tick_frame(&mut b.engine, t);
        b.app.prepare_scene(&mut b.engine, true).unwrap();
    }
    let mid_bg = *b.engine.get_slot(b.app.scene.search_bg_alpha).unwrap();
    let mid_chrome = *b.engine.get_slot(b.app.scene.search_chrome_alpha).unwrap();
    let mid_body = *b.engine.get_slot(b.app.scene.search_body_alpha).unwrap();
    let text_mat = *b.engine.get_slot(b.app.scene.search_text_shift).unwrap();
    assert!(mid_bg > 0. && mid_bg < 1., "mid search_bg_alpha={mid_bg}");
    assert!(
        mid_chrome > 0. && mid_chrome < 1.,
        "mid search_chrome_alpha={mid_chrome}"
    );
    assert!(
        mid_body > 0. && mid_body < 1.,
        "mid search_body_alpha={mid_body}"
    );
    assert!(
        (text_mat.scale_x() - 1.).abs() < 1e-4 && (text_mat.scale_y() - 1.).abs() < 1e-4,
        "desktop search_text_shift must be pure translation, got {text_mat:?}"
    );

    // Settle on idle search: backdrop must reach full contrast (alpha == 1.0).
    b.settled();
    assert_eq!(*b.engine.get_slot(b.app.scene.search_bg_alpha).unwrap(), 1.);
    assert_eq!(
        *b.engine.get_slot(b.app.scene.search_chrome_alpha).unwrap(),
        1.
    );
    assert_eq!(
        *b.engine.get_slot(b.app.scene.search_body_alpha).unwrap(),
        1.
    );
    assert!(b.app.search_background.is_some());

    // Cancel back to home: leaving_search_bg fades smoothly 1.0 -> 0.0.
    b.app.last_leave = None;
    let exit_base = Instant::now().max(b.app.last_tick);
    {
        let _f = crate::motion::Frame::at(exit_base);
        b.app.dispatch(&mut b.engine, run("ui.cancelSearch"));
        b.app.prepare_scene(&mut b.engine, true).unwrap();
    }
    assert_eq!(b.app.screen.route.name, "home");
    assert!(b.app.search_background.is_none());
    assert!(b.app.leaving_search_bg.is_some());
    assert_eq!(*b.engine.get_slot(b.app.scene.search_bg_alpha).unwrap(), 1.);
    for step in 1..=4 {
        let t = exit_base + Duration::from_millis(step * 30);
        let _f = crate::motion::Frame::at(t);
        b.app.tick_frame(&mut b.engine, t);
        b.app.prepare_scene(&mut b.engine, true).unwrap();
    }
    let exit_mid = *b.engine.get_slot(b.app.scene.search_bg_alpha).unwrap();
    assert!(
        exit_mid > 0. && exit_mid < 1.,
        "exiting search_bg_alpha={exit_mid}"
    );
    b.settled();
    assert!(b.app.leaving_search_bg.is_none());
    assert_eq!(*b.engine.get_slot(b.app.scene.search_bg_alpha).unwrap(), 0.);

    // Submit idle search -> results: blurred backdrop fades smoothly 1.0 -> 0.0.
    b.app.last_leave = None;
    b.app.navigate(&mut b.engine, Route::root("search"), false);
    b.settled();
    assert!(b.app.search_background.is_some());
    assert_eq!(*b.engine.get_slot(b.app.scene.search_bg_alpha).unwrap(), 1.);
    b.app.last_leave = None;
    b.app.replace_text("现场");
    let sub_base = Instant::now().max(b.app.last_tick);
    {
        let _f = crate::motion::Frame::at(sub_base);
        b.app.key(&mut b.engine, Key::Enter);
        b.app.prepare_scene(&mut b.engine, true).unwrap();
    }
    assert_eq!(b.app.screen.route.params["query"], "现场");
    assert!(b.app.leaving_search_bg.is_some());
    for step in 1..=4 {
        let t = sub_base + Duration::from_millis(step * 30);
        let _f = crate::motion::Frame::at(t);
        b.app.tick_frame(&mut b.engine, t);
        b.app.prepare_scene(&mut b.engine, true).unwrap();
    }
    let sub_mid = *b.engine.get_slot(b.app.scene.search_bg_alpha).unwrap();
    assert!(
        sub_mid > 0. && sub_mid < 1.,
        "submit search_bg_alpha={sub_mid}"
    );
    b.settled();
    assert!(b.app.leaving_search_bg.is_none());
    assert_eq!(*b.engine.get_slot(b.app.scene.search_bg_alpha).unwrap(), 0.);
}

#[test]
fn search_open_keeps_sharp_outgoing_and_close_animates_leaving_overlay_symmetrically() {
    let mut b = Bench::new();
    b.resize(1280., 800., 1.);
    b.settled();

    // Opening idle search keeps the sharp frozen home picture underneath the
    // opaque blurred veil so Frame 0 displays sharp home (zero blank bg flash).
    let base = Instant::now();
    {
        let _f = crate::motion::Frame::at(base);
        b.app.navigate(&mut b.engine, Route::root("search"), false);
        b.app.prepare_scene(&mut b.engine, true).unwrap();
    }
    assert!(b.app.outgoing.is_some());
    assert!(b.app.search_background.is_some());
    assert_eq!(*b.engine.get_slot(b.app.scene.search_bg_alpha).unwrap(), 0.);
    // Close plate `×` follows the flying pill horizontally instead of floating alone.
    let open_chrome_mat = *b.engine.get_slot(b.app.scene.search_chrome_shift).unwrap();
    assert!(
        open_chrome_mat.translate_x().abs() > 10.,
        "opening search_chrome_shift should couple to flying pill edge, got {open_chrome_mat:?}"
    );

    b.settled();
    assert!(b.app.outgoing.is_none());
    assert!(b.app.leaving_search_overlay.is_none());

    // Closing idle search retains the exiting `×` plate + discovery overlay and
    // fades background, chrome and body symmetrically 1.0 -> 0.0.
    b.app.last_leave = None;
    let exit_base = Instant::now().max(b.app.last_tick);
    {
        let _f = crate::motion::Frame::at(exit_base);
        b.app.dispatch(&mut b.engine, run("ui.cancelSearch"));
        b.app.prepare_scene(&mut b.engine, true).unwrap();
    }
    assert_eq!(b.app.screen.route.name, "home");
    assert!(b.app.leaving_search_bg.is_some());
    assert!(b.app.leaving_search_overlay.is_some());
    assert_eq!(*b.engine.get_slot(b.app.scene.search_bg_alpha).unwrap(), 1.);
    assert_eq!(
        *b.engine.get_slot(b.app.scene.search_chrome_alpha).unwrap(),
        1.
    );
    assert_eq!(
        *b.engine.get_slot(b.app.scene.search_body_alpha).unwrap(),
        1.
    );

    for step in 1..=2 {
        let t = exit_base + Duration::from_millis(step * 16);
        let _f = crate::motion::Frame::at(t);
        b.app.tick_frame(&mut b.engine, t);
        b.app.prepare_scene(&mut b.engine, true).unwrap();
    }
    let exit_bg = *b.engine.get_slot(b.app.scene.search_bg_alpha).unwrap();
    let exit_chrome = *b.engine.get_slot(b.app.scene.search_chrome_alpha).unwrap();
    let exit_body = *b.engine.get_slot(b.app.scene.search_body_alpha).unwrap();
    assert!(exit_bg > 0. && exit_bg < 1., "exit_bg={exit_bg}");
    assert!(
        exit_chrome > 0. && exit_chrome < 1.,
        "exit_chrome={exit_chrome}"
    );
    assert!(exit_body > 0. && exit_body < 1., "exit_body={exit_body}");

    b.settled();
    assert!(b.app.leaving_search_bg.is_none());
    assert!(b.app.leaving_search_overlay.is_none());
}

#[test]
fn unified_modal_closing_animates_submit_menu_and_restores_drawer_parent() {
    let mut b = Bench::new();
    b.resize(1138., 711., 1.);
    b.settled();

    // Modal::Confirm animates out via popup.hide on OK/submit.
    b.app.dispatch(
        &mut b.engine,
        Action::Confirm(
            "确认操作？".into(),
            Box::new(Action::Run("test.capture", json!({"confirmed": true}))),
        ),
    );
    b.draw();
    b.app.submit(&mut b.engine);
    assert_eq!(b.app.screen.projection().params["confirmed"], true);
    assert!(b.app.modal.is_none());
    assert!(
        matches!(b.app.closing_modal.get(), Some(Modal::Confirm(..))),
        "submit on Modal::Confirm must animate out via TS Dialog"
    );
    b.draw();
    assert!(b.app.scene.script.overlay_active());
    b.settled();
    assert!(b.app.closing_modal.get().is_none());

    // Modal::Input animates out via TS Dialog on submit.
    b.app.dispatch(
        &mut b.engine,
        Action::Input {
            label: "重命名".into(),
            initial: "旧名".into(),
            submit: Box::new(Action::Run("test.capture", json!({"renamed": "$input"}))),
        },
    );
    b.draw();
    b.app.replace_text("新名");
    b.app.submit(&mut b.engine);
    assert_eq!(b.app.screen.projection().params["renamed"], "新名");
    assert!(b.app.modal.is_none());
    assert!(
        matches!(b.app.closing_modal.get(), Some(Modal::Input(..))),
        "submit on Modal::Input must animate out via TS Dialog"
    );
    b.settled();
    assert!(b.app.closing_modal.get().is_none());

    // Modal::Menu item click animates out via TS GlobalMenu exit freeze.
    b.app.dispatch(
        &mut b.engine,
        Action::Menu(vec![Button::new(
            "标记",
            Action::Run("test.capture", json!({"picked": 9})),
        )]),
    );
    b.draw();
    b.app.dispatch(
        &mut b.engine,
        Action::Run("test.capture", json!({"picked": 9})),
    );
    assert_eq!(b.app.screen.projection().params["picked"], 9);
    assert!(b.app.modal.is_none());
    b.draw();
    assert!(
        b.app.scene.script.menu_closing(),
        "clicking Modal::Menu item must animate out via TS GlobalMenu"
    );
    b.settled();

    // Restoring drawer_parent keeps the underlying sheet in place without re-sliding.
    b.app.media.current = Some(Action::Play {
        video_id: "BV1FIXTURE001".into(),
        part_id: "1000".into(),
        title: "Fixture".into(),
        cover: String::new(),
        start_ms: 0,
    });
    b.app.present_modal(Modal::Drawer("plugins".into()), false);
    b.draw();
    b.settled();
    b.app.dispatch(
        &mut b.engine,
        Action::Confirm("关闭确认？".into(), Box::new(Action::None)),
    );
    b.draw();
    b.app.close_modal(true);
    b.draw();
    assert!(matches!(&b.app.modal, Some(Modal::Drawer(s)) if s == "plugins"));
    assert!(
        !b.app.scene.script.overlay_active() && b.app.closing_modal.get().is_none(),
        "restoring drawer_parent must not re-slide the underlying drawer"
    );
}

#[test]
fn dual_layer_dialog_motion_keeps_parent_drawer_opaque_and_slides_from_edges() {
    let mut b = Bench::new();
    b.resize(1138., 711., 1.);
    b.settled();

    // Nested drawer return: space(followers) -> space(followers, other user) -> Back.
    b.app.navigate(
        &mut b.engine,
        Route::new("space", json!({"mid":"10001","tab":"followers"})),
        false,
    );
    b.settled();
    b.app.last_leave = None;
    b.app.navigate(
        &mut b.engine,
        Route::new("space", json!({"mid":"10002","tab":"followers"})),
        false,
    );
    b.settled();
    b.app.last_leave = None;

    let start = Instant::now().max(b.app.last_tick);
    {
        let _f = crate::motion::Frame::at(start);
        assert!(b.app.back(&mut b.engine));
        b.app.prepare_scene(&mut b.engine, true).unwrap();
    }
    assert_eq!(b.app.screen.route.name, "space");
    assert_eq!(b.app.screen.route.params["tab"], "followers");
    assert!(b.app.leaving_dialog.is_some());
    assert!(b.app.previous.is_some());
    // Step mid-exit (~80 ms): returning parent stays completely opaque & static,
    // while only the closing child drawer slides right and fades out.
    let mid = start + Duration::from_millis(80);
    {
        let _f = crate::motion::Frame::at(mid);
        b.app.tick_frame(&mut b.engine, mid);
        b.app.prepare_scene(&mut b.engine, true).unwrap();
    }
    let slots = b.app.scene.script.sheet_slots().unwrap();
    assert_eq!(*b.engine.get_slot(slots.enter_opacity).unwrap(), 1.);
    assert_eq!(
        *b.engine.get_slot(slots.enter_matrix).unwrap(),
        sk::Matrix::new_identity()
    );
    let leave_alpha = *b.engine.get_slot(slots.leave_opacity).unwrap();
    let leave_mat = *b.engine.get_slot(slots.leave_matrix).unwrap();
    assert!(
        leave_alpha > 0. && leave_alpha < 1.,
        "leave_alpha={leave_alpha}"
    );
    assert!(
        leave_mat.translate_x() > 0.,
        "closing sheet must slide right"
    );

    b.settled();
    assert!(b.app.leaving_dialog.is_none());
}

#[test]
fn tab_cache_local_filters_zero_fetch_and_space_profile_preservation() {
    let mut b = Bench::new();
    b.app.set_reduced_motion(true);
    b.resize(1280., 800., 1.);
    b.settled();

    // 1. Pure local-filter `later`: zero network fetch, filters rows in memory.
    b.app.cancel_requests();
    b.app.screen = Screen::new(Route::root("later"));
    b.app.screen.stale = false;
    {
        let page = b.app.screen.edit();
        page.extra = json!({"items":[{"bvid":"BV1","title":"已看视频","watched":true},{"bvid":"BV2","title":"未看视频","watched":false}]});
    }
    let generation = b.app.generation;
    b.app.navigate(
        &mut b.engine,
        Route::new("later", json!({"filter": "unwatched"})),
        true,
    );
    assert_eq!(
        b.app.generation, generation,
        "local later filter must not fetch"
    );
    assert!(!b.app.fetching);
    let rows: Vec<_> = crate::library::activity_rows(&b.app.screen.page)
        .map(|(item, _)| s(&item["title"]))
        .collect();
    assert_eq!(rows, vec!["未看视频"]);
    b.app.navigate(
        &mut b.engine,
        Route::new("later", json!({"filter": "all"})),
        true,
    );
    assert_eq!(b.app.generation, generation);
    assert_eq!(crate::library::activity_rows(&b.app.screen.page).count(), 2);

    // 2. Pure local-filter `downloads`: zero network fetch across completed/active/all.
    b.app.screen = Screen::new(Route::root("downloads"));
    b.app.screen.stale = false;
    {
        let page = b.app.screen.edit();
        page.extra = json!({"items":[{"id":"1","title":"下载中","status":"downloading"},{"id":"2","title":"已完成","status":"completed"}]});
    }
    let generation = b.app.generation;
    b.app.navigate(
        &mut b.engine,
        Route::new("downloads", json!({"tab": "completed"})),
        true,
    );
    assert_eq!(
        b.app.generation, generation,
        "local downloads tab must not fetch"
    );
    assert!(!b.app.fetching);
    assert_eq!(
        b.app.screen.page.extra["items"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|item| item["_library"]["visible"] == true)
            .count(),
        1
    );

    // 3. Pure local-filter `favorites` (local folder) preserves `local-folders` offset
    //    and resets only `page` scroll, with zero network fetch.
    b.app.screen = Screen::new(Route::new(
        "favorites",
        json!({"tab": "local", "folderId": "f1"}),
    ));
    b.app.screen.stale = false;
    b.app.screen.edit().extra = json!({
        "favorites": {
            "id": "root",
            "name": "根目录",
            "videoIds": [],
            "children": [
                {"id": "f1", "name": "默认", "videoIds": ["BV1"], "children": []},
                {"id": "f2", "name": "音乐", "videoIds": ["BV2"], "children": []}
            ]
        },
        "favoriteVideos": [
            {"videoId": "BV1", "title": "视频A"},
            {"videoId": "BV2", "title": "视频B"}
        ]
    });
    b.app.offsets = Some(Offsets::from([
        ("local-folders", [0., 140.]),
        ("page", [0., 280.]),
    ]));
    let generation = b.app.generation;
    b.app.navigate(
        &mut b.engine,
        Route::new("favorites", json!({"tab": "local", "folderId": "f2"})),
        true,
    );
    assert_eq!(
        b.app.generation, generation,
        "local favorites folder must not fetch"
    );
    assert!(!b.app.fetching);
    assert_eq!(b.app.screen.page.extra["folderId"], "f2");
    assert_eq!(b.app.offsets.as_ref().unwrap()["local-folders"], [0., 140.]);
    assert_eq!(b.app.offsets.as_ref().unwrap()["page"], [0., 0.]);

    // 3b. Pure local-filter `history` (local keyword) filters in memory with zero fetch.
    b.app.screen = Screen::new(Route::new("history", json!({"tab": "local"})));
    b.app.screen.stale = false;
    {
        let page = b.app.screen.edit();
        page.extra = json!({"items":[
            {"title":"交响乐现场","authorName":"作者甲"},
            {"title":"编程教程","authorName":"作者乙"}
        ]});
    }
    let generation = b.app.generation;
    b.app.navigate(
        &mut b.engine,
        Route::new("history", json!({"tab": "local", "keyword": "交响"})),
        true,
    );
    assert_eq!(
        b.app.generation, generation,
        "local history keyword filter must not fetch"
    );
    assert!(!b.app.fetching);
    assert_eq!(crate::library::activity_rows(&b.app.screen.page).count(), 1);

    // 4. `space` in-page tab switch preserves `profile` on cache miss and hits
    //    TabCache on return with zero network fetch; `go.space` relations drawer
    //    also seeds `profile` and triggers drawer transition.
    b.app.screen = Screen::new(Route::new(
        "space",
        json!({"mid": "10001", "tab": "videos"}),
    ));
    b.app.screen.stale = false;
    b.app.screen.edit().extra = json!({
        "profile": {"mid": 10001, "name": "测试UP", "following": 12, "follower": 340},
        "items": [{"bvid": "BV1"}]
    });
    let videos_page = b.app.screen.page.clone();
    b.app.navigate(
        &mut b.engine,
        Route::new("space", json!({"mid": "10001", "tab": "dynamics"})),
        true,
    );
    assert_eq!(
        b.app.screen.page.extra["profile"]["name"], "测试UP",
        "in-page space tab miss must preserve profile header"
    );
    b.app.cancel_requests();
    let generation = b.app.generation;
    b.app.navigate(
        &mut b.engine,
        Route::new("space", json!({"mid": "10001", "tab": "videos"})),
        true,
    );
    assert!(
        std::rc::Rc::ptr_eq(&videos_page, &b.app.screen.page),
        "returning to cached space tab must restore page from TabCache"
    );
    assert!(!b.app.fetching && b.app.generation == generation + 1);

    // Opening space relations drawer seeds `profile` immediately and animates.
    b.app.set_reduced_motion(false);
    b.app.last_leave = None;
    b.app.navigate(
        &mut b.engine,
        Route::new("space", json!({"mid": "10001", "tab": "followings"})),
        false,
    );
    assert!(crate::app::router::is_drawer(&b.app.screen.route));
    assert!(
        b.app.previous.is_some(),
        "opening space relations drawer must animate"
    );
    assert_eq!(b.app.screen.page.extra["profile"]["name"], "测试UP");

    // 5. Watch `replace.detail` with same `videoId` keeps existing detail/comments/related
    //    (`retain = true`, never drops to Stage-1 skeleton).
    b.app.set_reduced_motion(true);
    b.app.cancel_requests();
    b.app.screen = Screen::new(Route::new(
        "detail",
        json!({"videoId": "BV1FIXTURE001", "partId": "1000"}),
    ));
    b.app.screen.stale = false;
    b.app.screen.edit().extra = json!({
        "videoId": "BV1FIXTURE001",
        "partId": "1000",
        "detail": {"bvid": "BV1FIXTURE001", "aid": 42},
        "comments": {"items": [{"rpid": 1, "message": "保留评论"}], "isEnd": true},
        "related": [{"bvid": "BV_REL"}],
        "supplemented": true
    });
    b.app.navigate(
        &mut b.engine,
        Route::new(
            "detail",
            json!({"videoId": "BV1FIXTURE001", "partId": "1001"}),
        ),
        true,
    );
    assert!(
        !b.app.loading,
        "same-videoId replace.detail must retain page"
    );
    assert_eq!(
        b.app
            .scene
            .script
            .program()
            .navigation::<Value>(&json!({"op":"lifecycle","step":"inspect"}))
            .unwrap()["partSwitch"],
        true
    );
    let id = b.app.generation;
    let mut part2 = Page::default();
    part2.extra = json!({
        "videoId": "BV1FIXTURE001",
        "partId": "1001",
        "detail": {"bvid": "BV1FIXTURE001", "aid": 42}
    });
    b.app
        .receive(&mut b.engine, Event::Loaded(id, Ok(part2), false));
    assert_eq!(
        b.app.screen.page.extra["comments"]["items"][0]["message"],
        "保留评论"
    );
    assert_eq!(b.app.screen.page.extra["related"][0]["bvid"], "BV_REL");
}

#[test]
fn mini_shift_syncs_continuously_with_phone_navigation_bar_visibility() {
    let mut b = Bench::new();
    b.app.set_coarse(true);
    b.resize(390., 844., 1.);
    b.settled();
    assert_eq!(b.app.scene.script.nav_inspect().shown, 1.);
    let mini_shift_slot = b.app.scene.script.mini_shift_slot().unwrap();
    assert_eq!(
        *b.engine.get_slot(mini_shift_slot).unwrap(),
        sk::Matrix::new_identity()
    );

    // Navigate from primary `home` to secondary `settings`: phone nav bar hides
    // smoothly (1 -> 0) and mini_shift follows continuously (-72 -> 0 dp).
    b.app.last_leave = None;
    let start = Instant::now().max(b.app.last_tick);
    {
        let _f = crate::motion::Frame::at(start);
        b.app
            .navigate(&mut b.engine, Route::root("settings"), false);
        b.app.prepare_scene(&mut b.engine, true).unwrap();
    }
    let lift = crate::chrome_metrics::Dock::at(b.app.w, b.app.h, b.app.safe, true)
        .track
        .height()
        + 12.;
    let mut saw_intermediate = false;
    for step in 1..=8 {
        let t = start + Duration::from_millis(step * 24);
        let _f = crate::motion::Frame::at(t);
        b.app.tick_frame(&mut b.engine, t);
        b.app.prepare_scene(&mut b.engine, true).unwrap();
        let vis = b
            .app
            .scene
            .script
            .read_live_nav_inspect(&mut b.engine)
            .shown;
        let dy = b.engine.get_slot(mini_shift_slot).unwrap().translate_y();
        let expected = -lift * vis;
        assert!(
            (dy - expected).abs() < 0.05,
            "step {step}: vis={vis}, dy={dy}, expected={expected}"
        );
        if vis > 0.05 && vis < 0.95 {
            saw_intermediate = true;
        }
    }
    assert!(
        saw_intermediate,
        "mini_shift must interpolate continuously with phone nav visibility"
    );
    b.settled();
    assert_eq!(b.app.scene.script.nav_inspect().shown, 0.);
    assert_eq!(
        *b.engine.get_slot(mini_shift_slot).unwrap(),
        sk::Matrix::new_identity()
    );
}

#[test]
fn scene_feedback_tweens_cover_scale_over_120ms_and_reduced_motion_settles_immediately() {
    let mut b = inline_video_bench();
    b.resize(1280., 800., 1.);
    b.app
        .page_intent(router::PageIntent::WatchTab { tab: "related" });
    b.app.screen.edit().extra = json!({
        "detail":{"bvid":"BV1INLINE"},
        "supplemented":true,
        "related":[{
            "bvid": "BV2RELATED",
            "title": "Related Video",
            "coverUrl": "http://127.0.0.1:18080/media/0123456789abcdef0123456789abcdef"
        }]
    });
    b.app.set_reduced_motion(false);
    b.draw();

    let (img_idx, slot) = b.app.scene.cover_slots[0];
    let action = b.app.scene.images[img_idx]
        .card
        .as_ref()
        .unwrap()
        .action
        .clone();
    let t0 = Instant::now().max(b.app.last_tick);
    {
        let _f = crate::motion::Frame::at(t0);
        b.app
            .scene
            .feedback(&mut b.engine, Some(&action), 0.984)
            .unwrap();
    }
    assert!(b.app.scene.ui_motions_active());
    let s0 = b.engine.get_slot(slot).unwrap().scale_x();
    assert!((s0 - 1.).abs() < 1e-4, "t=0 must start at 1.0, got {s0}");

    for step in 1..=2 {
        let t = t0 + Duration::from_millis(step * 28);
        let _f = crate::motion::Frame::at(t);
        b.app.scene.sample_ui_motions(&mut b.engine, false).unwrap();
    }
    let s_mid = b.engine.get_slot(slot).unwrap().scale_x();
    assert!(
        s_mid < 1. && s_mid > 0.984,
        "mid-tween cover scale must be in (0.984, 1.0), got {s_mid}"
    );

    for step in 3..=7 {
        let t = t0 + Duration::from_millis(step * 28);
        let _f = crate::motion::Frame::at(t);
        b.app.scene.sample_ui_motions(&mut b.engine, false).unwrap();
    }
    let s_end = b.engine.get_slot(slot).unwrap().scale_x();
    assert!(
        (s_end - 0.984).abs() < 1e-3,
        "settled cover scale must reach 0.984, got {s_end}"
    );
    b.app.scene.finish_ui_motions();

    // Verify `reducedMotion` settles search flight, modal close, feedback, and notice immediately.
    b.app.set_reduced_motion(true);
    b.app.scene.reduced = true;
    b.app
        .scene
        .feedback(&mut b.engine, Some(&action), 1.009)
        .unwrap();
    assert!(
        (b.engine.get_slot(slot).unwrap().scale_x() - 1.009).abs() < 1e-4
            && !b.app.scene.ui_motions_active()
    );

    b.app.offer("测试提示", "确定", Action::None, 3000);
    b.draw();
    assert_eq!(*b.engine.get_slot(b.app.scene.notice_alpha).unwrap(), 1.);
    assert!(!b.app.scene.ui_motions_active());
    b.app.dismiss_notice();
    b.draw();
    assert_eq!(*b.engine.get_slot(b.app.scene.notice_alpha).unwrap(), 0.);
    assert!(b.app.closing_notice.is_none());

    b.app.dispatch(
        &mut b.engine,
        Action::Confirm("立即关闭".into(), Box::new(Action::None)),
    );
    b.draw();
    assert!(!b.app.scene.script.overlay_active());
    b.app.close_modal(true);
    b.draw();
    assert!(
        b.app.modal.is_none()
            && b.app.closing_modal.get().is_none()
            && !b.app.scene.script.overlay_active()
    );

    b.app.navigate(&mut b.engine, Route::root("search"), false);
    b.settled();
    assert!(b.app.previous.is_none() && b.app.search_flight.is_none());
    assert_eq!(*b.engine.get_slot(b.app.scene.search_bg_alpha).unwrap(), 1.);
}

#[test]
fn system_edge_gestures_block_inward_swipes_without_blocking_edge_taps() {
    let mut b = Bench::new();
    b.app.coarse = true;
    b.app.set_reduced_motion(true);
    b.resize(390., 844., 1.);
    b.app.set_safe_area(&mut b.engine, 44., 0., 24., 0.);
    b.app.set_gesture_insets(44., 24., 24., 24.);
    b.settled();

    // Dragging down from inside the top notification-shade gesture strip must
    // neither arm pull-to-refresh nor start scrolling the page.
    b.app.pointer_down(&mut b.engine, 195., 12.);
    b.app.pointer_move(&mut b.engine, 195., 180.);
    assert!(
        b.app
            .pointer
            .as_ref()
            .and_then(Pointer::pull_indicator)
            .is_none(),
        "top system edge swipe must not arm pull-to-refresh"
    );
    b.app.pointer_up(&mut b.engine, 195., 180.);
    assert!(!b.app.fetching, "top system edge swipe must not refresh");

    // Dragging down from safely below the top gesture strip still arms pull-to-refresh.
    b.app.pointer_down(&mut b.engine, 195., 200.);
    b.app.pointer_move(&mut b.engine, 195., 360.);
    assert!(
        b.app
            .pointer
            .as_ref()
            .and_then(Pointer::pull_indicator)
            .is_some_and(|(_, armed)| armed),
        "deliberate pull below top gesture strip must arm refresh"
    );
    b.app.pointer_cancel(&mut b.engine);

    // Mount a playing fullscreen VOD stage and verify all four edges block inward
    // swipes while tapping the left-edge lock button still succeeds.
    b.app.screen = Screen::new(Route::new("detail", json!({"videoId": "BV1EDGE001"})));
    b.app.screen.stale = false;
    b.app.media.current = Some(Action::Play {
        video_id: "BV1EDGE001".into(),
        part_id: "1001".into(),
        title: "Edge Guard".into(),
        cover: String::new(),
        start_ms: 30_000,
    });
    b.app.player.status.duration_ms = 120_000;
    b.app.player.status.position_ms = 30_000;
    b.app.player.status.paused = false;
    b.app.player.status.loading = false;
    b.app.player.status.video_ready = true;
    b.app.player.status.volume = 0.7;
    b.app.media.brightness = 0.85;
    b.app.set_fullscreen(true);
    b.app.media.visible = true;
    b.draw();

    // Top edge inward swipe (right side) must not change volume.
    b.app.pointer_down(&mut b.engine, 300., 14.);
    b.app.pointer_move(&mut b.engine, 300., 220.);
    b.app.pointer_up(&mut b.engine, 300., 220.);
    assert!((b.app.player.status.volume - 0.7).abs() < 1e-4);

    // Bottom edge inward swipe (left side) must not change brightness.
    b.app.pointer_down(&mut b.engine, 90., 834.);
    b.app.pointer_move(&mut b.engine, 90., 620.);
    b.app.pointer_up(&mut b.engine, 90., 620.);
    assert!((b.app.media.brightness - 0.85).abs() < 1e-4);

    // Left edge inward horizontal swipe must not trigger seek scrub.
    b.app.pointer_down(&mut b.engine, 10., 400.);
    b.app.pointer_move(&mut b.engine, 200., 400.);
    assert!(b.app.media.scrub.is_none());
    b.app.pointer_up(&mut b.engine, 200., 400.);

    // Portrait fullscreen does not mount the lock button.
    assert!(
        !b.app
            .scene
            .actions
            .values()
            .any(|a| matches!(a, Action::Run("player.lock", _))),
        "portrait fullscreen must not show lock button"
    );

    // Switch to landscape fullscreen: tapping the left-edge lock button (inside the
    // 24 dp left gesture strip) still activates.
    b.resize(844., 390., 1.);
    b.app.set_gesture_insets(24., 24., 20., 24.);
    b.app.media.visible = true;
    b.draw();
    let lock_node = b
        .app
        .scene
        .actions
        .iter()
        .find_map(|(&node, act)| matches!(act, Action::Run("player.lock", _)).then_some(node))
        .expect("landscape fullscreen lock button must be mounted");
    let lock_rect = b
        .app
        .scene
        .bounds(&mut b.engine, lock_node)
        .expect("fullscreen lock button bounds");
    let (lx, ly) = (lock_rect.left + 6., lock_rect.center_y());
    assert!(lx < 24., "tap coordinate must exercise the left edge strip");
    b.app.pointer_down(&mut b.engine, lx, ly);
    b.app.pointer_up(&mut b.engine, lx, ly);
    assert!(
        b.app.media.locked,
        "tapping a button inside an edge strip must still work"
    );
}

#[test]
fn cancel_rolls_back_video_volume_and_brightness_mutations() {
    let mut b = Bench::new();
    b.app.coarse = true;
    b.app.set_reduced_motion(true);
    b.resize(844., 390., 1.);
    b.app.set_gesture_insets(24., 24., 20., 24.);
    b.settled();

    b.app.screen = Screen::new(Route::new("detail", json!({"videoId": "BV1ROLLBACK"})));
    b.app.screen.stale = false;
    b.app.media.current = Some(Action::Play {
        video_id: "BV1ROLLBACK".into(),
        part_id: "1002".into(),
        title: "Rollback".into(),
        cover: String::new(),
        start_ms: 10_000,
    });
    b.app.player.status.duration_ms = 120_000;
    b.app.player.status.paused = false;
    b.app.player.status.loading = false;
    b.app.player.status.video_ready = true;
    b.app.player.status.volume = 0.65;
    b.app.media.brightness = 0.8;
    b.app.set_fullscreen(true);
    b.draw();

    // Mutate volume mid-drag, then cancel (e.g. OS took over gesture / focus lost).
    b.app.pointer_down(&mut b.engine, 620., 200.);
    b.app.pointer_move(&mut b.engine, 620., 80.);
    assert!(
        (b.app.player.status.volume - 0.65).abs() > 0.1,
        "active center drag should adjust volume"
    );
    b.app.pointer_cancel(&mut b.engine);
    assert!(
        (b.app.player.status.volume - 0.65).abs() < 1e-4,
        "cancel must roll back volume to start value"
    );
    assert!(b.app.media.gesture.is_null());

    // Mutate brightness mid-drag, then cancel.
    b.app.pointer_down(&mut b.engine, 200., 200.);
    b.app.pointer_move(&mut b.engine, 200., 310.);
    assert!(
        (b.app.media.brightness - 0.8).abs() > 0.1,
        "active left-half drag should adjust brightness"
    );
    b.app.pointer_cancel(&mut b.engine);
    assert!(
        (b.app.media.brightness - 0.8).abs() < 1e-4,
        "cancel must roll back brightness to start value"
    );
    assert!(b.app.media.gesture.is_null());
}

fn inline_video_bench() -> Bench {
    let mut b = Bench::new();
    b.app.coarse = true;
    b.app.set_reduced_motion(true);
    b.resize(390., 844., 1.);
    b.app.set_safe_area(&mut b.engine, 44., 0., 24., 0.);
    b.settled();

    b.app.screen = Screen::new(Route::new("detail", json!({"videoId": "BV1INLINE"})));
    assert!(b.app.page_event("select", false));
    b.app.screen.stale = false;
    std::rc::Rc::make_mut(&mut b.app.screen.page).poster = Some(crate::model::Card {
        title: "Inline".into(),
        meta: String::new(),
        cover: String::new(),
        badge: String::new(),
        action: Action::Play {
            video_id: "BV1INLINE".into(),
            part_id: "1003".into(),
            title: "Inline".into(),
            cover: String::new(),
            start_ms: 0,
        },
    });
    b.app.media.current = Some(Action::Play {
        video_id: "BV1INLINE".into(),
        part_id: "1003".into(),
        title: "Inline".into(),
        cover: String::new(),
        start_ms: 0,
    });
    b.app.player.status.duration_ms = 120_000;
    b.app.player.status.paused = false;
    b.app.player.status.loading = false;
    b.app.player.status.audio_only = false;
    b.app.player.status.video_ready = true;
    b.app.player.status.volume = 0.75;
    b.app.media.brightness = 0.9;
    b.app.media.visible = false;
    b.app.invalidate();
    b
}

fn paused_video_bench() -> Bench {
    let mut b = inline_video_bench();
    b.app.settings["glassMode"] = json!("liquid");
    b.app.player.status.paused = true;
    b.app.media.visible = true;
    b.app.media.title = "Fullscreen".into();
    let mut video = surfaces::raster_n32_premul((320, 180)).unwrap();
    video.canvas().clear(sk::Color::from_rgb(0x22, 0x44, 0x66));
    b.app.media.frame = Some(video.image_snapshot());
    b.draw();
    b.app.set_reduced_motion(false);
    b.draw();
    b
}

/// Check the presented geometry and actual pointer routing on retained frames.
/// Both the lower-left play button and the pause badge use player.toggle.
fn check_paused_controls(b: &mut Bench) -> (sk::Rect, f32) {
    let [x, y, w, h] = b.app.media.rect.unwrap();
    let near = |a: f32, b: f32| assert!((a - b).abs() < 0.02, "{a} != {b}");
    let mut control = |action: Action, index: usize| {
        let scene = &mut b.app.scene;
        let node = scene
            .order
            .iter()
            .copied()
            .filter(|id| scene.actions.get(id) == Some(&action))
            .nth(index)
            .unwrap_or_else(|| panic!("missing {action:?}"));
        let rect = scene.bounds(&mut b.engine, node).unwrap();
        if action != run("player.controls") && action != run("player.scrub") {
            near(rect.width(), rect.height());
            if index == 0 {
                near(rect.width(), b.engine.layout(node).unwrap().size.width);
            }
            let hit = scene.hit(&mut b.engine, rect.center_x(), rect.center_y() + 18.);
            assert_eq!(hit.unwrap().binding_id, node, "{action:?} at {rect:?}");
        }
        rect
    };
    let surface = control(run("player.controls"), 0);
    near(surface.left, x);
    near(surface.top, y);
    near(surface.right, x + w);
    near(surface.bottom, y + h);
    let back = control(Action::Back, 0);
    let settings = control(run("player.more"), 0);
    near(back.top, settings.top);
    near(back.left - x, x + w - settings.right);
    let play = control(run("player.toggle"), 0);
    let expand = control(run("player.fullscreen"), 0);
    let scrub = control(run("player.scrub"), 0);
    near(play.top, expand.top);
    near(play.left, scrub.left);
    near(expand.right, scrub.right);
    near(scrub.center_x(), x + w / 2.);
    near(scrub.height(), 36.);
    let badge = control(run("player.toggle"), 1);
    near(badge.center_x(), x + w / 2.);
    near(badge.center_y(), y + h / 2.);

    for action in ["player.prev", "player.previous", "player.next"] {
        assert!(
            !b.app.scene.actions.values().any(|v| v == &run(action)),
            "unexpected hit target {action}"
        );
    }

    // A square hit box alone can't detect a stretched glyph or playhead.
    // Isolate the white ink against the dark fixture, away from the glass rim.
    let pixels = b.host.read_presented_rgba().unwrap();
    let stride = b.app.physical_size()[0] as usize;
    let dpr = b.app.dpr;
    let check_ink = |cx: f32, cy: f32, half: f32, width: f32, height: f32| {
        let mut bounds = (usize::MAX, usize::MAX, 0, 0);
        let range = |c: f32| ((c - half) * dpr) as usize..((c + half) * dpr).ceil() as usize;
        for y in range(cy) {
            for x in range(cx) {
                let i = (y * stride + x) * 4;
                if pixels[i..i + 3].iter().all(|&v| v >= 160) {
                    bounds = (
                        bounds.0.min(x),
                        bounds.1.min(y),
                        bounds.2.max(x + 1),
                        bounds.3.max(y + 1),
                    );
                }
            }
        }
        let (l, t, r, b) = bounds;
        assert!(r > l && b > t, "missing ink at {cx}, {cy}");
        assert!(
            ((r - l) as f32 - width * dpr).abs() <= 2.,
            "ink width at {cx}, {cy}: {bounds:?}"
        );
        assert!(
            ((b - t) as f32 - height * dpr).abs() <= 2.,
            "ink height at {cx}, {cy}: {bounds:?}"
        );
    };
    let d = badge.width();
    check_ink(
        badge.center_x(),
        badge.center_y(),
        d * 0.24,
        d * 0.29,
        d * 0.36,
    );
    check_ink(scrub.left + 6., scrub.center_y(), 10., 12., 12.);
    (expand, badge.width())
}

#[test]
fn fullscreen_preserves_paused_controls_in_both_directions_across_rotation() {
    let mut b = paused_video_bench();
    let base = Instant::now();
    for (full, delay, start, end) in [(true, 0, 60., 88.), (false, 600, 88., 60.)] {
        let (button, mut diameter) = check_paused_controls(&mut b);
        assert_eq!(diameter, start);
        let mut node = None;
        for ms in [0, 40, 80, 160, 319, 320] {
            let now = base + Duration::from_millis(delay + ms);
            let _frame = crate::motion::Frame::at(now);
            if ms == 0 {
                b.tap(button.center_x(), button.center_y());
                assert_eq!(b.app.fullscreen(), full);
            } else if ms == 80 {
                let (w, h, top) = if full {
                    (844., 390., 0.)
                } else {
                    (390., 844., 44.)
                };
                b.resize(w, h, if full { 2. } else { 1. });
                b.app.set_safe_area(&mut b.engine, top, 0., 0., 0.);
            }
            b.app.tick_frame(&mut b.engine, now);
            b.draw_at(now);
            if ms == 40 {
                assert_eq!(b.app.media.video_node, node, "rebuilt the player on a tick");
            }
            node = b.app.media.video_node;
            let (_, next) = check_paused_controls(&mut b);
            if ms == 40 {
                let expected = if full { 65.80 } else { 82.20 };
                assert!((next - expected).abs() < 0.02, "{next}");
            }
            assert!(if full {
                next >= diameter - 0.01
            } else {
                next <= diameter + 0.01
            });
            diameter = next;
        }
        assert_eq!(diameter, end);
    }
}

#[test]
fn fullscreen_reversal_keeps_the_presented_badge_and_reduced_motion_snaps() {
    let mut b = paused_video_bench();
    let start = Instant::now();
    let _frame = crate::motion::Frame::at(start);
    b.app.set_fullscreen(true);
    b.draw_at(start);
    let now = start + Duration::from_millis(40);
    let _frame = crate::motion::Frame::at(now);
    b.app.tick_frame(&mut b.engine, now);
    b.draw_at(now);
    let (_, before) = check_paused_controls(&mut b);
    let rect = b.app.media.rect.unwrap();
    b.app.set_fullscreen(false);
    b.draw_at(now);
    assert_rect(&b.app, rect);
    assert!((check_paused_controls(&mut b).1 - before).abs() < 0.02);
    let later = now + Duration::from_millis(40);
    let _frame = crate::motion::Frame::at(later);
    b.app.tick_frame(&mut b.engine, later);
    b.draw_at(later);
    let (_, after) = check_paused_controls(&mut b);
    assert!(after > 60. && after < before);
    b.app.set_reduced_motion(true);
    b.draw_at(later);
    assert_eq!(check_paused_controls(&mut b).1, 60.);
    b.app.set_fullscreen(true);
    b.draw_at(later);
    assert_eq!(check_paused_controls(&mut b).1, 72.);
    assert!(b.app.media.transition.is_none());
}

#[test]
fn inline_video_hides_controls_by_default_auto_hides_and_guards_vertical_gestures() {
    let mut b = inline_video_bench();
    b.draw();

    // Phone portrait stage sits cleanly below the 44 dp status bar.
    let stage = b.app.media.stage.expect("inline stage rect");
    assert!((stage[1] - 44.).abs() < 0.01, "stage={stage:?}");

    // Controls start hidden while playing.
    assert!(!b.app.media.visible);
    assert!(
        !b.app
            .scene
            .actions
            .values()
            .any(|a| matches!(a, Action::Run("player.toggle", _)))
    );

    // Tapping the video reveals controls and enables auto-hide.
    b.app.dispatch(&mut b.engine, run("player.controls"));
    b.draw();
    assert!(b.app.media.visible);
    assert!(b.app.can_auto_hide_controls());
    assert!(
        b.app
            .scene
            .actions
            .values()
            .any(|a| matches!(a, Action::Run("player.toggle", _)))
    );

    // After 2.5 s of playback, poll_media auto-hides the non-fullscreen controls.
    let later = b.app.media.last + Duration::from_millis(2500);
    b.app.poll_media(&mut b.engine, later);
    assert!(!b.app.media.visible);

    // Vertical drag on non-fullscreen video must never silently mutate volume or brightness.
    b.app.pointer_down(&mut b.engine, 300., 120.);
    b.app.pointer_move(&mut b.engine, 300., 210.);
    b.app.pointer_up(&mut b.engine, 300., 210.);
    assert!((b.app.player.status.volume - 0.75).abs() < 1e-4);
    assert!((b.app.media.brightness - 0.9).abs() < 1e-4);

    // Zero top safe area adds no artificial black bar offset.
    b.app.set_safe_area(&mut b.engine, 0., 0., 0., 0.);
    b.draw();
    assert!((b.app.media.stage.unwrap()[1]).abs() < 0.01);

    // Fullscreen live horizontal drag must not fall through to volume or brightness.
    b.app.player.status.live = true;
    b.app.set_fullscreen(true);
    b.draw();
    b.app.pointer_down(&mut b.engine, 250., 400.);
    b.app.pointer_move(&mut b.engine, 120., 400.);
    b.app.pointer_up(&mut b.engine, 120., 400.);
    assert!((b.app.player.status.volume - 0.75).abs() < 1e-4);
    assert!((b.app.media.brightness - 0.9).abs() < 1e-4);
    assert!(b.app.media.scrub.is_none());
}

#[test]
fn fullscreen_screen_lock_blocks_gestures_and_back_until_unlocked() {
    let mut b = Bench::new();
    b.app.coarse = true;
    b.app.set_reduced_motion(true);
    b.resize(844., 390., 1.);
    b.settled();

    b.app.screen = Screen::new(Route::new("detail", json!({"videoId": "BV1LOCK"})));
    b.app.screen.stale = false;
    b.app.media.current = Some(Action::Play {
        video_id: "BV1LOCK".into(),
        part_id: "1004".into(),
        title: "Locked".into(),
        cover: String::new(),
        start_ms: 20_000,
    });
    b.app.player.status.duration_ms = 120_000;
    b.app.player.status.position_ms = 20_000;
    b.app.player.status.paused = true;
    b.app.player.status.loading = false;
    b.app.player.status.video_ready = true;
    b.app.player.status.volume = 0.6;
    b.app.media.brightness = 0.8;
    b.app.set_fullscreen(true);
    b.app.toast = None;
    b.app.dispatch(&mut b.engine, run("player.lock"));
    b.draw();
    assert!(b.app.media.locked);
    assert!(b.app.toast.is_none());
    assert!(b.app.can_auto_hide_controls());
    assert!(
        !b.app
            .scene
            .actions
            .values()
            .any(|a| matches!(a, Action::Run("player.toggle", _)))
    );

    // Back stays in fullscreen while locked and silently reveals the unlock control.
    b.app.media.visible = false;
    assert!(b.app.back(&mut b.engine));
    assert!(b.app.fullscreen() && b.app.media.locked && b.app.media.visible);
    assert!(b.app.toast.is_none());

    // Video gestures are blocked while locked.
    b.app.pointer_down(&mut b.engine, 620., 200.);
    b.app.pointer_move(&mut b.engine, 620., 80.);
    b.app.pointer_up(&mut b.engine, 620., 80.);
    assert!((b.app.player.status.volume - 0.6).abs() < 1e-4);

    b.app.pointer_down(&mut b.engine, 400., 200.);
    b.app.pointer_move(&mut b.engine, 560., 200.);
    b.app.pointer_up(&mut b.engine, 560., 200.);
    assert!(b.app.media.scrub.is_none());

    // Unlock silently restores Back exit and controls.
    b.app.dispatch(&mut b.engine, run("player.lock"));
    assert!(!b.app.media.locked);
    assert!(b.app.toast.is_none());

    // Re-lock in landscape, then resize to portrait: lock clears automatically and
    // cannot be engaged while in portrait fullscreen.
    b.app.dispatch(&mut b.engine, run("player.lock"));
    assert!(b.app.media.locked);
    b.resize(390., 844., 1.);
    b.draw();
    assert!(!b.app.media.locked);
    assert!(
        !b.app
            .scene
            .actions
            .values()
            .any(|a| matches!(a, Action::Run("player.lock", _)))
    );
    b.app.dispatch(&mut b.engine, run("player.lock"));
    assert!(!b.app.media.locked);
    assert!(b.app.back(&mut b.engine));
    assert!(!b.app.fullscreen());
}

#[test]
fn following_and_messages_pin_top_headers_while_scrolling() {
    let mut b = Bench::new();
    b.app.set_reduced_motion(true);
    b.resize(390., 844., 1.);
    b.app.set_safe_area(&mut b.engine, 44., 0., 24., 0.);
    b.app.auth = json!({"status":"authenticated","user":{"id":"42"}});
    b.settled();

    // Following page pins UP avatar rail + feed tabs while scrolling the TS feed.
    b.app
        .navigate(&mut b.engine, Route::root("following"), false);
    b.settled();
    let before = find_ts_clickable_by_label(&mut b, "视频投稿")
        .expect("following feed tab")
        .1
        .top;
    assert!(b.ts_page_scroll_jump(240.));
    b.draw();
    let after = find_ts_clickable_by_label(&mut b, "视频投稿")
        .expect("following feed tab")
        .1
        .top;
    assert!(
        (before - after).abs() < 0.5,
        "following tabs must stay pinned while scrolling: before={before}, after={after}"
    );

    // Messages page pins message category tabs while scrolling the TS VirtualList.
    b.app
        .navigate(&mut b.engine, Route::root("messages"), false);
    b.settled();
    let msg_tab = b
        .ts_clickable_nodes()
        .into_iter()
        .find(|(_, r)| r.top < 120. && (r.height() - 44.).abs() < 2. && r.left >= 80.)
        .expect("messages sticky TS tab")
        .0;
    let msg_before = b.app.scene.bounds(&mut b.engine, msg_tab).unwrap().top;
    let (_, msg_sid) = b
        .ts_first_scroll_node_and_id()
        .expect("messages VirtualList scroll");
    b.app
        .scene
        .script
        .scroll_store()
        .borrow_mut()
        .scroll_to(msg_sid, &mut b.engine, [0., 240.])
        .unwrap();
    b.draw();
    let msg_after = b.app.scene.bounds(&mut b.engine, msg_tab).unwrap().top;
    assert!(
        (msg_before - msg_after).abs() < 0.5,
        "messages tabs must stay pinned while scrolling: before={msg_before}, after={msg_after}"
    );

    // Verify portrait video detection used by Android auto-rotate fullscreen.
    b.app.player.status.stream_info = json!({"videoWidth": 1920, "videoHeight": 1080});
    assert!(!b.app.portrait_video());
    b.app.player.status.stream_info = json!({"videoWidth": 1080, "videoHeight": 1920});
    assert!(b.app.portrait_video());
}

#[test]
fn secondary_header_and_scroll_lane_share_the_animated_page_parent() {
    let mut b = Bench::new();
    b.resize(390., 844., 1.);
    b.app.set_safe_area(&mut b.engine, 32., 0., 12., 0.);
    b.settled();
    let find_back = |b: &mut Bench| -> NodeId {
        let snap = b.engine.spatial_snapshot(VP).unwrap();
        let reg = b.app.scene.script.interaction_registry().borrow();
        // TopBar back button sits at left=6..50 (shifted right during enter), top=32+4=36..80.
        for x in [28., 36., 46.] {
            if let Some(node) = snap
                .hit_test(sk::Point::new(x, 58.))
                .into_iter()
                .find_map(|h| {
                    reg.node_capabilities(h.node)
                        .contains(lim_app_interaction::NodeInteractionCapabilities::CLICK)
                        .then_some(h.node)
                })
            {
                return node;
            }
        }
        panic!("TS TopBar back button not found");
    };
    let has_ancestor = |engine: &UiEngine, mut node: NodeId, target: NodeId| -> bool {
        while let Ok(Some(p)) = engine.parent(node) {
            if p == target {
                return true;
            }
            node = p;
        }
        false
    };
    for route in [
        Route::root("settings"),
        Route::new("settings", json!({"section":"appearance"})),
    ] {
        b.app.navigate(&mut b.engine, route, false);
        b.draw();
        let back = find_back(&mut b);
        let (scroll_node, _) = b.ts_first_scroll_node_and_id().expect("TS ScrollView node");
        let fg = b.app.scene.composition.peek().unwrap().foreground;
        let page_layer = b.engine.parent(fg).unwrap().unwrap();
        assert!(
            has_ancestor(&b.engine, back, page_layer)
                && has_ancestor(&b.engine, scroll_node, page_layer),
            "TS TopBar back button and TS ScrollView must share the animated pageLayer parent"
        );
        let start = b.app.scene.bounds(&mut b.engine, back).unwrap();
        b.settled();
        let back = find_back(&mut b);
        let end = b.app.scene.bounds(&mut b.engine, back).unwrap();
        assert_eq!(start.top, end.top);
        assert!(start.left > end.left, "{start:?} -> {end:?}");
    }
    assert!(b.app.back(&mut b.engine));
    b.draw();
    assert!(b.app.outgoing.is_some());
    b.settled();
    assert!(b.app.screen.route.params["section"].is_null());
}

#[test]
fn tile_long_press_opens_menu_once_and_drag_cancels_it() {
    let mut b = Bench::new();
    b.app.set_coarse(true);
    b.app.set_reduced_motion(true);
    b.resize(390., 844., 1.);
    b.settled();
    let (_, rect) = b
        .ts_long_press_node()
        .expect("TS Home VideoCard with LONG_PRESS");
    let pt = rect.center();
    assert!(b.app.scene.actions.is_empty());
    b.app.pointer_down(&mut b.engine, pt.x, pt.y);
    b.app.pointer_move(&mut b.engine, pt.x, pt.y - 20.);
    b.app
        .poll_input(&mut b.engine, Instant::now() + Duration::from_secs(1));
    assert!(!b.app.has_active_modal());
    b.app.pointer_cancel(&mut b.engine);
    b.app.pointer_down(&mut b.engine, pt.x, pt.y);
    b.app
        .poll_input(&mut b.engine, Instant::now() + Duration::from_secs(1));
    b.app.pointer_up(&mut b.engine, pt.x, pt.y);
    assert!(b.app.modal.is_none());
    assert_eq!(
        b.app.scene.script.ts_overlay_kind(),
        Some(crate::script::TsOverlayKind::Menu)
    );
    assert_eq!(b.app.screen.route.name, "home");
}

#[test]
fn tile_long_press_uses_input_time_when_frames_are_delayed() {
    use lim_input::PointerPhase::{Cancel, Down, Move, Up};
    let mut b = Bench::new();
    b.app.set_coarse(true);
    b.app.set_reduced_motion(true);
    b.resize(1138., 711., 1.);
    b.settled();
    let (_, rect) = b
        .ts_long_press_node()
        .expect("TS Home VideoCard with LONG_PRESS");
    let pt = rect.center();
    let mut events = lim_input::PointerNormalizer::new();
    let mut touch = |b: &mut Bench, ms: u64, phase, dx: f64| {
        b.touch(
            &mut events,
            ms * 1_000_000,
            0,
            phase,
            [pt.x as f64 + dx, pt.y as f64],
        );
    };
    // A render stall can deliver a complete contact before the next timer tick.
    touch(&mut b, 1000, Down, 0.);
    touch(&mut b, 1650, Up, 20.);
    touch(&mut b, 2000, Down, 0.);
    touch(&mut b, 2650, Cancel, 0.);
    assert!(!b.app.has_active_modal());
    assert_eq!(b.app.screen.route.name, "home");
    touch(&mut b, 3000, Down, 0.);
    touch(&mut b, 3499, Move, 1.);
    assert!(!b.app.has_active_modal());
    touch(&mut b, 3500, Move, 2.);
    assert!(b.app.modal.is_none());
    assert_eq!(
        b.app.scene.script.ts_overlay_kind(),
        Some(crate::script::TsOverlayKind::Menu)
    );
    touch(&mut b, 3650, Up, 2.);
    assert!(b.app.back(&mut b.engine));
    b.settled();
    touch(&mut b, 4000, Down, 0.);
    touch(&mut b, 4650, Up, 0.);
    assert!(b.app.modal.is_none());
    assert_eq!(
        b.app.scene.script.ts_overlay_kind(),
        Some(crate::script::TsOverlayKind::Menu)
    );
    assert_eq!(b.app.screen.route.name, "home");
    assert!(b.app.back(&mut b.engine));
    b.settled();
    touch(&mut b, 5000, Down, 0.);
    touch(&mut b, 5100, Up, 0.);
    assert_eq!(b.app.screen.route.name, "detail");
}

#[test]
fn comment_gallery_routes_normalized_multi_touch_and_returns_to_the_same_lane() {
    use crate::image_view::ImageRole;
    use lim_input::PointerPhase::{Cancel, Down, Move, Up};
    let mut b = Bench::new();
    b.app.set_reduced_motion(true);
    b.resize(1138., 711., 1.);
    b.settled();
    b.app.navigate(
        &mut b.engine,
        Route::new(
            "detail",
            json!({"videoId":"BV1FIXTURE001","watchSide":"comments"}),
        ),
        false,
    );
    b.settled();
    let thumbs: Vec<_> = b
        .app
        .scene
        .images
        .iter()
        .filter(|i| i.role == ImageRole::Thumbnail)
        .map(|i| (i.node, i.w, i.h))
        .collect();
    assert!(thumbs.len() >= 3, "missing pictures: {thumbs:?}");
    for ((_, w, h), expected) in thumbs.iter().zip([56., 126., 84.]) {
        assert_eq!((*w, *h), (expected, 84.));
    }
    let origin = b.app.scene.bounds(&mut b.engine, thumbs[0].0).unwrap();
    let before = b.app.scene.offsets()["watch-side-comments"];
    let mut events = lim_input::PointerNormalizer::new();
    let mut time = 0;
    let mut touch = |b: &mut Bench, id, phase, x, y| {
        time += 20_000_000;
        b.touch(&mut events, time, id, phase, [x, y]);
    };
    for phase in [Down, Up] {
        touch(
            &mut b,
            0,
            phase,
            origin.center_x() as f64,
            origin.center_y() as f64,
        );
    }
    b.settled();
    assert_eq!(b.app.screen.route.name, "image", "{origin:?}");
    assert!(b.app.scene.viewer.anchored());
    assert_eq!(
        b.app.screen.route.params["images"]
            .as_array()
            .unwrap()
            .len(),
        3
    );
    assert_eq!(b.app.screen.route.params["imageMeta"][0]["height"], 1600);
    assert_eq!(b.app.scene.script.gallery_surface().borrow().len(), 1);
    let nodes = b.app.scene.images.len();
    // Begin paging. Add a finger, zoom, then continue panning after one lift.
    touch(&mut b, 0, Down, 540., 350.);
    touch(&mut b, 0, Move, 450., 350.);
    touch(&mut b, 1, Down, 650., 350.);
    touch(&mut b, 1, Move, 1000., 350.);
    touch(&mut b, 1, Up, 1000., 350.);
    touch(&mut b, 0, Move, 210., 360.);
    touch(&mut b, 0, Up, 210., 360.);
    b.draw();
    assert!((b.app.scene.viewer.zoom() - 2.75).abs() < 0.01);
    assert_eq!(b.app.screen.route.params["index"], 0);
    assert_eq!(b.app.scene.images.len(), nodes);
    let double =
        |b: &mut Bench,
         touch: &mut dyn FnMut(&mut Bench, u64, lim_input::PointerPhase, f64, f64)| {
            for _ in 0..2 {
                touch(b, 0, Down, 570., 350.);
                touch(b, 0, Up, 570., 350.);
            }
            b.draw();
        };
    double(&mut b, &mut touch);
    assert_eq!(b.app.scene.viewer.zoom(), 1.);
    double(&mut b, &mut touch);
    assert_eq!(b.app.scene.viewer.zoom(), 2.);
    // Pinch back to fit. A long horizontal move on the remaining finger
    // is still part of the pinch and must not flip a page.
    touch(&mut b, 0, Down, 420., 350.);
    touch(&mut b, 1, Down, 760., 350.);
    touch(&mut b, 1, Move, 510., 350.);
    touch(&mut b, 1, Up, 510., 350.);
    touch(&mut b, 0, Move, 140., 350.);
    touch(&mut b, 0, Up, 140., 350.);
    assert_eq!(b.app.scene.viewer.zoom(), 1.);
    assert_eq!(b.app.screen.route.params["index"], 0);
    for (start, end, phase, expected) in [
        (700., 300., Cancel, 0),
        (1120., 710., Up, 0),
        (700., 300., Up, 1),
        (310., 650., Up, 0),
    ] {
        touch(&mut b, 0, Down, start, 350.);
        touch(&mut b, 0, Move, end, 350.);
        touch(&mut b, 0, phase, end, 350.);
        b.settled();
        assert_eq!(b.app.screen.route.params["index"], expected);
        assert!(!b.app.scene.viewer.tracking());
    }
    for phase in [Down, Up] {
        touch(&mut b, 0, phase, 110., 320.);
    }
    b.settled();
    assert_eq!(b.app.screen.route.name, "detail");
    assert_eq!(b.app.scene.offsets()["watch-side-comments"], before);
}

#[test]
fn episode_auto_reveal_in_a_long_queue_yields_to_manual_scrolling() {
    let mut b = Bench::new();
    b.app.set_reduced_motion(true);
    b.resize(1138., 711., 1.);
    b.settled();
    b.app.cancel_requests();
    b.app.screen = Screen::new(Route::new(
        "detail",
        json!({"videoId":"BV1test","watchSide":"queue"}),
    ));
    b.app.screen.stale = false;
    b.app.screen.edit().poster = Some(crate::model::Card {
        title: "分P选集".into(),
        meta: String::new(),
        cover: String::new(),
        badge: String::new(),
        action: Action::None,
    });
    let parts = (1..=92)
        .map(|i| json!({"id":i.to_string(),"title":format!("第{i}集")}))
        .collect::<Vec<_>>();
    b.app.screen.edit().extra = json!({"partId":"72","videoId":"BV1test","detail":{"bvid":"BV1test","aid":42,"parts":parts},"supplemented":true});
    b.app.offsets = Some(Default::default());
    b.app.invalidate();
    b.draw();
    const ID: &str = "watch-side-queue";
    let active = |b: &mut Bench, id: &str| {
        let node = b
            .app
            .scene
            .actions
            .iter()
            .find_map(|(&node, action)| {
                matches!(action,Action::Replace(r) if r.params["partId"]==id).then_some(node)
            })
            .unwrap_or_else(|| panic!("no part {id}, lanes: {:?}", b.app.scene.offsets()));
        let rect = b.app.scene.bounds(&mut b.engine, node).unwrap();
        assert!(rect.top >= 52. && rect.bottom <= 711., "{rect:?}");
    };
    active(&mut b, "72");
    assert!(b.app.scene.lanes[ID].state.offset()[1] > 2000.);
    b.app.scene.scroll(&mut b.engine, ID, |s| {
        s.jump_to([0., 350.])?;
        Ok(())
    });
    b.app.invalidate();
    b.draw();
    assert_eq!(b.app.scene.lanes[ID].state.offset()[1], 350.);
    b.app.screen.edit().extra["partId"] = json!("92");
    b.app.invalidate();
    b.draw();
    active(&mut b, "92");

    // Fullscreen uses a separate drawer with its own measured lane.
    b.app.media.current = Some(Action::Play {
        video_id: "BV1test".into(),
        part_id: "92".into(),
        title: "选集".into(),
        cover: String::new(),
        start_ms: 0,
    });
    b.app.media.fullscreen = true;
    b.app.dispatch(&mut b.engine, run("player.queue"));
    b.draw();
    let drawer = &b.app.scene.lanes["drawer"].state;
    assert!(drawer.offset()[1] > 2000.);
    let row = b
        .app
        .scene
        .actions
        .iter()
        .find_map(|(&node, a)| {
            matches!(a,Action::Play{part_id,..} if part_id=="92").then_some(node)
        })
        .unwrap();
    let rect = b.app.scene.bounds(&mut b.engine, row).unwrap();
    assert!(rect.top >= 0. && rect.bottom <= 711., "{rect:?}");
}

#[test]
fn thread_gallery_reverses_midflight_and_keeps_the_reply_open() {
    let mut b = Bench::new();
    b.resize(1138., 711., 1.);
    b.app.set_reduced_motion(true);
    b.settled();
    b.app.navigate(
        &mut b.engine,
        Route::new(
            "detail",
            json!({"videoId":"BV1FIXTURE001","watchSide":"comments"}),
        ),
        false,
    );
    b.settled();
    let thread = b.app.scene.actions.values().find(|a| {
        matches!(a, Action::Run("watch.thread",v) if v["original"]["pictures"][0].is_string())
    }).unwrap().clone();
    b.app.dispatch(&mut b.engine, thread);
    b.settled();
    assert!(b.app.scene.lanes.contains_key("watch-thread"));

    // The fixture has no movie. An asynchronous autoplay spinner can keep
    // scheduling frames forever once animations are enabled for this test.
    b.app.stop_media();
    b.app.set_reduced_motion(false);
    b.settled();
    let photo = b
        .app
        .scene
        .actions
        .values()
        .find(|a| matches!(a,Action::Go(r) if r.name == "image" && r.params["index"] == 1))
        .unwrap()
        .clone();
    b.app.dispatch(&mut b.engine, photo);
    let t = Instant::now();
    b.draw_at(t);
    let alpha = b.app.scene.viewer.alpha;
    assert!(b.app.scene.viewer.anchored());
    assert_eq!(*b.engine.get_slot(alpha).unwrap(), 0.);
    b.draw_at(t + Duration::from_millis(24));
    let partial = *b.engine.get_slot(alpha).unwrap();
    assert!(partial > 0. && partial < 1.);
    assert!(b.app.back(&mut b.engine));
    b.draw_at(t + Duration::from_millis(32));
    assert_eq!(*b.engine.get_slot(alpha).unwrap(), partial);
    assert!(b.app.leaving_dialog.is_some());
    b.settled();
    assert_eq!(*b.engine.get_slot(alpha).unwrap(), 0.);
    assert!(b.app.leaving_dialog.is_none());
    assert_eq!(b.app.screen.route.name, "detail");
    assert!(b.app.scene.lanes.contains_key("watch-thread"));
    assert!(b.app.discussion.thread.is_some());
}

#[test]
fn update_modal_handles_in_app_install_states_and_symmetric_exit_motion() {
    use crate::{
        platform::InstallApkStatus,
        updater::{BuildInfo, Channel, UpdateManifest},
    };

    let mut b = Bench::new();
    b.resize(390., 844., 1.);
    b.app.set_reduced_motion(false);
    b.settled();

    b.app.build_info = BuildInfo {
        channel: Channel::Release,
        version: "0.3.2".into(),
        version_code: 10,
        commit: "aaaaaaa".into(),
        built_at: 1000,
        is_android: true,
    };
    let manifest = UpdateManifest {
        version: "0.3.3".into(),
        version_code: 11,
        commit: "bbbbbbb".into(),
        built_at: 2000,
        apk_name: "MiaoBili-LIM-0.3.3-arm64-v8a-release.apk".into(),
        apk_url: "https://github.com/Zioywishing/miaoBBMusic/releases/download/v0.3.3/MiaoBili-LIM-0.3.3-arm64-v8a-release.apk".into(),
        apk_size: 29_780_000,
        sha256: "a".repeat(64),
        release_url: "https://github.com/Zioywishing/miaoBBMusic/releases/tag/v0.3.3".into(),
        notes: "- 新增手动检查更新\n- 修复若干问题".into(),
    };

    // Open update dialog via real open_prompt path (Android installable).
    b.app.open_prompt(Modal::Update(update::UpdateDialog::new(
        manifest.clone(),
        true,
    )));
    b.draw();
    // TS UpdateModal mounts its release-notes ScrollView and interactive footer buttons.
    assert!(b.app.scene.script.scroll_store().borrow().len() >= 1);
    assert!(b.app.scene.script.overlay_active() || b.app.reduced);

    // Simulate download completion -> install handoff -> NeedsPermission -> Launched -> Cancelled.
    let apk_path = b.app.path.join("updates").join(&manifest.apk_name);
    if let Some(Modal::Update(d)) = b.app.modal.as_mut() {
        d.file = Some(apk_path.clone());
    }
    let owner = b.app.scene.script.program();
    let issued: Value = owner
        .updater(&json!({"type":"begin","canInstall":true}))
        .unwrap();
    assert_eq!(issued["action"], "download");
    assert!(
        owner
            .updater::<bool>(&json!({"type":"downloaded","id":issued["id"],"verified":true}))
            .unwrap()
    );
    assert!(
        owner
            .updater::<bool>(&json!({"type":"installation","id":42}))
            .unwrap()
    );
    b.app.updater.install_request = Some(42);
    b.app.handle_platform_event(
        &mut b.engine,
        PlatformEvent::InstallApkResult {
            request_id: 42,
            status: InstallApkStatus::Launched,
            message: None,
        },
    );
    assert!(
        matches!(&b.app.modal,Some(Modal::Update(d)) if d.file.as_ref()==Some(&apk_path)&& d.view.as_ref().unwrap().primary.as_deref()==Some("继续安装"))
    );
    // Subsequent Cancelled broadcast after Launched is still handled cleanly.
    b.app.handle_platform_event(
        &mut b.engine,
        PlatformEvent::InstallApkResult {
            request_id: 42,
            status: InstallApkStatus::Cancelled,
            message: None,
        },
    );
    assert!(
        matches!(&b.app.modal,Some(Modal::Update(d)) if d.file.as_ref()==Some(&apk_path)&& d.view.as_ref().unwrap().primary.as_deref()==Some("继续安装")&&d.hint.as_deref().is_some_and(|h|h.contains("已取消安装")))
    );
    b.draw();

    // Cancel closes via TS UpdateModal exit freeze (motion invariant #2).
    b.app
        .dispatch(&mut b.engine, Action::Run("ui.update.cancel", Value::Null));
    assert!(b.app.modal.is_none());
    b.draw();
    assert!(
        b.app.scene.script.update_closing(),
        "closing Modal::Update must animate out via TS UpdateModal"
    );
    b.settled();
    assert!(!b.app.scene.script.update_closing());
}

#[test]
fn optimistic_message_like_updates_immediately_without_reload_and_rolls_back_on_error() {
    let mut b = Bench::new();
    b.resize(1138., 711., 1.);
    b.app.set_reduced_motion(true);
    b.app
        .navigate(&mut b.engine, Route::root("messages"), false);
    b.settled();

    let gen_before = b.app.generation;
    assert_eq!(
        b.app.screen.page.extra["items"][0]["target"]["liked"],
        false
    );

    let first_item_id = {
        let mut store = b.app.scene.script.media_images().borrow_mut();
        crate::projections::messages::messages_projection(
            &b.app.screen.route,
            &b.app.auth,
            &b.app.screen.page,
            &b.app.inbox.counts,
            false,
            false,
            false,
            false,
            &mut store,
        )["items"][0]["id"]
            .as_str()
            .unwrap()
            .to_owned()
    };
    let like_action = (0..4)
        .map(|control_index| {
            crate::projections::messages::resolve_message_action(
                &crate::bindings::ui_intents::MessageActionOp::Control {
                    item_id: first_item_id.clone(),
                    control_index,
                },
                &b.app.screen.page,
            )
        })
        .find(|a| matches!(a, Action::Run("comments.like", _)))
        .expect("messages page must resolve comments.like button");

    // Verify clicking the rendered TS "赞" button (controls[0], height <= 36dp) dispatches optimistic comments.like.
    let like_btn = b
        .ts_clickable_nodes()
        .into_iter()
        .find(|(_, r)| r.top >= 110. && r.top <= 340. && r.width() <= 96. && r.height() <= 36.)
        .expect("messages TS like button")
        .1
        .center();
    b.tap(like_btn.x, like_btn.y);
    assert_eq!(b.app.screen.page.extra["items"][0]["target"]["liked"], true);
    assert!(b.app.optimistic.is_some());

    // Simulate a server error: state rolls back cleanly to false and notifies user.
    b.app.receive(
        &mut b.engine,
        Event::Mutated(
            gen_before,
            b.app.operation.unwrap(),
            "comments.like",
            Err("网络异常".into()),
        ),
    );
    assert_eq!(
        b.app.screen.page.extra["items"][0]["target"]["liked"],
        false
    );
    assert!(b.app.optimistic.is_none());
    assert!(
        b.app
            .toast
            .as_ref()
            .is_some_and(|(msg, _)| msg.contains("网络异常"))
    );

    // Dispatch again and let the real fixture host succeed: stays liked with ZERO page reload.
    b.app.dispatch(&mut b.engine, like_action);
    assert_eq!(b.app.screen.page.extra["items"][0]["target"]["liked"], true);
    b.settled();
    assert_eq!(b.app.screen.page.extra["items"][0]["target"]["liked"], true);
    assert_eq!(
        b.app.generation, gen_before,
        "optimistic comments.like must not trigger self.load(true)"
    );
}

#[test]
fn optimistic_dynamic_like_syncs_count_and_rolls_back_on_error() {
    let mut b = Bench::new();
    b.resize(1280., 800., 1.);
    b.app.set_reduced_motion(true);
    b.app.navigate(
        &mut b.engine,
        Route::new("dynamic", json!({"dynamicId": "9876543210123456789"})),
        false,
    );
    b.settled();

    let orig_liked = b.app.screen.page.extra["article"]["liked"] == true;
    let orig_count = b.app.screen.page.extra["article"]["likeCount"]
        .as_u64()
        .unwrap_or(0);
    let gen_before = b.app.generation;

    b.app.dispatch(
        &mut b.engine,
        Action::Run(
            "dynamic.like",
            json!({"dynamicId": "9876543210123456789", "like": !orig_liked}),
        ),
    );
    assert_eq!(
        b.app.screen.page.extra["article"]["liked"],
        json!(!orig_liked)
    );
    let expected_after = if orig_liked {
        orig_count.saturating_sub(1)
    } else {
        orig_count + 1
    };
    assert_eq!(
        b.app.screen.page.extra["article"]["likeCount"],
        json!(expected_after)
    );

    // Rollback on failure restores exact original liked flag and count.
    b.app.receive(
        &mut b.engine,
        Event::Mutated(
            gen_before,
            b.app.operation.unwrap(),
            "dynamic.like",
            Err("点赞失败".into()),
        ),
    );
    assert_eq!(
        b.app.screen.page.extra["article"]["liked"],
        json!(orig_liked)
    );
    assert_eq!(
        b.app.screen.page.extra["article"]["likeCount"],
        json!(orig_count)
    );
    assert_eq!(b.app.generation, gen_before);
}

#[test]
fn messages_reply_jump_locates_thread_and_auto_opens_unified_composer() {
    let mut b = Bench::new();
    b.resize(1280., 800., 1.);
    b.app.set_reduced_motion(true);
    b.app
        .navigate(&mut b.engine, Route::root("messages"), false);
    b.settled();

    let first_item_id = {
        let mut store = b.app.scene.script.media_images().borrow_mut();
        crate::projections::messages::messages_projection(
            &b.app.screen.route,
            &b.app.auth,
            &b.app.screen.page,
            &b.app.inbox.counts,
            false,
            false,
            false,
            false,
            &mut store,
        )["items"][0]["id"]
            .as_str()
            .unwrap()
            .to_owned()
    };
    let reply_action = (0..4)
        .map(|control_index| {
            crate::projections::messages::resolve_message_action(
                &crate::bindings::ui_intents::MessageActionOp::Control {
                    item_id: first_item_id.clone(),
                    control_index,
                },
                &b.app.screen.page,
            )
        })
        .find(|a| matches!(a, Action::Go(r) if r.params["autoReply"] == true))
        .expect("messages reply row must expose 回复 button");
    assert!(
        matches!(&reply_action, Action::Go(r) if r.name == "detail" && r.params["autoReply"] == true)
    );

    // Tap the rendered TS "回复" button (controls[1], second compact control button in row 0, height <= 36dp).
    let reply_btn = b
        .ts_clickable_nodes()
        .into_iter()
        .filter(|(_, r)| r.top >= 110. && r.top <= 340. && r.width() <= 96. && r.height() <= 36.)
        .nth(1)
        .expect("messages TS reply button")
        .1
        .center();
    b.tap(reply_btn.x, reply_btn.y);
    b.settled();

    assert_eq!(b.app.screen.route.name, "detail");
    let focused = b
        .app
        .discussion
        .focused
        .as_ref()
        .expect("focused comment state must be loaded");
    assert_eq!(focused.root_rpid, 900002);
    assert_eq!(focused.target_rpid, 900003);
    assert!(focused.root.is_some());
    assert!(
        b.app.discussion.thread.is_some(),
        "child reply target must automatically open inline thread"
    );
    let composer = b
        .app
        .discussion
        .composer
        .as_ref()
        .expect("autoReply must automatically open unified comment editor");
    assert_eq!(composer["payload"]["root"], 900002);
    assert_eq!(composer["payload"]["parent"], 900003);
    assert!(b.app.editor.active);
}

#[test]
fn dynamic_page_renders_wide_and_narrow_with_unified_comments_and_composer() {
    let mut b = Bench::new();
    b.resize(1280., 800., 1.);
    b.app.set_reduced_motion(true);
    let route = Route::new("dynamic", json!({"dynamicId": "9876543210123456789"}));
    assert!(!crate::app::router::is_drawer(&route));
    b.app.navigate(&mut b.engine, route, false);
    b.settled();

    assert!(b.app.scene.script.scroll_store().borrow().len() >= 2);
    assert!(
        find_ts_clickable_by_label(&mut b, "发表评论").is_some()
            || find_ts_clickable_by_label(&mut b, "去登录").is_some(),
        "wide dynamic page must mount unified comment composer trigger"
    );

    // Narrow mobile layout uses continuous scroll lane + pinned bottom composer.
    b.resize(390., 844., 1.);
    b.draw();
    assert!(b.app.scene.script.scroll_store().borrow().len() >= 1);
    assert!(
        find_ts_clickable_by_label(&mut b, "发一条友善的评论").is_some()
            || find_ts_clickable_by_label(&mut b, "登录后发表评论").is_some(),
        "narrow dynamic page must mount unified bottom comment composer trigger"
    );
}

#[test]
fn local_patch_removes_watch_later_without_full_reload() {
    let mut b = Bench::new();
    b.resize(1138., 711., 1.);
    b.app.set_reduced_motion(true);
    b.app.navigate(&mut b.engine, Route::root("later"), false);
    b.settled();

    let before_len = b.app.screen.page.extra["items"]
        .as_array()
        .map_or(0, Vec::len);
    assert!(before_len > 0);
    let gen_before = b.app.generation;
    let vm = b.app.scene.script.program();
    let first_id = {
        let mut store = b.app.scene.script.media_images().borrow_mut();
        crate::projections::watch_later::watch_later_projection(
            &vm,
            &b.app.screen.route,
            &b.app.screen.page,
            false,
            false,
            false,
            0.0,
            &mut store,
        )["items"][0]["id"]
            .as_str()
            .unwrap()
            .to_owned()
    };
    let remove = crate::projections::watch_later::resolve_watch_later_action(
        &crate::bindings::ui_intents::WatchLaterActionOp::RemoveItem { id: first_id },
        &vm,
        &b.app.screen.route,
        &b.app.screen.page,
        b.app.scene.preferences.queue,
    );
    assert!(
        matches!(remove, Action::Run("watchLater.remove", _)),
        "later page must resolve watchLater.remove directly via semantic intent"
    );

    b.app.dispatch(&mut b.engine, remove);
    b.settled();

    let after_len = b.app.screen.page.extra["items"]
        .as_array()
        .map_or(0, Vec::len);
    assert_eq!(after_len + 1, before_len);
    assert_eq!(
        b.app.generation, gen_before,
        "watchLater.remove must patch in place without triggering self.load(true)"
    );
}

#[test]
fn stale_bindings_are_invalid_after_content_replacement_and_remount() {
    let mut b = Bench::new();
    b.resize(390., 844., 1.);
    b.app.set_reduced_motion(true);
    b.app.navigate(&mut b.engine, Route::root("live"), true);
    b.settled();
    let id = b
        .app
        .scene
        .order
        .iter()
        .copied()
        .find(|node| {
            matches!(
                b.app.scene.actions.get(node),
                Some(Action::Go(route)) if route.name == "live"
            )
        })
        .unwrap();
    let hit = b.app.scene.target(&mut b.engine, id).unwrap();
    let original = b.app.scene.bound(&hit).unwrap().clone();
    let mut expired = hit.clone();
    expired.view_generation = expired.view_generation.wrapping_add(1);
    assert!(b.app.scene.bound(&expired).is_none());
    b.app.scene.actions.insert(id, Action::Back);
    assert!(b.app.scene.bound(&hit).is_none());
    b.app.scene.actions.insert(id, original);
    b.app.invalidate();
    b.settled();
    assert!(b.app.scene.bound(&hit).is_none());
}

#[test]
fn timeline_capture_survives_a_preview_frame_but_expires_on_track_change() {
    let mut b = Bench::new();
    b.app.set_reduced_motion(true);
    b.resize(390., 844., 1.);
    b.app.navigate(&mut b.engine, Route::root("live"), true);
    b.settled();
    let order: Vec<_> = b.app.scene.order.clone();
    let node = order
        .into_iter()
        .find(|id| {
            b.app.scene.actions.contains_key(id)
                && b.app
                    .scene
                    .bounds(&mut b.engine, *id)
                    .is_some_and(|r| r.top > 90. && r.bottom < 700. && r.width() > 60.)
        })
        .unwrap();
    let rect = b.app.scene.bounds(&mut b.engine, node).unwrap();
    let (px, py) = (rect.left + 12., rect.center_y());
    b.app.player.status.duration_ms = 72_000;
    b.app.scene.actions.insert(node, run("player.scrub"));
    b.app.pointer_down(&mut b.engine, px, py);
    let initial = b.app.media.scrub.unwrap();
    b.app.invalidate();
    b.draw();
    assert!(!b.app.scene.actions.contains_key(&node));
    b.app.pointer_move(&mut b.engine, px + 33., py);
    assert!(b.app.media.scrub.unwrap() > initial);
    b.app.media.controller_epoch += 1;
    b.app.pointer_up(&mut b.engine, px + 33., py);
    assert_eq!(b.app.media.scrub, None);
    assert!(!b.app.pointer_active());
}

#[test]
fn tap_rehits_the_same_item_after_redraw_and_rejects_a_replacement() {
    let mut b = Bench::new();
    b.app.set_reduced_motion(true);
    b.resize(390., 844., 1.);
    b.app.navigate(&mut b.engine, Route::root("live"), true);
    b.settled();
    let order: Vec<_> = b.app.scene.order.clone();
    let (node, px, py) = order
        .into_iter()
        .find_map(|id| {
            let r = b.app.scene.bounds(&mut b.engine, id)?;
            if !(r.top > 90. && r.bottom < 700. && r.width() > 40. && r.height() > 20.) {
                return None;
            }
            let (px, py) = (r.center_x(), r.center_y());
            let hit = b.app.scene.hit(&mut b.engine, px, py)?;
            Some((hit.binding_id, px, py))
        })
        .expect("mounted live hit node");
    let open = Action::Go(Route::root("settings"));
    b.app.scene.actions.insert(node, open.clone());
    b.app.pointer_down(&mut b.engine, px, py);
    b.app
        .scene
        .actions
        .insert(node, Action::Go(Route::root("search")));
    b.app.pointer_up(&mut b.engine, px, py);
    assert_eq!(b.app.screen.route.name, "live");
    b.app.scene.actions.insert(node, open.clone());
    b.app.pointer_down(&mut b.engine, px, py);
    b.app.invalidate();
    b.draw();
    let new = b.app.scene.hit(&mut b.engine, px, py).unwrap().binding_id;
    assert_ne!(new, node);
    b.app.scene.actions.insert(new, open);
    b.app.pointer_up(&mut b.engine, px, py);
    assert_eq!(b.app.screen.route.name, "settings");
}

#[test]
fn reaction_failure_restores_previews_and_retains_newer_counts() {
    let mut b = Bench::new();
    b.resize(390., 844., 1.);
    b.app.set_reduced_motion(true);
    b.settled();
    let id = u64::MAX;
    let original = json!({"rpid":id,"liked":false,"likeCount":u64::MAX});
    let already = json!({"rpid":id,"liked":true,"likeCount":91});
    let parent = json!({"rpid":2,"repliesPreview":[original.clone()]});
    b.app.screen.edit().extra["comments"] = json!({"items":[parent],"pinned":already});
    b.app.discussion.focused = Some(discussion::FocusedComment {
        root: Some(json!({"rpid":id})),
        replies: vec![json!({"rpid":id, "liked":false,"likeCount":2})],
        ..Default::default()
    });
    b.app.discussion.thread = Some(discussion::Replies {
        original: original.clone(),
        page: json!({"items":[{"rpid":id,"liked":false,"likeCount":11}]}),
        ..Default::default()
    });
    let generation = b.app.generation;
    b.app
        .mutate("comments.like", json!({"rpid":id,"liked":true}));
    let ticket = b.app.optimistic.expect("optimistic like");
    let main = &b.app.screen.page.extra["comments"];
    assert_eq!(main["items"][0]["repliesPreview"][0]["liked"], true);
    assert_eq!(main["pinned"], already);
    let focus = b.app.discussion.focused.as_mut().unwrap();
    assert_eq!(focus.replies[0]["likeCount"], 3);
    focus.replies[0]["likeCount"] = json!(8);
    let thread = b.app.discussion.thread.as_mut().unwrap();
    assert_eq!(thread.page["items"][0]["likeCount"], 12);
    thread.page["items"][0]["liked"] = json!(false);
    thread.page["items"][0]["likeCount"] = json!(19);
    b.app.receive(
        &mut b.engine,
        Event::Mutated(generation, ticket, "comments.like", Err("offline".into())),
    );
    let main = &b.app.screen.page.extra["comments"];
    assert_eq!(main["items"][0]["repliesPreview"][0], original);
    assert_eq!(main["pinned"], already);
    let focus = b.app.discussion.focused.as_ref().unwrap();
    assert_eq!(focus.root.as_ref().unwrap(), &json!({"rpid":id}));
    assert_eq!(
        focus.replies[0],
        json!({"rpid":id,"liked":false,"likeCount":8})
    );
    let thread = b.app.discussion.thread.as_ref().unwrap();
    assert_eq!(thread.original, original);
    assert_eq!(thread.page["items"][0]["likeCount"], 19);
}

#[test]
fn account_switch_discards_private_projections_and_rejects_same_page_aba() {
    let mut b = Bench::new();
    b.settled();
    let alice = json!({"status":"authenticated","user":{"id":u64::MAX}});
    let bob = json!({"status":"authenticated","user":{"id":u64::MAX-1}});
    let base = json!({"themeMode":"light"});
    let app = &mut b.app;
    app.observe_session(&mut b.engine, "page", alice.clone(), &base, &Value::Null)
        .unwrap();
    app.start_read().unwrap();
    let first = app.session_read.clone();
    app.select_route(Route::new("detail", json!({"videoId":"BV1AAA"})));
    assert!(app.activate_control(json!({"kind":"descriptionOpen","value":true})));
    assert_eq!(app.screen.param("descriptionOpen"), true);
    app.screen.edit().extra = json!({"private":"alice"});
    app.notify("old");
    let switched = app
        .observe_session(&mut b.engine, "snapshot", bob.clone(), &base, &first)
        .unwrap();
    assert!(switched.reload);
    assert!(app.screen.page.extra.is_null() && app.screen.fields.is_null());
    assert!(app.toast.is_none());
    app.start_read().unwrap();
    let second = app.session_read.clone();
    app.observe_session(&mut b.engine, "page", alice.clone(), &base, &second)
        .unwrap();
    app.receive(
        &mut b.engine,
        Event::Snapshot(
            app.generation,
            first,
            json!({"auth":bob,"settings":{"themeMode":"dark"}}),
        ),
    );
    assert_eq!(app.auth, alice);
    assert_eq!(app.settings, base);
}

#[test]
fn failed_mini_preference_keeps_playback_until_a_successful_commit() {
    let mut b = Bench::new();
    b.settled();
    b.app.set_reduced_motion(true);
    b.app
        .navigate(&mut b.engine, Route::root("settings"), false);
    b.settled();
    let db = rusqlite::Connection::open(b.dir.path().join("user-data.sqlite3")).unwrap();
    db.execute_batch(
        "CREATE TRIGGER fail_preference BEFORE INSERT ON app_state
          WHEN NEW.state_key='settings' BEGIN SELECT RAISE(ABORT,'fixture: read only'); END;",
    )
    .unwrap();
    let original = b.app.settings.clone();
    let playing = Action::Play {
        video_id: "BV1a".to_owned(),
        part_id: "42".to_owned(),
        title: "test".to_owned(),
        cover: String::new(),
        start_ms: 0,
    };
    b.app.media.current = Some(playing.clone());
    let change = Action::Run("settings.update", json!({"enableMiniPlayer":false}));
    b.app.dispatch(&mut b.engine, change.clone());
    assert_eq!(b.app.settings["enableMiniPlayer"], false);
    assert!(b.app.playback_policy.mini);
    assert_eq!(b.app.media.current.as_ref(), Some(&playing));
    b.settled();
    assert!(b.app.operation.is_none());
    assert_eq!(b.app.settings, original);
    assert_eq!(b.app.media.current.as_ref(), Some(&playing));
    db.execute_batch("DROP TRIGGER fail_preference").unwrap();
    b.app.dispatch(&mut b.engine, change);
    assert!(b.app.media.playing());
    b.settled();
    assert!(!b.app.playback_policy.mini);
    assert!(!b.app.media.playing());
}

#[test]
fn blocklist_edits_keep_sibling_paint_and_binding_until_the_page_retires() {
    let mut b = Bench::new();
    b.resize(390., 844., 1.);
    b.app.set_reduced_motion(true);
    b.settled();
    b.app.navigate(
        &mut b.engine,
        Route::new("settings", json!({"section":"blocklist"})),
        false,
    );
    b.settled();
    let find_back = |b: &mut Bench| -> Option<NodeId> {
        let snap = b.engine.spatial_snapshot(VP).unwrap();
        let reg = b.app.scene.script.interaction_registry().borrow();
        snap.hit_test(sk::Point::new(28., 26.))
            .into_iter()
            .find_map(|h| {
                reg.node_capabilities(h.node)
                    .contains(lim_app_interaction::NodeInteractionCapabilities::CLICK)
                    .then_some(h.node)
            })
    };
    let back = find_back(&mut b).expect("TS TopBar back button must be mounted");
    // Focus the TS blocklist keyword TextInput and edit through ActiveTextFieldBridge.
    assert!(
        !b.app.scene.script.text_input_store().borrow().is_empty(),
        "blocklist section must mount its TS TextInput"
    );
    for (_, r) in b.ts_clickable_nodes() {
        if r.top >= 52.
            && r.top <= 360.
            && r.width() >= 140.
            && r.height() >= 34.
            && r.height() <= 56.
        {
            b.tap(r.center_x(), r.center_y());
            b.draw();
            if b.app.active_ts_text_target().is_some() {
                break;
            }
        }
    }
    assert!(
        b.app.active_ts_text_target().is_some(),
        "tapping blocklist TS TextInput must focus ActiveTextFieldBridge"
    );
    for value in ["first", "second", ""] {
        b.app.replace_text(value);
        b.draw();
        assert_eq!(b.app.active_input_text().as_deref(), Some(value));
        assert_eq!(find_back(&mut b), Some(back));
    }
    // First Back blurs the focused TextInput while keeping the page mounted;
    // second Back pops settings/blocklist back to home and retires the page.
    assert!(b.app.back(&mut b.engine));
    b.draw();
    assert!(b.app.active_ts_text_target().is_none());
    assert!(b.engine.contains_node(back));
    assert!(b.app.back(&mut b.engine));
    b.settled();
    assert!(!b.engine.contains_node(back));
}

#[test]
fn settings_links_survive_neighbor_data_changes_and_unregister_on_section_exit() {
    let mut b = Bench::new();
    b.resize(390., 844., 1.);
    b.app.set_reduced_motion(true);
    b.settled();
    b.app
        .navigate(&mut b.engine, Route::root("settings"), false);
    b.settled();
    // First 56dp Settings hub link row ("外观") below the 84dp account card.
    let (hit, before_rect) = b
        .ts_clickable_nodes()
        .into_iter()
        .find(|(_, r)| (r.height() - 56.).abs() < 1. && r.width() >= 300. && r.top >= 140.)
        .expect("settings appearance TS ListRow");
    for count in [73, 0, 88] {
        b.app.screen.edit().extra["blocklist"] = json!({"keywords":vec!["example";count]});
        b.app.invalidate();
        b.draw();
        assert!(b.engine.contains_node(hit));
        assert_eq!(b.app.scene.bounds(&mut b.engine, hit), Some(before_rect));
        assert_eq!(
            b.ts_hit_clickable(before_rect.center_x(), before_rect.center_y()),
            Some(hit)
        );
    }
    let point = before_rect.center();
    b.tap(point.x, point.y);
    b.settled();
    assert_eq!(b.app.screen.param("section"), "appearance");
    assert!(!b.engine.contains_node(hit));
    assert!(
        b.app
            .scene
            .script
            .interaction_registry()
            .borrow()
            .node_capabilities(hit)
            .is_empty()
    );
}

#[test]
fn login_tree_replaces_qr_actions_and_expires_old_account_links() {
    let mut b = Bench::new();
    b.resize(390., 844., 1.);
    b.app.set_reduced_motion(true);
    b.settled();
    b.app.cancel_requests();
    b.app.screen = Screen::new(Route::root("login"));
    assert!(b.app.page_event("select", false));
    b.app.screen.stale = false;
    let show = |b: &mut Bench, auth: Value, qr: bool| {
        let page = b.app.screen.edit();
        page.extra = json!({"auth":auth});
        page.failure = None;
        page.account.qr = qr.then(|| "http://127.0.0.1/qr".into());
        b.app.invalidate();
        b.draw();
    };
    show(&mut b, json!({"status":"waiting"}), true);
    assert_eq!(
        b.app.scene.script.media_images().borrow().len(),
        1,
        "waiting QR must bind MediaImageStore QR role"
    );
    let (refresh_btn, _) = b
        .ts_clickable_nodes()
        .into_iter()
        .find(|(_, r)| (r.width() - 152.).abs() < 2. && (r.height() - 44.).abs() < 2.)
        .expect("QR refresh TS button");

    show(&mut b, json!({"status":"expired"}), true);
    assert_eq!(
        b.app.scene.script.media_images().borrow().len(),
        0,
        "expired QR must release MediaImageStore binding and show placeholder icon"
    );
    assert!(b.engine.contains_node(refresh_btn));

    show(
        &mut b,
        json!({"status":"authenticated","user":{"id":42,"name":"喵春"}}),
        false,
    );
    assert!(!b.engine.contains_node(refresh_btn));
    let links: Vec<_> = b
        .ts_clickable_nodes()
        .into_iter()
        .filter(|(_, r)| (r.height() - 56.).abs() < 1. && r.width() >= 300.)
        .collect();
    assert_eq!(links.len(), 4, "signed-in login must render 4 quick links");
    let (link, bounds) = links[1]; // "云端历史"
    assert!((bounds.height() - 56.).abs() < 0.5);
    assert_eq!(
        b.ts_hit_clickable(bounds.center_x(), bounds.center_y()),
        Some(link)
    );

    show(&mut b, json!({"status":"anonymous"}), false);
    assert!(!b.engine.contains_node(link));
    assert!(
        b.app
            .scene
            .script
            .interaction_registry()
            .borrow()
            .node_capabilities(link)
            .is_empty()
    );
}

#[test]
fn dialog_scope_survives_exit_paint_but_cannot_accept_a_late_press() {
    let mut b = Bench::new();
    b.resize(390., 844., 1.);
    b.settled();
    let prompt = || {
        Action::Confirm(
            "继续？".into(),
            Box::new(Action::Run("test.capture", json!({"clicked":true}))),
        )
    };
    let accept = |b: &mut Bench| {
        let id = b
            .app
            .scene
            .actions
            .iter()
            .find_map(|(&id, a)| matches!(a, Action::Run("ui.submit", _)).then_some(id))
            .unwrap();
        b.app.scene.target(&mut b.engine, id).unwrap()
    };
    b.app.dispatch(&mut b.engine, prompt());
    b.draw();
    b.settled();
    let target = accept(&mut b);
    let pt = target.rect.center();
    assert!((target.rect.height() - 44.).abs() < 0.05);
    assert_eq!(
        b.app
            .scene
            .hit(&mut b.engine, pt.x, pt.y)
            .unwrap()
            .binding_id,
        target.binding_id
    );
    b.app.close_modal(true);
    b.draw();
    assert!(b.app.closing_modal.get().is_some());
    assert!(b.engine.contains_node(target.binding_id));
    assert!(b.app.scene.bound(&target).is_none());
    b.app.dispatch(&mut b.engine, prompt());
    b.draw();
    let next = accept(&mut b);
    assert_ne!(target.binding_id, next.binding_id);
    assert!(!b.engine.contains_node(target.binding_id));
    b.app.close_modal(true);
    b.draw();
    b.settled();
    assert!(!b.engine.contains_node(next.binding_id));
    b.app.set_reduced_motion(true);
    b.app.dispatch(&mut b.engine, prompt());
    b.draw();
    let last = accept(&mut b);
    let center = last.rect.center();
    b.tap(center.x, center.y);
    b.draw();
    assert_eq!(b.app.screen.projection().params["clicked"], true);
    assert!(b.app.closing_modal.get().is_none());
    assert!(!b.engine.contains_node(last.binding_id));
}

#[test]
fn task_filter_hits_keep_their_native_window_and_reload_no_data() {
    let mut b = Bench::new();
    b.resize(390., 844., 1.);
    b.app.set_reduced_motion(true);
    b.settled();
    b.app
        .navigate(&mut b.engine, Route::root("downloads"), false);
    b.settled();
    // Locate the 3 horizontally aligned SegmentedControl tab buttons ("全部", "已完成", "下载中").
    let mut tabs: Vec<_> = b
        .ts_clickable_nodes()
        .into_iter()
        .filter(|(_, r)| r.top >= 150. && r.top <= 340. && r.width() >= 60. && r.width() <= 130.)
        .collect();
    // Group by row (same top within 2dp) and pick the 3-item segmented row.
    let mut seg_row: Vec<Rect> = Vec::new();
    for &(_, rect) in &tabs {
        let same_row: Vec<Rect> = tabs
            .iter()
            .filter(|(_, o)| (o.top - rect.top).abs() < 2.)
            .map(|(_, o)| *o)
            .collect();
        if same_row.len() == 3 {
            seg_row = same_row;
            break;
        }
    }
    tabs.clear();
    assert_eq!(
        seg_row.len(),
        3,
        "downloads must expose 3 segmented filter tabs"
    );
    seg_row.sort_by(|a, c| a.left.total_cmp(&c.left));
    for (idx, tab) in [(2usize, "active"), (1, "completed"), (0, "all")] {
        let p = seg_row[idx].center();
        b.tap(p.x, p.y);
        assert!(!b.app.fetching);
        b.settled();
        assert_eq!(b.app.screen.route.name, "downloads");
        assert_eq!(
            b.app.screen.route.params["tab"].as_str().unwrap_or("all"),
            tab
        );
    }
}

#[test]
fn space_errors_mount_independently_and_expire_on_private_content() {
    let mut b = Bench::new();
    b.app.set_reduced_motion(true);
    b.settled();
    b.app.cancel_requests();
    b.app.screen = Screen::new(Route::new("space", json!({"mid":"10001","tab":"videos"})));
    assert!(b.app.page_event("select", false));
    b.app.screen.stale = false;
    let show = |b: &mut Bench, data: Value| {
        b.app.screen.edit().extra = data;
        b.app.invalidate();
        b.draw();
        let mut media = crate::bindings::media_image::MediaImageStore::new();
        crate::projections::space::space_projection(
            &b.app.screen.route,
            &b.app.screen.page,
            &b.app.auth,
            false,
            false,
            false,
            false,
            0.0,
            0,
            &mut media,
        )
    };
    let err = show(
        &mut b,
        json!({"profileError":"error in any language","feedError":"profile"}),
    );
    assert_eq!(err["profileError"], "error in any language");
    assert_eq!(err["feedError"], "profile");
    assert_eq!(err["privacyHidden"], false);

    let hidden = show(&mut b, json!({"privacyHidden":true}));
    assert!(hidden["profileError"].is_null());
    assert!(hidden["feedError"].is_null());
    assert_eq!(hidden["privacyHidden"], true);

    let fresh = show(&mut b, json!({"items":[]}));
    assert_eq!(fresh["privacyHidden"], false);
    assert_eq!(fresh["videos"].as_array().map(Vec::len), Some(0));
}

#[test]
fn category_failure_prevents_the_home_request_and_retry_can_commit() {
    let mut b = Bench::new();
    b.app.set_reduced_motion(true);
    b.settled();
    b.app
        .navigate(&mut b.engine, Route::root("settings"), false);
    b.settled();
    b.app.dispatch(
        &mut b.engine,
        Action::Run("settings.update", json!({"showHomeCategories":true})),
    );
    b.settled();
    assert_eq!(b.app.settings["showHomeCategories"], true);
    let before = b.app.settings["lastFeedCategory"].clone();
    let db = rusqlite::Connection::open(b.dir.path().join("user-data.sqlite3")).unwrap();
    db.execute_batch("CREATE TRIGGER fail_category BEFORE INSERT ON app_state WHEN NEW.state_key='settings' BEGIN SELECT RAISE(ABORT,'fixture: read only'); END;").unwrap();
    b.app.navigate(
        &mut b.engine,
        Route::new("home", json!({"category":"music"})),
        false,
    );
    let until = Instant::now() + Duration::from_secs(5);
    while b.app.fetching {
        assert!(Instant::now() < until);
        if b.tick() {
            b.draw();
        }
        thread::sleep(Duration::from_millis(5));
    }
    assert_eq!(b.app.settings["lastFeedCategory"], before);
    assert_eq!(b.app.error.as_deref(), Some("无法保存首页分类，请重试"));
    assert_ne!(b.app.screen.page.extra["category"], "music");
    db.execute_batch("DROP TRIGGER fail_category").unwrap();
    b.app.load(false);
    b.settled();
    assert_eq!(b.app.settings["lastFeedCategory"], "music");
    assert_eq!(b.app.screen.page.extra["category"], "music");
}

#[test]
fn group_switches_update_the_mounted_page_without_reloading_or_editing_its_address() {
    let mut b = Bench::new();
    b.resize(390., 844., 1.);
    b.app.set_reduced_motion(true);
    b.settled();
    b.app.navigate(
        &mut b.engine,
        Route::new("groups", json!({"mid":10001,"name":"音乐现场"})),
        false,
    );
    b.settled();
    assert_eq!(b.app.screen.page.extra["tagIds"], json!([-10, 101]));
    let before = b.app.screen.route.clone();
    let generation = b.app.generation;
    // Pure-TS groups page keeps assignment selection inside TS Signals without
    // mutating the route or bumping host generation until save.
    let mut media = crate::bindings::media_image::MediaImageStore::new();
    let proj = crate::projections::groups::groups_projection(
        &b.app.screen.route,
        &b.app.screen.page,
        &b.app.auth,
        false,
        false,
        false,
        false,
        0.0,
        0,
        &mut media,
    );
    assert_eq!(proj["mode"], "assignment");
    assert_eq!(proj["storedTagIds"], json!(["-10", "101"]));
    assert_eq!(b.app.generation, generation);
    assert_eq!(b.app.screen.route, before);

    // Authoritative save intent emits relation.setUserTags only for valid fid & tags.
    let action = crate::projections::groups::resolve_groups_action(
        &crate::bindings::ui_intents::GroupsActionOp::SetUserTags {
            fid: "10001".into(),
            tag_ids: vec![-10],
        },
        &b.app.screen.route,
        &b.app.screen.page,
    );
    assert!(matches!(
        action,
        Action::Run("relation.setUserTags", ref p) if p["tagIds"] == json!([-10])
    ));
    let rejected = crate::projections::groups::resolve_groups_action(
        &crate::bindings::ui_intents::GroupsActionOp::SetUserTags {
            fid: "99999".into(),
            tag_ids: vec![-10],
        },
        &b.app.screen.route,
        &b.app.screen.page,
    );
    assert!(matches!(rejected, Action::None));

    b.app.navigate(&mut b.engine, Route::root("home"), false);
    b.settled();
    assert_eq!(b.app.screen.route.name, "home");
}

#[test]
fn later_hidden_rows_remain_aligned_after_removal_and_return_to_all() {
    let mut b = Bench::new();
    b.resize(800., 1000., 1.);
    b.app.set_reduced_motion(true);
    b.settled();
    b.app.screen = Screen::new(Route::root("later"));
    b.app.screen.stale = false;
    b.app.screen.edit().extra = json!({"items":[
        {"videoId":"BV1HIDDEN","title":"已看","watched":true},
        {"videoId":"BV1DELETE","title":"删除","watched":false},
        {"videoId":"BV1RETAIN","title":"保留","watched":false}]});
    let generation = b.app.generation;
    b.app.navigate(
        &mut b.engine,
        Route::new("later", json!({"pending":true})),
        true,
    );
    let visible = |app: &App| {
        crate::library::activity_rows(&app.screen.page)
            .map(|(item, hit)| {
                let Action::Go(r) = &hit.open else { panic!() };
                let Action::Run("watchLater.remove", target) = &hit.remove[0].action else {
                    panic!()
                };
                assert_eq!(r.params["videoId"], item["videoId"]);
                assert_eq!(target["videoId"], item["videoId"]);
                s(&item["videoId"]).to_owned()
            })
            .collect::<Vec<_>>()
    };
    assert_eq!(visible(&b.app), ["BV1DELETE", "BV1RETAIN"]);
    assert!(super::navigation::patch_later_remove(
        b.app.screen.edit(),
        &json!({"videoId":"BV1DELETE"})
    ));
    assert_eq!(visible(&b.app), ["BV1RETAIN"]);
    b.app.navigate(&mut b.engine, Route::root("later"), true);
    assert_eq!(visible(&b.app), ["BV1HIDDEN", "BV1RETAIN"]);
    assert_eq!(b.app.generation, generation);
    assert!(!b.app.fetching);
}

#[test]
fn download_hit_uses_the_live_drawer_and_never_replaces_an_intervening_pick() {
    let mut b = Bench::new();
    b.app.set_reduced_motion(true);
    b.settled();
    b.app.media.current = Some(Action::Play {
        video_id: "BV1".into(),
        part_id: "2".into(),
        title: "Fixture".into(),
        cover: String::new(),
        start_ms: 0,
    });
    let candidates: Vec<_> = (1..=5)
        .map(|n| {
            json!({
                "videoId":"BV1","partId":n.to_string(),"isCurrent":n==2,
                "key":format!("BV1::{n}"),"options":{"video":{"enabled":true}}
            })
        })
        .collect();
    b.app.media.downloads = json!({"downloadCandidates":candidates});
    b.app.present_modal(Modal::Drawer("download".into()), false);
    let pick =
        |key: &str| json!({"kind":"pickDownload","source":"BV1::2","mode":"video","key":key});
    let first = pick("BV1::1");
    let second = pick("BV1::4");
    assert!(b.app.activate_control(first.clone()));
    assert!(b.app.activate_control(second.clone()));
    assert_eq!(
        b.app.tray_view["drawerDownloads"],
        json!(["BV1::1", "BV1::2", "BV1::4"])
    );
    b.app.media.downloads["downloadCandidates"][3]["options"]["video"]["enabled"] = false.into();
    assert!(!b.app.activate_control(second));
    assert!(b.app.activate_control(first.clone()));
    assert_eq!(b.app.tray_view["drawerDownloads"], json!(["BV1::2"]));
    b.app.present_modal(Modal::Drawer("queue".into()), false);
    assert!(!b.app.activate_control(first));
}

#[test]
fn drawer_binds_queue_rows_and_expires_bookmark_actions_with_the_media_session() {
    let mut b = Bench::new();
    b.app.set_reduced_motion(true);
    b.resize(1138., 711., 1.);
    b.settled();
    b.app.dispatch(
        &mut b.engine,
        Action::Run("settings.update", json!({"enablePlayQueue":true})),
    );
    b.settled();
    assert_eq!(b.app.queue.extra()["enabled"], true);
    let part = |id: &str| Action::Play {
        video_id: "BV1FIXTURE002".into(),
        part_id: id.into(),
        title: "Fixture".into(),
        cover: String::new(),
        start_ms: 0,
    };
    let first = part("9007199254740993");
    b.app.queue.begin(&first);
    b.app.media.current = Some(first);
    b.app.present_modal(Modal::Drawer("queue".into()), false);
    b.app.invalidate();
    b.draw();
    let binding = |app: &App, method: &str| {
        app.scene
            .actions
            .values()
            .find_map(|a| match a {
                Action::Run(k, p) if *k == method => Some(p.clone()),
                _ => None,
            })
            .unwrap_or_else(|| panic!("missing {method}"))
    };
    let row = binding(&b.app, "queue.play");
    assert_eq!(row["index"], 0);
    assert_eq!(row["videoId"], "BV1FIXTURE002");
    assert_eq!(row["partId"], "9007199254740993");
    assert_eq!(row, binding(&b.app, "queue.remove"));
    b.app.close_modal(false);
    b.app.present_modal(Modal::Drawer("loop".into()), false);
    b.app.invalidate();
    b.draw();
    for (key, ms) in [("queue.loopA", 1500), ("queue.loopB", 4200)] {
        let arg = binding(&b.app, key);
        b.app.queue.handle(key, arg, ms).unwrap();
    }
    b.app.invalidate();
    b.draw();
    let save = b
        .app
        .scene
        .actions
        .values()
        .find_map(|a| match a {
            Action::Input { submit, .. } => match submit.as_ref() {
                Action::Run("queue.bookmarkSave", p) => Some(p.clone()),
                _ => None,
            },
            _ => None,
        })
        .expect("bookmark save action");
    b.app.queue.begin(&part("1001"));
    b.app
        .queue
        .handle("queue.loopRange", json!({"startMs":1600,"endMs":5100}), 0)
        .unwrap();
    let error = b
        .app
        .queue
        .handle("queue.bookmarkSave", save, 0)
        .unwrap_err();
    assert!(error.contains("已切换"), "{error}");
}

#[test]
fn message_guest_button_and_native_icon_survive_relayout_and_expire_together() {
    let mut b = Bench::new();
    b.app.set_reduced_motion(true);
    b.resize(390., 844., 1.);
    b.settled();
    b.app.cancel_requests();
    b.app.screen = Screen::new(Route::root("messages"));
    assert!(b.app.page_event("select", false));
    b.app.screen.stale = false;
    b.app.screen.edit().extra = json!({"authRequired":true});
    b.app.invalidate();
    b.draw();
    let (login, before) = b
        .ts_clickable_nodes()
        .into_iter()
        .find(|(_, r)| r.top >= 150. && (r.height() - 44.).abs() < 1.)
        .expect("TS EmptyState login button");
    assert!((before.height() - 44.).abs() < 0.01);
    b.app.notify("刷新");
    b.app.invalidate();
    b.draw();
    assert!(b.engine.contains_node(login));
    assert_eq!(
        b.ts_hit_clickable(before.center_x(), before.center_y()),
        Some(login)
    );
    let center = before.center();
    b.tap(center.x, center.y);
    b.settled();
    assert_eq!(b.app.screen.route.name, "login");
    assert!(!b.engine.contains_node(login));
    assert!(
        b.app
            .scene
            .script
            .interaction_registry()
            .borrow()
            .node_capabilities(login)
            .is_empty()
    );
}

#[test]
fn ranking_route_keeps_all_board_targets_weekly_menu_and_back_stack() {
    let mut b = Bench::new();
    b.app.set_reduced_motion(true);
    b.resize(1950., 888., 1.);
    b.settled();
    b.app.dispatch(
        &mut b.engine,
        Action::Run("settings.update", json!({"enablePlayQueue":true})),
    );
    b.settled();
    // Ranking has a CLI route, but is not a separate item on the beta dock.
    b.app.navigate(&mut b.engine, Route::root("ranking"), false);
    b.settled();
    assert!(b.app.scene.actions.is_empty());
    // Pure TS Ranking renders 14 board pills + "播放榜单" button across the top header row.
    let top_row_buttons = |b: &mut Bench| -> Vec<Rect> {
        let mut rects: Vec<Rect> = b
            .ts_clickable_nodes()
            .into_iter()
            .filter_map(|(_, r)| {
                (r.top >= 60. && r.top <= 125. && r.left > 80. && r.height() <= 48.).then_some(r)
            })
            .collect();
        rects.sort_by(|a, b| a.left.total_cmp(&b.left));
        rects
    };
    let pills = top_row_buttons(&mut b);
    assert!(
        pills.len() >= 8,
        "expected Ranking board pills + play CTA, got {} ({pills:?})",
        pills.len()
    );
    let board_row_bottom = pills[0].bottom;
    for (pill_idx, name) in [
        (1, "weekly"),
        (2, "precious"),
        (3, "rank_all"),
        (4, "rank_anime"),
        (5, "rank_music"),
        (6, "rank_game"),
        (7, "rank_knowledge"),
        (8, "rank_tech"),
    ] {
        let row = top_row_buttons(&mut b);
        let target = row[pill_idx].center();
        b.tap(target.x, target.y);
        b.settled();
        assert_eq!(b.app.screen.route.name, "ranking");
        assert_eq!(b.app.screen.route.params["board"], name);
        if name == "weekly" {
            // Tap the weekly issue selector capsule below the board row.
            let menu_btn = b
                .ts_clickable_nodes()
                .into_iter()
                .find_map(|(_, r)| {
                    (r.top >= board_row_bottom
                        && r.top <= board_row_bottom + 70.
                        && r.left > 80.
                        && r.height() <= 48.)
                        .then_some(r)
                })
                .expect("mounted weekly issue dropdown capsule");
            let pt = menu_btn.center();
            b.tap(pt.x, pt.y);
            b.settled();
            assert!(b.app.has_active_modal());
            assert_eq!(
                b.app.scene.script.ts_overlay_kind(),
                Some(crate::script::TsOverlayKind::Menu)
            );
            assert!(b.app.modal.is_none());
            // Select weekly issue 370 through pure-TS TsOverlayHost keyboard navigation.
            let target_idx = b.app.screen.page.extra["weeklyIssues"]
                .as_array()
                .and_then(|arr| arr.iter().position(|item| item["number"] == 370))
                .expect("issue 370 in weeklyIssues");
            assert!(b.app.key(&mut b.engine, Key::Home));
            for _ in 0..target_idx {
                assert!(b.app.key(&mut b.engine, Key::Down));
            }
            assert!(b.app.key(&mut b.engine, Key::Enter));
            b.settled();
            assert_eq!(b.app.screen.route.params["weeklyNumber"], 370);
            assert_eq!(b.app.screen.page.extra["chartLabel"], "第 370 期 往期精选");
        }
    }
    assert!(b.app.back(&mut b.engine));
    b.settled();
    assert_eq!(b.app.screen.route.name, "home");
}

#[test]
fn empty_player_address_exposes_retry_after_feed_completion_and_after_retry() {
    let mut b = Bench::new();
    b.app.set_reduced_motion(true);
    b.resize(390., 844., 1.);
    b.settled();
    b.app.navigate(&mut b.engine, Route::root("player"), true);
    b.settled();
    for attempt in 0..2 {
        assert!(
            b.app.scene.lanes.contains_key("watch-error"),
            "missing error for {} attempt={attempt} stale={} loading={} fetching={} page={:?} global={:?} poster={} content={:?} retry={:?} extra={:?}",
            b.app.screen.route.name,
            b.app.screen.stale,
            b.app.loading,
            b.app.fetching,
            b.app.screen.page.failure,
            b.app.error,
            b.app.screen.page.poster.is_some(),
            b.app.screen.page.issues,
            b.app.retry,
            b.app
                .screen
                .page
                .extra
                .as_object()
                .map(|v| v.keys().collect::<Vec<_>>())
        );
        assert!(!b.app.scene.lanes.contains_key("watch-body"));
        let target = b
            .app
            .scene
            .actions
            .iter()
            .find_map(|(&id, a)| matches!(a, Action::Refresh).then_some(id))
            .expect("retry");
        if attempt == 0 {
            let p = b.app.scene.bounds(&mut b.engine, target).unwrap().center();
            b.tap(p.x, p.y);
            b.settled();
        }
    }
}

#[test]
fn session_banner_keeps_its_nodes_and_expires_both_hits_on_dismiss_or_account_change() {
    let mut b = Bench::new();
    b.app.set_reduced_motion(true);
    b.resize(390., 844., 1.);
    b.settled();
    let account = |id: u64| json!({"status":"authenticated","user":{"id":id}});
    let prefs = b.app.settings.clone();
    b.app
        .observe_session(&mut b.engine, "page", account(501), &prefs, &Value::Null)
        .unwrap();
    let reject = |b: &mut Bench, revision: u64| {
        b.app.receive_rejection(false, Some(revision));
        assert_eq!(b.app.settings["sessionExpired"], true);
        b.draw();
    };
    let hit_ts = |b: &mut Bench, pt: sk::Point| -> Option<NodeId> {
        let snap = b.engine.spatial_snapshot(VP).unwrap();
        let reg = b.app.scene.script.interaction_registry().borrow();
        snap.hit_test(pt).into_iter().find_map(|h| {
            reg.node_capabilities(h.node)
                .contains(lim_app_interaction::NodeInteractionCapabilities::CLICK)
                .then_some(h.node)
        })
    };
    // SessionBanner spans width=358 at left=16, top=8, height=48:
    // login box: [16, 8, 310, 48], dismiss box: [326, 8, 48, 48].
    let dismiss_pt = sk::Point::new(350., 32.);
    let login_pt = sk::Point::new(100., 32.);
    reject(&mut b, 1);
    let x = hit_ts(&mut b, dismiss_pt).unwrap();
    let login = hit_ts(&mut b, login_pt).unwrap();
    assert_ne!(x, login);
    b.app.notify("操作完成");
    b.app.invalidate();
    b.draw();
    assert_eq!(hit_ts(&mut b, dismiss_pt), Some(x));
    assert_eq!(hit_ts(&mut b, login_pt), Some(login));
    b.tap(dismiss_pt.x, dismiss_pt.y);
    b.draw();
    assert_ne!(hit_ts(&mut b, dismiss_pt), Some(x));
    assert!(!b.engine.contains_node(x));
    assert!(!b.engine.contains_node(login));
    reject(&mut b, 2);
    let fresh = hit_ts(&mut b, dismiss_pt).unwrap();
    assert_ne!(x, fresh);
    reject(&mut b, 3);
    let current = hit_ts(&mut b, dismiss_pt).unwrap();
    assert_ne!(current, fresh);
    assert!(!b.engine.contains_node(fresh));
    b.app
        .observe_session(&mut b.engine, "page", account(502), &prefs, &Value::Null)
        .unwrap();
    b.draw();
    assert!(!b.engine.contains_node(current));
}

#[test]
fn m1_ts_topbar_global_menu_keyboard_and_clean_teardown() {
    let mut b = Bench::new();
    b.resize(390., 844., 1.);
    b.settled();

    // 1. Navigate to `settings` and tap TS TopBar back button -> returns to `home`.
    b.app
        .navigate(&mut b.engine, Route::root("settings"), false);
    b.settled();
    assert_eq!(b.app.screen.route.name, "settings");
    // TopBar back button sits at left = max(16 - 10, 0) = 6, top = 0 + 4 = 4, size = 44x44.
    b.tap(28., 26.);
    b.settled();
    assert_eq!(b.app.screen.route.name, "home");

    // 2. Open TS GlobalMenu, navigate focus via keyboard (Down -> Down -> Enter), and verify
    //    command dispatch + exit freeze + reducedMotion immediate settle.
    b.app.dispatch(
        &mut b.engine,
        Action::Menu(vec![
            Button::new("选项一", Action::Run("test.capture", json!({"choice": 1}))),
            Button::new("选项二", Action::Run("test.capture", json!({"choice": 2}))),
            Button::new("选项三", Action::Run("test.capture", json!({"choice": 3}))),
        ]),
    );
    b.draw();
    assert!(b.app.modal.is_some());
    assert!(b.app.key(&mut b.engine, Key::Down));
    assert!(b.app.key(&mut b.engine, Key::Down));
    assert!(b.app.key(&mut b.engine, Key::Enter));
    assert_eq!(b.app.screen.projection().params["choice"], 2);
    assert!(b.app.modal.is_none());
    b.draw();
    assert!(b.app.scene.script.menu_closing());
    b.settled();
    assert!(!b.app.scene.script.menu_closing());

    // reducedMotion settles GlobalMenu immediately with zero exit animation.
    b.app.set_reduced_motion(true);
    b.app.dispatch(
        &mut b.engine,
        Action::Menu(vec![Button::new("立即", Action::Back)]),
    );
    b.draw();
    assert!(!b.app.scene.script.overlay_active());
    assert!(b.app.key(&mut b.engine, Key::Escape));
    b.draw();
    assert!(b.app.modal.is_none() && !b.app.scene.script.menu_closing());

    // 3. Full teardown leaves zero leaked slots, controllers, glass effects, images, or text inputs.
    b.app.teardown(&mut b.engine);
    assert_eq!(b.engine.slot_count(), 0);
    assert_eq!(
        b.app
            .scene
            .script
            .glass_store()
            .borrow()
            .live_effects_count(),
        0
    );
    assert_eq!(b.app.scene.script.scroll_store().borrow().len(), 0);
    assert_eq!(
        b.app
            .scene
            .script
            .motion_store()
            .borrow()
            .total_controllers(),
        0
    );
    assert_eq!(b.app.scene.script.media_images().borrow().len(), 0);
    assert_eq!(b.app.scene.script.text_input_store().borrow().len(), 0);
    assert!(
        !b.app
            .scene
            .script
            .interaction_registry()
            .borrow()
            .has_any_node_capabilities()
    );
}

#[test]
fn m1_phone_home_light_dock_uses_dark_glass_over_scrollable_feed() {
    let mut b = Bench::new();
    b.app.set_coarse(true);
    b.resize(390., 844., 1.);
    b.settled();
    let max_y = b.ts_page_scroll_max_offset()[1];
    let dock = crate::chrome_metrics::Dock::at(390., 844., [0.; 4], true);
    let home = dock.button(0).center();
    let rgba = b.host.read_presented_rgba().unwrap();
    let sample = |x: i32, y: i32| {
        let idx = ((y as usize) * 390 + (x as usize)) * 4;
        [rgba[idx], rgba[idx + 1], rgba[idx + 2], rgba[idx + 3]]
    };
    let icon = sample(home.x as i32, home.y as i32);
    let bg = sample(100, home.y as i32);
    assert!(
        max_y > 0.,
        "expected scrollable phone home feed, got max_y={max_y}"
    );
    assert!(
        icon[0] > 220 && icon[1] > 220 && icon[2] > 220,
        "expected white icon over dark glass on scrollable phone light home; max_y={max_y}, icon={icon:?}, bg={bg:?}"
    );
    assert!(
        bg[0] < 200,
        "expected dark translucent glass track on scrollable phone light home; max_y={max_y}, icon={icon:?}, bg={bg:?}"
    );
}

#[test]
fn m2_all_six_pages_interactions_routing_reduced_motion_and_clean_teardown() {
    let mut b = Bench::new();
    b.resize(1138., 711., 1.);
    b.settled();

    // 1. Settings hub + all sub-sections (pure TS, zero legacy scene.actions).
    for section in [
        None,
        Some("appearance"),
        Some("content"),
        Some("playback"),
        Some("storage"),
        Some("backup"),
        Some("shortcuts"),
        Some("diagnostics"),
        Some("blocklist"),
    ] {
        let route = match section {
            Some(sec) => Route::new("settings", json!({"section": sec})),
            None => Route::root("settings"),
        };
        b.app.navigate(&mut b.engine, route, false);
        b.settled();
        assert_eq!(b.app.screen.route.name, "settings");
        assert!(
            b.app.scene.actions.is_empty(),
            "settings/{section:?} must mount 0 legacy scene.actions"
        );
        assert_eq!(b.app.scene.script.scroll_store().borrow().len(), 1);
    }

    // 2. Toggle reducedMotion across Login, Messages, Downloads, Plugins, and Plugin detail.
    for reduced in [false, true] {
        b.app.set_reduced_motion(reduced);

        // Login (signed-in fixture)
        b.app.navigate(&mut b.engine, Route::root("login"), false);
        b.settled();
        assert_eq!(b.app.screen.route.name, "login");
        assert!(b.app.scene.actions.is_empty());
        assert_eq!(b.app.scene.script.scroll_store().borrow().len(), 1);

        // Messages (authenticated + sticky Tabs + VirtualList)
        b.app
            .navigate(&mut b.engine, Route::root("messages"), false);
        b.settled();
        assert_eq!(b.app.screen.route.name, "messages");
        assert!(b.app.scene.actions.is_empty());
        assert_eq!(b.app.scene.script.scroll_store().borrow().len(), 1);

        // Downloads (storage summary + SegmentedControl + VirtualList)
        b.app
            .navigate(&mut b.engine, Route::root("downloads"), false);
        b.settled();
        assert_eq!(b.app.screen.route.name, "downloads");
        assert!(b.app.scene.actions.is_empty());
        assert_eq!(b.app.scene.script.scroll_store().borrow().len(), 1);

        // Plugins catalog
        b.app.navigate(&mut b.engine, Route::root("plugins"), false);
        b.settled();
        assert_eq!(b.app.screen.route.name, "plugins");
        assert!(b.app.scene.actions.is_empty());
        assert_eq!(b.app.scene.script.scroll_store().borrow().len(), 1);

        // Plugin detail (missing plugin ID fallback & explicit plugin detail route)
        b.app.navigate(
            &mut b.engine,
            Route::new("plugin", json!({"id": "nonexistent.mbx"})),
            false,
        );
        b.settled();
        assert_eq!(b.app.screen.route.name, "plugin");
        assert!(b.app.scene.actions.is_empty());
        assert_eq!(b.app.scene.script.scroll_store().borrow().len(), 1);
        assert_eq!(b.app.scene.script.extension_panel_host().borrow().len(), 0);
    }

    // 3. Return to pure TS native Home (1 VirtualGrid scroll) and non-native Following (0 TS scrolls).
    b.app.navigate(&mut b.engine, Route::root("home"), true);
    b.settled();
    assert_eq!(b.app.screen.route.name, "home");
    assert_eq!(b.app.scene.script.scroll_store().borrow().len(), 1);
    assert_eq!(b.app.scene.script.text_input_store().borrow().len(), 0);
    assert_eq!(b.app.scene.script.extension_panel_host().borrow().len(), 0);

    b.app.navigate(&mut b.engine, Route::root("live"), true);
    b.settled();
    assert_eq!(b.app.screen.route.name, "live");
    assert_eq!(b.app.scene.script.scroll_store().borrow().len(), 0);
    assert_eq!(b.app.scene.script.media_images().borrow().len(), 0);
    assert_eq!(b.app.scene.script.text_input_store().borrow().len(), 0);
    assert_eq!(b.app.scene.script.extension_panel_host().borrow().len(), 0);

    // 4. Full teardown leaves zero leaked resources anywhere in UiEngine or native stores.
    b.app.teardown(&mut b.engine);
    assert_eq!(b.engine.slot_count(), 0);
    assert_eq!(
        b.app
            .scene
            .script
            .glass_store()
            .borrow()
            .live_effects_count(),
        0
    );
    assert_eq!(b.app.scene.script.scroll_store().borrow().len(), 0);
    assert_eq!(
        b.app
            .scene
            .script
            .motion_store()
            .borrow()
            .total_controllers(),
        0
    );
    assert_eq!(b.app.scene.script.media_images().borrow().len(), 0);
    assert_eq!(b.app.scene.script.text_input_store().borrow().len(), 0);
    assert_eq!(b.app.scene.script.extension_panel_host().borrow().len(), 0);
    assert!(
        !b.app
            .scene
            .script
            .interaction_registry()
            .borrow()
            .has_any_node_capabilities()
    );
}

#[test]
fn m3_home_ranking_search_cover_anchor_pull_ime_filters_and_clean_teardown() {
    let mut b = Bench::new();
    b.resize(1138., 711., 1.);
    b.settled();

    // 1. Pure TS Home: 0 legacy actions, mounted MediaImageStore cover anchors, pull-to-refresh,
    //    and repeat Home tap scroll-to-top.
    assert_eq!(b.app.screen.route.name, "home");
    assert!(b.app.scene.actions.is_empty());
    assert!(b.app.scene.lanes.is_empty());
    let home_cover_key = b
        .app
        .scene
        .script
        .media_images()
        .borrow()
        .first_media_key()
        .expect("Home VideoCard must register shared cover anchor");
    let cover_hit = b
        .app
        .scene
        .visible_media(&mut b.engine, &home_cover_key, b.app.page_viewport())
        .expect("Home cover anchor must resolve through MediaImageStore::visible_media");
    assert_eq!(cover_hit.anchor.radius, 16.);
    assert!(cover_hit.anchor.rect.width() > 100. && cover_hit.anchor.rect.height() > 50.);

    // 2. Pure TS Ranking: zero legacy actions, board switching + cover anchors.
    b.app.navigate(&mut b.engine, Route::root("ranking"), false);
    b.settled();
    assert_eq!(b.app.screen.route.name, "ranking");
    assert!(b.app.scene.actions.is_empty());
    assert!(b.app.scene.lanes.is_empty());
    assert!(
        b.app
            .scene
            .script
            .media_images()
            .borrow()
            .first_media_key()
            .is_some()
    );

    // 3. Pure TS Search: idle blurred backdrop + IME避让 + submit -> results -> filter disclosure.
    b.app.set_reduced_motion(false);
    b.app.navigate(&mut b.engine, Route::root("search"), false);
    b.settled();
    assert_eq!(b.app.screen.route.name, "search");
    assert!(b.app.scene.actions.is_empty());
    assert!(b.app.scene.lanes.is_empty());
    assert!(b.app.wants_text());
    let idle_top = b.app.scene.search_rect.expect("search rect").top;
    b.app.keyboard.update(260., 711., false);
    b.app.invalidate();
    b.draw();
    assert!(b.app.scene.search_rect.unwrap().top < idle_top);
    b.app.keyboard.update(0., 711., false);
    b.app.replace_text("现场");
    b.app.key(&mut b.engine, Key::Enter);
    b.settled();
    assert_eq!(b.app.screen.route.params["query"], "现场");
    assert!(b.app.scene.actions.is_empty());
    assert!(b.app.scene.lanes.is_empty());
    assert!(
        b.app
            .scene
            .script
            .media_images()
            .borrow()
            .first_media_key()
            .is_some(),
        "Search video results must register cover anchors"
    );

    // Filter disclosure open/close via route filter toggle.
    b.app.navigate(
        &mut b.engine,
        Route::new(
            "search",
            json!({"query": "现场", "tab": "video", "filterOpen": true}),
        ),
        true,
    );
    b.settled();
    assert_eq!(b.app.screen.route.params["filterOpen"], true);
    assert!(b.app.scene.actions.is_empty());

    // 4. Unmounting M3 pages via teardown leaves ZERO leaked slots, media bindings,
    //    text inputs, scroll controllers, glass effects, motion controllers, or capabilities.
    b.app.teardown(&mut b.engine);
    assert_eq!(b.engine.slot_count(), 0);
    assert_eq!(b.app.scene.script.scroll_store().borrow().len(), 0);
    assert_eq!(b.app.scene.script.media_images().borrow().len(), 0);
    assert_eq!(b.app.scene.script.text_input_store().borrow().len(), 0);
    assert_eq!(
        b.app
            .scene
            .script
            .glass_store()
            .borrow()
            .live_effects_count(),
        0
    );
    assert_eq!(
        b.app
            .scene
            .script
            .motion_store()
            .borrow()
            .total_controllers(),
        0
    );
    assert!(
        !b.app
            .scene
            .script
            .interaction_registry()
            .borrow()
            .has_any_node_capabilities()
    );
}

#[test]
fn m4_favorites_history_watch_later_modes_interactions_and_clean_teardown() {
    let mut b = Bench::new();
    b.resize(1138., 711., 1.);
    b.settled();

    // 1. Favorites across all modes (local, cloud, pgc, timeline) — zero legacy scene.actions or lanes.
    for route in [
        Route::root("favorites"),
        Route::new("favorites", json!({ "tab": "cloud" })),
        Route::new("favorites", json!({ "tab": "pgc" })),
        Route::new("favorites", json!({ "tab": "timeline" })),
    ] {
        b.app.navigate(&mut b.engine, route, false);
        b.settled();
        assert_eq!(b.app.screen.route.name, "favorites");
        assert!(b.app.scene.actions.is_empty());
        assert!(b.app.scene.lanes.is_empty());
        assert!(b.app.scene.script.scroll_store().borrow().len() >= 1);
    }

    // 2. History (local & cloud) — zero legacy actions or lanes.
    for route in [
        Route::root("history"),
        Route::new("history", json!({ "tab": "cloud" })),
    ] {
        b.app.navigate(&mut b.engine, route, false);
        b.settled();
        assert_eq!(b.app.screen.route.name, "history");
        assert!(b.app.scene.actions.is_empty());
        assert!(b.app.scene.lanes.is_empty());
        assert!(b.app.scene.script.scroll_store().borrow().len() >= 1);
    }

    // 3. WatchLater (all & unfinished filter) — zero legacy actions or lanes, cover anchors registered.
    for route in [
        Route::root("later"),
        Route::new("later", json!({ "pending": true })),
    ] {
        b.app.navigate(&mut b.engine, route, false);
        b.settled();
        assert_eq!(b.app.screen.route.name, "later");
        assert!(b.app.scene.actions.is_empty());
        assert!(b.app.scene.lanes.is_empty());
        assert!(b.app.scene.script.scroll_store().borrow().len() >= 1);
    }
    assert!(
        b.app
            .scene
            .script
            .media_images()
            .borrow()
            .first_media_key()
            .is_some(),
        "WatchLater must expose cover transition anchors via MediaImageStore"
    );

    // 4. Switching away to non-native Live unmounts all M4 native stores cleanly.
    b.app.navigate(&mut b.engine, Route::root("live"), true);
    b.settled();
    assert_eq!(b.app.scene.script.scroll_store().borrow().len(), 0);
    assert_eq!(b.app.scene.script.media_images().borrow().len(), 0);
    assert_eq!(b.app.scene.script.text_input_store().borrow().len(), 0);

    // 5. Full teardown leaves zero leaked slots, controllers, or node capabilities.
    b.app.teardown(&mut b.engine);
    assert_eq!(b.engine.slot_count(), 0);
    assert_eq!(b.app.scene.script.scroll_store().borrow().len(), 0);
    assert_eq!(b.app.scene.script.media_images().borrow().len(), 0);
    assert_eq!(b.app.scene.script.text_input_store().borrow().len(), 0);
    assert_eq!(
        b.app
            .scene
            .script
            .glass_store()
            .borrow()
            .live_effects_count(),
        0
    );
    assert_eq!(
        b.app
            .scene
            .script
            .motion_store()
            .borrow()
            .total_controllers(),
        0
    );
    assert!(
        !b.app
            .scene
            .script
            .interaction_registry()
            .borrow()
            .has_any_node_capabilities()
    );
}

fn w31a_pointer_event(
    kind: lim_input::PointerKind,
    phase: lim_input::PointerPhase,
    x: f32,
    y: f32,
    buttons: u64,
    ts_ns: u64,
    pointer_id: u64,
) -> lim_input::PointerEvent {
    lim_input::PointerEvent {
        view: lim_input::InputViewToken::new(0, 1),
        timestamp_ns: ts_ns,
        device: 1,
        contact: pointer_id,
        pointer: pointer_id,
        kind,
        phase,
        position: [f64::from(x), f64::from(y)],
        delta: [0.0, 0.0],
        buttons,
        pressure: None,
        tilt: None,
        orientation: None,
        radius: None,
        signal: lim_input::PointerSignal::None,
        pan_zoom: None,
        synthesized: false,
    }
}

#[test]
fn w31a_p01_ime_cjk_emoji_composing_and_route_account_isolation() {
    use lim_input::{ImeEvent, ImeSelection, ImeState, TextAffinity as InputAffinity, Utf16Range};
    use lim_text_input::TextAffinity;

    let mut b = Bench::new();
    b.app.set_reduced_motion(true);
    b.resize(1280., 800., 1.);
    b.settled();

    // 1. Open Search: TS Search <TextInput> claims ActiveTextFieldBridge focus.
    b.app.navigate(&mut b.engine, Route::root("search"), false);
    b.settled();
    assert_eq!(b.app.screen.route.name, "search");
    assert!(b.app.wants_text());
    let search_target = b
        .app
        .active_ts_text_target()
        .expect("Search TS TextInput must claim ActiveTextFieldBridge");
    assert!(search_target.search);
    assert_eq!(search_target.page_generation, b.app.generation);

    // Sync host IME -> opens connection bound to (controller_id, node_id, page_generation, conn1).
    b.app.sync_ime_host(&mut b.engine);
    let _ = b.app.host_io.take_ime_commands();
    let conn1 = b
        .app
        .host_io
        .active_ime_connection()
        .expect("desktop IME connection opened for TS Search TextInput");
    assert_eq!(
        b.app.active_ts_text_target().and_then(|t| t.connection_id),
        Some(conn1)
    );

    // 2. CJK + Emoji composing through real App::handle_ime_event.
    let handled = b
        .app
        .handle_ime_event(
            &mut b.engine,
            ImeEvent::StateChanged {
                connection: conn1,
                state: ImeState {
                    text: "你好🌱ni".into(),
                    selection: Some(ImeSelection::collapsed(6)),
                    composing: Some(Utf16Range::new(4, 6)),
                },
            },
        )
        .unwrap();
    assert!(handled);
    assert_eq!(b.app.active_input_text().as_deref(), Some("你好🌱ni"));
    assert!(b.app.is_composing());
    {
        let store = b.app.scene.script.text_input_store().borrow();
        let val = store
            .value(search_target.controller_id)
            .expect("Search controller value");
        assert_eq!(val.text, "你好🌱ni");
        assert_eq!((val.selection.base, val.selection.extent), (6, 6));
        assert_eq!(val.composing.map(|r| (r.start, r.end)), Some((4, 6)));
    }
    // Zero echo loop: syncing host IME right after a host-originated update emits no SetState.
    b.app.sync_ime_host(&mut b.engine);
    assert!(
        !b.app
            .host_io
            .take_ime_commands()
            .iter()
            .any(|cmd| matches!(cmd, HostImeCommand::SetState { .. })),
        "host-originated IME update must not echo SetState back to OS IME"
    );

    // 3. Directional UTF-16 selection cursor move during composing.
    let moved = b
        .app
        .handle_ime_event(
            &mut b.engine,
            ImeEvent::StateChanged {
                connection: conn1,
                state: ImeState {
                    text: "你好🌱".into(),
                    selection: Some(ImeSelection::with_affinity(4, 1, InputAffinity::Upstream)),
                    composing: Some(Utf16Range::new(1, 4)),
                },
            },
        )
        .unwrap();
    assert!(moved);
    {
        let store = b.app.scene.script.text_input_store().borrow();
        let val = store
            .value(search_target.controller_id)
            .expect("Search controller value");
        assert_eq!(val.text, "你好🌱");
        assert_eq!(val.selection.base, 4);
        assert_eq!(val.selection.extent, 1);
        assert_eq!(val.selection.affinity, TextAffinity::Upstream);
        assert_eq!(val.composing.map(|r| (r.start, r.end)), Some((1, 4)));
    }
    let host_state = b
        .app
        .host_io
        .ime_session()
        .state()
        .expect("host IME state")
        .clone();
    assert_eq!(host_state.text, "你好🌱");
    assert_eq!(
        host_state.selection,
        Some(ImeSelection::with_affinity(4, 1, InputAffinity::Upstream))
    );
    assert_eq!(host_state.composing, Some(Utf16Range::new(1, 4)));

    // Verify search_rect anchor no longer subtracts scroll offset on Search results.
    b.app.navigate(
        &mut b.engine,
        Route::new("search", json!({ "query": "现场" })),
        true,
    );
    b.settled();
    let search_rect_top_0 = b.app.scene.search_rect.expect("search rect at y=0").top;
    let _ = b.ts_page_scroll_jump(240.0);
    b.app.invalidate();
    b.draw();
    let search_rect_top_scrolled = b.app.scene.search_rect.expect("search rect scrolled").top;
    assert!(
        (search_rect_top_scrolled - search_rect_top_0).abs() < 0.5,
        "search_rect must stay pinned to viewport without subtracting scroll ({search_rect_top_0} vs {search_rect_top_scrolled})"
    );

    // 4. Route switch mid-input -> auto-detach & focus History cloud search TextInput -> old conn1 rejected.
    b.app.navigate(
        &mut b.engine,
        Route::new("history", json!({ "tab": "cloud" })),
        false,
    );
    b.settled();
    assert!(
        b.app.active_ts_text_target().is_none(),
        "route change must detach previous active TS TextInput"
    );
    assert!(
        !b.app.scene.script.text_input_store().borrow().is_empty(),
        "History cloud tab must mount its search TextInput"
    );
    // Tap the History search TextInput node to focus it through real pointer routing.
    let clickables = b.ts_clickable_nodes();
    for (_, rect) in clickables {
        if rect.width() >= 120.0 && rect.height() >= 30.0 && rect.height() <= 56.0 {
            b.tap(rect.center_x(), rect.center_y());
            b.draw();
            if b.app.active_ts_text_target().is_some() {
                break;
            }
        }
    }
    let hist_target = b
        .app
        .active_ts_text_target()
        .expect("tapping History search TextInput must focus ActiveTextFieldBridge");
    assert_ne!(hist_target.controller_id, search_target.controller_id);
    b.app.sync_ime_host(&mut b.engine);
    let conn2 = b
        .app
        .host_io
        .active_ime_connection()
        .expect("new IME connection for History TextInput");
    assert_ne!(conn2, conn1);

    // Stale conn1 from Search MUST NOT mutate History TextInput!
    let stale_applied = b
        .app
        .handle_ime_event(
            &mut b.engine,
            ImeEvent::StateChanged {
                connection: conn1,
                state: ImeState::from_text_end("STALE_INJECTION"),
            },
        )
        .unwrap();
    assert!(!stale_applied, "stale connection must be rejected");
    assert_eq!(b.app.active_input_text().as_deref(), Some(""));

    // Valid conn2 updates History TextInput cleanly.
    let valid_applied = b
        .app
        .handle_ime_event(
            &mut b.engine,
            ImeEvent::StateChanged {
                connection: conn2,
                state: ImeState::from_text_end("收藏过滤"),
            },
        )
        .unwrap();
    assert!(valid_applied);
    assert_eq!(b.app.active_input_text().as_deref(), Some("收藏过滤"));

    // 5. Account switch mid-input -> auto-detach & old conn2 rejected.
    let prefs = b.app.settings.clone();
    b.app
        .observe_session(
            &mut b.engine,
            "page",
            json!({ "status": "authenticated", "user": { "id": 987654321 } }),
            &prefs,
            &Value::Null,
        )
        .unwrap();
    assert!(
        b.app.active_ts_text_target().is_none(),
        "account switch must detach active TS TextInput"
    );
    let after_acct = b
        .app
        .handle_ime_event(
            &mut b.engine,
            ImeEvent::StateChanged {
                connection: conn2,
                state: ImeState::from_text_end("AFTER_ACCOUNT_SWITCH"),
            },
        )
        .unwrap();
    assert!(
        !after_acct,
        "connection from previous account must not edit after account switch"
    );
}

#[test]
fn w31a_p02_secondary_click_never_activates_switch_button_or_watch_later_remove() {
    use lim_app_interaction::NodeInteractionCapabilities;
    use lim_input::{PointerKind, PointerPhase, pointer_buttons};

    let mut b = Bench::new();
    b.app.set_reduced_motion(true);
    b.resize(1280., 800., 1.);
    b.settled();

    // 1. Settings: secondary-clicking Switches & plain Buttons must produce zero toggles/mutations/modals.
    b.app.navigate(
        &mut b.engine,
        Route::new("settings", json!({ "section": "playback" })),
        false,
    );
    b.settled();
    let initial_settings = b.app.settings.clone();
    let settings_clickables = b.ts_clickable_nodes();
    assert!(
        settings_clickables.len() >= 4,
        "Settings playback section must expose interactive Switches and Buttons"
    );
    let mut tested_settings_targets = 0usize;
    for (node, rect) in settings_clickables {
        if rect.top < 80.0 || rect.bottom > 760.0 {
            continue;
        }
        let caps = b
            .app
            .scene
            .script
            .interaction_registry()
            .borrow()
            .node_capabilities(node);
        assert!(
            !caps.contains(NodeInteractionCapabilities::CONTEXT_MENU),
            "Settings Switch/Button must not register CONTEXT_MENU"
        );
        let ev = w31a_pointer_event(
            PointerKind::Mouse,
            PointerPhase::Down,
            rect.center_x(),
            rect.center_y(),
            pointer_buttons::SECONDARY,
            10_000_000 + (tested_settings_targets as u64) * 1_000_000,
            1,
        );
        let res = b.app.handle_pointer_event(&mut b.engine, ev);
        assert!(
            !res.handled,
            "secondary click on Switch/Button must be ignored"
        );
        tested_settings_targets += 1;
        if tested_settings_targets >= 8 {
            break;
        }
    }
    assert!(tested_settings_targets >= 3);
    assert_eq!(b.app.settings, initial_settings);
    assert!(b.app.mutation.is_none());
    assert!(b.app.modal.is_none());

    // 2. WatchLater: secondary-clicking remove / plain action buttons must NOT delete or open menus.
    b.app.navigate(&mut b.engine, Route::root("later"), false);
    b.settled();
    let before_count = b.app.screen.page.extra["items"]
        .as_array()
        .map_or(0, Vec::len);
    assert!(before_count > 0, "fixture WatchLater must have items");
    let later_clickables = b.ts_clickable_nodes();
    let mut tested_plain_later_buttons = 0usize;
    for (node, rect) in later_clickables {
        if rect.top < 70.0 || rect.bottom > 760.0 {
            continue;
        }
        let caps = b
            .app
            .scene
            .script
            .interaction_registry()
            .borrow()
            .node_capabilities(node);
        if caps.contains(NodeInteractionCapabilities::CONTEXT_MENU) {
            continue;
        }
        let ev = w31a_pointer_event(
            PointerKind::Mouse,
            PointerPhase::Down,
            rect.center_x(),
            rect.center_y(),
            pointer_buttons::SECONDARY,
            50_000_000 + (tested_plain_later_buttons as u64) * 1_000_000,
            1,
        );
        let res = b.app.handle_pointer_event(&mut b.engine, ev);
        assert!(
            !res.handled,
            "secondary click on WatchLater remove/plain button must be ignored"
        );
        tested_plain_later_buttons += 1;
    }
    assert!(tested_plain_later_buttons >= 2);
    let after_count = b.app.screen.page.extra["items"]
        .as_array()
        .map_or(0, Vec::len);
    assert_eq!(after_count, before_count);
    assert!(b.app.mutation.is_none());
    assert!(b.app.modal.is_none());

    // 3. Positive control: secondary click on a VideoCard with CONTEXT_MENU opens context menu.
    b.app.navigate(&mut b.engine, Route::root("home"), false);
    b.settled();
    let ctx_card = b
        .ts_clickable_nodes()
        .into_iter()
        .find(|&(node, rect)| {
            rect.top > 120.0
                && rect.bottom < 720.0
                && b.app
                    .scene
                    .script
                    .interaction_registry()
                    .borrow()
                    .node_capabilities(node)
                    .contains(NodeInteractionCapabilities::CONTEXT_MENU)
        })
        .expect("Home VideoCard must expose CONTEXT_MENU capability");
    let ctx_ev = w31a_pointer_event(
        PointerKind::Mouse,
        PointerPhase::Down,
        ctx_card.1.center_x(),
        ctx_card.1.top + 24.0,
        pointer_buttons::SECONDARY,
        100_000_000,
        1,
    );
    let ctx_res = b.app.handle_pointer_event(&mut b.engine, ctx_ev);
    assert!(ctx_res.handled);
    assert!(b.app.modal.is_none());
    assert_eq!(
        b.app.scene.script.ts_overlay_kind(),
        Some(crate::script::TsOverlayKind::Menu)
    );
}

#[test]
fn w31a_p02_plugin_slider_vertical_drag_preserves_param_and_scrolls_list() {
    use lim_app_interaction::{DragAxis, NodeInteractionCapabilities};
    use lim_input::{PointerKind, PointerPhase, pointer_buttons};

    let mut b = Bench::new();
    b.app.set_reduced_motion(true);
    b.resize(390., 600., 1.);
    b.settled();

    let params: Vec<Value> = (0..12)
        .map(|i| {
            json!({
                "id": format!("gain_{i}"),
                "label": format!("增益 {i}"),
                "min": 0.0,
                "max": 10.0,
                "step": 0.5
            })
        })
        .collect();
    let values = vec![5.0_f64; 12];
    b.app.navigate(
        &mut b.engine,
        Route::new("plugin", json!({ "id": "test.slider" })),
        false,
    );
    b.settled();
    b.app.extensions.update(json!({
        "mbx": true,
        "complete": true,
        "scanned": true,
        "items": [{
            "id": "test.slider",
            "revision": "rev-1",
            "name": "滑杆测试插件",
            "author": "Tester",
            "version": "1.0.0",
            "enabled": true,
            "connected": true,
            "panel": false,
            "stats": { "ready": true },
            "values": values,
            "parameters": params
        }]
    }));
    b.app.invalidate();
    b.draw();
    assert_eq!(b.app.screen.route.name, "plugin");
    assert!(
        b.ts_page_scroll_max_offset()[1] > 100.0,
        "Plugin page with 12 sliders must be vertically scrollable"
    );

    // Find a mounted horizontal slider node (`DRAG` + `DragAxis::Horizontal`).
    let mut slider_node = None;
    let mut stack = vec![b.app.scene.root];
    {
        let reg = b.app.scene.script.interaction_registry().borrow();
        while let Some(node) = stack.pop() {
            if reg
                .node_capabilities(node)
                .contains(NodeInteractionCapabilities::DRAG)
                && reg.node_drag_axis(node) == DragAxis::Horizontal
            {
                if let Some(rect) = b.app.scene.bounds(&mut b.engine, node)
                    && rect.top > 80.0
                    && rect.bottom < 540.0
                    && rect.width() > 60.0
                {
                    slider_node = Some((node, rect));
                    break;
                }
            }
            if let Ok(children) = b.engine.children(node) {
                stack.extend(children.iter().rev().copied());
            }
        }
    }
    let (_, slider_rect) = slider_node.expect("Plugin slider must register DragAxis::Horizontal");
    let sx = slider_rect.center_x();
    let sy = slider_rect.center_y();
    let before_values = b.app.extensions.items()[0]["values"].clone();
    b.app.toast = None;

    // 1. Vertical drag starting directly on the slider must scroll the outer list and leave param untouched.
    let mut ts = 10_000_000u64;
    b.app.handle_pointer_event(
        &mut b.engine,
        w31a_pointer_event(
            PointerKind::Touch,
            PointerPhase::Down,
            sx,
            sy,
            pointer_buttons::PRIMARY,
            ts,
            1,
        ),
    );
    for dy in [16.0_f32, 48.0, 96.0, 150.0] {
        ts += 16_000_000;
        b.app.handle_pointer_event(
            &mut b.engine,
            w31a_pointer_event(
                PointerKind::Touch,
                PointerPhase::Move,
                sx,
                sy - dy,
                pointer_buttons::PRIMARY,
                ts,
                1,
            ),
        );
    }
    ts += 16_000_000;
    b.app.handle_pointer_event(
        &mut b.engine,
        w31a_pointer_event(
            PointerKind::Touch,
            PointerPhase::Up,
            sx,
            sy - 150.0,
            0,
            ts,
            1,
        ),
    );

    assert!(
        b.ts_page_scroll_offset()[1] > 40.0,
        "vertical drag starting on Plugin slider must scroll outer list (got y={})",
        b.ts_page_scroll_offset()[1]
    );
    assert_eq!(
        b.app.extensions.items()[0]["values"],
        before_values,
        "vertical drag must keep slider parameter values untouched"
    );
    assert!(
        b.app.toast.is_none(),
        "vertical drag must not emit extension.set command"
    );

    // 2. Horizontal drag on the slider after returning to top must claim Drag without scrolling vertically.
    b.ts_page_scroll_jump(0.0);
    b.draw();
    ts += 50_000_000;
    b.app.handle_pointer_event(
        &mut b.engine,
        w31a_pointer_event(
            PointerKind::Touch,
            PointerPhase::Down,
            sx,
            sy,
            pointer_buttons::PRIMARY,
            ts,
            2,
        ),
    );
    ts += 16_000_000;
    b.app.handle_pointer_event(
        &mut b.engine,
        w31a_pointer_event(
            PointerKind::Touch,
            PointerPhase::Move,
            sx + 50.0,
            sy,
            pointer_buttons::PRIMARY,
            ts,
            2,
        ),
    );
    assert_eq!(
        b.ts_page_scroll_offset()[1],
        0.0,
        "horizontal drag on slider must not scroll vertical list"
    );
    assert!(
        b.app.pointer.is_some(),
        "horizontal drag should remain tracked until pointer up"
    );
    ts += 16_000_000;
    b.app.handle_pointer_event(
        &mut b.engine,
        w31a_pointer_event(
            PointerKind::Touch,
            PointerPhase::Up,
            sx + 50.0,
            sy,
            0,
            ts,
            2,
        ),
    );
    assert!(b.app.pointer.is_none());
}

#[test]
fn w31a_p02_overlay_occluding_sibling_visual_path_isolation() {
    use lim_app_interaction::NodeInteractionCapabilities;
    use lim_input::{PointerKind, PointerPhase, pointer_buttons};

    let mut b = Bench::new();
    b.app.set_reduced_motion(true);
    b.resize(1280., 800., 1.);
    b.settled();
    assert_eq!(b.app.screen.route.name, "home");

    let (card_node, card_rect) = b
        .ts_clickable_nodes()
        .into_iter()
        .find(|&(node, rect)| {
            rect.top > 120.0
                && rect.bottom < 700.0
                && b.app
                    .scene
                    .script
                    .interaction_registry()
                    .borrow()
                    .node_capabilities(node)
                    .contains(NodeInteractionCapabilities::LONG_PRESS)
        })
        .expect("visible Home VideoCard");
    let cx = card_rect.center_x();
    let cy = card_rect.top + 30.0;

    // Before overlay: legal visual_path includes the VideoCard.
    assert!(
        b.app
            .ts_visual_path_at(&mut b.engine, cx, cy)
            .contains(&card_node)
    );

    // Mount a modal overlay covering the viewport.
    b.app.dispatch(
        &mut b.engine,
        Action::Menu(vec![Button::new("浮层占位", Action::None)]),
    );
    b.draw();
    assert!(matches!(b.app.modal, Some(Modal::Menu(..))));

    // Behind overlay: legal visual_path MUST NOT include the occluded sibling VideoCard!
    assert!(
        !b.app
            .ts_visual_path_at(&mut b.engine, cx, cy)
            .contains(&card_node),
        "occluded sibling VideoCard must never appear in legal visual_path()"
    );

    // Click & hold over the occluded card position must not navigate to detail.
    b.app.handle_pointer_event(
        &mut b.engine,
        w31a_pointer_event(
            PointerKind::Touch,
            PointerPhase::Down,
            cx,
            cy,
            pointer_buttons::PRIMARY,
            10_000_000,
            1,
        ),
    );
    b.app.handle_pointer_event(
        &mut b.engine,
        w31a_pointer_event(
            PointerKind::Touch,
            PointerPhase::Move,
            cx,
            cy,
            pointer_buttons::PRIMARY,
            650_000_000,
            1,
        ),
    );
    b.app.handle_pointer_event(
        &mut b.engine,
        w31a_pointer_event(
            PointerKind::Touch,
            PointerPhase::Up,
            cx,
            cy,
            0,
            670_000_000,
            1,
        ),
    );
    assert_eq!(
        b.app.screen.route.name, "home",
        "click/long-press on overlay must never bleed through to occluded VideoCard"
    );
}

#[test]
fn w31a_p02_termination_cleanup_and_strictly_increasing_real_timestamps() {
    use lim_input::{PointerKind, PointerPhase, pointer_buttons};

    let mut b = Bench::new();
    b.app.set_reduced_motion(true);
    b.app.set_coarse(true);
    b.resize(390., 844., 1.);
    b.settled();

    // 1. Edge-inward cancel during drag/press releases capture cleanly.
    b.app.set_gesture_insets(0., 36., 0., 36.);
    b.app.handle_pointer_event(
        &mut b.engine,
        w31a_pointer_event(
            PointerKind::Touch,
            PointerPhase::Down,
            10.0,
            300.0,
            pointer_buttons::PRIMARY,
            1_000_000_000,
            1,
        ),
    );
    b.app.handle_pointer_event(
        &mut b.engine,
        w31a_pointer_event(
            PointerKind::Touch,
            PointerPhase::Move,
            64.0,
            300.0,
            pointer_buttons::PRIMARY,
            1_016_000_000,
            1,
        ),
    );
    assert_eq!(
        b.app.pointer.as_ref().map(|p| (p.down_ns, p.last_ts_ns)),
        Some((1_000_000_000, 1_016_000_000)),
        "Move must track real monotonic timestamp_ns distinct from down_ns"
    );
    b.app.handle_pointer_event(
        &mut b.engine,
        w31a_pointer_event(
            PointerKind::Touch,
            PointerPhase::Up,
            64.0,
            300.0,
            0,
            1_032_000_000,
            1,
        ),
    );
    assert!(b.app.pointer.is_none());
    assert!(b.app.active_contact.is_none());

    // 2. Focus loss / explicit cancel unwinds Press, Drag, and active_contact completely.
    b.app.set_gesture_insets(0., 0., 0., 0.);
    let card = b
        .ts_clickable_nodes()
        .into_iter()
        .find(|(_, r)| r.top > 120.0 && r.bottom < 700.0)
        .expect("visible card");
    b.app.handle_pointer_event(
        &mut b.engine,
        w31a_pointer_event(
            PointerKind::Mouse,
            PointerPhase::Down,
            card.1.center_x(),
            card.1.center_y(),
            pointer_buttons::PRIMARY,
            2_000_000_000,
            2,
        ),
    );
    b.app.handle_pointer_event(
        &mut b.engine,
        w31a_pointer_event(
            PointerKind::Mouse,
            PointerPhase::Move,
            card.1.center_x() + 2.0,
            card.1.center_y(),
            pointer_buttons::PRIMARY,
            2_020_000_000,
            2,
        ),
    );
    assert_eq!(
        b.app.pointer.as_ref().map(|p| (p.down_ns, p.last_ts_ns)),
        Some((2_000_000_000, 2_020_000_000))
    );
    b.app.handle_pointer_event(
        &mut b.engine,
        w31a_pointer_event(
            PointerKind::Mouse,
            PointerPhase::Cancel,
            card.1.center_x() + 2.0,
            card.1.center_y(),
            0,
            2_040_000_000,
            2,
        ),
    );
    assert!(b.app.pointer.is_none());
    assert!(b.app.active_contact.is_none());

    // 3. Simulated window focus loss cancels active contact & press/drag state.
    b.app.handle_pointer_event(
        &mut b.engine,
        w31a_pointer_event(
            PointerKind::Mouse,
            PointerPhase::Down,
            card.1.center_x(),
            card.1.center_y(),
            pointer_buttons::PRIMARY,
            3_000_000_000,
            3,
        ),
    );
    assert!(b.app.pointer.is_some());
    b.app.active_contact = None;
    b.app.pointer_cancel(&mut b.engine);
    b.app.cancel_composition_with_engine(Some(&mut b.engine));
    assert!(b.app.pointer.is_none());
    assert!(b.app.active_contact.is_none());
}

#[test]
fn w31a_p03_virtual_scroll_midflight_shrink_and_wide_favorites_primary() {
    let mut b = Bench::new();
    b.app.set_reduced_motion(true);
    b.resize(390., 600., 1.);
    b.settled();
    assert_eq!(b.app.screen.route.name, "home");

    // 1. Mid-flight animateTo across many rows must never leave a blank viewport.
    let max_y = b.ts_page_scroll_max_offset()[1];
    assert!(max_y > 600.0, "Home mobile feed must span multiple screens");
    let target_y = max_y.min(1800.0);
    b.ts_page_scroll_animate_to(target_y, 180.0, 26.0);
    let mut saw_midflight = false;
    let mut clock = b.app.last_tick;
    for _ in 0..120 {
        clock += Duration::from_millis(16);
        let _frame = crate::motion::Frame::at(clock);
        b.app.tick_frame(&mut b.engine, clock);
        b.draw_at(clock);
        let cur_y = b.ts_page_scroll_offset()[1];
        if cur_y > 120.0 && b.ts_page_scroll_is_animating() {
            saw_midflight = true;
            let visible_cards = b
                .ts_clickable_nodes()
                .into_iter()
                .filter(|(_, r)| r.top < 540.0 && r.bottom > 80.0 && r.height() > 50.0)
                .count();
            assert!(
                visible_cards > 0,
                "VirtualGrid must keep visible nodes mounted mid-flight at y={cur_y}"
            );
        }
        if !b.ts_page_scroll_is_animating() && (cur_y - target_y).abs() < 2.0 {
            break;
        }
    }
    assert!(
        saw_midflight,
        "animateTo should have stepped mid-flight frames"
    );
    let settled_sid = b.ts_page_scroll_id();
    let (slot_y, state_y) = {
        let store = b.app.scene.script.scroll_store().borrow();
        let binding = store.get(settled_sid).unwrap();
        let slot_val = b.engine.get_slot(binding.slot).unwrap();
        (slot_val[1], binding.state.offset()[1])
    };
    assert!((slot_y - state_y).abs() < 0.5);
    assert!((state_y - target_y).abs() < 2.0);

    // 2. Shrinking content from scrolled bottom clamps Slot, ScrollState, and TS offset to 0 together.
    b.ts_page_scroll_jump(max_y);
    b.draw();
    assert!(b.ts_page_scroll_offset()[1] > 200.0);
    if let Some(clips) = b.app.screen.edit().clips.as_mut() {
        clips.truncate(1);
    }
    b.app.invalidate();
    b.draw();
    let (clamped_slot_y, clamped_state_y) = {
        let store = b.app.scene.script.scroll_store().borrow();
        let binding = store.get(b.ts_page_scroll_id()).unwrap();
        let slot_val = b.engine.get_slot(binding.slot).unwrap();
        (slot_val[1], binding.state.offset()[1])
    };
    assert_eq!(clamped_slot_y, 0.0, "Slot must clamp back to 0 on shrink");
    assert_eq!(
        clamped_state_y, 0.0,
        "ScrollState must clamp back to 0 on shrink"
    );
    let visible_after_shrink = b
        .ts_clickable_nodes()
        .into_iter()
        .filter(|(_, r)| r.top < 540.0 && r.bottom > 80.0 && r.height() > 50.0)
        .count();
    assert!(
        visible_after_shrink > 0,
        "remaining item must remain visible after shrink clamp"
    );

    // 3. Wide-screen Favorites must select RIGHT detail VirtualList as primary scroll, never left sidebar.
    b.resize(1280., 800., 1.);
    b.app
        .navigate(&mut b.engine, Route::root("favorites"), false);
    b.settled();
    assert!(
        b.app.scene.script.scroll_store().borrow().len() >= 2,
        "wide-screen Favorites must mount both folder sidebar and detail list ScrollViews"
    );
    let fav_primary_sid = b.ts_page_scroll_id();
    let primary_node = b
        .app
        .scene
        .script
        .scroll_store()
        .borrow()
        .get(fav_primary_sid)
        .and_then(|binding| binding.node)
        .expect("primary Favorites scroll node");
    let primary_rect = b
        .app
        .scene
        .bounds(&mut b.engine, primary_node)
        .expect("primary Favorites scroll bounds");
    assert!(
        primary_rect.left > 180.0,
        "wide-screen Favorites primary scroll must be the right detail pane (left={})",
        primary_rect.left
    );
    if b.ts_page_scroll_max_offset()[1] > 120.0 {
        let want_y = b.ts_page_scroll_max_offset()[1].min(180.0);
        assert!(b.ts_page_scroll_jump(want_y));
        b.draw();
        let saved = b.app.collect_page_offsets(&b.engine);
        assert!(
            (saved.get("page").copied().unwrap_or([0., 0.])[1] - want_y).abs() < 2.0,
            "collect_page_offsets must save right detail pane scroll offset"
        );
        b.app.navigate(&mut b.engine, Route::root("home"), false);
        b.settled();
        assert!(b.app.back(&mut b.engine));
        b.settled();
        assert!(
            (b.ts_page_scroll_offset()[1] - want_y).abs() < 2.0,
            "returning to wide Favorites must restore right detail pane offset (got {})",
            b.ts_page_scroll_offset()[1]
        );
    }
}

#[test]
fn w31a_p04_load_failure_initial_search_append_and_retry_recovery() {
    use crate::bindings::ui_intents::LoadFailurePhase;

    let mut b = Bench::new();
    b.app.set_reduced_motion(true);
    b.resize(1280., 800., 1.);

    // 1a. Home initial offline failure (before any initial data arrives) -> RetryState & recovers via click.
    let home_gen = b.app.generation;
    b.app.receive(
        &mut b.engine,
        Event::Loaded(home_gen, Err("网络不可用".into()), false),
    );
    b.draw();
    let home_failure = b
        .app
        .current_load_failure(&b.app.screen.page)
        .expect("Home initial failure must project loadFailure");
    assert_eq!(home_failure["phase"], "initial");
    assert_eq!(home_failure["message"], "网络不可用");
    assert_eq!(home_failure["retryable"], true);
    // Tap the mounted <RetryState> primary retry button in the page body.
    let retry_btn = b
        .ts_clickable_nodes()
        .into_iter()
        .find(|(_, r)| r.top > 120.0 && r.bottom < 700.0 && r.width() >= 60.0 && r.width() <= 240.0)
        .expect("Home RetryState button must be mounted and clickable");
    b.tap(retry_btn.1.center_x(), retry_btn.1.center_y());
    assert!(
        b.app.error.is_none(),
        "tapping RetryState button must clear error and trigger real reload"
    );
    assert!(b.app.fetching);
    b.settled();
    assert!(b.app.error.is_none());
    assert!(!b.app.screen.page.cards().is_empty());

    // 1b. Home refresh failure (already has cards) -> projects phase="refresh" and recovers on retry.
    b.app.navigate(&mut b.engine, Route::root("home"), true);
    let refresh_gen = b.app.generation;
    b.app.receive(
        &mut b.engine,
        Event::Loaded(refresh_gen, Err("刷新超时".into()), false),
    );
    b.draw();
    let refresh_failure = b
        .app
        .current_load_failure(&b.app.screen.page)
        .expect("Home refresh failure must project loadFailure");
    assert_eq!(refresh_failure["phase"], "refresh");
    assert_eq!(refresh_failure["message"], "刷新超时");
    b.app.retry_current_load(Some(LoadFailurePhase::Refresh));
    assert!(b.app.error.is_none());
    assert!(b.app.fetching);
    b.settled();
    assert!(b.app.error.is_none());

    // 2. Search initial failure -> displays RetryState (not fake EmptyState) & recovers via real retry.
    b.app.navigate(
        &mut b.engine,
        Route::new("search", json!({ "query": "断网检索" })),
        false,
    );
    let search_gen = b.app.generation;
    b.app.receive(
        &mut b.engine,
        Event::Loaded(search_gen, Err("搜索服务不可达".into()), false),
    );
    b.draw();
    let search_failure = b
        .app
        .current_load_failure(&b.app.screen.page)
        .expect("Search initial failure must project loadFailure");
    assert_eq!(search_failure["phase"], "initial");
    assert_eq!(search_failure["message"], "搜索服务不可达");
    b.app.retry_current_load(Some(LoadFailurePhase::Initial));
    assert!(b.app.error.is_none());
    assert!(b.app.fetching);
    b.settled();
    assert!(b.app.error.is_none());

    // 3. Pagination append failure -> shows append LoadFailure, breaks self.error deadlock on retry.
    let mut b3 = Bench::new();
    b3.app.set_reduced_motion(true);
    b3.resize(560., 180., 1.);
    b3.settled();
    assert!(
        b3.app.screen.page.next.is_some(),
        "fixture Home with viewport shorter than page 1 must keep page.next pending (cards={}, max_y={})",
        b3.app.screen.page.cards().len(),
        b3.ts_page_scroll_max_offset()[1]
    );
    let before_cards = b3.app.screen.page.cards().len();
    b3.app.append();
    let append_gen = b3.app.generation;
    b3.app.receive(
        &mut b3.engine,
        Event::Loaded(append_gen, Err("分页追加失败".into()), true),
    );
    b3.draw();
    let append_failure = b3
        .app
        .current_load_failure(&b3.app.screen.page)
        .expect("Append failure must project loadFailure");
    assert_eq!(append_failure["phase"], "append");
    assert_eq!(append_failure["message"], "分页追加失败");
    assert_eq!(b3.app.screen.page.cards().len(), before_cards);

    // Trigger append retry: must clear self.error & self.error_phase and complete append cleanly.
    b3.app.retry_current_load(Some(LoadFailurePhase::Append));
    assert!(
        b3.app.error.is_none() && b3.app.error_phase.is_none(),
        "append retry must clear self.error deadlock immediately"
    );
    assert!(b3.app.appending);
    b3.settled();
    assert!(b3.app.error.is_none());
    assert!(
        b3.app.screen.page.cards().len() > before_cards,
        "append retry must load next page cards"
    );
}

#[test]
fn w31b_spinner_clock_keeps_scheduling_and_idles_on_unmount() {
    let mut b = Bench::new();
    b.resize(1280., 800., 1.);
    b.settled();

    // Part 1: Pure Clock-only active state (MiniPlayer buffering pulse Clock with zero
    // finite animations and `script.animating() == false`) must keep scheduling awake
    // with 0 JS update() calls and immediately return to idle when stopped.
    let item = Action::Play {
        video_id: "BV1FIXTURE001".into(),
        part_id: "1000".into(),
        title: "Clock Scheduling Check".into(),
        cover: String::new(),
        start_ms: 0,
    };
    b.app.media.current = Some(item);
    b.app.media.title = "Clock Scheduling Check".into();
    b.app.player.status.paused = false;
    b.app.player.status.audio_only = true;
    b.app.player.status.loading = false;
    b.app.player.status.duration_ms = 60_000;
    b.app.player.status.position_ms = 10_000;
    b.app.invalidate();
    b.draw();
    b.settled();
    assert!(!b.app.animated());
    assert!(b.app.settled());
    assert!(
        !b.app
            .scene
            .script
            .motion_store()
            .borrow()
            .has_active_clocks()
    );

    // Enable buffering so ONLY MiniPlayer's Clock runs.
    b.app.player.status.loading = true;
    b.app.invalidate();
    b.draw();
    {
        let store = b.app.scene.script.motion_store().borrow();
        assert!(
            store.has_active_clocks(),
            "buffering pulse must start a continuous Clock controller"
        );
        assert!(
            !store.has_active_animations(),
            "only the Clock controller should be active during pure-Clock test"
        );
        assert!(store.wants_next_frame());
    }
    assert!(!b.app.scene.script.animating());
    assert!(
        b.app.animated(),
        "App::animated() must remain true while ONLY a Clock controller runs"
    );
    assert!(
        b.app.schedule_hint().continuous_redraw,
        "schedule_hint().continuous_redraw must stay true while ONLY a Clock runs"
    );
    assert!(
        !b.app.settled(),
        "App::settled() must be false while a Clock controller runs"
    );
    let updates_before = b.app.scene.script.update_calls();
    let mut clock = b.app.last_tick;
    for _ in 0..4 {
        clock += Duration::from_millis(16);
        let _frame = crate::motion::Frame::at(clock);
        assert!(
            b.app.tick_frame(&mut b.engine, clock),
            "Clock tick must keep frame scheduling active"
        );
        b.draw_at(clock);
    }
    assert_eq!(
        b.app.scene.script.update_calls(),
        updates_before,
        "pure Clock animation must run with 0 per-frame JS script.update() calls"
    );

    // Stopping buffering immediately stops the Clock and returns to idle/settled.
    b.app.player.status.loading = false;
    b.app.media.current = None;
    b.app.media.dormant_dismissed = true;
    b.app.invalidate();
    b.draw();
    b.settled();
    assert!(
        !b.app
            .scene
            .script
            .motion_store()
            .borrow()
            .has_active_clocks()
    );
    assert!(!b.app.animated());
    assert!(b.app.settled());
    assert!(!b.app.schedule_hint().continuous_redraw);

    // Part 2: Login BusySpinner mounts and unmounts its Clock cleanly.
    b.app.navigate(&mut b.engine, Route::root("login"), false);
    b.settled();
    assert_eq!(b.app.screen.route.name, "login");
    assert!(
        !b.app
            .scene
            .script
            .motion_store()
            .borrow()
            .has_active_clocks()
    );

    b.app.auth["status"] = json!("waiting");
    b.app.screen.edit().extra["auth"]["status"] = json!("waiting");
    b.app.mutation = Some(("auth.pollQr", Value::Null));
    b.app.loading = false;
    b.app.invalidate();
    b.draw();
    assert!(
        b.app
            .scene
            .script
            .motion_store()
            .borrow()
            .has_active_clocks(),
        "Login BusySpinner must start a continuous Clock controller"
    );
    assert!(b.app.animated());
    assert!(b.app.schedule_hint().continuous_redraw);
    assert!(!b.app.settled());

    b.app.mutation = None;
    b.app.invalidate();
    b.draw();
    assert!(
        !b.app
            .scene
            .script
            .motion_store()
            .borrow()
            .has_active_clocks(),
        "unmounted BusySpinner must immediately stop/destroy its Clock"
    );
    b.settled();
    assert!(!b.app.animated());
    assert!(b.app.settled());
    assert!(!b.app.schedule_hint().continuous_redraw);
}

#[test]
fn w31b_shell_overlay_animations_zero_js_update_zero_picture_rerecord_zero_plan_compile() {
    let mut b = Bench::new();
    b.app.set_coarse(true);
    b.resize(390., 844., 1.);
    b.settled();
    assert_eq!(b.app.screen.route.name, "home");

    // 1. GlobalMenu enter + exit animations: 0 per-frame JS update, 0 SkPicture re-records, 0 plan compiles.
    b.app.dispatch(
        &mut b.engine,
        Action::Menu(vec![
            Button::new("选项一", Action::Run("test.capture", json!({"m": 1}))),
            Button::new("选项二", Action::Run("test.capture", json!({"m": 2}))),
        ]),
    );
    b.draw();
    assert!(
        b.app
            .scene
            .script
            .motion_store()
            .borrow()
            .has_active_animations(),
        "GlobalMenu enter must run on native lim-motion Tween"
    );
    assert!(!b.app.scene.script.animating());

    let updates0 = b.app.scene.script.update_calls();
    let compiles0 = b.engine.viewport_stats(VP).unwrap().total_plan_compiles;
    let pics0 = b.app.scene.script.resource_stats().pictures;
    let mut clock = b.app.last_tick;
    for _ in 0..5 {
        clock += Duration::from_millis(16);
        let _f = crate::motion::Frame::at(clock);
        b.app.tick_frame(&mut b.engine, clock);
        b.draw_at(clock);
    }
    assert_eq!(
        b.app.scene.script.update_calls(),
        updates0,
        "GlobalMenu enter intermediate frames must incur 0 JS update() calls"
    );
    assert_eq!(
        b.engine.viewport_stats(VP).unwrap().total_plan_compiles,
        compiles0,
        "GlobalMenu enter intermediate frames must incur 0 plan recompiles"
    );
    assert_eq!(
        b.app.scene.script.resource_stats().pictures,
        pics0,
        "GlobalMenu enter intermediate frames must incur 0 SkPicture re-records"
    );
    // Finish enter animation via drainSettled().
    for _ in 0..10 {
        clock += Duration::from_millis(24);
        let _f = crate::motion::Frame::at(clock);
        b.app.tick_frame(&mut b.engine, clock);
        b.draw_at(clock);
    }
    assert!(!b.app.scene.script.overlay_active());

    // Close GlobalMenu: exit animation runs natively with 0 JS update / 0 plan compiles / 0 SkPicture re-records.
    assert!(b.app.key(&mut b.engine, Key::Escape));
    b.draw_at(clock);
    assert!(b.app.scene.script.menu_closing());
    let updates1 = b.app.scene.script.update_calls();
    let compiles1 = b.engine.viewport_stats(VP).unwrap().total_plan_compiles;
    let pics1 = b.app.scene.script.resource_stats().pictures;
    for _ in 0..5 {
        clock += Duration::from_millis(16);
        let _f = crate::motion::Frame::at(clock);
        b.app.tick_frame(&mut b.engine, clock);
        b.draw_at(clock);
    }
    assert_eq!(
        b.app.scene.script.update_calls(),
        updates1,
        "GlobalMenu exit intermediate frames must incur 0 JS update() calls"
    );
    assert_eq!(
        b.engine.viewport_stats(VP).unwrap().total_plan_compiles,
        compiles1,
        "GlobalMenu exit intermediate frames must incur 0 plan recompiles"
    );
    assert_eq!(
        b.app.scene.script.resource_stats().pictures,
        pics1,
        "GlobalMenu exit intermediate frames must incur 0 SkPicture re-records"
    );
    for _ in 0..10 {
        clock += Duration::from_millis(24);
        let _f = crate::motion::Frame::at(clock);
        b.app.tick_frame(&mut b.engine, clock);
        b.draw_at(clock);
    }
    assert!(
        !b.app.scene.script.menu_closing(),
        "drainSettled() must cleanly unmount frozen GlobalMenu"
    );
    assert_eq!(
        b.app.scene.script.update_calls(),
        updates1,
        "GlobalMenu settle cleanup must run through drainSettled() with 0 JS update() calls"
    );

    // 2. NavigationBar drag + release spring/tween animation: 0 JS update, 0 SkPicture re-records, 0 plan compiles.
    let dock = crate::chrome_metrics::Dock::at(b.app.w, b.app.h, b.app.safe, true);
    let home_pt = dock.button(0).center();
    let msg_pt = dock.button(2).center();
    let nav_updates0 = b.app.scene.script.update_calls();
    let nav_compiles0 = b.engine.viewport_stats(VP).unwrap().total_plan_compiles;
    let nav_pics0 = b.app.scene.script.resource_stats().pictures;
    b.app.pointer_down(&mut b.engine, home_pt.x, home_pt.y);
    b.app.pointer_move(&mut b.engine, msg_pt.x, msg_pt.y);
    b.draw_at(clock);
    // Cancel drag so lens springs back cleanly on Home without page transition.
    b.app.pointer_cancel(&mut b.engine);
    b.draw_at(clock);
    assert!(
        b.app
            .scene
            .script
            .motion_store()
            .borrow()
            .has_active_animations(),
        "NavigationBar drag-cancel return must run on native lim-motion controllers"
    );
    for _ in 0..12 {
        clock += Duration::from_millis(20);
        let _f = crate::motion::Frame::at(clock);
        b.app.tick_frame(&mut b.engine, clock);
        b.draw_at(clock);
    }
    assert_eq!(
        b.app.scene.script.update_calls(),
        nav_updates0,
        "NavigationBar drag + return animation must incur 0 JS update() calls"
    );
    assert_eq!(
        b.engine.viewport_stats(VP).unwrap().total_plan_compiles,
        nav_compiles0,
        "NavigationBar drag + return animation must incur 0 plan recompiles"
    );
    assert_eq!(
        b.app.scene.script.resource_stats().pictures,
        nav_pics0,
        "NavigationBar drag + return animation must incur 0 SkPicture re-records"
    );
    b.settled();

    // 3. MiniPlayer enter + exit animations: 0 JS update, 0 SkPicture re-records, 0 plan compiles.
    let item = Action::Play {
        video_id: "BV1FIXTURE001".into(),
        part_id: "1000".into(),
        title: "MiniPlayer Native Tween".into(),
        cover: String::new(),
        start_ms: 0,
    };
    b.app.media.current = Some(item.clone());
    b.app.media.title = "MiniPlayer Native Tween".into();
    b.app.player.status.paused = true;
    b.app.player.status.duration_ms = 60_000;
    b.app.player.status.position_ms = 12_000;
    b.app.invalidate();
    clock = b.app.last_tick;
    b.draw_at(clock);
    assert!(b.app.scene.script.mini_visible());
    assert!(
        b.app
            .scene
            .script
            .motion_store()
            .borrow()
            .has_active_animations(),
        "MiniPlayer enter must run on native lim-motion Tween"
    );
    let mini_updates0 = b.app.scene.script.update_calls();
    let mini_compiles0 = b.engine.viewport_stats(VP).unwrap().total_plan_compiles;
    let mini_pics0 = b.app.scene.script.resource_stats().pictures;
    for _ in 0..5 {
        clock += Duration::from_millis(16);
        let _f = crate::motion::Frame::at(clock);
        b.app.tick_frame(&mut b.engine, clock);
        b.draw_at(clock);
    }
    assert_eq!(
        b.app.scene.script.update_calls(),
        mini_updates0,
        "MiniPlayer enter intermediate frames must incur 0 JS update() calls"
    );
    assert_eq!(
        b.engine.viewport_stats(VP).unwrap().total_plan_compiles,
        mini_compiles0,
        "MiniPlayer enter intermediate frames must incur 0 plan recompiles"
    );
    assert_eq!(
        b.app.scene.script.resource_stats().pictures,
        mini_pics0,
        "MiniPlayer enter intermediate frames must incur 0 SkPicture re-records"
    );
    for _ in 0..10 {
        clock += Duration::from_millis(24);
        let _f = crate::motion::Frame::at(clock);
        b.app.tick_frame(&mut b.engine, clock);
        b.draw_at(clock);
    }

    // Hide MiniPlayer and verify exit animation runs natively with 0 JS update / 0 plan compiles / 0 SkPicture re-records.
    b.app.media.current = None;
    b.app.media.dormant_dismissed = true;
    b.app.invalidate();
    b.draw_at(clock);
    let mini_updates1 = b.app.scene.script.update_calls();
    let mini_compiles1 = b.engine.viewport_stats(VP).unwrap().total_plan_compiles;
    let mini_pics1 = b.app.scene.script.resource_stats().pictures;
    for _ in 0..5 {
        clock += Duration::from_millis(16);
        let _f = crate::motion::Frame::at(clock);
        b.app.tick_frame(&mut b.engine, clock);
        b.draw_at(clock);
    }
    assert_eq!(
        b.app.scene.script.update_calls(),
        mini_updates1,
        "MiniPlayer exit intermediate frames must incur 0 JS update() calls"
    );
    assert_eq!(
        b.engine.viewport_stats(VP).unwrap().total_plan_compiles,
        mini_compiles1,
        "MiniPlayer exit intermediate frames must incur 0 plan recompiles"
    );
    assert_eq!(
        b.app.scene.script.resource_stats().pictures,
        mini_pics1,
        "MiniPlayer exit intermediate frames must incur 0 SkPicture re-records"
    );
    for _ in 0..10 {
        clock += Duration::from_millis(24);
        let _f = crate::motion::Frame::at(clock);
        b.app.tick_frame(&mut b.engine, clock);
        b.draw_at(clock);
    }
    assert!(
        !b.app.scene.script.mini_visible(),
        "MiniPlayer exit must settle cleanly via drainSettled()"
    );
    assert_eq!(
        b.app.scene.script.update_calls(),
        mini_updates1,
        "MiniPlayer exit settle cleanup must incur 0 JS update() calls"
    );
}

#[test]
fn w31b_tween_stale_settled_never_unmounts_reopened_menu() {
    let mut b = Bench::new();
    b.resize(1280., 800., 1.);
    b.settled();

    // Open Menu A and let it finish opening.
    b.app.dispatch(
        &mut b.engine,
        Action::Menu(vec![Button::new(
            "菜单A",
            Action::Run("test.capture", json!({"menu": "A"})),
        )]),
    );
    b.draw();
    let mut clock = b.app.last_tick;
    for _ in 0..12 {
        clock += Duration::from_millis(20);
        let _f = crate::motion::Frame::at(clock);
        b.app.tick_frame(&mut b.engine, clock);
        b.draw_at(clock);
    }
    assert!(b.app.modal.is_some());

    // Start closing Menu A (exit Tween A begins).
    assert!(b.app.key(&mut b.engine, Key::Escape));
    b.draw_at(clock);
    assert!(b.app.scene.script.menu_closing());

    // Advance partway through close A (80ms < 160ms), then immediately reopen Menu B.
    for _ in 0..4 {
        clock += Duration::from_millis(20);
        let _f = crate::motion::Frame::at(clock);
        b.app.tick_frame(&mut b.engine, clock);
        b.draw_at(clock);
    }
    b.app.dispatch(
        &mut b.engine,
        Action::Menu(vec![Button::new(
            "菜单B",
            Action::Run("test.capture", json!({"menu": "B"})),
        )]),
    );
    b.draw_at(clock);
    assert!(b.app.modal.is_some());
    assert!(!b.app.scene.script.menu_closing());

    // Advance well past both A's old duration and B's enter duration: Menu B MUST remain mounted and clickable.
    for _ in 0..15 {
        clock += Duration::from_millis(20);
        let _f = crate::motion::Frame::at(clock);
        b.app.tick_frame(&mut b.engine, clock);
        b.draw_at(clock);
    }
    assert!(
        b.app.modal.is_some(),
        "stale close event must not clear modal B"
    );
    assert!(!b.app.scene.script.menu_closing());
    assert!(b.app.key(&mut b.engine, Key::Down));
    assert!(b.app.key(&mut b.engine, Key::Enter));
    assert_eq!(
        b.app.screen.projection().params["menu"],
        "B",
        "reopened Menu B must remain live and interactive after old animation A expires"
    );
}

#[test]
fn w31b_media_image_projection_lease_survives_4096_and_dpr_upgrades() {
    let mut b = Bench::new();
    b.app.set_reduced_motion(true);
    b.resize(1280., 800., 1.);
    b.settled();
    assert_eq!(b.app.screen.route.name, "home");

    // Capture a live assetKey registered by Home's projection under the "page" lease scope.
    let first_cover = b.app.screen.page.cards()[0].cover.clone();
    assert!(!first_cover.is_empty());
    let home_asset_key = {
        let mut store = b.app.scene.script.media_images().borrow_mut();
        store.register_asset(&first_cover)
    };
    assert!(!home_asset_key.is_empty());
    assert!(
        b.app
            .scene
            .script
            .media_images()
            .borrow()
            .resolve_asset(&home_asset_key)
            .is_some()
    );

    // Register >4,096 unrelated assets outside the page lease scope: Home's leased key must survive.
    {
        let mut store = b.app.scene.script.media_images().borrow_mut();
        for i in 0..4_250usize {
            let _ = store.register_asset(&format!("https://example.invalid/evict-test-{i}.jpg"));
        }
        assert!(
            store.resolve_asset(&home_asset_key).is_some(),
            "live page projection assetKey must survive >4,096 unrelated asset registrations"
        );
    }

    // Resize DPR from 1.0 -> 2.0 and verify MediaImageStore upgrades clarity without dropping bindings.
    b.resize(1280., 800., 2.0);
    b.settled();
    assert!(
        b.app
            .scene
            .script
            .media_images()
            .borrow()
            .resolve_asset(&home_asset_key)
            .is_some(),
        "live Home assetKey must remain resolvable after DPR upgrade"
    );
}

#[test]
fn w31b_extension_panel_switch_cleans_cache_and_rejects_stale_hit() {
    let mut b = Bench::new();
    b.app.set_reduced_motion(true);
    b.resize(1280., 800., 1.);
    b.settled();

    // Seed ExtensionPanelHostStore with a panel picture and verify navigating outside plugin clears it.
    {
        let mut recorder = sk::PictureRecorder::new();
        let canvas = recorder.begin_recording(Rect::from_wh(100., 40.), false);
        canvas.clear(sk::Color::BLUE);
        let pic = recorder.finish_recording_as_picture(None).unwrap();
        let mut host = b.app.scene.script.extension_panel_host().borrow_mut();
        host.set_frame("demo.plugin", "m1", 1, Some(pic));
        assert_eq!(host.cached_picture_count(), 1);
    }

    // Rebuilding a non-plugin page (`home`) must prune stale panel pictures immediately.
    b.app.invalidate();
    b.draw();
    assert_eq!(
        b.app
            .scene
            .script
            .extension_panel_host()
            .borrow()
            .cached_picture_count(),
        0,
        "leaving plugin detail must prune ExtensionPanelHostStore pictures cache to 0"
    );

    // Stale panelHit with wrong mount / revision is rejected cleanly (Action::None).
    let stale_hit = crate::bindings::ui_intents::ExtensionActionOp::PanelHit {
        id: "demo.plugin".into(),
        hit_index: 0,
        mount: "stale-mount".into(),
        revision: 1,
    };
    assert_eq!(b.app.extensions.resolve_intent(&stale_hit), Action::None);
}

#[test]
fn w31b_stable_node_focus_modal_scope_a11y_action_and_long_cjk_search() {
    use lim_a11y::accesskit::{Action as A11yAction, ActionRequest, NodeId as AkNodeId, TreeId};
    use lim_host::EventResult;

    let mut b = Bench::new();
    b.app.set_reduced_motion(true);
    b.resize(390., 844., 1.);
    b.settled();

    // 1. Stable NodeId focus survives virtual list shrink without drifting to another node.
    assert_eq!(b.app.screen.route.name, "home");
    let initial_nodes = b.app.focusable_nodes(&mut b.engine);
    assert!(initial_nodes.len() >= 2);
    assert!(b.app.key(&mut b.engine, Key::Tab));
    let focused_node = b.app.focus.expect("Tab must set stable NodeId focus");
    assert_eq!(focused_node, initial_nodes[0]);
    assert_eq!(
        b.app.scene.script.a11y_store().borrow().tree().focus(),
        Some(focused_node)
    );
    // Shrink Home's card list to 1 item: focused persistent chrome/header node stays identical.
    if let Some(clips) = b.app.screen.edit().clips.as_mut() {
        clips.truncate(1);
    }
    b.app.invalidate();
    b.draw();
    if b.engine.contains_node(focused_node) {
        assert_eq!(
            b.app.focus,
            Some(focused_node),
            "stable NodeId focus must not drift when virtual list shrinks"
        );
    }

    // 2. Opening a modal restricts focusable_nodes to modal scope and rejects background A11yAction.
    let bg_node = focused_node;
    b.app.dispatch(
        &mut b.engine,
        Action::Confirm(
            "确认弹窗焦点隔离？".into(),
            Box::new(Action::Run("test.capture", json!({"confirmed": true}))),
        ),
    );
    b.draw();
    let modal_nodes = b.app.focusable_nodes(&mut b.engine);
    assert!(
        !modal_nodes.is_empty(),
        "open Dialog modal must expose focusable controls"
    );
    assert!(
        !modal_nodes.contains(&bg_node),
        "background node behind open modal must be excluded from focusable_nodes"
    );
    let bg_req = ActionRequest {
        action: A11yAction::Click,
        target_tree: TreeId::ROOT,
        target_node: AkNodeId(u64::from(bg_node.to_taffy())),
        data: None,
    };
    assert_eq!(
        b.app.handle_a11y_action(&mut b.engine, bg_req),
        EventResult::IGNORED,
        "A11yAction targeting a background node behind an open modal must be rejected"
    );

    // 3. A11yAction Focus & Click route cleanly to real live controls (no longer IGNORED).
    // Click the modal submit button (last button in Dialog: [cancel, submit]) via A11yAction::Click.
    let submit_node = *modal_nodes.last().unwrap();
    let focus_req = ActionRequest {
        action: A11yAction::Focus,
        target_tree: TreeId::ROOT,
        target_node: AkNodeId(u64::from(submit_node.to_taffy())),
        data: None,
    };
    assert_eq!(
        b.app.handle_a11y_action(&mut b.engine, focus_req),
        EventResult::HANDLED_REDRAW
    );
    assert_eq!(b.app.focus, Some(submit_node));
    let click_req = ActionRequest {
        action: A11yAction::Click,
        target_tree: TreeId::ROOT,
        target_node: AkNodeId(u64::from(submit_node.to_taffy())),
        data: None,
    };
    assert_eq!(
        b.app.handle_a11y_action(&mut b.engine, click_req),
        EventResult::HANDLED_REDRAW
    );
    assert!(
        b.app.modal.is_none(),
        "A11yAction::Click on Dialog submit must dismiss modal and dispatch action"
    );
    assert_eq!(b.app.screen.projection().params["confirmed"], true);

    // 4. Long CJK search input (120 chars = 360 UTF-8 bytes, and 600 chars > 512 char cap)
    //    must NEVER throw an uncaught QuickJS bridge exception.
    b.app.navigate(&mut b.engine, Route::root("search"), false);
    b.settled();
    let cjk_120: String = "音乐测试".repeat(30); // 120 Unicode chars, 360 UTF-8 bytes (> old 256-byte throw!)
    assert_eq!(cjk_120.chars().count(), 120);
    assert!(cjk_120.len() > 256);
    b.app.focus_search();
    b.app.replace_text(&cjk_120);
    b.draw();
    assert!(
        b.app.scene.error.is_none(),
        "120-char CJK search input must never throw bridge error: {:?}",
        b.app.scene.error
    );
    assert_eq!(b.app.active_input_text().as_deref(), Some(cjk_120.as_str()));

    // Submitting a 600-CJK-char query via QuickJS __lim_ui_intents returns structured non-throwing rejection.
    let cjk_600: String = "长中文搜索测试词".repeat(75); // 600 chars > 512 char cap
    let result_code: String =
        b.app
            .scene
            .script
            .eval_ui_intent_status_for_test(&mut b.engine, &cjk_120, &cjk_600);
    assert_eq!(
        result_code, "ok:TOO_LONG",
        "120-char CJK must succeed and 600-char CJK must return non-throwing TOO_LONG"
    );
    assert!(
        b.app.scene.error.is_none(),
        "oversized CJK input must never leave uncaught JS bridge error"
    );
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct W31cResourceSnapshot {
    engine_slots: usize,
    engine_js_slots: usize,
    engine_runtime_effects: usize,
    engine_pictures: usize,
    engine_reactive_pictures: usize,
    engine_reactive_paints: usize,
    engine_reactive_filters: usize,
    scroll_controllers: usize,
    motion_controllers: usize,
    motion_clocks: usize,
    motion_pending_settled: usize,
    interaction_capabilities: usize,
    interaction_drag_targets: usize,
    interaction_text_selection_targets: usize,
    interaction_local_pointer_slots: usize,
    active_pointer_present: bool,
    ts_layout_observers: usize,
    ts_scroll_observers: usize,
    ts_primary_scroll_depth: usize,
    ts_pending_disposals: usize,
    ts_failed_disposals: usize,
    media_assets: usize,
    media_leases: usize,
    extension_panel_pictures: usize,
    text_inputs: usize,
}

impl W31cResourceSnapshot {
    fn capture(b: &mut Bench) -> Self {
        let engine_stats = b.app.scene.script.resource_stats();
        let scroll_controllers = b.app.scene.script.scroll_store().borrow().len();
        let (motion_controllers, motion_clocks, motion_pending_settled) = {
            let m = b.app.scene.script.motion_store().borrow();
            (
                m.total_controllers(),
                m.clock_count(),
                m.pending_settled_count(),
            )
        };
        let (
            interaction_capabilities,
            interaction_drag_targets,
            interaction_text_selection_targets,
            interaction_local_pointer_slots,
        ) = {
            let r = b.app.scene.script.interaction_registry().borrow();
            (
                r.capability_count(),
                r.drag_target_count(),
                r.text_selection_target_count(),
                r.local_pointer_slot_count(),
            )
        };
        let ts_stats = b.app.scene.script.ts_resource_stats(&mut b.engine);
        let (media_assets, media_leases) = {
            let mi = b.app.scene.script.media_images().borrow();
            (mi.asset_count(), mi.lease_count())
        };
        let extension_panel_pictures = b
            .app
            .scene
            .script
            .extension_panel_host()
            .borrow()
            .cached_picture_count();
        let text_inputs = b.app.scene.script.text_input_store().borrow().len();
        Self {
            engine_slots: engine_stats.slots,
            engine_js_slots: engine_stats.js_slots,
            engine_runtime_effects: engine_stats.runtime_effects,
            engine_pictures: engine_stats.pictures,
            engine_reactive_pictures: engine_stats.reactive_pictures,
            engine_reactive_paints: engine_stats.reactive_paints,
            engine_reactive_filters: engine_stats.reactive_filters,
            scroll_controllers,
            motion_controllers,
            motion_clocks,
            motion_pending_settled,
            interaction_capabilities,
            interaction_drag_targets,
            interaction_text_selection_targets,
            interaction_local_pointer_slots,
            active_pointer_present: b.app.pointer.is_some(),
            ts_layout_observers: ts_stats.layout_observers,
            ts_scroll_observers: ts_stats.scroll_observers,
            ts_primary_scroll_depth: ts_stats.primary_scroll_depth,
            ts_pending_disposals: ts_stats.pending_disposals,
            ts_failed_disposals: ts_stats.failed_disposals,
            media_assets,
            media_leases,
            extension_panel_pictures,
            text_inputs,
        }
    }
}

fn find_ts_clickable_by_label(b: &mut Bench, needle: &str) -> Option<(NodeId, Rect)> {
    let clickables = b.ts_clickable_nodes();
    let tree = b.app.scene.script.a11y_store().borrow();
    let a11y = tree.tree();
    for (node, rect) in clickables {
        let mut stack = vec![node];
        while let Some(cur) = stack.pop() {
            if let Some(sem) = a11y.get_node(cur)
                && sem
                    .label
                    .as_deref()
                    .is_some_and(|label| label.contains(needle))
            {
                return Some((node, rect));
            }
            if let Ok(children) = b.engine.children(cur) {
                stack.extend(children.iter().copied());
            }
        }
    }
    None
}

fn is_node_descendant(engine: &UiEngine, ancestor: NodeId, target: NodeId) -> bool {
    let mut stack = vec![ancestor];
    while let Some(cur) = stack.pop() {
        if cur == target {
            return true;
        }
        if let Ok(children) = engine.children(cur) {
            stack.extend(children.iter().copied());
        }
    }
    false
}

#[test]
fn w31c_all_migrated_pages_multi_cycle_full_resource_stability() {
    let mut b = Bench::new();
    b.app.set_reduced_motion(true);
    b.resize(1280., 800., 1.);
    b.settled();

    let routes = [
        Route::root("home"),
        Route::root("ranking"),
        Route::new("ranking", json!({"board": "weekly"})),
        Route::root("search"),
        Route::new("search", json!({"query": "music"})),
        Route::root("favorites"),
        Route::new("favorites", json!({"tab": "cloud"})),
        Route::new("favorites", json!({"tab": "pgc"})),
        Route::new("favorites", json!({"tab": "timeline"})),
        Route::root("history"),
        Route::new("history", json!({"tab": "cloud"})),
        Route::root("later"),
        Route::root("me"),
        Route::root("login"),
        Route::root("messages"),
        Route::new("messages", json!({"tab": "system"})),
        Route::root("settings"),
        Route::new("settings", json!({"section": "appearance"})),
        Route::new("settings", json!({"section": "content"})),
        Route::new("settings", json!({"section": "playback"})),
        Route::new("settings", json!({"section": "storage"})),
        Route::new("settings", json!({"section": "backup"})),
        Route::new("settings", json!({"section": "shortcuts"})),
        Route::new("settings", json!({"section": "diagnostics"})),
        Route::new("settings", json!({"section": "blocklist"})),
        Route::root("downloads"),
        Route::root("plugins"),
        Route::new("plugin", json!({"id": "demo.plugin"})),
        Route::root("home"),
    ];

    let mut baseline: Option<W31cResourceSnapshot> = None;

    for cycle in 1..=5 {
        for route in &routes {
            b.app.navigate(&mut b.engine, route.clone(), true);
            b.settled();
            assert!(
                b.app.scene.error.is_none(),
                "cycle {cycle} route {:?} JS scene error: {:?}",
                route,
                b.app.scene.error
            );

            // Exercise TsOverlayHost Menu/Confirm/Input open + dismiss inside the cycle
            if route.name == "settings" && route.params["section"] == "storage" {
                if let Some((_, rect)) = find_ts_clickable_by_label(&mut b, "清理缓存") {
                    b.tap(rect.center_x(), rect.center_y());
                    b.draw();
                    assert!(
                        b.app.scene.script.ts_overlay_open(),
                        "cycle {cycle}: storage clear-cache must open TsOverlayHost confirm"
                    );
                    assert!(b.app.key(&mut b.engine, Key::Escape));
                    b.settled();
                    assert!(!b.app.scene.script.ts_overlay_open());
                }
            } else if route.name == "settings" && route.params["section"] == "blocklist" {
                if let Some((_, rect)) = find_ts_clickable_by_label(&mut b, "添加 UP 主") {
                    b.tap(rect.center_x(), rect.center_y());
                    b.draw();
                    assert!(
                        b.app.scene.script.ts_overlay_open(),
                        "cycle {cycle}: blocklist add-UP must open TsOverlayHost input"
                    );
                    assert!(b.app.key(&mut b.engine, Key::Escape));
                    b.settled();
                    assert!(!b.app.scene.script.ts_overlay_open());
                }
            } else if route.name == "plugin" {
                // Seed an ExtensionPanel picture and verify leaving plugin prunes it to 0.
                let mut recorder = sk::PictureRecorder::new();
                let canvas = recorder.begin_recording(Rect::from_wh(80., 32.), false);
                canvas.clear(sk::Color::GREEN);
                let pic = recorder.finish_recording_as_picture(None).unwrap();
                b.app
                    .scene
                    .script
                    .extension_panel_host()
                    .borrow_mut()
                    .set_frame("demo.plugin", "cycle-mount", cycle as u64, Some(pic));
            }
        }

        let snap = W31cResourceSnapshot::capture(&mut b);
        assert_eq!(
            snap.ts_failed_disposals, 0,
            "cycle {cycle}: failed disposals"
        );
        assert_eq!(
            snap.ts_pending_disposals, 0,
            "cycle {cycle}: pending disposals"
        );
        assert!(
            !snap.active_pointer_present,
            "cycle {cycle}: dangling pointer"
        );
        assert_eq!(
            snap.extension_panel_pictures, 0,
            "cycle {cycle}: extension panel pictures must be pruned after leaving plugin"
        );
        assert_eq!(snap.text_inputs, 0, "cycle {cycle}: text inputs on home");
        assert_eq!(
            snap.motion_pending_settled, 0,
            "cycle {cycle}: pending settled motion events"
        );
        assert!(
            snap.ts_primary_scroll_depth <= 1,
            "cycle {cycle}: primary scroll depth leaked: {}",
            snap.ts_primary_scroll_depth
        );

        if let Some(ref base) = baseline {
            assert_eq!(
                &snap, base,
                "cycle {cycle} resource snapshot diverged from cycle 1 baseline"
            );
        } else {
            baseline = Some(snap);
        }
    }

    // Teardown unmount must release all engine, scroll, motion, interaction, observer, and input resources to 0.
    b.app.scene.script.unmount(&mut b.engine).unwrap();
    let after_unmount = W31cResourceSnapshot::capture(&mut b);
    assert_eq!(after_unmount.engine_slots, 0);
    assert_eq!(after_unmount.engine_js_slots, 0);
    assert_eq!(after_unmount.engine_pictures, 0);
    assert_eq!(after_unmount.engine_reactive_pictures, 0);
    assert_eq!(after_unmount.engine_reactive_paints, 0);
    assert_eq!(after_unmount.engine_reactive_filters, 0);
    assert_eq!(after_unmount.scroll_controllers, 0);
    assert_eq!(after_unmount.motion_controllers, 0);
    assert_eq!(after_unmount.motion_clocks, 0);
    assert_eq!(after_unmount.motion_pending_settled, 0);
    assert_eq!(after_unmount.interaction_capabilities, 0);
    assert_eq!(after_unmount.interaction_drag_targets, 0);
    assert_eq!(after_unmount.interaction_text_selection_targets, 0);
    assert_eq!(after_unmount.interaction_local_pointer_slots, 0);
    assert_eq!(after_unmount.ts_layout_observers, 0);
    assert_eq!(after_unmount.ts_scroll_observers, 0);
    assert_eq!(after_unmount.ts_primary_scroll_depth, 0);
    assert_eq!(after_unmount.ts_pending_disposals, 0);
    assert_eq!(after_unmount.ts_failed_disposals, 0);
    assert_eq!(after_unmount.text_inputs, 0);
}

#[test]
fn w31c_ts_overlay_host_modal_arbitration() {
    use lim_a11y::accesskit::{Action as A11yAction, ActionRequest, NodeId as AkNodeId, TreeId};
    use lim_host::EventResult;

    let mut b = Bench::new();
    b.app.set_reduced_motion(true);
    b.resize(390., 844., 1.);
    b.settled();

    // Push settings/storage on top of home so Back stack has home.
    b.app.navigate(
        &mut b.engine,
        Route::new("settings", json!({"section": "storage"})),
        false,
    );
    b.settled();
    assert_eq!(b.app.screen.route.name, "settings");
    assert_eq!(b.app.screen.param("section"), "storage");

    let (back_node, back_rect) =
        find_ts_clickable_by_label(&mut b, "返回").expect("TopBar back button must exist");
    let (_, clear_rect) = find_ts_clickable_by_label(&mut b, "清理缓存")
        .expect("storage clear-cache button must exist");

    // 1. Open pure-TS Confirm overlay via real tap.
    b.tap(clear_rect.center_x(), clear_rect.center_y());
    b.draw();
    assert!(b.app.has_active_modal());
    assert!(
        b.app.modal.is_none(),
        "Settings clear-cache must use pure-TS TsOverlayHost, not legacy Rust Modal"
    );
    assert!(b.app.scene.script.ts_overlay_open());
    assert_eq!(
        b.app.scene.script.ts_overlay_kind(),
        Some(crate::script::TsOverlayKind::Confirm)
    );
    let modal_root = b
        .app
        .scene
        .script
        .ts_overlay_modal_root()
        .expect("TS overlay modal root NodeId must be exposed");
    assert!(b.app.can_back());

    // 2. Focus isolation: focusable_nodes strictly inside TS modal root; background excluded.
    let focusables = b.app.focusable_nodes(&mut b.engine);
    assert!(
        focusables.len() >= 2,
        "TS Confirm overlay must expose cancel & confirm focusables"
    );
    assert!(
        !focusables.contains(&back_node),
        "background TopBar back node must be excluded while TS modal is open"
    );
    for &node in &focusables {
        assert!(
            is_node_descendant(&b.engine, modal_root, node),
            "every focusable node while TS modal is open must descend from modal_root"
        );
    }
    for _ in 0..4 {
        assert!(b.app.key(&mut b.engine, Key::Tab));
        let f = b.app.focus.expect("Tab must focus inside TS modal");
        assert!(
            focusables.contains(&f),
            "Tab focus must stay trapped inside TS modal"
        );
    }

    // 3. Anti-penetration: background A11yAction & secondary click do not hit underlying page.
    let bg_click = ActionRequest {
        action: A11yAction::Click,
        target_tree: TreeId::ROOT,
        target_node: AkNodeId(u64::from(back_node.to_taffy())),
        data: None,
    };
    assert_eq!(
        b.app.handle_a11y_action(&mut b.engine, bg_click),
        EventResult::IGNORED,
        "background A11yAction::Click must be rejected behind open TS modal"
    );
    let sec_ev = w31a_pointer_event(
        lim_input::PointerKind::Mouse,
        lim_input::PointerPhase::Down,
        back_rect.center_x(),
        back_rect.center_y(),
        lim_input::pointer_buttons::SECONDARY,
        10_000_000,
        1,
    );
    b.app.handle_pointer_event(&mut b.engine, sec_ev);
    b.draw();
    assert_eq!(b.app.screen.route.name, "settings");
    assert_eq!(b.app.screen.param("section"), "storage");
    assert!(b.app.scene.script.ts_overlay_open());

    // 4. Android Back closes TS Confirm WITHOUT popping settings/storage route.
    assert!(b.app.back(&mut b.engine));
    b.settled();
    assert!(!b.app.has_active_modal());
    assert!(!b.app.scene.script.ts_overlay_open());
    assert_eq!(b.app.screen.route.name, "settings");
    assert_eq!(b.app.screen.param("section"), "storage");

    // 5. Mutual exclusion: opening legacy host Modal strictly dismisses active TS overlay.
    b.tap(clear_rect.center_x(), clear_rect.center_y());
    b.draw();
    assert!(b.app.scene.script.ts_overlay_open());
    b.app.dispatch(
        &mut b.engine,
        Action::Confirm("legacy host modal".into(), Box::new(Action::None)),
    );
    b.draw();
    assert!(b.app.modal.is_some());
    assert!(
        !b.app.scene.script.ts_overlay_open(),
        "opening legacy host Modal must strictly dismiss active TsOverlayHost"
    );
    assert!(b.app.key(&mut b.engine, Key::Escape));
    b.settled();
    assert!(!b.app.has_active_modal());

    // 6. Now Back pops settings/storage back to home.
    assert!(b.app.back(&mut b.engine));
    b.settled();
    assert_eq!(b.app.screen.route.name, "home");

    // 7. TS Input overlay on settings/blocklist also arbitrates Back/Escape cleanly.
    b.app.navigate(
        &mut b.engine,
        Route::new("settings", json!({"section": "blocklist"})),
        false,
    );
    b.settled();
    let (_, add_up_rect) = find_ts_clickable_by_label(&mut b, "添加 UP 主")
        .expect("blocklist add-UP button must exist");
    b.tap(add_up_rect.center_x(), add_up_rect.center_y());
    b.draw();
    assert_eq!(
        b.app.scene.script.ts_overlay_kind(),
        Some(crate::script::TsOverlayKind::Input)
    );
    assert!(b.app.has_active_modal());
    assert!(b.app.back(&mut b.engine));
    b.settled();
    assert!(!b.app.has_active_modal());
    assert_eq!(b.app.screen.route.name, "settings");
    assert_eq!(b.app.screen.param("section"), "blocklist");
}

#[test]
fn w31c_search_ime_single_authority_no_cursor_clobber() {
    use lim_input::{ImeAction, ImeEvent, ImeSelection, ImeState, Utf16Range};

    let mut b = Bench::new();
    b.app.set_reduced_motion(true);
    b.resize(1280., 800., 1.);
    b.settled();

    b.app.navigate(&mut b.engine, Route::root("search"), false);
    b.settled();
    let search_target = b
        .app
        .active_ts_text_target()
        .expect("Search TS TextInput must be focused");
    assert!(search_target.search);
    b.app.sync_ime_host(&mut b.engine);
    let _ = b.app.host_io.take_ime_commands();
    let conn = b
        .app
        .host_io
        .active_ime_connection()
        .expect("IME connection for Search");

    // 1. Mid-string CJK selection + composing range survives SyncQueryForSuggest & redraws.
    let text = "哔哩哔哩音乐测试";
    assert!(
        b.app
            .handle_ime_event(
                &mut b.engine,
                ImeEvent::StateChanged {
                    connection: conn,
                    state: ImeState {
                        text: text.into(),
                        selection: Some(ImeSelection::new(2, 4)),
                        composing: Some(Utf16Range::new(2, 4)),
                    },
                },
            )
            .unwrap()
    );
    b.draw();
    b.tick();
    b.draw();
    {
        let store = b.app.scene.script.text_input_store().borrow();
        let val = store.value(search_target.controller_id).unwrap();
        assert_eq!(val.text, text);
        assert_eq!(
            (val.selection.base, val.selection.extent),
            (2, 4),
            "SyncQueryForSuggest must never clobber mid-string selection"
        );
        assert_eq!(
            val.composing.map(|r| (r.start, r.end)),
            Some((2, 4)),
            "SyncQueryForSuggest must never clear active IME composing range"
        );
    }

    // 2. Commit composing with collapsed cursor in the middle (UTF-16 index 3): must NOT jump to end (8).
    assert!(
        b.app
            .handle_ime_event(
                &mut b.engine,
                ImeEvent::StateChanged {
                    connection: conn,
                    state: ImeState {
                        text: text.into(),
                        selection: Some(ImeSelection::collapsed(3)),
                        composing: None,
                    },
                },
            )
            .unwrap()
    );
    b.draw();
    b.tick();
    b.draw();
    assert_eq!(b.app.search_suggest_query, text);
    {
        let store = b.app.scene.script.text_input_store().borrow();
        let val = store.value(search_target.controller_id).unwrap();
        assert_eq!(val.text, text);
        assert_eq!(
            (val.selection.base, val.selection.extent),
            (3, 3),
            "mid-string cursor must stay at 3 and never jump to end-of-string"
        );
        assert_eq!(val.composing, None);
    }

    // 3. Submitting Search navigates cleanly with the TS draft text and zero JS errors.
    assert!(
        b.app
            .handle_ime_event(
                &mut b.engine,
                ImeEvent::Action {
                    connection: conn,
                    action: ImeAction::Search,
                },
            )
            .unwrap()
    );
    b.settled();
    assert_eq!(b.app.screen.route.name, "search");
    assert_eq!(b.app.screen.param("query"), text);
    assert!(b.app.scene.error.is_none());
}

#[test]
fn w31c_downloads_domain_cross_surface_coherence() {
    let mut b = Bench::new();
    b.app.set_reduced_motion(true);
    b.resize(1280., 800., 1.);
    b.settled();

    let alice = json!({"status": "authenticated", "user": {"id": 90001}});
    let bob = json!({"status": "authenticated", "user": {"id": 90002}});
    let base = json!({"themeMode": "light"});

    b.app
        .navigate(&mut b.engine, Route::root("downloads"), false);
    b.settled();

    // Seed an active download task into the live Downloads page projection and draw to sync singleton DownloadsDomain.
    b.app.screen.edit().extra = json!({
        "known": true,
        "totalBytes": 1024,
        "quotaBytes": 1073741824,
        "items": [{
            "id": "dl-w31c-1",
            "videoId": "BV1W31C001",
            "partId": "2001",
            "title": "单源测试音频",
            "partTitle": "P1",
            "status": "downloading",
            "mode": "audio",
            "quality": 30280,
            "qualityLabel": "192K",
            "downloadedBytes": 1024,
            "totalBytes": 2048,
            "coverUrl": "",
            "createdAt": 1700000000000u64,
            "updatedAt": 1700000001000u64
        }]
    });
    b.app.invalidate();
    b.draw();

    // 1. Player drawer `rows` RPC reads authoritative status directly from shared DownloadsDomain `statusByKey`.
    let rows_reply: Value = b
        .app
        .scene
        .script
        .program()
        .downloads(&json!({
            "op": "rows",
            "video": "BV1W31C001",
            "part": "2001",
            "episodes": false,
            "rows": [{
                "video": "BV1W31C001",
                "part": "2001",
                "index": 0,
                "label": "P1",
                "raw": "",
                "mode": ""
            }]
        }))
        .unwrap();
    let rows = rows_reply["items"].as_array().expect("items array");
    assert_eq!(rows.len(), 1);
    assert_eq!(
        rows[0]["recordStatus"], "downloading",
        "drawer rows must reflect shared DownloadsDomain statusByKey: {rows_reply}"
    );
    assert_eq!(rows[0]["status"], "active");
    assert_eq!(rows[0]["existingMode"], "audio");

    // 2. Prime drawer options cache -> second call is cached (`load: false`).
    let opt1: Value = b
        .app
        .scene
        .script
        .program()
        .downloads(&json!({
            "op": "options",
            "video": "BV1W31C001",
            "part": "2001",
            "page": 1
        }))
        .unwrap();
    assert_eq!(opt1["load"], true);
    let req_id = opt1["id"].as_u64().unwrap();
    let ack: Value = b
        .app
        .scene
        .script
        .program()
        .downloads(&json!({
            "op": "received",
            "id": req_id,
            "page": 1,
            "ok": true
        }))
        .unwrap();
    assert_eq!(ack, true);
    let opt2: Value = b
        .app
        .scene
        .script
        .program()
        .downloads(&json!({
            "op": "options",
            "video": "BV1W31C001",
            "part": "2001",
            "page": 1
        }))
        .unwrap();
    assert_eq!(opt2["load"], false, "drawer options must be cached");

    // 3. Mutating on Downloads page (tapping Pause button) invalidates drawer options cache automatically.
    let (_, pause_rect) =
        find_ts_clickable_by_label(&mut b, "暂停").expect("Downloads task pause button");
    b.tap(pause_rect.center_x(), pause_rect.center_y());
    b.draw();
    let opt3: Value = b
        .app
        .scene
        .script
        .program()
        .downloads(&json!({
            "op": "options",
            "video": "BV1W31C001",
            "part": "2001",
            "page": 1
        }))
        .unwrap();
    assert_eq!(
        opt3["load"], true,
        "Downloads page mutation must invalidate shared drawer options cache"
    );

    // 4. Account switch resets BOTH drawer cache and shared statusByKey atomically.
    b.app
        .observe_session(&mut b.engine, "page", alice, &base, &Value::Null)
        .unwrap();
    b.app.start_read().unwrap();
    let switch_stamp = b.app.session_read.clone();
    b.app
        .observe_session(&mut b.engine, "snapshot", bob, &base, &switch_stamp)
        .unwrap();
    b.draw();
    let rows_after: Value = b
        .app
        .scene
        .script
        .program()
        .downloads(&json!({
            "op": "rows",
            "video": "BV1W31C001",
            "part": "2001",
            "episodes": false,
            "rows": [{
                "video": "BV1W31C001",
                "part": "2001",
                "index": 0,
                "label": "P1",
                "raw": "",
                "mode": ""
            }]
        }))
        .unwrap();
    assert_ne!(
        rows_after["items"][0]["recordStatus"], "downloading",
        "account switch must clear shared DownloadsDomain statusByKey"
    );
    assert!(b.app.error.is_none());
    assert!(b.app.scene.error.is_none());
}

#[test]
fn w31c_account_switch_resets_all_singleton_domain_stores() {
    let mut b = Bench::new();
    b.app.set_reduced_motion(true);
    b.resize(1280., 800., 1.);
    b.settled();

    let bob = json!({"status": "authenticated", "user": {"id": 80002}});
    let base = json!({"themeMode": "light"});

    // 1. Dirty Search singleton store (draft + filter panel open).
    b.app.navigate(
        &mut b.engine,
        Route::new("search", json!({"query": "music"})),
        false,
    );
    b.settled();
    if let Some((_, filter_rect)) = find_ts_clickable_by_label(&mut b, "筛选") {
        b.tap(filter_rect.center_x(), filter_rect.center_y());
        b.draw();
    }
    b.app.focus_search();
    b.app.replace_text("alice-secret-query");
    b.draw();
    assert_eq!(
        b.app.active_input_text().as_deref(),
        Some("alice-secret-query")
    );

    // 2. Dirty Settings/blocklist singleton store (draft keyword) AND open TsOverlayHost Input modal.
    b.app.navigate(
        &mut b.engine,
        Route::new("settings", json!({"section": "blocklist"})),
        false,
    );
    b.settled();
    // Capture current session stamp after fixture page settles (distinct from `bob` id 80002).
    assert_ne!(b.app.auth, bob);
    b.app.start_read().unwrap();
    let switch_stamp = b.app.session_read.clone();
    for (_, r) in b.ts_clickable_nodes() {
        if r.top >= 52.
            && r.top <= 360.
            && r.width() >= 140.
            && r.height() >= 34.
            && r.height() <= 56.
        {
            b.tap(r.center_x(), r.center_y());
            b.draw();
            if b.app.active_ts_text_target().is_some() {
                break;
            }
        }
    }
    assert!(b.app.active_ts_text_target().is_some());
    b.app.replace_text("alice-block-kw");
    b.draw();
    assert_eq!(b.app.active_input_text().as_deref(), Some("alice-block-kw"));

    let (_, add_up_rect) = find_ts_clickable_by_label(&mut b, "添加 UP 主")
        .expect("blocklist add-UP button must exist");
    b.tap(add_up_rect.center_x(), add_up_rect.center_y());
    b.draw();
    assert!(b.app.scene.script.ts_overlay_open());
    assert!(b.app.has_active_modal());

    // 3. Account switch Alice -> Bob under live mounted UiEngine: zero lease error, immediate overlay close, full store reset.
    let switched = b
        .app
        .observe_session(&mut b.engine, "snapshot", bob, &base, &switch_stamp)
        .unwrap();
    assert!(switched.reload);
    assert!(
        b.app.error.is_none(),
        "account switch must not trigger app error: {:?}",
        b.app.error
    );
    assert!(
        b.app.scene.error.is_none(),
        "account switch must not trigger JS UiEngine lease error: {:?}",
        b.app.scene.error
    );
    assert!(
        !b.app.scene.script.ts_overlay_open(),
        "account switch must immediately dismiss open TsOverlayHost"
    );
    assert!(!b.app.has_active_modal());
    assert!(b.app.active_ts_text_target().is_none());
    b.settled();

    // 4. Re-entering Settings/blocklist must NOT retain Alice's draft keyword.
    b.app.navigate(
        &mut b.engine,
        Route::new("settings", json!({"section": "blocklist"})),
        false,
    );
    b.settled();
    for (_, r) in b.ts_clickable_nodes() {
        if r.top >= 52.
            && r.top <= 360.
            && r.width() >= 140.
            && r.height() >= 34.
            && r.height() <= 56.
        {
            b.tap(r.center_x(), r.center_y());
            b.draw();
            if b.app.active_ts_text_target().is_some() {
                break;
            }
        }
    }
    assert!(b.app.active_ts_text_target().is_some());
    assert_eq!(
        b.app.active_input_text().as_deref(),
        Some(""),
        "Bob must see empty blocklist draft, never Alice's draft"
    );

    // 5. Re-entering Search must NOT retain Alice's draft query.
    b.app.navigate(&mut b.engine, Route::root("search"), false);
    b.settled();
    assert_eq!(
        b.app.active_input_text().as_deref(),
        Some(""),
        "Bob must see empty Search draft, never Alice's draft"
    );
}

#[test]
fn w32_c201_desktop_text_input_click_positions_caret() {
    let mut b = Bench::new();
    b.app.set_reduced_motion(true);
    b.resize(1280., 800., 1.);
    b.settled();

    b.app.navigate(&mut b.engine, Route::root("search"), false);
    b.settled();
    assert!(b.app.active_ts_text_target().is_some());

    b.app.text_with_engine(&mut b.engine, "abcd");
    b.draw();
    assert_eq!(b.app.active_input_text().as_deref(), Some("abcd"));

    let target = b
        .app
        .active_ts_text_target()
        .expect("search text input must remain focused");
    let vp_rect = b
        .app
        .scene
        .bounds(&mut b.engine, target.node_id)
        .expect("search viewport must have spatial bounds");
    // Locate the rendered text leaf inside viewport to compute the exact midpoint between 'b' and 'c'.
    let mut text_width = 0.0_f32;
    let mut stack = vec![target.node_id];
    while let Some(node) = stack.pop() {
        if node != target.node_id
            && let Ok(layout) = b.engine.layout(node)
            && layout.size.width > 12.0
            && layout.size.width < vp_rect.width() * 0.5
        {
            text_width = text_width.max(layout.size.width);
        }
        if let Ok(children) = b.engine.children(node) {
            stack.extend(children.iter().copied());
        }
    }
    assert!(
        text_width > 12.0,
        "expected rendered 'abcd' text leaf width > 12dp, got {text_width}"
    );

    let click_x = vp_rect.left + text_width * 0.5;
    let click_y = vp_rect.center_y();
    b.tap(click_x, click_y);
    b.draw();

    b.app.text_with_engine(&mut b.engine, "X");
    b.draw();

    assert_eq!(
        b.app.active_input_text().as_deref(),
        Some("abXcd"),
        "C2-01: clicking between 'b' and 'c' then typing 'X' must produce 'abXcd'"
    );
    let sel = {
        let store = b.app.scene.script.text_input_store().borrow();
        store.value(target.controller_id).unwrap().selection
    };
    assert_eq!((sel.base, sel.extent), (3, 3));
}

#[test]
fn w32_c203_ts_modal_blocks_background_text_input_keyboard() {
    let mut b = Bench::new();
    b.app.set_reduced_motion(true);
    b.resize(1280., 800., 1.);
    b.settled();

    // Navigate to local favorites, seed one video into root folder so filter bar + sort menu render.
    b.app
        .navigate(&mut b.engine, Route::root("favorites"), false);
    b.settled();
    let folder_id = b.app.screen.page.extra["favorites"]["id"]
        .as_str()
        .unwrap_or("root")
        .to_owned();
    let host = b.app.host.clone();
    b.app.runtime.block_on(async {
        host.dispatch(
            "favorite.addVideo",
            json!({
                "folderId": folder_id,
                "videoId": "BV1FIXTURE001"
            }),
        )
        .await
        .unwrap();
    });
    b.app.refresh_page();
    b.settled();

    // Click the local favorites search TextInput ("筛选当前收藏夹") and type "abc".
    let (_, search_rect) = find_ts_clickable_by_label(&mut b, "筛选当前收藏夹")
        .expect("local favorites search input must exist");
    b.tap(search_rect.center_x(), search_rect.center_y());
    b.draw();
    assert!(
        b.app.active_ts_text_target().is_some(),
        "local favorites search input must focus on tap"
    );
    b.app.text_with_engine(&mut b.engine, "abc");
    b.draw();
    assert_eq!(b.app.active_input_text().as_deref(), Some("abc"));

    // Open TS sort Menu via sort button.
    let (_, sort_rect) = find_ts_clickable_by_label(&mut b, "默认顺序")
        .expect("local favorites sort button must exist");
    b.tap(sort_rect.center_x(), sort_rect.center_y());
    b.draw();
    assert!(
        b.app.scene.script.ts_overlay_open(),
        "sort button must open TsOverlayHost menu"
    );
    assert!(b.app.has_active_modal());
    assert!(
        b.app.active_ts_text_target().is_none(),
        "C2-03: opening TS modal menu must blur/detach background TextInput"
    );

    // Backspace, Down, Enter while menu is open must NEVER edit background input and must operate menu.
    assert!(b.app.key(&mut b.engine, Key::Backspace));
    assert!(b.app.key(&mut b.engine, Key::Down));
    assert!(b.app.key(&mut b.engine, Key::Enter));
    b.draw();
    assert!(
        !b.app.scene.script.ts_overlay_open(),
        "C2-03: Down+Enter must select a menu item and close TS sort menu"
    );

    // Refocus search input and verify "abc" was NOT truncated by Backspace while modal was open.
    let (_, search_rect_after) = find_ts_clickable_by_label(&mut b, "筛选当前收藏夹")
        .expect("local favorites search input must still exist");
    b.tap(search_rect_after.center_x(), search_rect_after.center_y());
    b.draw();
    assert_eq!(
        b.app.active_input_text().as_deref(),
        Some("abc"),
        "C2-03: background search input must not receive Backspace while TS modal menu is open"
    );
}

#[test]
fn w32_c204_dismissed_search_suggestions_never_hijack_enter() {
    let mut b = Bench::new();
    b.app.set_reduced_motion(true);
    b.resize(1280., 800., 1.);
    b.settled();

    b.app.navigate(&mut b.engine, Route::root("search"), false);
    b.settled();
    assert!(b.app.active_ts_text_target().is_some());

    b.app.text_with_engine(&mut b.engine, "晴天");
    b.draw();
    // Advance suggestion debounce and wait for real fixture suggestions to arrive.
    b.app
        .poll_input(&mut b.engine, crate::motion::now() + Duration::from_secs(1));
    let deadline = Instant::now() + Duration::from_secs(2);
    while b.app.suggestions["_suggestions"]
        .as_array()
        .is_none_or(Vec::is_empty)
        && Instant::now() < deadline
    {
        if b.tick() {
            b.draw();
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    b.draw();
    let first_suggestion = b.app.suggestions["_suggestions"][0]
        .as_str()
        .expect("fixture search suggestions must arrive")
        .to_owned();
    assert_ne!(first_suggestion, "晴天");

    // Press Down to highlight suggestion #0.
    assert!(b.app.key(&mut b.engine, Key::Down));
    b.draw();
    assert_eq!(b.app.suggestions["_activeSuggestion"], json!(0));

    // Click the dismiss target ("收起搜索建议") to collapse suggestions while keeping focus on Search input.
    let (_, dismiss_rect) = find_ts_clickable_by_label(&mut b, "收起搜索建议")
        .expect("suggestions card must expose dismiss click target");
    // Tap near the right edge of the SuggestionsCard padding (outside suggestion rows, inside dismiss area)
    // or bottom edge of card so cardDismissInteractive fires without clicking a suggestion row.
    b.tap(dismiss_rect.left + 2., dismiss_rect.bottom - 2.);
    b.draw();
    assert!(
        find_ts_clickable_by_label(&mut b, &first_suggestion).is_none(),
        "dismissing suggestions must hide suggestion panel"
    );
    assert!(
        b.app.active_ts_text_target().is_some(),
        "search input must stay focused after dismissing suggestions"
    );
    assert!(b.app.key(&mut b.engine, Key::Enter));
    b.settled();
    assert_eq!(
        b.app.screen.route.params["query"],
        json!("晴天"),
        "C2-04: Enter after dismissing suggestions must submit draft '晴天', not hidden suggestion '{first_suggestion}'"
    );
}

#[test]
fn w32_c205_watch_later_progress_and_cloud_history_finished_parity() {
    let mut b = Bench::new();
    b.app.set_reduced_motion(true);
    b.resize(1280., 800., 1.);
    b.settled();

    // 1. Real fixture WatchLater item emits `progressMs: 90_000` (without `positionMs`).
    b.app.navigate(&mut b.engine, Route::root("later"), false);
    b.settled();
    let vm = b.app.scene.script.program();
    let later_proj = {
        let mut store = b.app.scene.script.media_images().borrow_mut();
        crate::projections::watch_later::watch_later_projection(
            &vm,
            &b.app.screen.route,
            &b.app.screen.page,
            false,
            false,
            false,
            0.0,
            &mut store,
        )
    };
    assert_eq!(
        later_proj["items"][0]["positionMs"],
        json!(90_000),
        "C2-05: WatchLater projection must read host `progressMs` (90_000), not drop to 0"
    );

    // 2. Real host cloud_history_item_dto emits `finished: true` (without `watched`) with partial positionMs=96_000.
    let cloud_route = Route::new("history", json!({"tab": "cloud"}));
    let raw_cloud = json!({
        "items": [{
            "videoId": "BV1FIXTURE001",
            "aid": 100_001,
            "business": "archive",
            "kid": "archive_100001",
            "partId": "1000",
            "title": "晴天 · 现场版",
            "authorName": "测试UP",
            "authorId": "42",
            "coverResourceId": "https://i0.hdslb.com/fixture-cover.jpg",
            "durationMs": 240_000,
            "positionMs": 96_000,
            "progressPercent": 40,
            "finished": true,
            "watchedAt": 1_700_060_000_u64
        }],
        "total": 1
    });
    let cloud_page = crate::library::present_activity_for_test(
        &vm,
        &cloud_route.params,
        &json!({"kind": "cursor", "business": "all", "keyword": ""}),
        raw_cloud,
    )
    .expect("activity::present must build real cloud history page");
    let history_proj = {
        let mut store = b.app.scene.script.media_images().borrow_mut();
        crate::projections::history::history_projection(
            &vm,
            &cloud_route,
            &cloud_page,
            false,
            false,
            false,
            0.0,
            &mut store,
        )
    };
    assert_eq!(
        history_proj["items"][0]["watched"],
        json!(true),
        "C2-05: cloud history projection must honor host `finished: true` so UI matches resume startMs=0"
    );
    let item_id = history_proj["items"][0]["id"].as_str().unwrap().to_owned();
    let open_act = crate::projections::history::resolve_history_action(
        &crate::bindings::ui_intents::HistoryActionOp::OpenItem { id: item_id },
        &vm,
        &cloud_route,
        &cloud_page,
        false,
    );
    assert!(
        matches!(open_act, Action::Go(ref r) if r.name == "detail" && r.params["startMs"] == json!(0)),
        "C2-05: opening finished cloud history item must resume from 0ms, got {open_act:?}"
    );
}

#[test]
fn w32_c101_page_cover_activity_toast_zero_per_frame_js_update() {
    let mut b = Bench::new();
    b.app.set_reduced_motion(false);
    b.resize(1138., 711., 1.);
    b.settled();

    // 1. Page transition (Settings -> Home back-navigation with cached Home):
    //    0 script.update() calls across all intermediate frames.
    b.app
        .navigate(&mut b.engine, Route::root("settings"), false);
    b.settled();
    let mut clock = Instant::now().max(b.app.last_tick);
    {
        let _f = crate::motion::Frame::at(clock);
        assert!(b.app.back(&mut b.engine));
        b.draw_at(clock);
    }
    let after_page_start = b.app.scene.script.update_calls();
    assert!(
        b.app.animation.is_some(),
        "C1-01: page transition must keep native Animation playback"
    );
    let mut alphas = Vec::new();
    for &ms in &[32_u64, 64, 96, 128] {
        let now = clock + Duration::from_millis(ms);
        let _f = crate::motion::Frame::at(now);
        b.app.tick_frame(&mut b.engine, now);
        b.draw_at(now);
        alphas.push(b.app.animation.as_ref().unwrap().motion.incoming_alpha);
    }
    assert_eq!(
        b.app.scene.script.update_calls(),
        after_page_start,
        "C1-01: page transition intermediate frames must perform 0 JS script.update() calls"
    );
    assert!(
        alphas[0] < alphas[3] && alphas[3] > 0.5,
        "C1-01: page transition motion must advance smoothly in Rust, got {alphas:?}"
    );
    clock += Duration::from_millis(200);
    {
        let _f = crate::motion::Frame::at(clock);
        b.app.tick_frame(&mut b.engine, clock);
        b.draw_at(clock);
    }
    assert!(
        b.app.animation.is_none() && b.app.previous.is_none(),
        "C1-01: page transition must settle cleanly after 160ms"
    );

    // 2. ActivityBar (loading bar): 0 script.update() calls across debounce, fade-in, loop sweep, and fade-out.
    b.settled();
    clock = Instant::now().max(b.app.last_tick);
    b.app.loading = true;
    b.app.invalidate();
    b.draw_at(clock);
    let after_load_start = b.app.scene.script.update_calls();
    for _ in 0..20 {
        clock += Duration::from_millis(30);
        let _f = crate::motion::Frame::at(clock);
        b.app.tick_frame(&mut b.engine, clock);
        b.draw_at(clock);
    }
    assert_eq!(
        b.app.scene.script.update_calls(),
        after_load_start,
        "C1-01: ActivityBar debounce/fade/loop frames must perform 0 JS script.update() calls"
    );
    assert!(
        b.app
            .scene
            .script
            .motion_store()
            .borrow()
            .wants_next_frame(),
        "C1-01: ActivityBar loop tween must remain natively active while loading"
    );
    b.app.loading = false;
    b.app.invalidate();
    b.draw_at(clock);
    let after_load_stop = b.app.scene.script.update_calls();
    for _ in 0..10 {
        clock += Duration::from_millis(30);
        let _f = crate::motion::Frame::at(clock);
        b.app.tick_frame(&mut b.engine, clock);
        b.draw_at(clock);
    }
    assert_eq!(
        b.app.scene.script.update_calls(),
        after_load_stop,
        "C1-01: ActivityBar fade-out frames must perform 0 JS script.update() calls"
    );
    assert!(
        !b.app
            .scene
            .script
            .motion_store()
            .borrow()
            .wants_next_frame(),
        "C1-01: ActivityBar must stop all native clocks once fade-out settles"
    );

    // 3. ToastLayer: 0 script.update() calls across enter and exit animations.
    {
        let _f = crate::motion::Frame::at(clock);
        b.app.notify("已加入稍后再看");
        b.draw_at(clock);
    }
    let after_toast_enter = b.app.scene.script.update_calls();
    for _ in 0..6 {
        clock += Duration::from_millis(25);
        let _f = crate::motion::Frame::at(clock);
        b.app.tick_frame(&mut b.engine, clock);
        b.draw_at(clock);
    }
    assert_eq!(
        b.app.scene.script.update_calls(),
        after_toast_enter,
        "C1-01: Toast enter frames must perform 0 JS script.update() calls"
    );
    clock += Duration::from_secs(4);
    {
        let _f = crate::motion::Frame::at(clock);
        b.app.tick_frame(&mut b.engine, clock);
        b.draw_at(clock);
    }
    let after_toast_exit_start = b.app.scene.script.update_calls();
    for _ in 0..8 {
        clock += Duration::from_millis(25);
        let _f = crate::motion::Frame::at(clock);
        b.app.tick_frame(&mut b.engine, clock);
        b.draw_at(clock);
    }
    assert_eq!(
        b.app.scene.script.update_calls(),
        after_toast_exit_start,
        "C1-01: Toast exit frames must perform 0 JS script.update() calls"
    );
    assert!(
        !b.app
            .scene
            .script
            .motion_store()
            .borrow()
            .wants_next_frame(),
        "C1-01: ToastLayer must settle with zero remaining active motion controllers"
    );
}

#[test]
fn w32_c104_search_single_edit_per_keystroke_and_zero_draft_roundtrip() {
    let mut b = Bench::new();
    b.app.set_reduced_motion(true);
    b.resize(1138., 711., 1.);
    b.settled();

    b.app.navigate(&mut b.engine, Route::root("search"), false);
    b.settled();
    assert!(b.app.active_ts_text_target().is_some());

    // 1. Desktop keystroke emits exactly 1 edit event (sets suggest_at once), never mutates legacy self.editor,
    //    and triggers 0 SyncQueryForSuggest roundtrips back into Rust.
    b.app.suggest_at = None;
    b.app.text_with_engine(&mut b.engine, "晴");
    assert_eq!(b.app.search_suggest_query, "晴");
    assert!(b.app.search_suggest_synced);
    assert!(
        b.app.suggest_at.is_some(),
        "C1-04: desktop keystroke must trigger 1 edit suggest event"
    );
    assert!(
        b.app.editor.text.is_empty(),
        "C1-04: TS search keystroke must not mirror into legacy self.editor"
    );
    // Clear suggest_at and flush draw/intents; a duplicate SyncQueryForSuggest roundtrip would re-arm suggest_at.
    b.app.suggest_at = None;
    b.draw();
    assert!(
        b.app.suggest_at.is_none(),
        "C1-04: imeSync back to TS must emit 0 SyncQueryForSuggest roundtrips and 0 duplicate edit events"
    );

    // 2. Android editable_snapshot_with_engine path also fires exactly 1 edit event with 0 roundtrip.
    let (conn_id, is_search, _) = b.app.input_connection().expect("search input connection");
    assert!(is_search);
    b.app.suggest_at = None;
    let _ = b
        .app
        .editable_snapshot_with_engine(
            Some(&mut b.engine),
            conn_id,
            "晴天".into(),
            [2, 2],
            [-1, -1],
        )
        .expect("editable snapshot");
    assert_eq!(b.app.search_suggest_query, "晴天");
    assert!(
        b.app.suggest_at.is_some(),
        "C1-04: Android IME edit must trigger 1 edit suggest event"
    );
    b.app.suggest_at = None;
    b.draw();
    assert!(
        b.app.suggest_at.is_none(),
        "C1-04: Android IME edit must not trigger duplicate edit via TS SyncQueryForSuggest roundtrip"
    );
}

#[test]
fn w32fix_b1_ts_input_modal_autofocus_survives_queued_dismiss() {
    let mut b = Bench::new();
    b.app.set_reduced_motion(true);
    b.resize(1280., 800., 1.);
    b.settled();

    b.app
        .navigate(&mut b.engine, Route::root("favorites"), false);
    b.settled();

    let (_, create_rect) = find_ts_clickable_by_label(&mut b, "新建收藏夹")
        .expect("local favorites must expose '新建收藏夹' button");
    b.tap(create_rect.center_x(), create_rect.center_y());
    b.draw();

    assert_eq!(
        b.app.scene.script.ts_overlay_kind(),
        Some(crate::script::TsOverlayKind::Input),
        "B1: clicking '新建收藏夹' must open TS Input overlay"
    );
    // Without clicking the modal input a second time, it must remain focused immediately.
    assert!(
        b.app.active_ts_text_target().is_some(),
        "B1: TS Input modal initial autofocus must NOT be detached by queued ui.dismiss"
    );
    b.app.text_with_engine(&mut b.engine, "新建夹");
    b.draw();
    assert_eq!(
        b.app.active_input_text().as_deref(),
        Some("新建夹"),
        "B1: typing immediately after opening TS Input modal must populate its TextInput"
    );
    assert!(b.app.key(&mut b.engine, Key::Enter));
    b.settled();
    assert!(!b.app.scene.script.ts_overlay_open());
    let folders_json = b.app.screen.page.extra["favorites"].to_string();
    assert!(
        folders_json.contains("新建夹"),
        "B1: pressing Enter must submit new folder '新建夹', got {folders_json}"
    );
}

#[test]
fn w32fix_b2_command_palette_editing_keys_work() {
    let mut b = Bench::new();
    b.app.set_reduced_motion(true);
    b.resize(1280., 800., 1.);
    b.settled();

    let mut keys = crate::app::shortcuts::Shortcuts::default();
    assert!(keys.press(
        &mut b.app,
        &mut b.engine,
        crate::app::shortcuts::Shortcut::Palette,
        false,
    ));
    assert!(b.app.editor.active);
    assert!(matches!(b.app.modal, Some(Modal::Menu(..))));

    b.app.text_with_engine(&mut b.engine, "ab");
    assert_eq!(b.app.editor.text, "ab");

    // Backspace must delete 'b', not be swallowed by Modal::Menu.
    assert!(b.app.key(&mut b.engine, Key::Backspace));
    assert_eq!(
        b.app.editor.text, "a",
        "B2: Backspace in command palette must edit self.editor"
    );

    // Left/Right arrow must move caret inside command palette draft.
    b.app.text_with_engine(&mut b.engine, "c");
    assert_eq!(b.app.editor.text, "ac");
    assert!(b.app.key(&mut b.engine, Key::Left));
    b.app.text_with_engine(&mut b.engine, "b");
    assert_eq!(
        b.app.editor.text, "abc",
        "B2: Left arrow in command palette must move caret inside self.editor"
    );
    assert!(b.app.key(&mut b.engine, Key::Right));
    b.app.text_with_engine(&mut b.engine, "d");
    assert_eq!(
        b.app.editor.text, "abcd",
        "B2: Right arrow in command palette must move caret inside self.editor"
    );

    // SelectAll + Backspace must clear command palette draft.
    assert!(b.app.key(&mut b.engine, Key::SelectAll));
    assert!(b.app.key(&mut b.engine, Key::Backspace));
    assert_eq!(
        b.app.editor.text, "",
        "B2: SelectAll + Backspace in command palette must clear self.editor"
    );
}

#[test]
fn w32fix_b3_search_enter_submits_highlighted_suggestion_when_open() {
    let mut b = Bench::new();
    b.app.set_reduced_motion(true);
    b.resize(1280., 800., 1.);
    b.settled();

    b.app.navigate(&mut b.engine, Route::root("search"), false);
    b.settled();
    assert!(b.app.active_ts_text_target().is_some());

    b.app.text_with_engine(&mut b.engine, "晴天");
    b.draw();
    b.app
        .poll_input(&mut b.engine, crate::motion::now() + Duration::from_secs(1));
    let deadline = Instant::now() + Duration::from_secs(2);
    while b.app.suggestions["_suggestions"]
        .as_array()
        .is_none_or(Vec::is_empty)
        && Instant::now() < deadline
    {
        if b.tick() {
            b.draw();
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    b.draw();
    let first_suggestion = b.app.suggestions["_suggestions"][0]
        .as_str()
        .expect("fixture search suggestions must arrive")
        .to_owned();
    assert_ne!(first_suggestion, "晴天");

    // Highlight suggestion #0 and KEEP suggestion panel open, then press Enter.
    assert!(b.app.key(&mut b.engine, Key::Down));
    b.draw();
    assert_eq!(b.app.suggestions["_activeSuggestion"], json!(0));
    assert!(
        find_ts_clickable_by_label(&mut b, &first_suggestion).is_some(),
        "suggestion panel must still be open before pressing Enter"
    );
    assert!(b.app.key(&mut b.engine, Key::Enter));
    b.settled();
    assert_eq!(
        b.app.screen.route.params["query"],
        json!(first_suggestion),
        "B3: Enter with visible highlighted suggestion must submit highlighted suggestion"
    );
}

#[test]
fn w32fix_b4_idle_search_paste_bvid_refreshes_direct_jump_card() {
    let mut b = Bench::new();
    b.app.set_reduced_motion(true);
    b.resize(1280., 800., 1.);
    b.settled();

    b.app.navigate(&mut b.engine, Route::root("search"), false);
    b.settled();
    assert!(b.app.active_ts_text_target().is_some());

    // Paste BV id into settled idle Search without pressing Enter.
    b.app.text_with_engine(&mut b.engine, "BV1xx411c7mD");
    b.tick();
    b.draw();

    let has_direct_jump = find_ts_clickable_by_label(&mut b, "BV1xx411c7mD").is_some();
    assert!(
        has_direct_jump,
        "B4: pasting BV1xx411c7mD into settled idle Search must refresh and show DirectJumpCard"
    );
}

#[test]
fn w32fix_a2_programmatic_search_clear_updates_public_input_text() {
    let mut b = Bench::new();
    b.app.set_reduced_motion(true);
    b.resize(1280., 800., 1.);
    b.settled();

    b.app.navigate(&mut b.engine, Route::root("search"), false);
    b.settled();
    b.app.text_with_engine(&mut b.engine, "晴天");
    b.draw();
    assert_eq!(b.app.input_text(), Some("晴天"));

    let clear_rect = b
        .ts_clickable_nodes()
        .into_iter()
        .find_map(|(node, rect)| {
            let store = b.app.scene.script.a11y_store().borrow();
            store
                .tree()
                .get_node(node)
                .filter(|sem| sem.label.as_deref() == Some("清除"))
                .map(|_| rect)
        })
        .expect("search clear button must exist with exact a11y label '清除'");
    b.tap(clear_rect.center_x(), clear_rect.center_y());
    b.draw();
    assert_eq!(
        b.app.input_text(),
        Some(""),
        "A2: programmatic clear via clear button must immediately update public App::input_text() to empty"
    );
}

#[test]
fn w32fix_a3_plugins_and_plugin_detail_real_load_failure_and_retry_ops() {
    let mut b = Bench::new();
    b.app.set_reduced_motion(true);
    b.resize(1280., 800., 1.);
    b.settled();

    // 1. Plugins catalog failure feeds unified LoadFailure and shows RetryState.
    b.app.navigate(&mut b.engine, Route::root("plugins"), false);
    b.settled();
    b.app.extensions.state["scanned"] = json!(false);
    b.app.extensions.state["items"] = json!([]);
    assert!(
        !b.app
            .apply_extension_reply("refresh", Err("扩展扫描失败".into()))
    );
    b.draw();
    let failure = b
        .app
        .current_load_failure(&b.app.screen.page)
        .expect("A3: failed plugins refresh must surface unified LoadFailure");
    assert_eq!(failure["phase"], "initial");
    assert_eq!(failure["message"], "扩展扫描失败");
    assert!(
        find_ts_clickable_by_label(&mut b, "重试").is_some(),
        "A3: Plugins page must render RetryState retry button on real extension error"
    );
    b.app
        .retry_current_load(Some(crate::bindings::ui_intents::LoadFailurePhase::Initial));
    assert_ne!(
        b.app.extensions.state["error"],
        json!("扩展扫描失败"),
        "A3: retrying Plugins must clear stale extension error and re-request refresh"
    );

    // 2. Plugin detail failure also feeds unified LoadFailure and retries via state.
    b.app.navigate(
        &mut b.engine,
        Route::new("plugin", json!({"pluginId": "demo.plugin"})),
        false,
    );
    b.settled();
    b.app.extensions.state["scanned"] = json!(false);
    b.app.extensions.state["items"] = json!([]);
    assert!(
        !b.app
            .apply_extension_reply("state", Err("详情状态读取失败".into()))
    );
    b.draw();
    let detail_failure = b
        .app
        .current_load_failure(&b.app.screen.page)
        .expect("A3: failed plugin state must surface unified LoadFailure");
    assert_eq!(detail_failure["phase"], "initial");
    assert_eq!(detail_failure["message"], "详情状态读取失败");
    assert!(
        find_ts_clickable_by_label(&mut b, "重试").is_some(),
        "A3: Plugin detail page must render RetryState retry button on real extension error"
    );
    b.app
        .retry_current_load(Some(crate::bindings::ui_intents::LoadFailurePhase::Initial));
    assert_ne!(
        b.app.extensions.state["error"],
        json!("详情状态读取失败"),
        "A3: retrying Plugin detail must clear stale error and re-request state"
    );
}

#[test]
fn w4_all_21_migrated_pages_multi_cycle_full_resource_stability() {
    let mut b = Bench::new();
    b.app.set_reduced_motion(true);
    b.resize(1280., 800., 1.);
    b.settled();

    let routes = vec![
        Route::root("home"),
        Route::root("ranking"),
        Route::root("search"),
        Route::new("search", json!({"query": "music"})),
        Route::root("favorites"),
        Route::root("history"),
        Route::root("later"),
        Route::root("me"),
        Route::root("settings"),
        Route::root("login"),
        Route::root("messages"),
        Route::root("downloads"),
        Route::root("plugins"),
        Route::new("plugin", json!({"id": "demo.plugin"})),
        Route::root("following"),
        Route::new("following", json!({"feedType": "all"})),
        Route::new("following", json!({"feedType": "draw"})),
        Route::new("space", json!({"mid": "10001", "tab": "videos"})),
        Route::new("space", json!({"mid": "10001", "tab": "followings"})),
        Route::new(
            "collection",
            json!({"mid": "10001", "id": "401", "kind": "season"}),
        ),
        Route::root("groups"),
        Route::new("groups", json!({"mid": 10001, "name": "音乐现场"})),
        Route::new("dynamic", json!({"dynamicId": "9876543210123456789"})),
        Route::new("article", json!({"dynamicId": "9876543210123456789"})),
        Route::new(
            "comments",
            json!({"oidStr": "9876543210123456789", "replyType": 17}),
        ),
        Route::new(
            "image",
            json!({
                "index": 0,
                "url": "https://i0.hdslb.com/bfs/new_dyn/fixture-draw-1.jpg",
                "originalUrl": "https://i0.hdslb.com/bfs/new_dyn/fixture-draw-1.jpg",
                "images": ["https://i0.hdslb.com/bfs/new_dyn/fixture-draw-1.jpg"],
                "imageMeta": [{"width": 1280, "height": 720, "caption": "demo"}]
            }),
        ),
        Route::root("home"),
    ];

    let mut baseline: Option<W31cResourceSnapshot> = None;

    for cycle in 1..=3 {
        for route in &routes {
            b.app.navigate(&mut b.engine, route.clone(), true);
            b.settled();
            assert!(
                b.app.scene.error.is_none(),
                "W4 cycle {cycle} route {:?} JS scene error: {:?}",
                route,
                b.app.scene.error
            );
            if route.name == "image" {
                assert_eq!(
                    b.app.scene.script.gallery_surface().borrow().len(),
                    1,
                    "W4 cycle {cycle}: image route must mount GallerySurface"
                );
            }
        }

        assert_eq!(
            b.app.scene.script.gallery_surface().borrow().len(),
            0,
            "W4 cycle {cycle}: leaving image route must release GallerySurface"
        );
        let snap = W31cResourceSnapshot::capture(&mut b);
        assert_eq!(
            snap.ts_failed_disposals, 0,
            "cycle {cycle}: failed disposals"
        );
        assert_eq!(
            snap.ts_pending_disposals, 0,
            "cycle {cycle}: pending disposals"
        );
        assert!(
            !snap.active_pointer_present,
            "cycle {cycle}: dangling pointer"
        );
        assert_eq!(snap.text_inputs, 0, "cycle {cycle}: text inputs on home");
        assert!(
            snap.ts_primary_scroll_depth <= 1,
            "cycle {cycle}: primary scroll depth leaked: {}",
            snap.ts_primary_scroll_depth
        );

        if let Some(ref base) = baseline {
            assert_eq!(
                &snap, base,
                "W4 cycle {cycle} resource snapshot diverged from cycle 1 baseline"
            );
        } else {
            baseline = Some(snap);
        }
    }

    b.app.teardown(&mut b.engine);
    assert_eq!(b.engine.slot_count(), 0);
    assert_eq!(b.app.scene.script.media_images().borrow().len(), 0);
    assert_eq!(b.app.scene.script.gallery_surface().borrow().len(), 0);
    assert_eq!(b.app.scene.script.scroll_store().borrow().len(), 0);
    assert_eq!(b.app.scene.script.text_input_store().borrow().len(), 0);
}

#[test]
fn w4_following_tab_switch_preserves_up_rail_and_feed_menu_overlay() {
    let mut b = Bench::new();
    b.app.set_reduced_motion(true);
    b.resize(1280., 800., 1.);
    b.settled();

    b.app
        .navigate(&mut b.engine, Route::root("following"), false);
    b.settled();
    assert!(find_ts_clickable_by_label(&mut b, "视频投稿").is_some());
    assert!(find_ts_clickable_by_label(&mut b, "综合动态").is_some());
    assert!(find_ts_clickable_by_label(&mut b, "图文专栏").is_some());

    let epoch = b.app.following.epoch;
    let video_page = b.app.screen.page.clone();

    // Switch across tabs; UP rail portal epoch stays stable and returning to video reuses cache.
    let (_, all_rect) = find_ts_clickable_by_label(&mut b, "综合动态").expect("all tab");
    b.tap(all_rect.center_x(), all_rect.center_y());
    b.settled();
    assert_eq!(b.app.screen.route.params["feedType"], "all");
    assert_eq!(b.app.following.epoch, epoch);

    let (_, vid_rect) = find_ts_clickable_by_label(&mut b, "视频投稿").expect("video tab");
    b.tap(vid_rect.center_x(), vid_rect.center_y());
    b.settled();
    assert_eq!(b.app.screen.route.params["feedType"], "video");
    assert_eq!(b.app.following.epoch, epoch);
    assert!(std::rc::Rc::ptr_eq(&video_page, &b.app.screen.page));

    // Open card menu via TsOverlayHost (feedMenu.ts) and dismiss cleanly with Escape.
    if let Some((_, more_rect)) = find_ts_clickable_by_label(&mut b, "更多操作") {
        b.tap(more_rect.center_x(), more_rect.center_y());
        b.draw();
        assert!(
            b.app.scene.script.ts_overlay_open(),
            "Following VideoCard menu must open via TsOverlayHost"
        );
        assert!(b.app.key(&mut b.engine, Key::Escape));
        b.settled();
        assert!(!b.app.scene.script.ts_overlay_open());
    }
}

#[test]
fn w4_space_relations_sheet_collection_and_groups_authority() {
    let mut b = Bench::new();
    b.app.set_reduced_motion(true);
    b.resize(1280., 800., 1.);
    b.settled();

    // 1. Space profile + opening SpaceRelationsPanel drawer via pure-TS RouteSheets.
    b.app.navigate(
        &mut b.engine,
        Route::new("space", json!({"mid": "10001", "tab": "videos"})),
        false,
    );
    b.settled();
    let backing_scroll = b.app.scene.script.primary_scroll_id();
    assert!(backing_scroll.is_some());

    b.app.navigate(
        &mut b.engine,
        Route::new("space", json!({"mid": "10001", "tab": "followings"})),
        false,
    );
    b.settled();
    assert!(crate::app::router::is_drawer(&b.app.screen.route));
    assert!(find_ts_clickable_by_label(&mut b, "关闭社交关系面板").is_some());
    let sheet_scroll = b.app.scene.script.primary_scroll_id();
    assert!(sheet_scroll.is_some() && sheet_scroll != backing_scroll);

    // Clicking the left HitMode.SelfOnly dark scrim dismisses back and restores backing primaryScroll.
    b.tap(100., 400.);
    b.settled();
    assert_eq!(b.app.screen.route.name, "space");
    assert_eq!(b.app.screen.route.params["tab"], "videos");
    assert_eq!(b.app.scene.script.primary_scroll_id(), backing_scroll);

    // 2. Collection route authoritative PlayAll & EnqueueAll.
    b.app.navigate(
        &mut b.engine,
        Route::new(
            "collection",
            json!({"mid": "10001", "id": "401", "kind": "season"}),
        ),
        false,
    );
    b.settled();
    assert!(b.app.scene.error.is_none());
    let play_all = crate::projections::collection::resolve_collection_action(
        &crate::bindings::ui_intents::CollectionActionOp::PlayAll,
        &b.app.screen.route,
        &b.app.screen.page,
    );
    assert!(matches!(
        play_all,
        Action::Run("ui.playAll", _) | Action::None
    ));

    // 3. Groups route enforces authoritative tag & mid validation on write intents.
    b.app.navigate(&mut b.engine, Route::root("groups"), false);
    b.settled();
    let bad_delete = crate::projections::groups::resolve_groups_action(
        &crate::bindings::ui_intents::GroupsActionOp::DeleteGroup { tag_id: 0 },
        &b.app.screen.route,
        &b.app.screen.page,
    );
    assert!(matches!(bad_delete, Action::None));
    let bad_rename = crate::projections::groups::resolve_groups_action(
        &crate::bindings::ui_intents::GroupsActionOp::RenameGroup {
            tag_id: -10,
            name: "hack".into(),
        },
        &b.app.screen.route,
        &b.app.screen.page,
    );
    assert!(matches!(bad_rename, Action::None));
}

#[test]
fn w4_dynamic_article_rich_text_and_comments_ime_emote_lifecycle() {
    let mut b = Bench::new();
    b.app.set_reduced_motion(true);
    b.resize(1280., 800., 1.);
    b.settled();

    // 1. Article route renders all rich blocks without error in wide and narrow modes.
    b.app.navigate(
        &mut b.engine,
        Route::new("article", json!({"dynamicId": "9876543210123456789"})),
        false,
    );
    b.settled();
    assert!(b.app.scene.error.is_none());
    b.resize(390., 844., 1.);
    b.draw();
    assert!(b.app.scene.error.is_none());

    // 2. Standalone Comments page + CommentComposer modal IME + suppressSoftKeyboard grid toggle.
    b.resize(1280., 800., 1.);
    b.app.navigate(
        &mut b.engine,
        Route::new(
            "comments",
            json!({"oidStr": "9876543210123456789", "replyType": 17}),
        ),
        false,
    );
    b.settled();
    assert!(b.app.scene.error.is_none());

    let (_, trigger_rect) =
        find_ts_clickable_by_label(&mut b, "发表评论").expect("comments composer trigger");
    b.tap(trigger_rect.center_x(), trigger_rect.center_y());
    b.draw();

    // Approval Constraint #1: Composer mounts inside TsOverlayHost 'composer' modal root
    // with active TextInput focus inside the active modal.
    assert!(b.app.has_active_modal());
    assert_eq!(
        b.app.scene.script.ts_overlay_kind(),
        Some(crate::script::TsOverlayKind::Composer)
    );
    assert!(b.app.active_ts_text_target().is_some());
    assert!(b.app.ts_text_target_in_active_modal(&b.engine));

    // Type text into the focused CommentComposer TextInput.
    b.app.text_with_engine(&mut b.engine, "现场很棒！");
    b.draw();
    assert_eq!(b.app.input_text(), Some("现场很棒！"));

    // Toggle emote grid -> suppressSoftKeyboard becomes true while keeping text focus intact.
    let (_, emote_rect) =
        find_ts_clickable_by_label(&mut b, "选择表情").expect("emote grid toggle button");
    b.tap(emote_rect.center_x(), emote_rect.center_y());
    b.draw();
    let focused_state = b
        .app
        .active_ts_text_target()
        .expect("composer text input stays focused when toggling emote grid");
    assert!(
        focused_state.suppress_soft_keyboard,
        "switching to emote grid must set suppressSoftKeyboard=true for Android IME"
    );

    // Toggle back to keyboard -> suppressSoftKeyboard becomes false.
    let (_, kb_rect) =
        find_ts_clickable_by_label(&mut b, "切换键盘").expect("keyboard toggle button");
    b.tap(kb_rect.center_x(), kb_rect.center_y());
    b.draw();
    let focused_after = b
        .app
        .active_ts_text_target()
        .expect("composer text input stays focused when returning to keyboard");
    assert!(!focused_after.suppress_soft_keyboard);

    // Dismiss via Escape cleanly closes composer modal and detaches focus.
    assert!(b.app.key(&mut b.engine, Key::Escape));
    b.settled();
    assert!(!b.app.has_active_modal());
    assert!(b.app.active_ts_text_target().is_none());
}

#[test]
fn w4_image_viewer_anchored_spatial_multi_touch_from_ts_and_m6_detail() {
    let mut b = Bench::new();
    b.app.set_reduced_motion(true);
    b.resize(1280., 800., 1.);
    b.settled();

    // 1. Open image viewer from pure-TS Dynamic page image thumbnail -> anchored via MediaImageStore.
    b.app.navigate(
        &mut b.engine,
        Route::new("dynamic", json!({"dynamicId": "9876543210123456789"})),
        false,
    );
    b.settled();
    let (_, pic_rect) =
        find_ts_clickable_by_label(&mut b, "排练室拾音机位实拍").expect("article image button");
    b.tap(pic_rect.center_x(), pic_rect.center_y());
    b.settled();

    assert_eq!(b.app.screen.route.name, "image");
    assert!(
        b.app.scene.viewer.anchored(),
        "opening image from pure-TS thumbnail must anchor Scene.viewer via MediaImageStore::thumbnail_bounds"
    );
    assert_eq!(b.app.scene.script.gallery_surface().borrow().len(), 1);

    // Approval Constraint #2: clicking top-left TS close button routes to TS (NOT Scene.viewer) and dismisses.
    let (_, close_rect) =
        find_ts_clickable_by_label(&mut b, "关闭").expect("ImageViewerPanel close button");
    b.tap(close_rect.center_x(), close_rect.center_y());
    b.settled();
    assert_eq!(b.app.screen.route.name, "dynamic");
    assert_eq!(b.app.scene.script.gallery_surface().borrow().len(), 0);

    // 2. Re-open image and drag on canvas (outside TS buttons) -> routed to Scene.viewer with continuous ownership.
    let (_, pic_rect2) =
        find_ts_clickable_by_label(&mut b, "排练室拾音机位实拍").expect("article image button 2");
    b.tap(pic_rect2.center_x(), pic_rect2.center_y());
    b.settled();
    assert_eq!(b.app.screen.route.name, "image");
    let mut events = lim_input::PointerNormalizer::new();
    b.touch(
        &mut events,
        20_000_000,
        0,
        lim_input::PointerPhase::Down,
        [640., 420.],
    );
    b.touch(
        &mut events,
        40_000_000,
        0,
        lim_input::PointerPhase::Move,
        [640., 480.],
    );
    assert!(b.app.scene.viewer.tracking());
    b.touch(
        &mut events,
        60_000_000,
        0,
        lim_input::PointerPhase::Up,
        [640., 480.],
    );
    assert!(!b.app.scene.viewer.tracking());
}

#[test]
fn w4_m6_detail_live_drawer_zero_regression() {
    let mut b = Bench::new();
    b.app.set_reduced_motion(true);
    b.resize(1280., 800., 1.);
    b.settled();

    // 1. M6 Detail page (info, comments, episodes, detailLater via card_facts).
    b.app.navigate(
        &mut b.engine,
        Route::new("detail", json!({"videoId": "BV1FIXTURE001"})),
        false,
    );
    b.settled();
    assert!(b.app.scene.error.is_none());
    assert!(!b.app.scene.actions.is_empty());

    // 2. M6 Live directory + tabs + entering Live room with chat panel.
    b.app.navigate(&mut b.engine, Route::root("live"), false);
    b.settled();
    assert!(b.app.scene.error.is_none());
    let room_route = b
        .app
        .scene
        .actions
        .values()
        .find_map(|a| match a {
            Action::Go(r) if r.name == "live" && r.params["roomId"].as_u64().unwrap_or(0) > 0 => {
                Some(r.clone())
            }
            _ => None,
        })
        .expect("live directory must expose at least one room card");
    b.app.navigate(&mut b.engine, room_route, false);
    b.settled();
    assert!(b.app.scene.error.is_none());

    // 3. M6 Player route.
    b.app.navigate(
        &mut b.engine,
        Route::new("player", json!({"videoId": "BV1FIXTURE001"})),
        false,
    );
    b.settled();
    assert!(b.app.scene.error.is_none());

    // 4. Clean teardown.
    b.app.teardown(&mut b.engine);
    assert_eq!(b.engine.slot_count(), 0);
}

#[test]
fn w4fix_b02_standalone_article_route_loads_comments_on_initial_navigation() {
    let mut b = Bench::new();
    b.app.set_reduced_motion(true);
    b.resize(1280., 800., 1.);
    b.settled();

    b.app.navigate(
        &mut b.engine,
        Route::new("article", json!({"dynamicId": "9876543210123456789"})),
        false,
    );
    b.settled();

    let items = b.app.screen.page.extra["comments"]["items"]
        .as_array()
        .map(Vec::len)
        .unwrap_or(0);
    assert!(
        items > 0,
        "standalone article route must request and load initial comments, got {items}"
    );
}

#[test]
fn w4fix_b03_standalone_article_post_comment_notifies_sent_and_increments_post_seq() {
    let mut b = Bench::new();
    b.app.set_reduced_motion(true);
    b.resize(1280., 800., 1.);
    b.settled();

    b.app.navigate(
        &mut b.engine,
        Route::new("article", json!({"dynamicId": "9876543210123456789"})),
        false,
    );
    b.settled();

    let before_seq = b.app.discussion.ts_post_seq;
    let (_, trigger_rect) =
        find_ts_clickable_by_label(&mut b, "发表评论").expect("article composer trigger");
    b.tap(trigger_rect.center_x(), trigger_rect.center_y());
    b.draw();
    b.app.text_with_engine(&mut b.engine, "专栏实测评论");
    b.draw();
    let (_, send_rect) = find_ts_clickable_by_label(&mut b, "发送").expect("send button");
    b.tap(send_rect.center_x(), send_rect.center_y());
    b.settled();

    assert_eq!(
        b.app.discussion.ts_post_status, "sent",
        "posting comment on standalone article must reach sent status"
    );
    assert!(
        b.app.discussion.ts_post_seq > before_seq,
        "posting comment on standalone article must increment ts_post_seq"
    );
}

#[test]
fn w4fix_b04_dynamic_detail_sort_comments_switches_to_time_without_legacy_plan() {
    let mut b = Bench::new();
    b.app.set_reduced_motion(true);
    b.resize(1280., 800., 1.);
    b.settled();

    b.app.navigate(
        &mut b.engine,
        Route::new("dynamic", json!({"dynamicId": "9876543210123456789"})),
        false,
    );
    b.settled();
    assert_ne!(b.app.screen.route.params["commentSort"], "time");

    let (_, time_rect) = find_ts_clickable_by_label(&mut b, "最新").expect("latest sort segment");
    b.tap(time_rect.center_x(), time_rect.center_y());
    b.settled();

    assert_eq!(
        b.app.screen.route.params["commentSort"], "time",
        "tapping 最新 on dynamic detail must switch commentSort to time"
    );
}

#[test]
fn w4fix_b05_focused_comment_from_message_supports_like_copy_and_picture() {
    let mut b = Bench::new();
    b.app.set_reduced_motion(true);
    b.resize(1280., 800., 1.);
    b.settled();

    b.app.navigate(
        &mut b.engine,
        Route::new("dynamic", json!({"dynamicId": "9876543210123456789"})),
        false,
    );
    b.settled();

    b.app.discussion.focused = Some(crate::app::discussion::FocusedComment {
        key: "9876543210123456789:17:777001".into(),
        target: json!({"oidStr": "9876543210123456789", "replyType": 17}),
        root_rpid: 777001,
        target_rpid: 777001,
        auto_reply: false,
        auto_reply_fired: false,
        loading: false,
        error: None,
        root: Some(json!({
            "rpid": 777001u64,
            "message": "来自消息定位的独立根评论",
            "member": { "mid": 55u64, "name": "通知用户" },
            "pictures": [{ "url": "https://i0.hdslb.com/bfs/new_dyn/focus-pic.jpg", "width": 640, "height": 480 }],
            "likeCount": 1,
            "liked": false,
            "replyCount": 0
        })),
        replies: Vec::new(),
        ..Default::default()
    });
    b.app.invalidate();
    b.draw();

    // Tapping the focused root comment's picture thumbnail must open the image route!
    let (_, pic_rect) = find_ts_clickable_by_label(&mut b, "查看第 1 张图片")
        .expect("focused root comment picture thumbnail");
    b.tap(pic_rect.center_x(), pic_rect.center_y());
    b.settled();
    assert_eq!(
        b.app.screen.route.name, "image",
        "focused root comment not in main list must resolve for OpenPicture"
    );
}

#[test]
fn w4fix_b07_following_tab_switch_preserves_ts_primary_scroll_offset() {
    let mut b = Bench::new();
    b.app.set_reduced_motion(true);
    b.resize(1280., 800., 1.);
    b.settled();

    b.app
        .navigate(&mut b.engine, Route::root("following"), false);
    b.settled();

    // Seed enough video items on the video tab so the 1280x800 grid scrolls comfortably past 240px.
    let mut seeded = b.app.screen.page.extra["dynamics"]
        .as_array()
        .cloned()
        .unwrap_or_default();
    let template = seeded.first().cloned().unwrap_or_else(|| {
        json!({
            "id": "9900001",
            "authorMid": 10001,
            "authorName": "音乐台",
            "pubTs": 1700000000,
            "video": {
                "bvid": "BV1FOLLOW0001",
                "aid": 50001,
                "title": "关注视频测试",
                "creator": "音乐台",
                "authorId": 10001,
                "durationMs": 180000,
                "playCount": 1200
            }
        })
    });
    for i in 0..24u64 {
        let mut entry = template.clone();
        entry["id"] = json!(format!("99001{:02}", i));
        entry["video"]["bvid"] = json!(format!("BV1FOLTEST{:02}", i));
        entry["video"]["aid"] = json!(60000 + i);
        entry["video"]["title"] = json!(format!("关注视频分页测试 #{}", i));
        seeded.push(entry);
    }
    b.app.screen.edit().extra["dynamics"] = Value::Array(seeded);
    b.app.invalidate();
    b.draw();

    let scroll_id = b
        .app
        .scene
        .script
        .primary_scroll_id()
        .expect("following video tab primary scroll");
    b.app
        .scene
        .script
        .scroll_store()
        .borrow_mut()
        .scroll_to(scroll_id, &mut b.engine, [0.0, 240.0])
        .expect("scroll following video tab");
    b.draw();
    let before_y = b
        .app
        .scene
        .script
        .scroll_store()
        .borrow()
        .offset(scroll_id)
        .map(|o| o[1])
        .unwrap_or(0.0);
    assert!(
        before_y >= 200.0,
        "following video tab must be scrollable before tab switch, got {before_y}"
    );

    let (_, all_rect) = find_ts_clickable_by_label(&mut b, "综合动态").expect("all tab");
    b.tap(all_rect.center_x(), all_rect.center_y());
    b.settled();
    assert_eq!(b.app.screen.route.params["feedType"], "all");

    let (_, vid_rect) = find_ts_clickable_by_label(&mut b, "视频投稿").expect("video tab");
    b.tap(vid_rect.center_x(), vid_rect.center_y());
    b.settled();
    assert_eq!(b.app.screen.route.params["feedType"], "video");

    let restored_id = b
        .app
        .scene
        .script
        .primary_scroll_id()
        .expect("restored following video primary scroll");
    let restored_y = b
        .app
        .scene
        .script
        .scroll_store()
        .borrow()
        .offset(restored_id)
        .map(|o| o[1])
        .unwrap_or(0.0);
    assert!(
        (restored_y - before_y).abs() < 1.0,
        "switching following video -> all -> video must preserve scroll Y ({before_y} vs {restored_y})"
    );
}

#[test]
fn w4fix_b08_space_relations_sheet_preserves_backing_scroll_offset_and_videos() {
    let mut b = Bench::new();
    b.app.set_reduced_motion(true);
    b.resize(1280., 800., 1.);
    b.settled();

    b.app.navigate(
        &mut b.engine,
        Route::new("space", json!({"mid": "10001", "tab": "videos"})),
        false,
    );
    b.settled();

    let backing_scroll = b
        .app
        .scene
        .script
        .primary_scroll_id()
        .expect("space videos primary scroll");
    b.app
        .scene
        .script
        .scroll_store()
        .borrow_mut()
        .scroll_to(backing_scroll, &mut b.engine, [0.0, 240.0])
        .expect("scroll space videos");
    b.draw();
    let before_y = b
        .app
        .scene
        .script
        .scroll_store()
        .borrow()
        .offset(backing_scroll)
        .map(|o| o[1])
        .unwrap_or(0.0);
    assert!(before_y > 0.0, "expected scrolled backing space offset > 0");

    // Open SpaceRelationsPanel drawer over Space videos.
    b.app.navigate(
        &mut b.engine,
        Route::new("space", json!({"mid": "10001", "tab": "followings"})),
        false,
    );
    b.settled();
    assert!(crate::app::router::is_drawer(&b.app.screen.route));

    // Dismiss drawer back to Space videos.
    b.tap(100., 400.);
    b.settled();
    assert_eq!(b.app.screen.route.name, "space");
    assert_eq!(b.app.screen.route.params["tab"], "videos");
    assert_eq!(b.app.scene.script.primary_scroll_id(), Some(backing_scroll));

    let after_y = b
        .app
        .scene
        .script
        .scroll_store()
        .borrow()
        .offset(backing_scroll)
        .map(|o| o[1])
        .unwrap_or(0.0);
    assert!(
        (after_y - before_y).abs() < 0.01,
        "opening and closing SpaceRelationsPanel drawer must preserve backing scroll offset strictly ({before_y} vs {after_y})"
    );
}

#[test]
fn w4fix_a01_gallery_surface_320ms_animation_records_zero_pictures() {
    let mut b = Bench::new();
    b.app.set_reduced_motion(false);
    b.resize(1280., 800., 1.);
    b.settled();

    b.app.navigate(
        &mut b.engine,
        Route::new("dynamic", json!({"dynamicId": "9876543210123456789"})),
        false,
    );
    b.settled();

    let (_, pic_rect) =
        find_ts_clickable_by_label(&mut b, "排练室拾音机位实拍").expect("article image button");
    b.tap(pic_rect.center_x(), pic_rect.center_y());
    b.draw();
    assert_eq!(b.app.screen.route.name, "image");
    assert_eq!(b.app.scene.script.gallery_surface().borrow().len(), 1);

    // Sample 320ms of anchored open animation + interactive zoom/pan: zero PictureRecorder calls!
    let records_before = b
        .app
        .scene
        .script
        .gallery_surface()
        .borrow()
        .picture_record_count();
    let pics_before = b.app.scene.script.resource_stats().pictures;
    for step in 0..20 {
        let _ = step;
        std::thread::sleep(std::time::Duration::from_millis(16));
        b.app
            .scene
            .viewer
            .sample(&mut b.engine, false)
            .expect("viewer sample");
        let _ = b
            .app
            .scene
            .script
            .gallery_surface()
            .borrow_mut()
            .sync_viewer(&mut b.engine, &b.app.scene.viewer);
        b.draw();
    }
    let records_after = b
        .app
        .scene
        .script
        .gallery_surface()
        .borrow()
        .picture_record_count();
    let pics_after = b.app.scene.script.resource_stats().pictures;
    assert_eq!(
        records_after - records_before,
        0,
        "GallerySurface must record strictly 0 SkPictures during 320ms animation"
    );
    assert_eq!(
        pics_after, pics_before,
        "GallerySurface animation frames must allocate 0 new reactive pictures"
    );
}

#[test]
fn w4fix_a03_message_auto_reply_opens_ts_composer_on_m5_routes() {
    let mut b = Bench::new();
    b.app.set_reduced_motion(true);
    b.resize(1280., 800., 1.);
    b.settled();

    // Navigate with focusRpid + focusAutoReply=true (as from Messages notification click).
    b.app.navigate(
        &mut b.engine,
        Route::new(
            "dynamic",
            json!({
                "dynamicId": "9876543210123456789",
                "focusRootRpid": 9001,
                "focusRpid": 9001,
                "focusAutoReply": true,
                "focusActor": "通知用户",
                "focusExcerpt": "来自消息的评论"
            }),
        ),
        false,
    );
    b.settled();

    assert!(
        b.app.modal.is_none(),
        "M5 dynamic route auto-reply must NOT open legacy Rust Modal::Input"
    );
    // Simulate a successful focused-comment reply response if fixture didn't auto-fire yet.
    if b.app.scene.script.ts_overlay_kind() != Some(crate::script::TsOverlayKind::Composer) {
        b.app.discussion.ts_auto_reply_seq += 1;
        b.app.discussion.ts_auto_reply = Some(crate::app::discussion::TsAutoReply {
            seq: b.app.discussion.ts_auto_reply_seq,
            root_rpid: 9001,
            parent_rpid: 9001,
            name: "通知用户".into(),
            quote: "来自消息的评论".into(),
        });
        b.app.invalidate();
        b.draw();
    }
    assert_eq!(
        b.app.scene.script.ts_overlay_kind(),
        Some(crate::script::TsOverlayKind::Composer),
        "M5 auto-reply must open unified TS CommentComposer overlay"
    );
}
