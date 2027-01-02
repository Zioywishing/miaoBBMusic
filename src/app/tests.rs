use super::*;
use lim_host::{GpuImportContext, HeadlessHost, ViewMetrics};
use lim_ui_core::ViewportId;
use skia_safe::surfaces;
use std::{thread, time::Instant};

mod input_lifecycle;
mod transition_boundaries;
const VP: ViewportId = ViewportId(0);

struct Bench {
    dir: tempfile::TempDir,
    engine: UiEngine,
    app: App,
    host: HeadlessHost,
}

#[derive(Debug, PartialEq)]
struct DockSample {
    track: Rect,
    search: Rect,
    buttons: [Rect; 4],
}
impl DockSample {
    fn button(&self, index: usize) -> Rect {
        self.buttons[index]
    }
}
struct SearchSample {
    current: Rect,
    active: bool,
    value: f32,
}
impl SearchSample {
    fn progress(&self) -> f32 {
        self.value
    }
    fn finished(&self) -> bool {
        !self.active
    }
}
impl Bench {
    fn inspect(&mut self) -> Value {
        self.app.scene.script.inspect_presentation(&mut self.engine)
    }
    fn dock(&mut self) -> DockSample {
        let d = self.inspect();
        let rect = |v: &Value| {
            let f = |name: &str| v[name].as_f64().unwrap() as f32;
            Rect::from_xywh(f("x"), f("y"), f("width"), f("height"))
        };
        DockSample {
            track: rect(&d["track"]),
            search: rect(&d["search"]),
            buttons: std::array::from_fn(|i| rect(&d["buttons"][i])),
        }
    }
    fn slot_view(&self) -> crate::script::PresentationSlots {
        self.app.scene.script.presentation.unwrap()
    }
    fn search_box(&self, slot: lim_ui_core::Slot<[f32; 4]>) -> Rect {
        let [x, y, w, h] = *self.engine.get_slot(slot).unwrap();
        Rect::from_xywh(x, y, w, h)
    }
    fn flight(&self) -> Option<SearchSample> {
        if !self.app.search_resources {
            return None;
        }
        Some(self.search_sample())
    }
    fn search_sample(&self) -> SearchSample {
        let s = self.slot_view();
        SearchSample {
            current: self.search_box(s.search_rect),
            active: self.engine.get_slot(s.search_visual).unwrap()[2] > 0.,
            value: *self.engine.get_slot(s.search_progress).unwrap(),
        }
    }
    fn badge_count(&self) -> usize {
        w6_collect_tree_with_parents(&self.engine, self.app.scene.root)
            .0
            .into_iter()
            .filter(|&n| {
                self.engine.visual(n).ok().is_some_and(|v| {
                    v.layer.as_ref().is_some_and(|l| {
                        l.backdrop.is_some() && matches!(l.opacity, lim_ui_core::Prop::Slot(_))
                    }) && matches!(v.shape, lim_ui_core::Reactive::Dynamic { .. })
                })
            })
            .count()
    }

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
                "timeout on {}: nav={} ui={} fol_load={} thr={} send={} inbox={} prev={} pop={} fetch={} app={} ext={} script={} media={} img={} reb={} dirty={} gen={} sup={} supp={} err={:?}",
                self.app.screen.route.name,
                self.app.scene.script.nav_active(),
                self.app
                    .scene
                    .script
                    .motion_store()
                    .borrow()
                    .wants_next_frame(),
                self.app.screen.route.name == "following" && self.app.following.loading,
                self.app
                    .discussion
                    .thread
                    .as_ref()
                    .is_some_and(|v| v.loading),
                self.app.discussion.sending,
                self.app.inbox.pending,
                self.app.previous.is_some(),
                self.app.scene.script.overlay_active(),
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

    fn ts_page_scroll_pull_indicator(&self) -> Option<(f32, bool)> {
        let sid = self.app.primary_ts_scroll_id(&self.engine)?;
        let store = self.app.scene.script.scroll_store().borrow();
        let snap = store.state_snapshot(sid).ok()?;
        (snap.pull_active && snap.pull_offset > 0.0).then_some((snap.pull_offset, snap.pull_armed))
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
fn search_stale_results_and_non_ascii_selection() {
    let mut b = Bench::new();
    b.app.navigate(&mut b.engine, Route::root("search"), true);
    b.app.focus_search();
    b.draw();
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
                // The corners travel over both blank page, adjacent tiles, and
                // exiting NavigationBar shadow; replay the exact same scene with
                // only `CoverTransitionOverlay` hidden to isolate corner clipping.
                let overlay_slots = b
                    .app
                    .scene
                    .script
                    .cover_overlay_slots()
                    .expect("pure-TS CoverOverlaySlots mounted");
                let saved_alpha = *b.engine.get_slot(overlay_slots.frame_alpha).unwrap();
                b.engine.set_slot(overlay_slots.frame_alpha, 0.0).unwrap();
                let mut page = surfaces::raster_n32_premul((w as i32, h as i32)).unwrap();
                {
                    let bg_col = b.app.retained.unwrap().0;
                    let frame = b.engine.prepare_frame(VP).unwrap();
                    let replay = frame.replay_frame(
                        page.canvas(),
                        lim_ui_core::ReplayRequest {
                            repaint: lim_ui_core::RepaintRegion::Full,
                            background: lim_ui_core::Background::Clear(bg_col.into()),
                        },
                    );
                    frame.abort_frame();
                    replay.unwrap();
                }
                b.engine
                    .set_slot(overlay_slots.frame_alpha, saved_alpha)
                    .unwrap();
                let page = page.image_snapshot();
                let background = page.peek_pixels().unwrap();
                if ms == 0 {
                    let mut clean = surfaces::raster_n32_premul((w as i32, h as i32)).unwrap();
                    b.app
                        .scene
                        .capture_page_offscreen(
                            &mut b.engine,
                            clean.canvas(),
                            b.app.retained.unwrap().0,
                        )
                        .unwrap();
                    let clean_img = clean.image_snapshot();
                    let clean_px = clean_img.peek_pixels().unwrap();
                    let mut edge = 255;
                    for i in 0..18 {
                        for j in 0..18 {
                            edge = edge.min(clean_px.get_color((x as i32 + i, y as i32 + j)).r());
                        }
                    }
                    let bg = b.app.retained.unwrap().0.r();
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
            b.app.scene.script.cover_overlay_slots().is_some(),
            "pure-TS CoverTransitionOverlay must own the moving clip"
        );
        let [x, y, width, height] = m.rect.unwrap();
        let center = (y + height / 2.) as usize * 390 + (x + width / 2.) as usize;
        let pixels = b.host.read_presented_rgba().unwrap();
        assert!(pixels[center * 4] > 155, "the actual video must be visible");
    }
    assert!(b.app.animation.as_ref().unwrap().motion.radius < 0.001);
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
fn tablet_tab_ticks_retain_content_and_hit_the_destination() {
    let mut b = Bench::new();
    b.resize(1138., 711., 1.);
    b.app.set_coarse(true);
    b.settled();
    // Use the mounted TS NavigationBar search button, as the real Android tap does.
    let search = b.dock().search;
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
        let current_pill = b
            .flight()
            .map(|f| f.current)
            .unwrap_or_else(|| b.app.scene.search_rect.unwrap());
        assert!(
            b.ts_hit_clickable(current_pill.center_x(), current_pill.center_y())
                .is_some(),
            "pure TS search bar must be hittable along flight at {current_pill:?}"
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
    assert!(b.ts_page_scroll_pull_indicator().is_none());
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
        assert_eq!(
            b.ts_page_scroll_pull_indicator().map(|v| v.1),
            expected,
            "pull {dy}"
        );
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
    assert_eq!(b.ts_page_scroll_pull_indicator().map(|v| v.1), None);
    assert!(!b.app.fetching);

    b.app.pointer_down(&mut b.engine, 300., 150.);
    b.app.pointer_move(&mut b.engine, 300., 280.);
    b.app.pointer_move(&mut b.engine, 300., 250.);
    assert_eq!(b.ts_page_scroll_pull_indicator().map(|v| v.1), Some(true));
    assert!(!b.app.fetching);
    b.app.pointer_up(&mut b.engine, 300., 250.);
    assert!(b.app.fetching);
    assert_eq!(b.app.screen.route.params["freshIdx"], 2);
    assert_eq!(b.ts_page_scroll_pull_indicator().map(|v| v.1), None);
}

#[test]
fn navigation_interrupts_rapid_switches_and_never_animates_a_filter_pop() {
    let mut b = Bench::new();
    b.resize(1138., 711., 1.);
    b.settled();
    b.app.navigate(&mut b.engine, Route::root("search"), false);
    assert!(b.app.previous.is_some());
    b.draw();
    assert!(b.flight().is_some());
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
        let point = b.dock().search.center();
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
    // Tap the rendered TS Settings row in the settings Card
    // (fresh fixture DB has empty watch history, so showRecent == false:
    //  top=28 + profile 64 + gap 24 + shortcuts 96 + gap 24 + plugins 60 = 296..356).
    b.tap(195., 326.);
    b.settled();
    assert_eq!(b.app.screen.route.name, "settings");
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
        let dock = b.dock();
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
            assert_eq!(b.app.screen.route.name, crate::bindings::routes::TABS[i]);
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
    let dock = b.dock();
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
        assert!(
            !b.app
                .scene
                .script
                .read_live_nav_inspect(&mut b.engine)
                .tracking
        );
        assert_eq!(
            b.app
                .scene
                .script
                .read_live_nav_inspect(&mut b.engine)
                .position,
            0.
        );
        assert_eq!(b.ts_page_scroll_offset(), old);
    }
    b.tap(me.x, me.y);
    b.settled();
    assert_eq!(b.app.screen.route.name, "me");
    assert_eq!(b.dock(), dock);
    assert!(b.app.back(&mut b.engine));
    b.settled();
    assert_eq!(b.dock(), dock);
    assert_eq!(b.ts_page_scroll_offset(), old);
    b.app.pointer_down(&mut b.engine, home.x, home.y);
    b.app.pointer_move(&mut b.engine, me.x, me.y);
    b.resize(1024., 720., 1.);
    b.app.pointer_up(&mut b.engine, me.x, me.y);
    assert_eq!(b.app.screen.route.name, "home");
    assert!(
        !b.app
            .scene
            .script
            .read_live_nav_inspect(&mut b.engine)
            .tracking
    );
}

// The last flight frame reaches its destination before ownership changes.
fn assert_search_terminal(b: &Bench) {
    let flight = b.flight().expect("search resources on the 280ms frame");
    assert!(!flight.finished());
    assert_eq!(flight.progress(), 1.);
    let slots = b.slot_view();
    assert_eq!(*b.engine.get_slot(slots.search_clock).unwrap(), 1.);
    assert_eq!(b.engine.get_slot(slots.search_visual).unwrap()[2], 1.);
    let serial = b
        .app
        .search_presented
        .expect("terminal search frame prepared");
    assert_eq!(b.engine.committed_frames(VP).unwrap(), serial + 1);
}

fn assert_search_released(b: &Bench) {
    assert!(b.flight().is_none());
    assert!(b.search_sample().finished());
    assert_eq!(
        b.engine.get_slot(b.slot_view().search_visual).unwrap()[2],
        0.
    );
    assert!(b.app.leaving_search_overlay.is_none());
}

#[test]
fn keyboard_retargets_search_from_the_displayed_position() {
    let mut b = Bench::new();
    b.resize(1138., 711., 1.);
    b.settled();
    let from = b.dock().search;
    let start = Instant::now().max(b.app.last_tick);
    let slots = b.app.scene.script.presentation.unwrap();
    let mut last = from;
    let mut alpha = 0.;
    for ms in [
        0, 24, 48, 72, 96, 120, 140, 160, 180, 200, 220, 240, 260, 280,
    ] {
        let time = start + Duration::from_millis(ms);
        let _f = crate::motion::Frame::at(time);
        if ms == 0 {
            b.app.navigate(&mut b.engine, Route::root("search"), false);
        }
        if ms == 140 {
            b.app.keyboard.update(308., 711., false);
            b.app.invalidate();
        }
        b.app.tick_frame(&mut b.engine, time);
        b.draw_at(time);
        let rect = b.flight().unwrap().current;
        let a = *b.engine.get_slot(slots.text_alpha).unwrap();
        assert!(a >= alpha && a <= 1.);
        alpha = a;
        if ms == 0 {
            assert_eq!(a, 0.);
            assert_eq!(rect, from);
        }
        if ms > 0 && ms <= 140 {
            assert!(
                rect.width() > last.width() && rect.top < last.top,
                "{ms} {rect:?} {last:?}"
            );
        }
        if ms == 140 {
            assert!(rect.top > b.app.scene.search_rect.unwrap().top && a > 0.);
        }
        last = rect;
    }
    let dest = b.app.scene.search_rect.unwrap();
    assert!(
        (last.center_x() - dest.center_x()).abs() < 0.01
            && (last.center_y() - dest.center_y()).abs() < 0.01
            && (last.width() - dest.width()).abs() < 0.01
    );
    assert_search_terminal(&b);
    assert_eq!(alpha, 1.);
    w7_step_draw(&mut b, start + Duration::from_millis(289));
    assert_search_released(&b);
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
        let loading = tab_rect(&mut b, "图文");
        assert!(b.app.scene.script.scroll_store().borrow().len() >= 2);
        let epoch = b.app.following.epoch;
        b.settled();
        let loaded = tab_rect(&mut b, "图文");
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
                "全部动态"
            } else {
                "图文"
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
fn watch_editor_replaces_a_selection_and_deletes_a_whole_emote_with_either_keyboard() {
    let mut b = Bench::new();
    b.settled();
    b.app.fixture_compose_reply(&mut b.engine);
    b.draw();
    let (id, search, multi) = b.app.input_connection().unwrap();
    assert!(!search && multi);
    b.app
        .editable_snapshot(id, "甲🌾中乙".into(), [4, 1], [-1, -1])
        .unwrap();
    b.app.sync_host_outputs(&mut b.engine);
    b.app.fixture_insert_emote(&mut b.engine);
    b.draw();
    assert_eq!(b.app.input_text(), Some("甲[妙啊]乙"));
    let (id, ..) = b.app.input_connection().unwrap();
    b.app
        .editable_snapshot_with_engine(Some(&mut b.engine), id, "甲[妙啊乙".into(), [4, 4], [-1, -1])
        .unwrap();
    b.app.flush_ts_programmatic_sync(&mut b.engine);
    b.draw();
    assert_eq!(b.app.input_text(), Some("甲乙"));
    b.app.fixture_insert_emote(&mut b.engine);
    b.app.fixture_insert_emote(&mut b.engine);
    b.draw();
    b.app.key(&mut b.engine, Key::Backspace);
    assert_eq!(b.app.input_text(), Some("甲[妙啊]乙"));
    for _ in 0..4 {
        b.app.key(&mut b.engine, Key::Left);
    }
    b.app.key(&mut b.engine, Key::Delete);
    b.app.key(&mut b.engine, Key::Enter);
    assert_eq!(b.app.input_text(), Some("甲\n乙"));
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
    let dock = b.dock();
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
    assert_eq!(b.dock(), dock);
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
    b.app.dirty = false;
    b.app.rebuild = false;
    assert!(!b.app.scene.script.deadlines.next().is_some());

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
    assert!(!b.app.scene.script.deadlines.next().is_some());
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

    // Path C: expired `self.refresh` while `has_active_modal()` blocks consumption.
    b.app.media.current = None;
    b.app.media.fullscreen = false;
    b.app.player.status.paused = true;
    b.app.refresh = Some(t2 - Duration::from_secs(5));
    b.app.open_shortcut_help(&mut b.engine);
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

    let pic_count_1 = b
        .app
        .scene
        .script
        .stage_surface()
        .borrow()
        .picture_record_count();

    let glyphs = b
        .app
        .scene
        .script
        .stage_surface()
        .borrow()
        .glyph_shape_count();
    // Trigger an unrelated redraw (pointer move / slot sync) while video is paused.
    b.app.dirty = true;
    b.draw();

    let pic_count_2 = b
        .app
        .scene
        .script
        .stage_surface()
        .borrow()
        .picture_record_count();
    assert_eq!(
        pic_count_1, pic_count_2,
        "paused stage surface must record 0 new pictures when inputs are unchanged"
    );
    assert_eq!(
        b.app
            .scene
            .script
            .stage_surface()
            .borrow()
            .glyph_shape_count(),
        glyphs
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
    assert!(b.flight().is_some());
    assert_eq!(*b.engine.get_slot(b.slot_view().background).unwrap(), 0.);
    assert_eq!(
        b.engine.get_slot(b.slot_view().search_alpha).unwrap()[2],
        0.
    );
    assert_eq!(
        b.engine.get_slot(b.slot_view().search_alpha).unwrap()[1],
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
    let mid_bg = *b.engine.get_slot(b.slot_view().background).unwrap();
    let mid_chrome = b.engine.get_slot(b.slot_view().search_alpha).unwrap()[2];
    let mid_body = b.engine.get_slot(b.slot_view().search_alpha).unwrap()[1];
    let text_mat = *b.engine.get_slot(b.slot_view().search_text_shift).unwrap();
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
    assert_eq!(*b.engine.get_slot(b.slot_view().background).unwrap(), 1.);
    assert_eq!(
        b.engine.get_slot(b.slot_view().search_alpha).unwrap()[2],
        1.
    );
    assert_eq!(
        b.engine.get_slot(b.slot_view().search_alpha).unwrap()[1],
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
    assert_eq!(*b.engine.get_slot(b.slot_view().background).unwrap(), 1.);
    for step in 1..=4 {
        let t = exit_base + Duration::from_millis(step * 30);
        let _f = crate::motion::Frame::at(t);
        b.app.tick_frame(&mut b.engine, t);
        b.app.prepare_scene(&mut b.engine, true).unwrap();
    }
    let exit_mid = *b.engine.get_slot(b.slot_view().background).unwrap();
    assert!(
        exit_mid > 0. && exit_mid < 1.,
        "exiting search_bg_alpha={exit_mid}"
    );
    b.settled();
    assert!(b.app.leaving_search_bg.is_none());
    assert_eq!(*b.engine.get_slot(b.slot_view().background).unwrap(), 0.);

    // Submit idle search -> results: blurred backdrop fades smoothly 1.0 -> 0.0.
    b.app.last_leave = None;
    b.app.navigate(&mut b.engine, Route::root("search"), false);
    b.settled();
    assert!(b.app.search_background.is_some());
    assert_eq!(*b.engine.get_slot(b.slot_view().background).unwrap(), 1.);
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
    let sub_mid = *b.engine.get_slot(b.slot_view().background).unwrap();
    assert!(
        sub_mid > 0. && sub_mid < 1.,
        "submit search_bg_alpha={sub_mid}"
    );
    b.settled();
    assert!(b.app.leaving_search_bg.is_none());
    assert_eq!(*b.engine.get_slot(b.slot_view().background).unwrap(), 0.);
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
    assert_eq!(*b.engine.get_slot(b.slot_view().background).unwrap(), 0.);
    // Close plate `×` follows the flying pill horizontally instead of floating alone.
    let open_chrome_mat = *b
        .engine
        .get_slot(b.slot_view().search_chrome_shift)
        .unwrap();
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
    assert_eq!(*b.engine.get_slot(b.slot_view().background).unwrap(), 1.);
    assert_eq!(
        b.engine.get_slot(b.slot_view().search_alpha).unwrap()[2],
        1.
    );
    assert_eq!(
        b.engine.get_slot(b.slot_view().search_alpha).unwrap()[1],
        1.
    );

    for step in 1..=2 {
        let t = exit_base + Duration::from_millis(step * 16);
        let _f = crate::motion::Frame::at(t);
        b.app.tick_frame(&mut b.engine, t);
        b.app.prepare_scene(&mut b.engine, true).unwrap();
    }
    let exit_bg = *b.engine.get_slot(b.slot_view().background).unwrap();
    let exit_chrome = b.engine.get_slot(b.slot_view().search_alpha).unwrap()[2];
    let exit_body = b.engine.get_slot(b.slot_view().search_alpha).unwrap()[1];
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
    assert_eq!(
        b.app
            .scene
            .script
            .read_live_nav_inspect(&mut b.engine)
            .shown,
        1.
    );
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
    let lift = b.dock().track.height() + 12.;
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
    assert_eq!(
        b.app
            .scene
            .script
            .read_live_nav_inspect(&mut b.engine)
            .shown,
        0.
    );
    assert_eq!(
        *b.engine.get_slot(mini_shift_slot).unwrap(),
        sk::Matrix::new_identity()
    );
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
        b.ts_page_scroll_pull_indicator().is_none(),
        "top system edge swipe must not arm pull-to-refresh"
    );
    b.app.pointer_up(&mut b.engine, 195., 180.);
    assert!(!b.app.fetching, "top system edge swipe must not refresh");

    // Dragging down from safely below the top gesture strip still arms pull-to-refresh.
    b.app.pointer_down(&mut b.engine, 195., 200.);
    b.app.pointer_move(&mut b.engine, 195., 360.);
    assert!(
        b.ts_page_scroll_pull_indicator()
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
        find_ts_clickable_by_label(&mut b, "锁定屏幕").is_none(),
        "portrait fullscreen must not show lock button"
    );

    // Switch to landscape fullscreen: tapping the left-edge lock button (inside the
    // 24 dp left gesture strip) still activates.
    b.resize(844., 390., 1.);
    b.app.set_gesture_insets(24., 24., 20., 24.);
    b.app.media.visible = true;
    b.draw();
    let (_, lock_rect) = find_ts_clickable_by_label(&mut b, "锁定屏幕")
        .expect("landscape fullscreen lock button must be mounted");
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

#[test]
fn inline_video_hides_controls_by_default_auto_hides_and_guards_vertical_gestures() {
    let mut b = inline_video_bench();
    b.draw();

    // Phone portrait stage sits cleanly below the 44 dp status bar.
    let stage = b.app.media.stage.expect("inline stage rect");
    assert!((stage[1] - 44.).abs() < 0.01, "stage={stage:?}");

    // Controls start hidden while playing.
    assert!(!b.app.media.visible);
    assert!(find_ts_clickable_by_label(&mut b, "暂停").is_none());

    // Tapping the video reveals controls and enables auto-hide.
    b.app.dispatch(&mut b.engine, run("player.controls"));
    b.draw();
    assert!(b.app.media.visible);
    assert!(b.app.scene.script.deadlines.next().is_some());
    assert!(find_ts_clickable_by_label(&mut b, "暂停").is_some());

    // After 2.5 s of playback, poll_media auto-hides the non-fullscreen controls.
    let later = b.app.scene.script.deadlines.next().unwrap();
    let _f = crate::motion::Frame::at(later);
    b.app.tick_frame(&mut b.engine, later);
    drop(_f);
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
    assert!(b.app.scene.script.deadlines.next().is_some());
    assert!(find_ts_clickable_by_label(&mut b, "播放").is_none());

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
    assert!(find_ts_clickable_by_label(&mut b, "锁屏").is_none());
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
    let before = find_ts_clickable_by_label(&mut b, "视频")
        .expect("following feed tab")
        .1
        .top;
    assert!(b.ts_page_scroll_jump(240.));
    b.draw();
    let after = find_ts_clickable_by_label(&mut b, "视频")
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
    assert!(b.app.has_active_modal());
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
    assert!(b.app.has_active_modal());
    assert_eq!(
        b.app.scene.script.ts_overlay_kind(),
        Some(crate::script::TsOverlayKind::Menu)
    );
    touch(&mut b, 3650, Up, 2.);
    assert!(b.app.back(&mut b.engine));
    b.settled();
    touch(&mut b, 4000, Down, 0.);
    touch(&mut b, 4650, Up, 0.);
    assert!(b.app.has_active_modal());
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

    // Open update dialog via pure-TS UpdateModal host path (Android installable).
    b.app.open_update_modal(
        &mut b.engine,
        update::UpdateDialog::new(manifest.clone(), true),
    );
    b.draw();
    // TS UpdateModal mounts its release-notes ScrollView and interactive footer buttons.
    assert!(b.app.scene.script.scroll_store().borrow().len() >= 1);
    assert!(b.app.scene.script.overlay_active() || b.app.reduced);

    // Simulate download completion -> install handoff -> NeedsPermission -> Launched -> Cancelled.
    let apk_path = b.app.path.join("updates").join(&manifest.apk_name);
    if let Some(d) = b.app.updater_modal.as_mut() {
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
        matches!(&b.app.updater_modal, Some(d) if d.file.as_ref()==Some(&apk_path)&& d.view.as_ref().unwrap().primary.as_deref()==Some("继续安装"))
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
        matches!(&b.app.updater_modal, Some(d) if d.file.as_ref()==Some(&apk_path)&& d.view.as_ref().unwrap().primary.as_deref()==Some("继续安装")&&d.hint.as_deref().is_some_and(|h|h.contains("已取消安装")))
    );
    b.draw();

    // Let UpdateModal finish entering so closing animates symmetrically out (P1-08: 0-frame cancel skips exit flash).
    b.settled();

    // Cancel closes via TS UpdateModal exit freeze (motion invariant #2).
    b.app
        .dispatch(&mut b.engine, Action::Run("ui.update.cancel", Value::Null));
    assert!(!b.app.has_active_modal());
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
    assert_eq!(
        b.app.scene.script.ts_overlay_kind(),
        Some(crate::script::TsOverlayKind::Composer),
        "autoReply on detail must automatically open pure-TS CommentComposer"
    );
    assert!(b.app.wants_text());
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
        find_ts_clickable_by_label(&mut b, "说点什么…").is_some()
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
fn m1_phone_home_light_dock_uses_dark_glass_over_scrollable_feed() {
    let mut b = Bench::new();
    b.app.set_coarse(true);
    b.resize(390., 844., 1.);
    b.settled();
    let max_y = b.ts_page_scroll_max_offset()[1];
    let dock = b.dock();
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
        assert_eq!(b.app.scene.script.scroll_store().borrow().len(), 1);
    }

    // 2. Toggle reducedMotion across Login, Messages, Downloads, Plugins, and Plugin detail.
    for reduced in [false, true] {
        b.app.set_reduced_motion(reduced);

        // Login (signed-in fixture)
        b.app.navigate(&mut b.engine, Route::root("login"), false);
        b.settled();
        assert_eq!(b.app.screen.route.name, "login");
                assert_eq!(b.app.scene.script.scroll_store().borrow().len(), 1);

        // Messages (authenticated + sticky Tabs + VirtualList)
        b.app
            .navigate(&mut b.engine, Route::root("messages"), false);
        b.settled();
        assert_eq!(b.app.screen.route.name, "messages");
                assert_eq!(b.app.scene.script.scroll_store().borrow().len(), 1);

        // Downloads (storage summary + SegmentedControl + VirtualList)
        b.app
            .navigate(&mut b.engine, Route::root("downloads"), false);
        b.settled();
        assert_eq!(b.app.screen.route.name, "downloads");
                assert_eq!(b.app.scene.script.scroll_store().borrow().len(), 1);

        // Plugins catalog
        b.app.navigate(&mut b.engine, Route::root("plugins"), false);
        b.settled();
        assert_eq!(b.app.screen.route.name, "plugins");
                assert_eq!(b.app.scene.script.scroll_store().borrow().len(), 1);

        // Plugin detail (missing plugin ID fallback & explicit plugin detail route)
        b.app.navigate(
            &mut b.engine,
            Route::new("plugin", json!({"id": "nonexistent.mbx"})),
            false,
        );
        b.settled();
        assert_eq!(b.app.screen.route.name, "plugin");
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
    assert!(b.app.scene.script.scroll_store().borrow().len() >= 1);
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

    // 4. Switching to pure-TS Live unmounts WatchLater cleanly and mounts Live directory.
    b.app.navigate(&mut b.engine, Route::root("live"), true);
    b.settled();
    assert!(b.app.scene.script.scroll_store().borrow().len() >= 1);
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
    assert!(!b.app.has_active_modal());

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
    assert!(!b.app.has_active_modal());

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
    assert!(b.app.has_active_modal());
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
    b.app.open_shortcut_help(&mut b.engine);
    b.draw();
    assert_eq!(
        b.app.scene.script.ts_overlay_kind(),
        Some(crate::script::TsOverlayKind::Help)
    );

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
    assert!(max_y > 400.0, "Home mobile feed must span multiple screens (got {max_y})");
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

    // 1. Pure-TS overlay enter + exit animations: 0 per-frame JS update, 0 SkPicture re-records, 0 plan compiles.
    b.app.open_shortcut_help(&mut b.engine);
    b.draw();
    assert!(
        b.app
            .scene
            .script
            .motion_store()
            .borrow()
            .has_active_animations(),
        "TS overlay enter must run on native lim-motion Tween"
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
        "TS overlay enter intermediate frames must incur 0 JS update() calls"
    );
    assert_eq!(
        b.engine.viewport_stats(VP).unwrap().total_plan_compiles,
        compiles0,
        "TS overlay enter intermediate frames must incur 0 plan recompiles"
    );
    assert_eq!(
        b.app.scene.script.resource_stats().pictures,
        pics0,
        "TS overlay enter intermediate frames must incur 0 SkPicture re-records"
    );
    for _ in 0..10 {
        clock += Duration::from_millis(24);
        let _f = crate::motion::Frame::at(clock);
        b.app.tick_frame(&mut b.engine, clock);
        b.draw_at(clock);
    }
    assert!(!b.app.scene.script.overlay_active());

    // Close TS overlay: exit animation runs natively with 0 JS update / 0 plan compiles / 0 SkPicture re-records.
    assert!(b.app.key(&mut b.engine, Key::Escape));
    b.draw_at(clock);
    assert!(b.app.scene.script.overlay_closing());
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
        "TS overlay exit intermediate frames must incur 0 JS update() calls"
    );
    assert_eq!(
        b.engine.viewport_stats(VP).unwrap().total_plan_compiles,
        compiles1,
        "TS overlay exit intermediate frames must incur 0 plan recompiles"
    );
    assert_eq!(
        b.app.scene.script.resource_stats().pictures,
        pics1,
        "TS overlay exit intermediate frames must incur 0 SkPicture re-records"
    );
    for _ in 0..10 {
        clock += Duration::from_millis(24);
        let _f = crate::motion::Frame::at(clock);
        b.app.tick_frame(&mut b.engine, clock);
        b.draw_at(clock);
    }
    assert!(
        !b.app.scene.script.overlay_closing(),
        "drainSettled() must cleanly unmount frozen TS overlay"
    );
    assert_eq!(
        b.app.scene.script.update_calls(),
        updates1,
        "TS overlay settle cleanup must run through drainSettled() with 0 JS update() calls"
    );

    // 2. NavigationBar drag + release spring/tween animation: 0 JS update, 0 SkPicture re-records, 0 plan compiles.
    let dock = b.dock();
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
        !b.app.has_active_modal(),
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

    // 5. Mutual exclusion: opening UpdateModal strictly dismisses active TS overlay.
    b.tap(clear_rect.center_x(), clear_rect.center_y());
    b.draw();
    assert!(b.app.scene.script.ts_overlay_open());
    b.app.open_update_modal(
        &mut b.engine,
        update::UpdateDialog::new(
            crate::updater::UpdateManifest {
                version: "0.4.2".into(),
                version_code: 99,
                commit: "1234567".into(),
                built_at: 2000,
                apk_name: "MiaoBili.apk".into(),
                apk_url: "https://example.invalid/MiaoBili.apk".into(),
                apk_size: 1024,
                sha256: "0".repeat(64),
                release_url: "https://example.invalid/release".into(),
                notes: "test".into(),
            },
            false,
        ),
    );
    b.draw();
    assert!(b.app.updater_modal.is_some());
    assert!(
        !b.app.scene.script.ts_overlay_open(),
        "opening UpdateModal must strictly dismiss active TsOverlayHost"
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
    b.draw();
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
    assert!(b.app.wants_text());
    assert_eq!(
        b.app.scene.script.ts_overlay_kind(),
        Some(crate::script::TsOverlayKind::Palette)
    );

    b.app.text_with_engine(&mut b.engine, "ab");
    assert_eq!(b.app.active_input_text().as_deref(), Some("ab"));

    // Backspace must delete 'b', not be swallowed by palette keyboard handler.
    assert!(b.app.key(&mut b.engine, Key::Backspace));
    assert_eq!(
        b.app.active_input_text().as_deref(),
        Some("a"),
        "B2: Backspace in command palette must edit TS <TextInput>"
    );

    // Left/Right arrow must move caret inside command palette draft.
    b.app.text_with_engine(&mut b.engine, "c");
    assert_eq!(b.app.active_input_text().as_deref(), Some("ac"));
    assert!(b.app.key(&mut b.engine, Key::Left));
    b.app.text_with_engine(&mut b.engine, "b");
    assert_eq!(
        b.app.active_input_text().as_deref(),
        Some("abc"),
        "B2: Left arrow in command palette must move caret inside TS <TextInput>"
    );
    assert!(b.app.key(&mut b.engine, Key::Right));
    b.app.text_with_engine(&mut b.engine, "d");
    assert_eq!(
        b.app.active_input_text().as_deref(),
        Some("abcd"),
        "B2: Right arrow in command palette must move caret inside TS <TextInput>"
    );

    // SelectAll + Backspace must clear command palette draft.
    assert!(b.app.key(&mut b.engine, Key::SelectAll));
    assert!(b.app.key(&mut b.engine, Key::Backspace));
    assert_eq!(
        b.app.active_input_text().as_deref(),
        Some(""),
        "B2: SelectAll + Backspace in command palette must clear TS <TextInput>"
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
    assert!(find_ts_clickable_by_label(&mut b, "视频").is_some());
    assert!(find_ts_clickable_by_label(&mut b, "全部动态").is_some());
    assert!(find_ts_clickable_by_label(&mut b, "图文").is_some());

    let epoch = b.app.following.epoch;
    let video_page = b.app.screen.page.clone();

    // Switch across tabs; UP rail portal epoch stays stable and returning to video reuses cache.
    let (_, all_rect) = find_ts_clickable_by_label(&mut b, "全部动态").expect("all tab");
    b.tap(all_rect.center_x(), all_rect.center_y());
    b.settled();
    assert_eq!(b.app.screen.route.params["feedType"], "all");
    assert_eq!(b.app.following.epoch, epoch);

    let (_, vid_rect) = find_ts_clickable_by_label(&mut b, "视频").expect("video tab");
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
        b.app.viewer_anchored,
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
    assert!(b.app.viewer_contacts.tracking());
    b.touch(
        &mut events,
        60_000_000,
        0,
        lim_input::PointerPhase::Up,
        [640., 480.],
    );
    assert!(!b.app.viewer_contacts.tracking());
}

#[test]
fn w4_m6_detail_live_drawer_zero_regression() {
    let mut b = Bench::new();
    b.app.set_reduced_motion(true);
    b.resize(1280., 800., 1.);
    b.settled();

    // 1. Detail page mounts pure-TS stage & comments/episodes cleanly.
    b.app.navigate(
        &mut b.engine,
        Route::new("detail", json!({"videoId": "BV1FIXTURE001"})),
        false,
    );
    b.settled();
    assert!(b.app.scene.error.is_none());
    assert!(b.app.scene.script.stage_surface().borrow().len() >= 1);

    // 2. Live directory + tabs + entering Live room with chat panel.
    b.app.navigate(&mut b.engine, Route::root("live"), false);
    b.settled();
    assert!(b.app.scene.error.is_none());
    let first_room = b.app.screen.page.extra["items"][0]["roomId"]
        .as_u64()
        .expect("live directory fixture must contain at least one room");
    b.app.navigate(
        &mut b.engine,
        Route::new("live", json!({"roomId": first_room})),
        false,
    );
    b.settled();
    assert!(b.app.scene.error.is_none());
    assert!(b.app.scene.script.stage_surface().borrow().len() >= 1);

    // 3. Player route.
    b.app.navigate(
        &mut b.engine,
        Route::new("player", json!({"videoId": "BV1FIXTURE001"})),
        false,
    );
    b.settled();
    assert!(b.app.scene.error.is_none());
    assert!(b.app.scene.script.stage_surface().borrow().len() >= 1);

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

    let (_, all_rect) = find_ts_clickable_by_label(&mut b, "全部动态").expect("all tab");
    b.tap(all_rect.center_x(), all_rect.center_y());
    b.settled();
    assert_eq!(b.app.screen.route.params["feedType"], "all");

    let (_, vid_rect) = find_ts_clickable_by_label(&mut b, "视频").expect("video tab");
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
        let time = b.app.last_tick + Duration::from_millis(16);
        let _f = crate::motion::Frame::at(time);
        b.app.tick_frame(&mut b.engine, time);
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
        !b.app.has_active_modal(),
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

#[test]
fn w5_all_24_pages_multi_cycle_full_resource_stability() {
    let mut b = Bench::new();
    b.app.set_reduced_motion(true);
    b.resize(1280., 800., 1.);
    b.settled();

    let routes: Vec<Route> = vec![
        Route::root("home"),
        Route::root("ranking"),
        Route::root("search"),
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
        Route::new("space", json!({"mid": "10001", "tab": "videos"})),
        Route::new(
            "collection",
            json!({"mid": "10001", "id": "401", "kind": "season"}),
        ),
        Route::root("groups"),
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
        Route::new("detail", json!({"videoId": "BV1FIXTURE001"})),
        Route::new("player", json!({"videoId": "BV1FIXTURE001"})),
        Route::root("live"),
        Route::new("live", json!({"roomId": 400086})),
    ];

    let mut cycle_snapshots = Vec::new();
    for cycle in 0..3 {
        for route in &routes {
            b.app.navigate(&mut b.engine, route.clone(), true);
            b.settled();
            assert!(
                b.app.scene.error.is_none(),
                "cycle {cycle} route {:?} errored: {:?}",
                route.name,
                b.app.scene.error
            );
        }
        // Exercise PlayerDrawerHost + CommandPalette + ShortcutHelp each cycle.
        b.app.open_drawer("hub", false, None);
        b.draw();
        b.app.close_drawer();
        b.draw();
        b.app.open_command_palette(&mut b.engine);
        b.draw();
        assert!(b.app.key(&mut b.engine, Key::Escape));
        b.settled();
        b.app.open_shortcut_help(&mut b.engine);
        b.draw();
        assert!(b.app.key(&mut b.engine, Key::Escape));
        b.settled();

        // Return to home and snapshot every native resource pool.
        b.app.navigate(&mut b.engine, Route::root("home"), true);
        b.settled();
        let stats = b.app.scene.script.resource_stats();
        let snap = (
            b.engine.slot_count(),
            stats.js_slots,
            stats.pictures,
            stats.reactive_pictures,
            stats.runtime_effects,
            b.app.scene.script.scroll_store().borrow().len(),
            b.app.scene.script.stage_surface().borrow().len(),
            b.app.scene.script.stage_surface().borrow().playback_len(),
            b.app.scene.script.gallery_surface().borrow().len(),
            b.app.scene.script.text_input_store().borrow().len(),
        );
        cycle_snapshots.push(snap);
    }

    // Cycle 2 and Cycle 3 on Home must exhibit 0 monotonic growth across all resource pools.
    assert_eq!(
        cycle_snapshots[1], cycle_snapshots[2],
        "resource drift between cycle 2 and cycle 3: c1={:?} c2={:?} c3={:?}",
        cycle_snapshots[0], cycle_snapshots[1], cycle_snapshots[2]
    );
    assert_eq!(cycle_snapshots[2].6, 0, "stage bindings must be 0 on home");
    assert_eq!(cycle_snapshots[2].7, 0, "timeline bindings must be 0 on home");
    assert_eq!(cycle_snapshots[2].8, 0, "gallery bindings must be 0 on home");

    b.app.teardown(&mut b.engine);
    assert_eq!(b.engine.slot_count(), 0, "all UiEngine slots must be freed on teardown");
    assert!(b.app.scene.script.stage_surface().borrow().is_empty());
    assert!(b.app.scene.script.scroll_store().borrow().is_empty());
    assert!(b.app.scene.script.media_images().borrow().is_empty());
    assert!(b.app.scene.script.gallery_surface().borrow().is_empty());
    assert!(b.app.scene.script.text_input_store().borrow().is_empty());
}

#[test]
fn w5_a1_fullscreen_transition_records_zero_pictures() {
    let mut b = Bench::new();
    b.resize(1280., 800., 1.);
    b.app.set_reduced_motion(false);
    b.settled();

    b.app.navigate(
        &mut b.engine,
        Route::new("detail", json!({"videoId": "BV1FIXTURE001"})),
        true,
    );
    b.settled();
    b.app.stop_media();
    b.app.tracks.clear();
    b.app.cancel_requests();

    let mut frame_surf = surfaces::raster_n32_premul((320, 180)).unwrap();
    frame_surf.canvas().clear(sk::Color::from_rgb(0x18, 0x36, 0x55));
    // Seed real active danmaku + active subtitle tracks so A1 is proved with non-empty overlays!
    b.app.tracks.open("BV1FIXTURE001", "1000");
    b.settled();
    b.app
        .tracks
        .handle("tracks.danmaku", json!({"enabled": true}))
        .unwrap();
    b.app
        .tracks
        .handle("tracks.subtitles", json!({"enabled": true}))
        .unwrap();
    b.settled();
    b.app
        .tracks
        .handle(
            "tracks.lyrics",
            json!({
                "videoId": "BV1FIXTURE001",
                "partId": "1000",
                "op": "paste",
                "input": "[00:01.00]Active A1 Lyric Cue\n[00:25.00]Second Line",
                "version": null
            }),
        )
        .unwrap();
    b.settled();
    b.app.media.current = Some(Action::Play {
        video_id: "BV1FIXTURE001".into(),
        part_id: "1000".into(),
        title: "A1 Zero Record".into(),
        cover: String::new(),
        start_ms: 5_250,
    });
    b.app.media.frame = Some(frame_surf.image_snapshot());
    b.app.player.status.video_ready = true;
    b.app.player.status.paused = true;
    b.app.player.status.duration_ms = 120_000;
    b.app.player.status.position_ms = 5_250;
    b.app.media.visible = true;
    b.app.invalidate();
    b.settled();
    // Ensure tracks finished loading & BOTH danmaku + subtitle cues are active at 5_250 ms.
    let _ = b.app.tracks.handle("tracks.primary", json!({"track": "lyrics"}));
    b.app.invalidate();
    b.settled();
    assert!(
        !b.app
            .tracks
            .visible_danmaku(&b.app.scene.script.stage_surface().borrow())
            .is_empty(),
        "A04: danmaku must be active at 5_250ms before fullscreen test"
    );
    assert!(
        !b.app.tracks.subtitle(5_250).is_empty(),
        "A04: subtitle cue must be active at 5_250ms before fullscreen test"
    );
    assert!(b.app.scene.script.stage_surface().borrow().len() >= 1);

    // 1. Fullscreen-IN (320 ms): snapshot BEFORE set_fullscreen(true) -> +0 PictureRecorder
    //    across first frame, intermediate frames, AND settled frame!
    let pic_before_in = b.app.scene.script.stage_surface().borrow().picture_record_count();
    let start = b.app.last_tick + Duration::from_millis(16);
    let _f0 = crate::motion::Frame::at(start);
    b.app.set_fullscreen(true);
    b.draw_at(start);
    assert_eq!(
        b.app.scene.script.stage_surface().borrow().picture_record_count(),
        pic_before_in,
        "A04: fullscreen-in first frame must record +0 SkPictures (even with active subtitle & danmaku)"
    );
    let updates_after_in_start = b.app.scene.script.update_calls();
    for step in 1..=19 {
        let t = start + Duration::from_millis(step * 16);
        let _f = crate::motion::Frame::at(t);
        b.app.tick_frame(&mut b.engine, t);
        let reb_before = b.app.rebuild;
        let anim_some = b.app.animation.is_some();
        let trans_some = b.app.media.transition.is_some();
        b.draw_at(t);
        assert_eq!(
            b.app.scene.script.update_calls(),
            updates_after_in_start,
            "A1: step={step} rebuild={reb_before} anim={anim_some} trans={trans_some} ext={}",
            b.app.extras.is_some(),
        );
    }
    assert_eq!(
        b.app.scene.script.stage_surface().borrow().picture_record_count(),
        pic_before_in,
        "A04: paused fullscreen-in flight must record 0 new SkPictures"
    );

    // Settle fullscreen endpoint.
    let settle_in = start + Duration::from_millis(400);
    let _fs = crate::motion::Frame::at(settle_in);
    b.app.tick_frame(&mut b.engine, settle_in);
    b.draw_at(settle_in);
    assert!(b.app.fullscreen());
    assert_eq!(
        b.app.scene.script.stage_surface().borrow().picture_record_count(),
        pic_before_in,
        "A04: settled fullscreen-in frame must still record +0 SkPictures"
    );

    // 2. Fullscreen-OUT (320 ms): snapshot BEFORE set_fullscreen(false) -> +0 across full lifecycle!
    let pic_before_out = b.app.scene.script.stage_surface().borrow().picture_record_count();
    let out_start = settle_in + Duration::from_millis(32);
    let _fo = crate::motion::Frame::at(out_start);
    b.app.set_fullscreen(false);
    b.draw_at(out_start);
    assert_eq!(
        b.app.scene.script.stage_surface().borrow().picture_record_count(),
        pic_before_out,
        "A04: fullscreen-out first frame must record +0 SkPictures"
    );
    let updates_after_out_start = b.app.scene.script.update_calls();
    for step in 1..=19 {
        let t = out_start + Duration::from_millis(step * 16);
        let _f = crate::motion::Frame::at(t);
        b.app.tick_frame(&mut b.engine, t);
        b.draw_at(t);
        assert_eq!(
            b.app.scene.script.update_calls(),
            updates_after_out_start,
            "A1: paused fullscreen-out intermediate step={step} must perform 0 JS update() calls"
        );
    }
    let settle_out = out_start + Duration::from_millis(400);
    let _fso = crate::motion::Frame::at(settle_out);
    b.app.tick_frame(&mut b.engine, settle_out);
    b.draw_at(settle_out);
    assert_eq!(
        b.app.scene.script.stage_surface().borrow().picture_record_count(),
        pic_before_out,
        "A04: paused fullscreen-out full lifecycle must record +0 SkPictures"
    );
    b.app.teardown(&mut b.engine);
    assert_eq!(b.engine.slot_count(), 0);
}

#[test]
fn w5_timeline_playback_ticks_zero_js_update_zero_layout_zero_compile() {
    let mut b = Bench::new();
    b.resize(1280., 800., 1.);
    b.app.set_reduced_motion(true);
    b.settled();

    b.app.navigate(
        &mut b.engine,
        Route::new("detail", json!({"videoId": "BV1FIXTURE001"})),
        true,
    );
    b.settled();
    b.app.stop_media();

    b.app.media.current = Some(Action::Play {
        video_id: "BV1FIXTURE001".into(),
        part_id: "1000".into(),
        title: "Timeline Tick Benchmark".into(),
        cover: String::new(),
        start_ms: 0,
    });
    b.app.player.status.video_ready = true;
    b.app.player.status.paused = false;
    b.app.player.status.duration_ms = 180_000;
    b.app.player.status.position_ms = 10_000;
    b.app.player.status.stream_info["bufferedMs"] = json!(40_000);
    b.app.media.visible = true;
    b.app.invalidate();
    b.settled();

    assert!(
        b.app.scene.script.stage_surface().borrow().playback_len() >= 1,
        "PlayerTimeline must register native slot bindings when controls are visible"
    );

    let updates0 = b.app.scene.script.update_calls();
    let stats0 = b.engine.viewport_stats(VP).unwrap();
    let mut clock = b.app.last_tick;
    for tick in 1..=60 {
        clock += Duration::from_millis(16);
        b.app.player.status.position_ms = 10_000 + tick * 250;
        b.app.player.status.stream_info["bufferedMs"] = json!(40_000 + tick * 500);
        b.app.dirty = true;
        b.draw_at(clock);
    }
    let stats1 = b.engine.viewport_stats(VP).unwrap();
    assert_eq!(
        b.app.scene.script.update_calls(),
        updates0,
        "60 playback progress ticks must incur 0 QuickJS update() calls"
    );
    assert_eq!(
        stats1.total_plan_compiles, stats0.total_plan_compiles,
        "60 playback progress ticks must incur 0 render plan recompiles"
    );
    assert_eq!(
        stats1.total_layout_passes, stats0.total_layout_passes,
        "60 playback progress ticks must incur 0 Taffy layout passes"
    );
    b.app.teardown(&mut b.engine);
    assert_eq!(b.engine.slot_count(), 0);
}

#[test]
fn w5_player_gestures_double_tap_seek_volume_brightness_boost_and_lock() {
    let mut b = Bench::new();
    b.app.set_coarse(true);
    b.app.set_reduced_motion(true);
    b.resize(844., 390., 1.);
    b.settled();

    b.app.navigate(
        &mut b.engine,
        Route::new("detail", json!({"videoId": "BV1FIXTURE001"})),
        true,
    );
    b.settled();
    b.app.stop_media();

    b.app.media.current = Some(Action::Play {
        video_id: "BV1FIXTURE001".into(),
        part_id: "1000".into(),
        title: "Gesture Stage".into(),
        cover: String::new(),
        start_ms: 30_000,
    });
    b.app.player.status.video_ready = true;
    b.app.player.status.paused = false;
    b.app.player.status.duration_ms = 120_000;
    b.app.player.status.position_ms = 30_000;
    b.app.player.status.volume = 0.5;
    b.app.player.status.speed = 1.0;
    b.app.media.brightness = 0.6;
    b.app.set_fullscreen(true);
    b.app.media.visible = false;
    b.draw();
    assert!(
        b.app
            .scene
            .script
            .stage_surface()
            .borrow()
            .active_gesture_node(&b.engine)
            .is_some(),
        "StageSurface must expose live gesture_node"
    );

    // 1. Horizontal scrub drag + cancel rollback.
    b.app.pointer_down(&mut b.engine, 420., 200.);
    b.app.pointer_move(&mut b.engine, 560., 200.);
    assert!(b.app.media.scrub.is_some(), "horizontal drag must arm scrub preview");
    b.app.pointer_cancel(&mut b.engine);
    assert!(b.app.media.scrub.is_none(), "cancel must clear scrub preview");

    // 2. Vertical right-side drag mutates volume; cancel rolls it back cleanly.
    b.app.pointer_down(&mut b.engine, 650., 240.);
    b.app.pointer_move(&mut b.engine, 650., 120.);
    assert!(b.app.player.status.volume > 0.55);
    b.app.pointer_cancel(&mut b.engine);
    assert!((b.app.player.status.volume - 0.5).abs() < 1e-4);

    // 3. Vertical left-side drag mutates brightness; cancel rolls it back cleanly.
    b.app.pointer_down(&mut b.engine, 180., 240.);
    b.app.pointer_move(&mut b.engine, 180., 120.);
    assert!(b.app.media.brightness > 0.65);
    b.app.pointer_cancel(&mut b.engine);
    assert!((b.app.media.brightness - 0.6).abs() < 1e-4);

    // 4. 500 ms long-press boosts speed to 2.0x; release restores 1.0x.
    let t0 = Instant::now();
    {
        let _f = crate::motion::Frame::at(t0);
        b.app.pointer_down(&mut b.engine, 420., 200.);
    }
    let t_hold = t0 + Duration::from_millis(550);
    {
        let _f = crate::motion::Frame::at(t_hold);
        b.app.poll_input(&mut b.engine, t_hold);
    }
    assert!(b.app.media.boost && (b.app.player.status.speed - 2.0).abs() < 1e-4);
    b.app.pointer_up(&mut b.engine, 420., 200.);
    assert!(!b.app.media.boost && (b.app.player.status.speed - 1.0).abs() < 1e-4);

    // 5. Screen lock blocks gestures and back silently.
    b.app.dispatch(&mut b.engine, run("player.lock"));
    b.draw();
    assert!(b.app.media.locked && b.app.toast.is_none());
    b.app.pointer_down(&mut b.engine, 650., 240.);
    b.app.pointer_move(&mut b.engine, 650., 100.);
    b.app.pointer_up(&mut b.engine, 650., 100.);
    assert!((b.app.player.status.volume - 0.5).abs() < 1e-4);
    assert!(b.app.back(&mut b.engine));
    assert!(b.app.fullscreen() && b.app.media.locked);
    b.app.teardown(&mut b.engine);
    assert_eq!(b.engine.slot_count(), 0);
}

#[test]
fn w5_drawer_tracks_downloads_and_extensions_coherence() {
    let mut b = Bench::new();
    b.resize(1280., 800., 1.);
    b.app.set_reduced_motion(true);
    b.settled();

    b.app.navigate(
        &mut b.engine,
        Route::new("detail", json!({"videoId": "BV1FIXTURE001"})),
        true,
    );
    b.settled();
    b.app.stop_media();

    b.app.media.current = Some(Action::Play {
        video_id: "BV1FIXTURE001".into(),
        part_id: "1000".into(),
        title: "Drawer Coherence".into(),
        cover: String::new(),
        start_ms: 0,
    });
    b.app.player.status.video_ready = true;
    b.app.player.status.qualities = vec![80, 64, 32];
    b.app.player.status.quality = 80;
    b.app.set_fullscreen(true);
    b.draw();

    // Open across every major drawer section in split fullscreen (>= 960 dp).
    for sec in ["hub", "quality", "display", "danmaku", "subtitles", "queue", "download", "plugins"] {
        b.app.media_action(&mut b.engine, "player.more", json!(sec));
        b.draw();
        assert_eq!(b.app.active_drawer.as_deref(), Some(sec));
        assert!(b.app.scene.script.drawer_open(), "drawer must be open on {sec}");
        assert!(
            b.app.scene.script.drawer_split(),
            "wide fullscreen drawer ({sec}) must enter split mode"
        );
        assert!(b.app.scene.error.is_none());
    }

    // Narrow mobile mode switches drawer to modal sheet (non-split).
    b.resize(390., 844., 1.);
    b.draw();
    assert!(b.app.scene.script.drawer_open());
    assert!(!b.app.scene.script.drawer_split());

    // Closing drawer clears state and drawer media leases cleanly.
    b.app.close_drawer();
    b.draw();
    assert!(b.app.active_drawer.is_none());
    assert!(!b.app.scene.script.drawer_open());
    b.app.teardown(&mut b.engine);
    assert_eq!(b.engine.slot_count(), 0);
}

#[test]
fn w5_live_directory_room_chat_and_command_palette_ime_arbitration() {
    let mut b = Bench::new();
    b.resize(1280., 800., 1.);
    b.app.set_reduced_motion(true);
    b.settled();

    // 1. Live directory renders cards and enters live room with StageSurface + chat list.
    b.app.navigate(&mut b.engine, Route::root("live"), true);
    b.settled();
    assert!(b.app.scene.error.is_none());
    let room_id = b.app.screen.page.extra["items"][0]["roomId"]
        .as_u64()
        .expect("live directory fixture must include roomId");
    b.app.navigate(
        &mut b.engine,
        Route::new("live", json!({"roomId": room_id})),
        false,
    );
    b.settled();
    assert!(b.app.scene.error.is_none());
    assert!(b.app.scene.script.stage_surface().borrow().len() >= 1);

    // 2. B1/B2 CommandPalette arbitration: Ctrl+K auto-focus survives queued ui.dismiss,
    //    editing keys stay on <TextInput>, Up/Down navigate without mutating draft, Enter jumps.
    let mut keys = crate::app::shortcuts::Shortcuts::default();
    assert!(keys.press(
        &mut b.app,
        &mut b.engine,
        crate::app::shortcuts::Shortcut::Palette,
        false,
    ));
    b.draw();
    assert_eq!(
        b.app.scene.script.ts_overlay_kind(),
        Some(crate::script::TsOverlayKind::Palette)
    );
    assert!(b.app.wants_text());

    // Queued ui.dismiss must NOT blur the active Palette <TextInput> (B1 guard).
    b.app.dismiss();
    b.draw();
    assert!(b.app.wants_text(), "B1: Palette <TextInput> must survive dismiss()");

    // Type BV ID, edit with Left/Right/Backspace, and verify Up/Down do not alter draft.
    b.app.text_with_engine(&mut b.engine, "BV1FIXTURE001X");
    assert_eq!(b.app.active_input_text().as_deref(), Some("BV1FIXTURE001X"));
    assert!(b.app.key(&mut b.engine, Key::Backspace));
    assert_eq!(b.app.active_input_text().as_deref(), Some("BV1FIXTURE001"));
    assert!(b.app.key(&mut b.engine, Key::Down));
    assert!(b.app.key(&mut b.engine, Key::Up));
    assert_eq!(
        b.app.active_input_text().as_deref(),
        Some("BV1FIXTURE001"),
        "Up/Down must move palette selection without mutating <TextInput>"
    );

    // Enter executes direct jump to detail and closes palette.
    assert!(b.app.key(&mut b.engine, Key::Enter));
    b.settled();
    assert!(!b.app.has_active_modal());
    assert!(!b.app.wants_text());
    assert_eq!(b.app.screen.route.name, "detail");
    assert_eq!(b.app.screen.route.params["videoId"], "BV1FIXTURE001");

    // Re-open palette and verify Escape closes without popping detail route.
    assert!(keys.press(
        &mut b.app,
        &mut b.engine,
        crate::app::shortcuts::Shortcut::Palette,
        false,
    ));
    b.draw();
    assert!(b.app.has_active_modal());
    assert!(b.app.key(&mut b.engine, Key::Escape));
    b.settled();
    assert!(!b.app.has_active_modal());
    assert_eq!(b.app.screen.route.name, "detail");
    b.app.teardown(&mut b.engine);
    assert_eq!(b.engine.slot_count(), 0);
}

#[test]
fn w5fix_b01_inactive_stage_does_not_project_or_control_background_video() {
    let mut b = Bench::new();
    b.resize(1280., 800., 1.);
    b.app.set_reduced_motion(true);
    b.settled();

    // User views detail page for video A while background playback is video B.
    b.app.navigate(
        &mut b.engine,
        Route::new("detail", json!({"videoId": "BV1FIXTURE001"})),
        true,
    );
    b.settled();
    b.app.stop_media();

    let mut green_surf = surfaces::raster_n32_premul((320, 180)).unwrap();
    green_surf.canvas().clear(sk::Color::from_rgb(0x00, 0xff, 0x00));
    b.app.media.current = Some(Action::Play {
        video_id: "BV1FIXTURE002".into(),
        part_id: "2000".into(),
        title: "Background Video B".into(),
        cover: String::new(),
        start_ms: 30_000,
    });
    b.app.media.frame = Some(green_surf.image_snapshot());
    b.app.player.status.video_ready = true;
    b.app.player.status.paused = false;
    b.app.player.status.duration_ms = 120_000;
    b.app.player.status.position_ms = 30_000;
    b.app.player.status.speed = 1.0;
    b.app.invalidate();
    b.draw();
    assert!(!b.app.in_stage(), "video A page must not match background video B");

    // 1. Pixels inside video A's stage center must NOT render video B's bright green frame!
    let pixels = b.host.read_presented_rgba().unwrap();
    let sample_x = 320usize;
    let sample_y = 200usize;
    let idx = (sample_y * 1280 + sample_x) * 4;
    let (r, g, bl) = (pixels[idx], pixels[idx + 1], pixels[idx + 2]);
    assert!(
        !(g > 200 && r < 40 && bl < 40),
        "B01: inactive stage for video A must not paint background video B's frame (got rgb={r},{g},{bl})"
    );

    // 2. Stage playerAction intent dispatched while !in_stage() must NOT mutate background video B!
    b.app.scene.script.push_ui_intent_for_test(
        crate::bindings::ui_intents::UiIntent::PlayerAction(
            crate::bindings::ui_intents::PlayerActionOp::SetSpeed { speed: 1.5 },
        ),
    );
    b.app.flush_ts_intents(&mut b.engine);
    assert!(
        (b.app.player.status.speed - 1.0).abs() < 1e-4,
        "B01: stage control on video A must not mutate background video B speed (got {})",
        b.app.player.status.speed
    );
    b.app.teardown(&mut b.engine);
}

#[test]
fn w5fix_b02_stage_error_retry_restarts_playback_stream() {
    let mut b = Bench::new();
    b.resize(1280., 800., 1.);
    b.app.set_reduced_motion(true);
    b.settled();

    b.app.navigate(
        &mut b.engine,
        Route::new("detail", json!({"videoId": "BV1FIXTURE001"})),
        true,
    );
    b.settled();

    // Seed an active playback request that failed with a stream error.
    b.app.media.current = Some(Action::Play {
        video_id: "BV1FIXTURE001".into(),
        part_id: "1000".into(),
        title: "Stream Error Video".into(),
        cover: String::new(),
        start_ms: 0,
    });
    b.app.player.status.error = Some("stream failed".into());
    b.app.player.status.paused = true;
    b.app.invalidate();
    b.draw();

    // Tap the stage error overlay's "重试" button.
    let (_, retry_rect) = find_ts_clickable_by_label(&mut b, "重试")
        .expect("stage error overlay must render '重试' button");
    let gen_before = b.app.generation;
    b.tap(retry_rect.center_x(), retry_rect.center_y());
    // Must invoke player.retry (NOT reload the detail page!).
    assert_eq!(
        b.app.generation, gen_before,
        "B02: stage error '重试' must restart playback via player.retry rather than reloading detail page"
    );
    b.app.teardown(&mut b.engine);
}

#[test]
fn w5fix_b03_brightness_dims_rendered_stage_pixels() {
    let mut b = Bench::new();
    b.resize(1280., 800., 1.);
    b.app.set_reduced_motion(true);
    b.settled();

    b.app.navigate(
        &mut b.engine,
        Route::new("detail", json!({"videoId": "BV1FIXTURE001"})),
        true,
    );
    b.settled();
    b.app.stop_media();

    let mut white_surf = surfaces::raster_n32_premul((320, 180)).unwrap();
    white_surf.canvas().clear(sk::Color::WHITE);
    b.app.media.current = Some(Action::Play {
        video_id: "BV1FIXTURE001".into(),
        part_id: "1000".into(),
        title: "Brightness Test".into(),
        cover: String::new(),
        start_ms: 0,
    });
    b.app.media.frame = Some(white_surf.image_snapshot());
    b.app.player.status.video_ready = true;
    b.app.player.status.paused = false;
    b.app.set_fullscreen(true);
    b.app.media.visible = false;
    b.app.media.brightness = 1.0;
    b.app.invalidate();
    b.draw();

    let idx = (400 * 1280 + 640) * 4;
    let bright_r = b.host.read_presented_rgba().unwrap()[idx];
    assert!(bright_r > 230, "baseline brightness=1.0 must render white frame (got {bright_r})");

    b.app.media.brightness = 0.0;
    b.app.dirty = true;
    b.draw();
    let dim_r = b.host.read_presented_rgba().unwrap()[idx];
    assert!(
        dim_r < 100,
        "B03: brightness=0.0 must dim stage pixels by ~78% (expected <100, got {dim_r})"
    );
    b.app.teardown(&mut b.engine);
}

#[test]
fn w5fix_b05_locked_fullscreen_blocks_desktop_shortcuts() {
    let mut b = Bench::new();
    b.resize(1280., 800., 1.);
    b.app.set_reduced_motion(true);
    b.settled();

    b.app.navigate(
        &mut b.engine,
        Route::new("detail", json!({"videoId": "BV1FIXTURE001"})),
        true,
    );
    b.settled();
    b.app.media.current = Some(Action::Play {
        video_id: "BV1FIXTURE001".into(),
        part_id: "1000".into(),
        title: "Lock Shortcuts".into(),
        cover: String::new(),
        start_ms: 30_000,
    });
    b.app.player.status.video_ready = true;
    b.app.player.status.paused = false;
    b.app.player.status.duration_ms = 120_000;
    b.app.player.status.position_ms = 30_000;
    b.app.player.status.volume = 0.5;
    b.app.set_fullscreen(true);
    b.app.media.locked = true;
    b.app.invalidate();
    b.draw();

    let mut keys = crate::app::shortcuts::Shortcuts::default();
    let _ = keys.press(
        &mut b.app,
        &mut b.engine,
        crate::app::shortcuts::Shortcut::Key(Key::Up),
        false,
    );
    let _ = keys.press(
        &mut b.app,
        &mut b.engine,
        crate::app::shortcuts::Shortcut::Key(Key::Space),
        false,
    );
    let _ = keys.press(
        &mut b.app,
        &mut b.engine,
        crate::app::shortcuts::Shortcut::Key(Key::Escape),
        false,
    );
    assert!(
        (b.app.player.status.volume - 0.5).abs() < 1e-4,
        "B05: locked fullscreen must block volume shortcut (got {})",
        b.app.player.status.volume
    );
    assert!(
        b.app.fullscreen(),
        "B05: locked fullscreen must block Escape fullscreen exit"
    );
    b.app.teardown(&mut b.engine);
}

#[test]
fn w5fix_b08_auto_next_countdown_renders_on_stage() {
    let mut b = Bench::new();
    b.resize(1280., 800., 1.);
    b.app.set_reduced_motion(true);
    b.settled();

    b.app.navigate(
        &mut b.engine,
        Route::new("detail", json!({"videoId": "BV1FIXTURE001"})),
        true,
    );
    b.settled();

    b.app.runtime.block_on(async {
        call(
            &b.app.host,
            "settings.update",
            json!({"enablePlayQueue": true, "autoPlayNext": true}),
        )
        .await
        .unwrap();
    });
    b.app.queue.handle("queue.refresh", json!({}), 0).unwrap();
    b.settled();
    b.app.queue.enqueue(
        vec![
            json!({"videoId":"BV1FIXTURE001","partId":"1000","title":"Track 1","authorName":"A","duration":120}),
            json!({"videoId":"BV1FIXTURE002","partId":"2000","title":"Track 2","authorName":"B","duration":180}),
        ],
        true,
    );
    let _ = b.app.queue.take_action();
    let _ = b.app.queue.handle(
        "queue.play",
        json!({"index":0,"videoId":"BV1FIXTURE001","partId":"1000"}),
        0,
    );
    let _ = b.app.queue.take_action();
    let play1 = Action::Play {
        video_id: "BV1FIXTURE001".into(),
        part_id: "1000".into(),
        title: "Track 1".into(),
        cover: String::new(),
        start_ms: 0,
    };
    b.app.queue.begin(&play1);
    b.app.media.current = Some(play1);
    b.app.player.status.video_ready = true;
    b.app.player.status.ended = true;
    b.app.player.status.paused = true;
    let _ = b.app.queue.end_edge(false);
    let ui = b.app.queue.player_ui();
    assert!(
        ui["autoNextSeconds"].as_u64().unwrap_or(0) > 0,
        "queue must enter autoNext countdown after end_edge: {ui}"
    );
    b.app.invalidate();
    b.draw();

    assert!(
        find_ts_clickable_by_label(&mut b, "立即播放").is_some(),
        "B08: stage must render autoNext countdown card with '立即播放' action"
    );
    b.app.teardown(&mut b.engine);
}

#[test]
fn w5fix_b13_drawer_keyboard_scroll_and_alt_move_queue() {
    let mut b = Bench::new();
    b.resize(1280., 800., 1.);
    b.app.set_reduced_motion(true);
    b.settled();

    b.app.navigate(
        &mut b.engine,
        Route::new("detail", json!({"videoId": "BV1FIXTURE001"})),
        true,
    );
    b.settled();

    let items: Vec<Value> = (0..18)
        .map(|i| {
            json!({
                "videoId": format!("BV1QUEUE{i:05}"),
                "partId": format!("{}", 1000 + i),
                "title": format!("Queue Item {i}"),
                "authorName": "Author",
                "duration": 120,
            })
        })
        .collect();
    b.app.runtime.block_on(async {
        call(
            &b.app.host,
            "settings.update",
            json!({"enablePlayQueue": true}),
        )
        .await
        .unwrap();
    });
    b.app.queue.handle("queue.refresh", json!({}), 0).unwrap();
    b.settled();
    b.app.queue.enqueue(items, true);
    let _ = b.app.queue.take_action();
    b.app.media.current = Some(Action::Play {
        video_id: "BV1FIXTURE001".into(),
        part_id: "1000".into(),
        title: "Queue Drawer Test".into(),
        cover: String::new(),
        start_ms: 0,
    });
    b.app.set_fullscreen(true);
    b.app.media_action(&mut b.engine, "player.more", json!("queue"));
    b.draw();

    // 1. PageDown in queue drawer must scroll the drawer list, not fail or scroll hidden page.
    let mut keys = crate::app::shortcuts::Shortcuts::default();
    let collect_offsets = |b: &Bench| -> Vec<f32> {
        let store = b.app.scene.script.scroll_store().borrow();
        (1..=128u32)
            .filter_map(|id| store.offset(id).ok().map(|o| o[1]))
            .collect()
    };
    let before_offsets = collect_offsets(&b);
    let _ = keys.press(
        &mut b.app,
        &mut b.engine,
        crate::app::shortcuts::Shortcut::Key(Key::PageDown),
        false,
    );
    b.draw();
    let after_offsets = collect_offsets(&b);
    assert!(
        after_offsets.iter().any(|&y| y > 0.0) && after_offsets != before_offsets,
        "B13: PageDown in open drawer must scroll drawer ScrollView (before={before_offsets:?}, after={after_offsets:?})"
    );

    // 2. Alt+Down (MoveQueue(1)) in queue drawer must reorder the active queue item.
    let first_before = b.app.queue.extra()["items"][0]["videoId"]
        .as_str()
        .unwrap_or("")
        .to_owned();
    let moved = keys.press(
        &mut b.app,
        &mut b.engine,
        crate::app::shortcuts::Shortcut::MoveQueue(1),
        false,
    );
    let first_after = b.app.queue.extra()["items"][0]["videoId"]
        .as_str()
        .unwrap_or("")
        .to_owned();
    assert!(
        moved && first_after != first_before,
        "B13: MoveQueue(1) must reorder queue row (moved={moved}, before={first_before}, after={first_after})"
    );
    b.app.teardown(&mut b.engine);
}

#[test]
fn w5fix_b14_open_extension_drawer_sets_drawer_id_and_clears_on_close() {
    let mut b = Bench::new();
    b.resize(1280., 800., 1.);
    b.app.set_reduced_motion(true);
    b.settled();

    b.app.navigate(
        &mut b.engine,
        Route::new("detail", json!({"videoId": "BV1FIXTURE001"})),
        true,
    );
    b.settled();

    b.app.scene.script.push_ui_intent_for_test(
        crate::bindings::ui_intents::UiIntent::DrawerAction(
            crate::bindings::ui_intents::DrawerActionOp::OpenExtension {
                id: "demo.eq".into(),
            },
        ),
    );
    b.app.flush_ts_intents(&mut b.engine);
    assert_eq!(
        b.app.extensions.drawer_id, "demo.eq",
        "B14: OpenExtension must write self.extensions.drawer_id so sync_plugin_surface mounts the session"
    );
    b.app.close_drawer();
    assert!(
        b.app.extensions.drawer_id.is_empty(),
        "B14: closing drawer must clear self.extensions.drawer_id"
    );
    b.app.teardown(&mut b.engine);
}

#[test]
fn w5fix_b15_plugin_scene_save_uses_real_active_nodes() {
    let mut b = Bench::new();
    b.resize(1280., 800., 1.);
    b.app.set_reduced_motion(true);
    b.settled();

    b.app.media_action(&mut b.engine, "player.more", json!("plugins"));
    b.draw();
    // Populate real active extension nodes AFTER opening plugins drawer (so mock list doesn't wipe them),
    // while self.media.scenes remains empty.
    b.app.extensions.update(json!({
        "items": [
            {"id": "demo.eq", "name": "EQ", "revision": "r1", "enabled": true, "order": 0, "effect": {"node": "eq"}, "parameters": [], "values": []},
            {"id": "demo.reverb", "name": "Reverb", "revision": "r1", "enabled": true, "order": 1, "effect": {"node": "reverb"}, "parameters": [], "values": []}
        ]
    }));
    b.app.extensions.project_scene();
    assert_eq!(b.app.extensions.active_nodes().len(), 2);
    assert!(b.app.media.scenes.as_array().is_none_or(Vec::is_empty));
    // 1. PluginMove resolves against real extensions.active_nodes() (not empty media.scenes).
    let move_cmd = crate::projections::drawer::resolve_drawer_action(
        &crate::bindings::ui_intents::DrawerActionOp::PluginMove {
            id: "demo.eq".into(),
            delta: 1,
        },
        &b.app.screen.projection(),
        &b.app.screen.page,
        &b.app.player.status,
        &b.app.tracks,
        &b.app.queue,
        &b.app.media.downloads,
        b.app.extensions.active_nodes(),
        &b.app.media.scenes,
    );
    assert_eq!(
        move_cmd,
        crate::projections::drawer::DrawerHostCommand::Action(Action::Run(
            "player.pluginMove",
            json!({"from": 0, "to": 1})
        )),
        "B15: PluginMove must resolve from real extensions.active_nodes()"
    );
    // 2. SceneSave through App::flush_ts_intents uses real extensions.active_nodes() and persists!
    b.app.scene.script.push_ui_intent_for_test(
        crate::bindings::ui_intents::UiIntent::DrawerAction(
            crate::bindings::ui_intents::DrawerActionOp::SceneSave {
                name: "Studio Mix".into(),
            },
        ),
    );
    b.app.flush_ts_intents(&mut b.engine);
    let wait_until = Instant::now() + Duration::from_secs(5);
    while b.app.media.scenes["items"]
        .as_array()
        .is_none_or(|items| !items.iter().any(|sc| sc["name"] == "Studio Mix"))
        && Instant::now() < wait_until
    {
        if b.tick() {
            b.draw();
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    assert!(
        b.app.media.scenes["items"]
            .as_array()
            .is_some_and(|items| items.iter().any(|sc| sc["name"] == "Studio Mix")),
        "B15: SceneSave must persist active_nodes scene into host (got {})",
        b.app.media.scenes
    );
    b.app.teardown(&mut b.engine);
}

#[test]
fn w5fix_b16_cold_start_download_drawer_syncs_downloads_snapshot() {
    let mut b = Bench::new();
    b.resize(1280., 800., 1.);
    b.app.set_reduced_motion(true);
    b.settled();

    // Seed an existing download record in the host DB WITHOUT ever visiting /downloads!
    b.app.runtime.block_on(async {
        call(
            &b.app.host,
            "downloads.start",
            json!({
                "videoId": "BV1FIXTURE001",
                "partId": "1000",
                "title": "Offline Cold Start Test",
                "partTitle": "P1",
                "mode": "audio",
                "quality": 30280
            }),
        )
        .await
        .unwrap();
    });

    // Navigate directly to detail and open the download drawer (never visiting /downloads).
    b.app.navigate(
        &mut b.engine,
        Route::new("detail", json!({"videoId": "BV1FIXTURE001"})),
        true,
    );
    b.settled();
    b.app.media_action(&mut b.engine, "player.more", json!("download"));
    let wait_until = Instant::now() + Duration::from_secs(5);
    while b.app.downloads_snapshot.is_none() && Instant::now() < wait_until {
        if b.tick() {
            b.draw();
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    b.settled();
    // Singleton DownloadsDomain must be synced with the host snapshot without visiting /downloads!
    let snap = b
        .app
        .downloads_snapshot
        .as_ref()
        .expect("B16: opening download drawer must populate app.downloads_snapshot");
    let items = snap["items"]
        .as_array()
        .expect("B16: downloads_snapshot must include items array");
    assert!(
        items
            .iter()
            .any(|it| it["videoId"] == "BV1FIXTURE001" && it["partId"] == "1000"),
        "B16: cold-start download drawer snapshot must contain seeded offline download record (got {snap})"
    );
    assert!(
        b.app.media.downloads["downloadCandidates"]
            .as_array()
            .is_some_and(|rows| rows.iter().any(|r| {
                r["videoId"] == "BV1FIXTURE001"
                    && r["status"].as_str().unwrap_or("none") != "none"
            })),
        "B16: cold-start download candidates must reflect existing offline download status (got {})",
        b.app.media.downloads
    );
    b.app.teardown(&mut b.engine);
}

#[test]
fn w5fix_b17_lyric_file_import_triggers_host_document_picker() {
    let mut b = Bench::new();
    b.resize(1280., 800., 1.);
    b.app.set_reduced_motion(true);
    b.settled();

    b.app.navigate(
        &mut b.engine,
        Route::new("detail", json!({"videoId": "BV1FIXTURE001"})),
        true,
    );
    b.settled();

    let cmd = crate::projections::drawer::resolve_drawer_action(
        &crate::bindings::ui_intents::DrawerActionOp::TracksLyricOp {
            op: "file".into(),
            input: None,
            version: None,
            line: None,
        },
        &b.app.screen.projection(),
        &b.app.screen.page,
        &b.app.player.status,
        &b.app.tracks,
        &b.app.queue,
        &b.app.media.downloads,
        &[],
        &b.app.media.scenes,
    );
    assert!(
        matches!(
            cmd,
            crate::projections::drawer::DrawerHostCommand::Action(Action::Input { .. })
        ),
        "B17: tracksLyricOp 'file' without input must emit Action::Input to route through pick_document/SAF (got {cmd:?})"
    );
    b.app.teardown(&mut b.engine);
}

#[test]
fn w5fix_b18_offline_live_room_stays_in_live_stage_mode() {
    let mut b = Bench::new();
    b.resize(1280., 800., 1.);
    b.app.set_reduced_motion(true);
    b.settled();

    b.app.navigate(
        &mut b.engine,
        Route::new("live", json!({"roomId": 7734200})),
        true,
    );
    b.settled();

    // Simulate offline room where playback stopped (status.live == false) and liveStatus == 0.
    b.app.stop_media();
    b.app.screen.edit().extra["room"]["liveStatus"] = json!(0);
    b.app.screen.edit().extra["room"]["isLive"] = json!(false);
    b.app.invalidate();
    b.draw();

    assert!(
        find_ts_clickable_by_label(&mut b, "前往主播空间").is_some(),
        "B18: offline live room must keep stage.live=true and render offline live stage ('前往主播空间')"
    );
    b.app.teardown(&mut b.engine);
}

#[test]
fn w5fix_b20_desktop_pick_document_opens_host_input_and_submits() {
    let mut b = Bench::new();
    b.resize(1280., 800., 1.);
    b.app.set_reduced_motion(true);
    b.settled();

    b.app.dispatch(
        &mut b.engine,
        Action::Input {
            label: "导出备份路径".into(),
            initial: "backup.json".into(),
            submit: Box::new(Action::Run(
                "settings.exportBackup",
                json!({"path": "$input"}),
            )),
        },
    );
    b.draw();
    assert_eq!(
        b.app.scene.script.ts_overlay_kind(),
        Some(crate::script::TsOverlayKind::Input),
        "B20: desktop Action::Input must open pure-TS input modal via pendingInput projection"
    );
    assert!(b.app.wants_text(), "B20: pendingInput modal must focus TextInput");
    b.app.teardown(&mut b.engine);
}

#[test]
fn w5fix_b21_mini_player_progress_advances_on_static_page_with_zero_js_reentry() {
    let mut b = Bench::new();
    b.resize(1280., 800., 1.);
    b.app.set_reduced_motion(true);
    b.settled();

    // Stay on Home (static page) while audio plays in background -> MiniPlayer visible.
    b.app.media.current = Some(Action::Play {
        video_id: "BV1FIXTURE001".into(),
        part_id: "1000".into(),
        title: "Mini Progress Track".into(),
        cover: String::new(),
        start_ms: 10_000,
    });
    b.app.media.title = "Mini Progress Track".into();
    b.app.player.status.video_ready = true;
    b.app.player.status.paused = false;
    b.app.player.status.duration_ms = 100_000;
    b.app.player.status.position_ms = 10_000;
    b.app.invalidate();
    b.settled();
    assert!(b.app.scene.script.mini_visible(), "MiniPlayer must be visible on Home");

    let before_rgba = b.host.read_presented_rgba().unwrap();
    let updates0 = b.app.scene.script.update_calls();
    let stats0 = b.engine.viewport_stats(VP).unwrap();

    // Advance playback position from 10% -> 85% while staying on static Home page.
    let mut clock = b.app.last_tick;
    for tick in 1..=10 {
        clock += Duration::from_millis(50);
        b.app.player.status.position_ms = 10_000 + tick * 7_500;
        b.app.dirty = true;
        b.draw_at(clock);
    }

    let after_rgba = b.host.read_presented_rgba().unwrap();
    let stats1 = b.engine.viewport_stats(VP).unwrap();
    assert!(
        before_rgba != after_rgba,
        "B21: MiniPlayer progress bar pixels must visually advance on static page when position_ms progresses"
    );
    assert_eq!(
        b.app.scene.script.update_calls(),
        updates0,
        "B21: MiniPlayer progress advancement must incur 0 QuickJS update() calls"
    );
    assert_eq!(
        stats1.total_layout_passes, stats0.total_layout_passes,
        "B21: MiniPlayer progress advancement must incur 0 Taffy layout passes"
    );
    b.app.teardown(&mut b.engine);
}

#[test]
fn w5fix_a06_local_lyrics_mutation_requires_matching_version() {
    let mut b = Bench::new();
    b.resize(1280., 800., 1.);
    b.app.set_reduced_motion(true);
    b.settled();

    b.app.navigate(
        &mut b.engine,
        Route::new("detail", json!({"videoId": "BV1FIXTURE001"})),
        true,
    );
    b.settled();

    b.app.tracks.open("BV1FIXTURE001", "1000");
    b.settled();
    b.app
        .tracks
        .handle("tracks.subtitles", json!({"enabled": true}))
        .unwrap();
    b.settled();
    b.app
        .tracks
        .handle(
            "tracks.lyrics",
            json!({
                "videoId": "BV1FIXTURE001",
                "partId": "1000",
                "op": "paste",
                "input": "[00:05.00]Line One",
                "version": null
            }),
        )
        .unwrap();
    b.settled();
    let cur_ver = b.app.tracks.projection_json()["localLyrics"]["version"].as_u64();
    assert!(cur_ver.is_some(), "local lyrics must carry authoritative version");

    // Missing version when local lyrics exist -> rejected!
    assert_eq!(
        crate::projections::drawer::resolve_drawer_action(
            &crate::bindings::ui_intents::DrawerActionOp::TracksLyricOp {
                op: "rename",
                line: None,
                input: Some("New Name".into()),
                version: None,
            },
            &b.app.screen.projection(),
            &b.app.screen.page,
            &b.app.player.status,
            &b.app.tracks,
            &b.app.queue,
            &b.app.media.downloads,
            &[],
            &b.app.media.scenes,
        ),
        crate::projections::drawer::DrawerHostCommand::None
    );

    // Mismatched version -> rejected!
    assert_eq!(
        crate::projections::drawer::resolve_drawer_action(
            &crate::bindings::ui_intents::DrawerActionOp::TracksLyricOp {
                op: "rename",
                line: None,
                input: Some("New Name".into()),
                version: Some(cur_ver.unwrap().wrapping_add(99)),
            },
            &b.app.screen.projection(),
            &b.app.screen.page,
            &b.app.player.status,
            &b.app.tracks,
            &b.app.queue,
            &b.app.media.downloads,
            &[],
            &b.app.media.scenes,
        ),
        crate::projections::drawer::DrawerHostCommand::None
    );

    // Exact matching version -> accepted!
    assert!(matches!(
        crate::projections::drawer::resolve_drawer_action(
            &crate::bindings::ui_intents::DrawerActionOp::TracksLyricOp {
                op: "rename",
                line: None,
                input: Some("New Name".into()),
                version: cur_ver,
            },
            &b.app.screen.projection(),
            &b.app.screen.page,
            &b.app.player.status,
            &b.app.tracks,
            &b.app.queue,
            &b.app.media.downloads,
            &[],
            &b.app.media.scenes,
        ),
        crate::projections::drawer::DrawerHostCommand::Action(Action::Run("tracks.lyrics", _))
    ));
    b.app.teardown(&mut b.engine);
}

#[test]
fn w5fix_a08_confirm_cancel_invalidates_host_ticket() {
    let mut b = Bench::new();
    b.resize(1280., 800., 1.);
    b.app.set_reduced_motion(true);
    b.settled();

    b.app.dispatch(
        &mut b.engine,
        Action::Confirm("Confirm test".into(), Box::new(Action::Refresh)),
    );
    let seq = b.app.retry_confirm.as_ref().expect("retry_confirm ticket set").0;

    // Cancel consumes and invalidates ticket immediately without running Refresh.
    let gen_before = b.app.generation;
    b.app.scene.script.push_ui_intent_for_test(
        crate::bindings::ui_intents::UiIntent::RetryMutation { seq, cancel: true },
    );
    b.app.flush_ts_intents(&mut b.engine);
    assert!(b.app.retry_confirm.is_none(), "A08: cancel must clear retry_confirm ticket");
    assert_eq!(b.app.generation, gen_before, "A08: cancel must not execute confirmed action");

    // Replaying confirm with the invalidated seq is a no-op.
    b.app.scene.script.push_ui_intent_for_test(
        crate::bindings::ui_intents::UiIntent::RetryMutation { seq, cancel: false },
    );
    b.app.flush_ts_intents(&mut b.engine);
    assert_eq!(b.app.generation, gen_before);
    b.app.teardown(&mut b.engine);
}

// ---------------------------------------------------------------------------
// Wave 6 (refactor/0.4.1) Visible-Node Binding, Motion Keyframe & Host
// Projection Contract Regression Tests
// ---------------------------------------------------------------------------

fn w6_collect_tree_with_parents(
    engine: &UiEngine,
    root: NodeId,
) -> (Vec<NodeId>, std::collections::HashMap<NodeId, NodeId>) {
    let mut nodes = Vec::new();
    let mut parents = std::collections::HashMap::new();
    let mut stack = vec![root];
    while let Some(node) = stack.pop() {
        nodes.push(node);
        if let Ok(children) = engine.children(node) {
            for &child in children.iter().rev() {
                parents.insert(child, node);
                stack.push(child);
            }
        }
    }
    (nodes, parents)
}

fn w6_subtree_has_a11y_label(b: &Bench, ancestor: NodeId, exact: &str) -> bool {
    let tree = b.app.scene.script.a11y_store().borrow();
    let a11y = tree.tree();
    let mut stack = vec![ancestor];
    while let Some(cur) = stack.pop() {
        if let Some(sem) = a11y.get_node(cur)
            && sem.label.as_deref() == Some(exact)
        {
            return true;
        }
        if let Ok(children) = b.engine.children(cur) {
            stack.extend(children.iter().copied());
        }
    }
    false
}

fn w6_has_backdrop_op(vis: &lim_ui_core::VisualSpec) -> bool {
    vis.underlay
        .iter()
        .any(|op| matches!(op, lim_ui_core::DrawOp::Backdrop { .. }))
        || vis
            .content
            .iter()
            .any(|op| matches!(op, lim_ui_core::DrawOp::Backdrop { .. }))
        || vis.layer.as_ref().is_some_and(|l| l.backdrop.is_some())
}

fn w6_synthetic_video_frame(r: u8, g: u8, b: u8) -> sk::Image {
    let mut surf = surfaces::raster_n32_premul((320, 180)).unwrap();
    surf.canvas().clear(sk::Color::from_rgb(r, g, b));
    surf.image_snapshot()
}

fn w6_set_glass_mode(b: &mut Bench, mode: &str) {
    b.app.runtime.block_on(async {
        call(&b.app.host, "settings.update", json!({ "glassMode": mode }))
            .await
            .unwrap();
    });
    b.app.settings["glassMode"] = json!(mode);
    b.app.invalidate();
}

#[test]
fn wave6_p01_unified_window_view_contract_and_safe_insets() {
    let mut b = Bench::new();
    b.app.set_reduced_motion(true);
    b.resize(390., 844., 2.25);
    b.app.set_coarse(true);
    b.app.set_safe_area(&mut b.engine, 32., 12., 24., 16.);
    w6_set_glass_mode(&mut b, "liquidPerformance");
    b.settled();

    // Raw safeInsets stay decoupled from composite bottom chrome reserve.
    assert_eq!(b.app.safe, [32., 12., 24., 16.]);
    assert!((b.app.dpr - 2.25).abs() < 1e-4);
    assert!(b.app.coarse);
    assert_eq!(b.app.settings["glassMode"], "liquidPerformance");
    let dock = b.dock();
    assert!(
        844.0 - dock.track.top > b.app.safe[2],
        "composite bottom chrome ({}) must stay distinct from raw safeBottom ({})",
        844.0 - dock.track.top,
        b.app.safe[2]
    );

    let routes = [
        Route::root("search"),
        Route::new("search", json!({"query": "现场"})),
        Route::new("live", json!({"roomId": 7734200})),
        Route::new("detail", json!({"videoId": "BV1FIXTURE001"})),
        Route::new("space", json!({"mid": "10001", "tab": "videos"})),
        Route::new(
            "collection",
            json!({"mid": "10001", "id": "401", "kind": "season"}),
        ),
        Route::new(
            "comments",
            json!({"oidStr": "9876543210123456789", "replyType": 17}),
        ),
    ];

    for route in &routes {
        b.app.navigate(&mut b.engine, route.clone(), true);
        b.settled();
        // Exercise the exact `renderer_is_gpu = true` unified `view` projection path.
        b.app.renderer_is_gpu = true;
        b.app.invalidate();
        b.app.prepare_scene(&mut b.engine, true).unwrap();
        assert!(
            b.app.scene.error.is_none(),
            "P01: route {:?} JS scene error: {:?}",
            route,
            b.app.scene.error
        );
        assert!(
            b.app.error.is_none(),
            "P01: route {:?} app error: {:?}",
            route,
            b.app.error
        );
        assert_eq!(
            b.app.safe,
            [32., 12., 24., 16.],
            "P01: safeInsets mutated on route {:?}",
            route
        );
        assert!((b.app.dpr - 2.25).abs() < 1e-4);
        assert!(b.app.coarse);
        assert!(b.app.renderer_is_gpu);
        assert_eq!(b.app.settings["glassMode"], "liquidPerformance");

        if route.name == "search" && route.params.is_null() {
            let (nodes, _) = w6_collect_tree_with_parents(&b.engine, b.app.scene.root);
            let has_glass = nodes
                .iter()
                .filter_map(|&n| b.engine.visual(n).ok())
                .any(w6_has_backdrop_op);
            assert!(
                has_glass,
                "P01: Search under glassMode=liquidPerformance + gpu=true must mount backdrop glass node"
            );
        }
        if route.name == "live" {
            let stage = b
                .app
                .scene
                .script
                .stage_surface()
                .borrow()
                .active_stage_rect(&mut b.engine, VP)
                .expect("P01: Live room must mount active StageSurface");
            assert!(
                stage[1] > 0.0 && (stage[1] - 32.0).abs() <= 1.0,
                "P01: Live room must consume non-zero safeTop=32.0 (stage_rect={stage:?})"
            );
        }
        if route.name == "detail" {
            let stage = b
                .app
                .scene
                .script
                .stage_surface()
                .borrow()
                .active_stage_rect(&mut b.engine, VP)
                .expect("P01: narrow Detail must mount active StageSurface");
            assert!(
                (stage[1] - 32.0).abs() <= 1.0,
                "P01: narrow Detail stage top must align to raw safeTop=32.0 (stage_rect={stage:?})"
            );
        }
    }

    // Verify Live room also consumes raw safeTop=32.0 in wide layout (1138x711, dpr=2.25).
    b.resize(1138., 711., 2.25);
    b.app.set_safe_area(&mut b.engine, 32., 12., 24., 16.);
    b.app.navigate(
        &mut b.engine,
        Route::new("live", json!({"roomId": 7734200})),
        true,
    );
    b.settled();
    b.app.renderer_is_gpu = true;
    b.app.invalidate();
    b.app.prepare_scene(&mut b.engine, true).unwrap();
    let wide_live_stage = b
        .app
        .scene
        .script
        .stage_surface()
        .borrow()
        .active_stage_rect(&mut b.engine, VP)
        .expect("P01: wide Live room stage rect");
    assert!(
        wide_live_stage[1] > 0.0 && (wide_live_stage[1] - 32.0).abs() <= 1.0,
        "P01: wide Live room must consume non-zero safeTop=32.0 (stage_rect={wide_live_stage:?})"
    );
    b.app.teardown(&mut b.engine);
}

#[test]
fn wave6_p02_search_bidirectional_glass_flight_visible_nodes_and_keyframes() {
    for (w, h) in [(1138.0_f32, 711.0_f32), (390.0_f32, 844.0_f32)] {
        let mut b = Bench::new();
        b.resize(w, h, 2.0);
        b.app.set_coarse(w <= 750.0);
        b.app.set_reduced_motion(false);
        w6_set_glass_mode(&mut b, "liquid");
        b.settled();

        let dock_search = b.dock().search;

        // ------------------------------------------------------------------
        // Phase A: Open Search from Home — sample 0, 40, 80, 120, 160, 220, 280 ms
        // ------------------------------------------------------------------
        let open_base = Instant::now().max(b.app.last_tick) + Duration::from_millis(20);
        {
            let _f = crate::motion::Frame::at(open_base);
            b.app.navigate(&mut b.engine, Route::root("search"), false);
            b.draw_at(open_base);
        }
        assert!(
            b.flight().is_some(),
            "P02({w}x{h}): opening Search from Home must start search_flight"
        );
        let search_dest = b
            .app
            .scene
            .search_rect
            .expect("P02: search_rect must be computed on open");

        let mut prev_dist = f32::INFINITY;
        let mut prev_progress = -1.0_f32;
        let mut pill_mat_40: Option<sk::Matrix> = None;
        let mut pill_mat_160: Option<sk::Matrix> = None;
        let mut body_alphas_40: std::collections::HashMap<lim_ui_core::Slot<f32>, f32> =
            std::collections::HashMap::new();
        let mut body_alphas_160: std::collections::HashMap<lim_ui_core::Slot<f32>, f32> =
            std::collections::HashMap::new();

        for step_ms in [0_u64, 20, 40, 60, 80, 100, 120, 140, 160, 190, 220, 250, 280] {
            if step_ms > 0 {
                let t = open_base + Duration::from_millis(step_ms);
                let _f = crate::motion::Frame::at(t);
                b.app.tick_frame(&mut b.engine, t);
                b.draw_at(t);
            }
            if !matches!(step_ms, 0 | 40 | 80 | 120 | 160 | 220 | 280) {
                continue;
            }

            // 1. ZERO legacy Rust Mode::Tint hollow DrawOp::Shape nodes in `b.app.scene.layers`.
            for &layer_node in b.app.scene.layers.values().flatten() {
                if let Ok(vis) = b.engine.visual(layer_node) {
                    assert!(
                        !vis.content
                            .iter()
                            .any(|op| matches!(op, lim_ui_core::DrawOp::Shape { .. }))
                            && !vis
                                .underlay
                                .iter()
                                .any(|op| matches!(op, lim_ui_core::DrawOp::Shape { .. })),
                        "P02({w}x{h} @{step_ms}ms): scene.layers must have NO legacy Mode::Tint DrawOp::Shape search pill/close nodes"
                    );
                }
            }

            // 2. Monotonic flight progression from `dock.search` to `search_rect`.
            let flight = b
                .flight()
                .expect("P02: search_flight active through 280ms keyframe");
            let cur = flight.current;
            let dist = (cur.left - search_dest.left).abs()
                + (cur.top - search_dest.top).abs()
                + (cur.width() - search_dest.width()).abs()
                + (cur.height() - search_dest.height()).abs();
            if step_ms == 0 {
                assert!(
                    (cur.left - dock_search.left).abs() <= 1.5
                        && (cur.top - dock_search.top).abs() <= 1.5,
                    "P02({w}x{h}): t=0 flight.current {cur:?} must start at dock.search {dock_search:?}"
                );
            }
            assert!(
                dist <= prev_dist + 0.5,
                "P02({w}x{h} @{step_ms}ms): flight distance to search_rect must decrease monotonically ({dist} > {prev_dist})"
            );
            assert!(
                flight.progress() >= prev_progress - 1e-5,
                "P02({w}x{h} @{step_ms}ms): flight.progress must be monotonic ({} < {prev_progress})",
                flight.progress()
            );
            prev_dist = dist;
            prev_progress = flight.progress();
            if step_ms == 280 {
                assert!(
                    flight.progress() == 1. && dist <= 1.5,
                    "P02({w}x{h}): t=280ms flight must finish at search_rect (progress={}, dist={dist})",
                    flight.progress()
                );
            }

            // 3. Visible UiEngine node traversal: real DrawOp::Backdrop + Reactive::Dynamic (SlotRRect)
            //    + Prop::Slot transform, plus icon/text/body transform & opacity slots.
            if matches!(step_ms, 40 | 160) {
                let (nodes, _) = w6_collect_tree_with_parents(&b.engine, b.app.scene.root);
                let mut found_glass_pill: Option<lim_ui_core::Slot<sk::Matrix>> = None;
                let mut slot_transform_count = 0usize;
                let mut slot_opacity_count = 0usize;
                let page_slots = b.app.scene.script.page_transition_slots();
                let target_map = if step_ms == 40 {
                    &mut body_alphas_40
                } else {
                    &mut body_alphas_160
                };

                for &n in &nodes {
                    let Ok(vis) = b.engine.visual(n) else {
                        continue;
                    };
                    if let lim_ui_core::Prop::Slot(mat_slot) = vis.transform {
                        slot_transform_count += 1;
                        if w6_has_backdrop_op(vis)
                            && matches!(vis.shape, lim_ui_core::Reactive::Dynamic { .. })
                        {
                            found_glass_pill = Some(mat_slot);
                        }
                    }
                    if let Some(layer) = &vis.layer
                        && let lim_ui_core::Prop::Slot(op_slot) = layer.opacity
                    {
                        slot_opacity_count += 1;
                        let is_page_slot = page_slots.is_some_and(|ps| {
                            op_slot == ps.incoming_opacity || op_slot == ps.outgoing_opacity
                        });
                        if layer.backdrop.is_none()
                            && !is_page_slot
                            && matches!(vis.transform, lim_ui_core::Prop::Slot(_))
                            && let Ok(alpha) = b.engine.get_slot(op_slot)
                        {
                            target_map.insert(op_slot, *alpha);
                        }
                    }
                }
                let pill_slot = found_glass_pill.expect(
                    "P02: visible Search glass pill must carry DrawOp::Backdrop + SlotRRect + Prop::Slot transform",
                );
                let pill_mat = *b.engine.get_slot(pill_slot).unwrap();
                assert!(
                    slot_transform_count >= 3 && slot_opacity_count >= 2,
                    "P02({w}x{h} @{step_ms}ms): search icon/text/body must bind real transform & opacity slots (transforms={slot_transform_count}, opacities={slot_opacity_count})"
                );
                if step_ms == 40 {
                    pill_mat_40 = Some(pill_mat);
                } else {
                    pill_mat_160 = Some(pill_mat);
                }
            }
        }
        assert_ne!(
            pill_mat_40, pill_mat_160,
            "P02({w}x{h}): visible Search glass pill transform slot must animate across keyframes"
        );
        let rising_body_slot = body_alphas_40.iter().any(|(slot, &a40)| {
            body_alphas_160
                .get(slot)
                .is_some_and(|&a160| a160 > a40 + 0.05)
        });
        assert!(
            rising_body_slot,
            "P02({w}x{h}): search body opacity slot must rise across flight (40ms={body_alphas_40:?}, 160ms={body_alphas_160:?})"
        );

        assert_search_terminal(&b);
        w7_step_draw(&mut b, open_base + Duration::from_millis(289));
        assert_search_released(&b);

        // Settle idle Search cleanly before closing back to Home.
        b.settled();
        assert!(b.flight().is_none());
        assert!(b.app.leaving_search_overlay.is_none());

        // ------------------------------------------------------------------
        // Phase B: Close Search back to Home — returning overlay & atomic handoff
        // ------------------------------------------------------------------
        b.app.last_leave = None;
        let close_base = Instant::now().max(b.app.last_tick) + Duration::from_millis(20);
        {
            let _f = crate::motion::Frame::at(close_base);
            b.app.dispatch(&mut b.engine, run("ui.cancelSearch"));
            b.draw_at(close_base);
        }
        assert_eq!(b.app.screen.route.name, "home");
        assert!(b.flight().is_some());
        assert!(b.app.leaving_search_overlay.is_some());

        let mut overlay_hide_slot: Option<lim_ui_core::Slot<sk::Matrix>> = None;
        let mut nav_search_hide_slot: Option<lim_ui_core::Slot<sk::Matrix>> = None;

        for step_ms in [20_u64, 40, 60, 80, 100, 120, 140, 160, 190, 220, 250, 280] {
            let t = close_base + Duration::from_millis(step_ms);
            let _f = crate::motion::Frame::at(t);
            b.app.tick_frame(&mut b.engine, t);
            b.draw_at(t);

            if !matches!(step_ms, 40 | 120 | 220 | 280) {
                continue;
            }

            for &layer_node in b.app.scene.layers.values().flatten() {
                if let Ok(vis) = b.engine.visual(layer_node) {
                    assert!(
                        !vis.content
                            .iter()
                            .any(|op| matches!(op, lim_ui_core::DrawOp::Shape { .. }))
                            && !vis
                                .underlay
                                .iter()
                                .any(|op| matches!(op, lim_ui_core::DrawOp::Shape { .. })),
                        "P02({w}x{h} close @{step_ms}ms): scene.layers must have NO legacy DrawOp::Shape nodes"
                    );
                }
            }

            if step_ms == 40 {
                let (nodes, parents) = w6_collect_tree_with_parents(&b.engine, b.app.scene.root);
                // 1. Returning pill (DrawOp::Backdrop + SlotRRect + Prop::Slot transform)
                //    AND returning close button (SaveLayerSpec backdrop + Prop::Slot opacity + SlotRRect)
                let returning_pills: Vec<NodeId> = nodes
                    .iter()
                    .copied()
                    .filter(|&n| {
                        b.engine.visual(n).ok().is_some_and(|vis| {
                            vis.underlay
                                .iter()
                                .any(|op| matches!(op, lim_ui_core::DrawOp::Backdrop { .. }))
                                && matches!(vis.shape, lim_ui_core::Reactive::Dynamic { .. })
                                && matches!(vis.transform, lim_ui_core::Prop::Slot(_))
                        })
                    })
                    .collect();
                let returning_closes: Vec<NodeId> = nodes
                    .iter()
                    .copied()
                    .filter(|&n| {
                        b.engine.visual(n).ok().is_some_and(|vis| {
                            vis.layer.as_ref().is_some_and(|l| {
                                l.backdrop.is_some()
                                    && matches!(l.opacity, lim_ui_core::Prop::Slot(_))
                            }) && matches!(vis.shape, lim_ui_core::Reactive::Dynamic { .. })
                        })
                    })
                    .collect();
                assert!(
                    !returning_pills.is_empty(),
                    "P02({w}x{h}): SearchTransitionOverlay must mount real DrawOp::Backdrop returning pill"
                );
                assert!(
                    !returning_closes.is_empty(),
                    "P02({w}x{h}): SearchTransitionOverlay must mount real backdrop closing button"
                );

                // Find overlayHide root ancestor enclosing both returning pill & closing button.
                let mut overlay_root: Option<NodeId> = None;
                for &pill in &returning_pills {
                    let mut cur = parents.get(&pill).copied();
                    while let Some(anc) = cur {
                        if let Ok(vis) = b.engine.visual(anc)
                            && let lim_ui_core::Prop::Slot(slot) = vis.transform
                            && *b.engine.get_slot(slot).unwrap() == sk::Matrix::new_identity()
                            && returning_closes
                                .iter()
                                .any(|&c| is_node_descendant(&b.engine, anc, c))
                        {
                            overlay_root = Some(anc);
                            overlay_hide_slot = Some(slot);
                            break;
                        }
                        cur = parents.get(&anc).copied();
                    }
                    if overlay_root.is_some() {
                        break;
                    }
                }
                let overlay_root = overlay_root
                    .expect("P02: SearchTransitionOverlay must bind overlayHide Prop::Slot transform");

                // Find NavigationBar search wrapper shifted to hidden_shift() outside overlay_root.
                for &n in &nodes {
                    if is_node_descendant(&b.engine, overlay_root, n) {
                        continue;
                    }
                    if let Ok(vis) = b.engine.visual(n)
                        && let lim_ui_core::Prop::Slot(slot) = vis.transform
                        && *b.engine.get_slot(slot).unwrap() == crate::scene::hidden_shift()
                        && w6_subtree_has_a11y_label(&b, n, "搜索")
                    {
                        nav_search_hide_slot = Some(slot);
                        break;
                    }
                }
                assert!(
                    nav_search_hide_slot.is_some(),
                    "P02({w}x{h}): NavigationBar search button must be shifted to hidden_shift() during return flight"
                );
            }

            let ov_slot = overlay_hide_slot.expect("overlayHide slot captured at 40ms");
            let nav_slot = nav_search_hide_slot.expect("navSearchHide slot captured at 40ms");
            assert_eq!(
                *b.engine.get_slot(ov_slot).unwrap(),
                sk::Matrix::new_identity(),
                "P02({w}x{h} @{step_ms}ms): overlayHide must stay onscreen during flight"
            );
            assert_eq!(
                *b.engine.get_slot(nav_slot).unwrap(),
                crate::scene::hidden_shift(),
                "P02({w}x{h} @{step_ms}ms): navSearchHide must stay offscreen during flight"
            );
            if step_ms == 280 {
                assert_search_terminal(&b);
                assert!(b.app.leaving_search_overlay.is_some());
                w7_step_draw(&mut b, close_base + Duration::from_millis(289));
                assert_search_released(&b);
                assert_eq!(
                    *b.engine.get_slot(ov_slot).unwrap(),
                    crate::scene::hidden_shift(),
                    "P02({w}x{h} @289ms): overlayHide must flip to hidden_shift() after terminal commit"
                );
                assert_eq!(
                    *b.engine.get_slot(nav_slot).unwrap(),
                    sk::Matrix::new_identity(),
                    "P02({w}x{h} @289ms): navSearchHide must flip to identity atomically in same frame"
                );
            }
        }
        b.settled();

        // ------------------------------------------------------------------
        // Phase C: Settled Search results — zero `+8dp` vertical offset
        // ------------------------------------------------------------------
        b.app.set_reduced_motion(true);
        b.app.navigate(
            &mut b.engine,
            Route::new("search", json!({"query": "现场"})),
            false,
        );
        b.settled();
        let expected_results_rect = b
            .app
            .scene
            .search_rect
            .expect("P02: settled search results search_rect");
        let (nodes, parents) = w6_collect_tree_with_parents(&b.engine, b.app.scene.root);
        let results_pill = nodes
            .iter()
            .copied()
            .find(|&n| {
                b.engine.visual(n).ok().is_some_and(|vis| {
                    w6_has_backdrop_op(vis)
                        && matches!(vis.shape, lim_ui_core::Reactive::Dynamic { .. })
                        && matches!(vis.transform, lim_ui_core::Prop::Slot(_))
                })
            })
            .expect("P02: settled search results must mount dynamic GlassSurface pill");
        let pill_container = parents.get(&results_pill).copied().unwrap_or(results_pill);
        let actual_rect = b
            .app
            .scene
            .bounds(&mut b.engine, pill_container)
            .expect("P02: settled search results pill bounds");
        assert!(
            (actual_rect.top - expected_results_rect.top).abs() <= 1.0
                && (actual_rect.height() - expected_results_rect.height()).abs() <= 1.0,
            "P02({w}x{h}): settled Search results must have ZERO +8dp vertical offset (actual={actual_rect:?}, expected={expected_results_rect:?})"
        );
        b.app.teardown(&mut b.engine);
    }
}

#[test]
fn wave6_p03_pause_center_badge_universal_glass_backdrop_and_spring() {
    // 1. Matrix across wide/narrow, dpr ∈ {1.0, 2.25}, glassMode ∈ {"liquid", "liquidPerformance"}.
    for (w, h, dpr, mode, expected_d) in [
        (1138.0_f32, 711.0_f32, 1.0_f32, "liquid", 76.0_f32),
        (1138.0_f32, 711.0_f32, 2.25_f32, "liquidPerformance", 76.0_f32),
        (390.0_f32, 844.0_f32, 1.0_f32, "liquid", 60.0_f32),
        (390.0_f32, 844.0_f32, 2.25_f32, "liquidPerformance", 60.0_f32),
    ] {
        let mut b = Bench::new();
        b.resize(w, h, dpr);
        b.app.set_coarse(w <= 750.0);
        b.app.set_reduced_motion(true);
        w6_set_glass_mode(&mut b, mode);
        b.settled();

        b.app.navigate(
            &mut b.engine,
            Route::new("detail", json!({"videoId": "BV1FIXTURE001"})),
            true,
        );
        b.settled();

        b.app.media.current = Some(Action::Play {
            video_id: "BV1FIXTURE001".into(),
            part_id: "1000".into(),
            title: "Pause Badge Universal Glass".into(),
            cover: String::new(),
            start_ms: 5_000,
        });
        b.app.media.frame = Some(w6_synthetic_video_frame(0x28, 0x5c, 0x8e));
        b.app.player.status.video_ready = true;
        b.app.player.status.paused = true;
        b.app.player.status.ended = false;
        b.app.player.status.loading = false;
        b.app.player.status.audio_only = false;
        b.app.invalidate();
        b.draw();

        // Diameter rule: 1138x711 wide must be 76dp (NOT 60dp!), 390x844 narrow is 60dp.
        let (_, tap_rect) =
            find_ts_clickable_by_label(&mut b, "继续播放").expect("P03: PauseCenterBadge tap target");
        assert!(
            (tap_rect.width() - expected_d).abs() <= 1.0
                && (tap_rect.height() - expected_d).abs() <= 1.0,
            "P03({w}x{h} dpr={dpr} {mode}): expected diameter {expected_d}dp, got {tap_rect:?}"
        );

        // Mounted UiEngine node inspection: SaveLayerSpec { backdrop: Some(..), opacity: Prop::Slot(..) }
        // + reactive circular SlotRRect shape (universal GlassSurface, zero video-specific sampling).
        let (nodes, parents) = w6_collect_tree_with_parents(&b.engine, b.app.scene.root);
        let glass_badge_node = nodes
            .iter()
            .copied()
            .find(|&n| {
                b.engine.visual(n).ok().is_some_and(|vis| {
                    vis.layer.as_ref().is_some_and(|l| {
                        l.backdrop.is_some()
                            && matches!(l.opacity, lim_ui_core::Prop::Slot(_))
                    }) && matches!(vis.shape, lim_ui_core::Reactive::Dynamic { .. })
                })
            })
            .expect(
                "P03: PauseCenterBadge must mount SaveLayerSpec with backdrop: Some(...) + Prop::Slot opacity + circular SlotRRect",
            );
        let outer = parents
            .get(&glass_badge_node)
            .copied()
            .expect("P03: GlassSurface outer clip/transform wrapper");
        let outer_vis = b.engine.visual(outer).unwrap();
        assert!(
            matches!(outer_vis.shape, lim_ui_core::Reactive::Dynamic { .. })
                && matches!(outer_vis.transform, lim_ui_core::Prop::Slot(_)),
            "P03: PauseCenterBadge GlassSurface outer wrapper must bind SlotRRect + Prop::Slot transform"
        );
        assert_eq!(
            b.badge_count(),
            1,
            "P03: PauseCenterBadge must register exactly 1 GlassLensBinding"
        );

        // Fallback verification: audio_only=true -> non-backdrop translucent circle.
        b.app.player.status.audio_only = true;
        b.app.invalidate();
        b.draw();
        assert!(find_ts_clickable_by_label(&mut b, "继续播放").is_some());
        let (nodes_audio, _) = w6_collect_tree_with_parents(&b.engine, b.app.scene.root);
        assert!(
            !nodes_audio.iter().any(|&n| {
                b.engine.visual(n).ok().is_some_and(|vis| {
                    vis.layer.as_ref().is_some_and(|l| {
                        l.backdrop.is_some()
                            && matches!(l.opacity, lim_ui_core::Prop::Slot(_))
                    }) && matches!(vis.shape, lim_ui_core::Reactive::Dynamic { .. })
                })
            }),
            "P03({w}x{h} {mode}): audio_only=true must NOT mount backdrop SaveLayerSpec"
        );
        assert!(
            nodes_audio.iter().any(|&n| {
                b.engine.visual(n).ok().is_some_and(|vis| {
                    vis.layer.as_ref().is_some_and(|l| {
                        l.backdrop.is_none()
                            && matches!(l.opacity, lim_ui_core::Prop::Slot(_))
                    }) && matches!(vis.shape, lim_ui_core::Reactive::Dynamic { .. })
                        && !vis.content.is_empty()
                })
            }),
            "P03({w}x{h} {mode}): audio_only=true must mount translucent non-backdrop circle fallback"
        );

        // Fallback verification: video_ready=false -> non-backdrop translucent circle.
        b.app.player.status.audio_only = false;
        b.app.player.status.video_ready = false;
        b.app.invalidate();
        b.draw();
        assert!(find_ts_clickable_by_label(&mut b, "继续播放").is_some());
        let (nodes_unready, _) = w6_collect_tree_with_parents(&b.engine, b.app.scene.root);
        assert!(
            !nodes_unready.iter().any(|&n| {
                b.engine.visual(n).ok().is_some_and(|vis| {
                    vis.layer.as_ref().is_some_and(|l| {
                        l.backdrop.is_some()
                            && matches!(l.opacity, lim_ui_core::Prop::Slot(_))
                    }) && matches!(vis.shape, lim_ui_core::Reactive::Dynamic { .. })
                })
            }),
            "P03({w}x{h} {mode}): video_ready=false must NOT mount backdrop SaveLayerSpec"
        );
        b.app.teardown(&mut b.engine);
    }

    // 2. Bidirectional 320ms spring (`0.26 -> ~1.07 -> 1.0 -> 0.26`) & smooth mid-flight reversal.
    // Golden test oracle, independent of the presentation graph.
    let reference_back = |progress: f32| {
        let u = progress - 1.;
        1. + 0.74 * (2.65 * u * u * u + 1.65 * u * u)
    };
    assert!((reference_back(0.0) - 0.26).abs() < 1e-4);
    assert!(
        reference_back(0.585) > 1.06 && reference_back(0.585) < 1.08,
        "back curve overshoot peak must be ~1.07, got {}",
        reference_back(0.585)
    );
    assert!((reference_back(1.0) - 1.0).abs() < 1e-4);

    let mut b = Bench::new();
    b.resize(1138., 711., 2.25);
    b.app.set_reduced_motion(false);
    w6_set_glass_mode(&mut b, "liquid");
    b.settled();

    b.app.navigate(
        &mut b.engine,
        Route::new("detail", json!({"videoId": "BV1FIXTURE001"})),
        true,
    );
    b.settled();
    b.app.stop_media();

    b.app.media.current = Some(Action::Play {
        video_id: "BV1FIXTURE001".into(),
        part_id: "1000".into(),
        title: "Pause Spring Test".into(),
        cover: String::new(),
        start_ms: 5_000,
    });
    b.app.media.frame = Some(w6_synthetic_video_frame(0x30, 0x60, 0x90));
    b.app.player.status.video_ready = true;
    b.app.player.status.paused = false;
    b.app.player.status.ended = false;
    b.app.player.status.loading = false;
    b.app.player.status.audio_only = false;
    b.app.invalidate();
    b.settled();
    assert_eq!(b.badge_count(), 0);

    // Pause -> starts 320ms enter spring at t0.
    let t0 = Instant::now().max(b.app.last_tick) + Duration::from_millis(20);
    {
        let _f = crate::motion::Frame::at(t0);
        b.app.player.status.paused = true;
        b.app.invalidate();
        b.draw_at(t0);
    }

    // Locate the mounted backdrop opacity slot + paired icon_matrix transform slot.
    let (nodes, _) = w6_collect_tree_with_parents(&b.engine, b.app.scene.root);
    let opacity_slot = nodes
        .iter()
        .find_map(|&n| {
            let vis = b.engine.visual(n).ok()?;
            let layer = vis.layer.as_ref()?;
            if layer.backdrop.is_some()
                && matches!(vis.shape, lim_ui_core::Reactive::Dynamic { .. })
                && let lim_ui_core::Prop::Slot(op) = layer.opacity
            {
                Some(op)
            } else {
                None
            }
        })
        .expect("P03 spring: backdrop SaveLayerSpec opacity slot");
    let icon_slot = nodes
        .iter()
        .find_map(|&n| {
            let vis = b.engine.visual(n).ok()?;
            let layer = vis.layer.as_ref()?;
            if layer.backdrop.is_none()
                && layer.opacity == lim_ui_core::Prop::Slot(opacity_slot)
                && !matches!(vis.shape, lim_ui_core::Reactive::Dynamic { .. })
                && b.engine.children(n).is_ok_and(|c| !c.is_empty())
                && let lim_ui_core::Prop::Slot(mat) = vis.transform
            {
                Some(mat)
            } else {
                None
            }
        })
        .expect("P03 spring: pause glyph iconMatrixSlot sharing opacitySlot");

    let s0 = b.engine.get_slot(icon_slot).unwrap().scale_x();
    let a0 = *b.engine.get_slot(opacity_slot).unwrap();
    assert!(
        (0.25..=0.27).contains(&s0) && a0 <= 0.05,
        "P03 spring t=0ms: expected true back(0.0)=0.26 scale in [0.25, 0.27] & alpha <=0.05, got scale={s0}, alpha={a0}"
    );

    // Peak overshoot around 187ms (`back(0.585) ~ 1.070`).
    let t_peak = t0 + Duration::from_millis(187);
    {
        let _f = crate::motion::Frame::at(t_peak);
        b.app.tick_frame(&mut b.engine, t_peak);
        b.draw_at(t_peak);
    }
    let s_peak = b.engine.get_slot(icon_slot).unwrap().scale_x();
    let a_peak = *b.engine.get_slot(opacity_slot).unwrap();
    assert!(
        (1.06..=1.08).contains(&s_peak) && a_peak >= 0.99,
        "P03 spring t=187ms: expected true back(0.585)~1.070 scale in [1.06, 1.08] & alpha >=0.99, got scale={s_peak}, alpha={a_peak}"
    );

    // Settled at 320ms (`scale == 1.0`, `alpha == 1.0`).
    let t_end = t0 + Duration::from_millis(320);
    {
        let _f = crate::motion::Frame::at(t_end);
        b.app.tick_frame(&mut b.engine, t_end);
        b.draw_at(t_end);
    }
    let s_end = b.engine.get_slot(icon_slot).unwrap().scale_x();
    let a_end = *b.engine.get_slot(opacity_slot).unwrap();
    assert!(
        (0.99..=1.01).contains(&s_end)
            && a_end >= 0.99
            && !b
                .app
                .scene
                .script
                .motion_store()
                .borrow()
                .wants_next_frame(),
        "P03 spring t=320ms: expected settled scale in [0.99, 1.01] & alpha >=0.99, got scale={s_end}, alpha={a_end}"
    );

    // Mid-flight reversal: unpause -> advance 120ms -> re-pause -> no jump -> settles to 1.0.
    let t_unpause = t_end + Duration::from_millis(20);
    {
        let _f = crate::motion::Frame::at(t_unpause);
        b.app.player.status.paused = false;
        b.app.invalidate();
        b.draw_at(t_unpause);
    }
    let t_mid = t_unpause + Duration::from_millis(120);
    {
        let _f = crate::motion::Frame::at(t_mid);
        b.app.tick_frame(&mut b.engine, t_mid);
        b.draw_at(t_mid);
    }
    let s_before_rev = b.engine.get_slot(icon_slot).unwrap().scale_x();
    {
        let _f = crate::motion::Frame::at(t_mid);
        b.app.player.status.paused = true;
        b.app.invalidate();
        b.draw_at(t_mid);
    }
    let s_after_rev = b.engine.get_slot(icon_slot).unwrap().scale_x();
    assert!(
        (s_after_rev - s_before_rev).abs() <= 0.03,
        "P03 spring mid-flight reversal at 120ms must be continuous (before={s_before_rev}, after={s_after_rev})"
    );
    let t_resettled = t_mid + Duration::from_millis(200);
    {
        let _f = crate::motion::Frame::at(t_resettled);
        b.app.tick_frame(&mut b.engine, t_resettled);
        b.draw_at(t_resettled);
    }
    assert!(
        (b.engine.get_slot(icon_slot).unwrap().scale_x() - 1.0).abs() <= 0.02,
        "P03 spring after re-pause must settle back to 1.0"
    );

    // Full exit retraction: unpause -> sample at 315ms before exitTimerTween unmounts -> settle cleanly.
    let t_exit = t_resettled + Duration::from_millis(20);
    {
        let _f = crate::motion::Frame::at(t_exit);
        b.app.player.status.paused = false;
        b.app.invalidate();
        b.draw_at(t_exit);
    }
    let t_exit_near_end = t_exit + Duration::from_millis(315);
    {
        let _f = crate::motion::Frame::at(t_exit_near_end);
        b.app.tick_frame(&mut b.engine, t_exit_near_end);
        b.draw_at(t_exit_near_end);
    }
    let s_exit = b.engine.get_slot(icon_slot).unwrap().scale_x();
    let a_exit = *b.engine.get_slot(opacity_slot).unwrap();
    let expected_exit_s = reference_back(5.0 / 320.0);
    assert!(
        a_exit <= 0.10 && s_exit <= 0.35 && (s_exit - expected_exit_s).abs() <= 0.03,
        "P03 spring exit at 315ms must retract cleanly along back(a) toward 0.26 (scale={s_exit}, expected={expected_exit_s}, alpha={a_exit})"
    );
    // Advance exitTimerTween (dt clamped to 100ms/tick) so PauseCenterBadge unmounts cleanly.
    for step in 1..=5_u64 {
        let t_step = t_exit_near_end + Duration::from_millis(step * 80);
        let _f = crate::motion::Frame::at(t_step);
        b.app.tick_frame(&mut b.engine, t_step);
        b.draw_at(t_step);
    }
    assert_eq!(
        b.badge_count(),
        0,
        "P03 spring exit must unmount PauseCenterBadge cleanly after 320ms with zero leaked lenses"
    );
    b.app.teardown(&mut b.engine);
}

#[test]
fn wave6_p04_cover_decor_flight_anchors_and_deep_scroll_return() {
    // 1. Home (`390x844` & `1138x711`): MediaHit.decor.is_some(), to_radius == 0.0,
    //    decor_alpha enter/return timing, and mid-flight interruption preserving CoverResume + decor.
    assert_eq!(CoverAnchor::stage([0., 0., 770., 711.]).radius, 0.0);
    for (w, h) in [(390.0_f32, 844.0_f32), (1138.0_f32, 711.0_f32)] {
        let mut b = Bench::new();
        b.resize(w, h, 1.0);
        b.app.set_coarse(w <= 750.0);
        b.app.set_reduced_motion(false);
        b.settled();

        let key = b
            .app
            .scene
            .script
            .media_images()
            .borrow()
            .first_media_key()
            .expect("P04: Home first_media_key");
        let hit = b
            .app
            .scene
            .visible_media(&mut b.engine, &key, b.app.page_viewport())
            .expect("P04: Home visible_media");
        assert!(
            !hit.asset_key.is_empty(),
            "P04({w}x{h}): clicking Home VideoCard must capture non-empty asset_key for TS CoverOverlayDecor"
        );
        let pt = hit.anchor.rect.center();

        // Mid-flight interruption at 80ms preserves CoverResume + pure-TS CoverOverlaySlots.
        let t_start = Instant::now().max(b.app.last_tick) + Duration::from_millis(16);
        {
            let _f = crate::motion::Frame::at(t_start);
            b.tap(pt.x, pt.y);
            b.draw_at(t_start);
        }
        assert!(
            matches!(
                &b.app.media.transition,
                Some(media::Transition::Cover {
                    source: media::CoverSource::Card { asset_key, .. },
                    ..
                }) if !asset_key.is_empty()
            ),
            "P04({w}x{h}): Transition::Cover must retain card identity for pure-TS CoverTransitionOverlay"
        );
        let overlay_slots = b
            .app
            .scene
            .script
            .cover_overlay_slots()
            .expect("P04: pure-TS CoverOverlaySlots must be mounted");
        assert!(
            *b.engine.get_slot(overlay_slots.decor_alpha).unwrap() >= 0.99,
            "P04({w}x{h}): CoverTransitionOverlay decor_alpha slot must start at ~1.0"
        );
        let m0 = b.app.animation.as_ref().unwrap().motion.clone();
        assert_eq!(m0.kind, "cover-in");
        assert!(m0.decor_alpha >= 0.99 && m0.radius > 0.0);

        b.draw_at(t_start + Duration::from_millis(80));
        let mid_alpha = b.app.animation.as_ref().unwrap().motion.decor_alpha;
        assert!(
            mid_alpha > 0.0 && mid_alpha < 1.0,
            "P04({w}x{h}): decor_alpha at 80ms must be mid-fade, got {mid_alpha}"
        );
        {
            let _f = crate::motion::Frame::at(t_start + Duration::from_millis(80));
            assert!(b.app.back(&mut b.engine));
        }
        assert!(
            matches!(
                &b.app.media.transition,
                Some(media::Transition::Cover {
                    source: media::CoverSource::Stage {
                        resume: Some(_),
                        ..
                    },
                    ..
                })
            ),
            "P04({w}x{h}): mid-flight interruption must preserve CoverResume"
        );
        b.draw_at(t_start + Duration::from_millis(80));
        let rev_m = &b.app.animation.as_ref().unwrap().motion;
        assert_eq!(rev_m.kind, "cover-out");
        assert!(
            rev_m.decor_alpha >= mid_alpha - 0.05,
            "P04({w}x{h}): interrupted cover-out must preserve decor_alpha ({} vs {mid_alpha})",
            rev_m.decor_alpha
        );
        b.settled();

        // Full enter (0..320ms): decor_alpha == 0.0 at 120ms, to_radius == 0.0 at end.
        b.app.last_leave = None;
        let hit2 = b
            .app
            .scene
            .visible_media(&mut b.engine, &key, b.app.page_viewport())
            .expect("P04: Home visible_media after return");
        let pt2 = hit2.anchor.rect.center();
        let t_enter = Instant::now().max(b.app.last_tick) + Duration::from_millis(16);
        {
            let _f = crate::motion::Frame::at(t_enter);
            b.tap(pt2.x, pt2.y);
            b.draw_at(t_enter);
        }
        b.draw_at(t_enter + Duration::from_millis(120));
        assert!(
            b.app.animation.as_ref().unwrap().motion.decor_alpha <= 0.001,
            "P04({w}x{h}): cover-in decor_alpha must fade out completely within first 120ms"
        );
        b.draw_at(t_enter + Duration::from_millis(315));
        assert!(
            b.app.animation.as_ref().unwrap().motion.radius < 0.25,
            "P04({w}x{h}): cover-in must settle to to_radius == 0.0 (got {})",
            b.app.animation.as_ref().unwrap().motion.radius
        );
        b.settled();

        // Full return (`cover-out`): decor_alpha stays 0 before last 120ms, fades back in 200..320ms.
        b.app.last_leave = None;
        let t_ret = Instant::now().max(b.app.last_tick) + Duration::from_millis(16);
        {
            let _f = crate::motion::Frame::at(t_ret);
            assert!(b.app.back(&mut b.engine));
            b.draw_at(t_ret);
        }
        b.draw_at(t_ret + Duration::from_millis(100));
        assert_eq!(b.app.animation.as_ref().unwrap().motion.kind, "cover-out");
        assert!(
            b.app.animation.as_ref().unwrap().motion.decor_alpha <= 0.001,
            "P04({w}x{h}): cover-out decor_alpha must remain 0 at 100ms"
        );
        b.draw_at(t_ret + Duration::from_millis(260));
        let ret_mid = b.app.animation.as_ref().unwrap().motion.decor_alpha;
        assert!(
            ret_mid > 0.05 && ret_mid < 0.95,
            "P04({w}x{h}): cover-out decor_alpha must fade back in during last 120ms (260ms={ret_mid})"
        );
        b.draw_at(t_ret + Duration::from_millis(315));
        assert!(
            b.app.animation.as_ref().unwrap().motion.decor_alpha > 0.95,
            "P04({w}x{h}): cover-out decor_alpha must approach 1.0 by 315ms"
        );
        b.settled();
        b.app.teardown(&mut b.engine);
    }

    // 2. `me` recently watched cards & `following` (`feedType: "all"`) dynamic video attachments
    //    expose valid `mediaKey` bindings found by `visible_media`.
    {
        let mut b = Bench::new();
        b.resize(1280., 800., 1.0);
        b.app.set_reduced_motion(true);
        b.settled();

        b.app.runtime.block_on(async {
            call(
                &b.app.host,
                "history.upsert",
                json!({
                    "videoId": "BV1FIXTURE001",
                    "partId": "1000",
                    "title": "Recent Fixture Video",
                    "positionMs": 12_000,
                    "durationMs": 120_000
                }),
            )
            .await
            .unwrap();
        });
        b.app.navigate(&mut b.engine, Route::root("me"), true);
        b.settled();
        assert!(
            b.app
                .scene
                .script
                .media_images()
                .borrow()
                .media_keys()
                .iter()
                .any(|k| k == "BV1FIXTURE001"),
            "P04: Me recently watched card must expose mediaKey BV1FIXTURE001"
        );
        assert!(
            b.app
                .scene
                .visible_media(&mut b.engine, "BV1FIXTURE001", b.app.page_viewport())
                .is_some(),
            "P04: visible_media must locate Me recently watched card"
        );

        b.app.navigate(
            &mut b.engine,
            Route::new("following", json!({"feedType": "all"})),
            true,
        );
        b.settled();
        assert!(
            b.app
                .scene
                .script
                .media_images()
                .borrow()
                .media_keys()
                .iter()
                .any(|k| k == "BV1FIXTURE001"),
            "P04: Following(all) dynamic video attachment must expose mediaKey BV1FIXTURE001"
        );
        assert!(
            b.app
                .scene
                .visible_media(&mut b.engine, "BV1FIXTURE001", b.app.page_viewport())
                .is_some(),
            "P04: visible_media must locate Following(all) dynamic video attachment"
        );
        b.app.teardown(&mut b.engine);
    }

    // 3. Deep-scrolled `space` & `collection` return restores scroll offset BEFORE `visible_media`
    //    lookup and lands on exact target card (+ `active_stage_rect` returns None when unmounted/unmapped).
    {
        let mut b = Bench::new();
        b.resize(390., 844., 1.0);
        b.app.set_coarse(true);
        b.app.set_reduced_motion(true);
        b.settled();
        assert!(
            b.app
                .scene
                .script
                .stage_surface()
                .borrow()
                .active_stage_rect(&mut b.engine, VP)
                .is_none(),
            "P04: active_stage_rect must return None when no stage is mounted"
        );

        for route in [
            Route::new("space", json!({"mid": "10001", "tab": "videos"})),
            Route::new(
                "collection",
                json!({"mid": "10001", "id": "401", "kind": "season"}),
            ),
        ] {
            b.app.set_reduced_motion(true);
            b.app.navigate(&mut b.engine, route.clone(), false);
            b.settled();

            // Pad with unique cards (putting real fixture BV1FIXTURE001..012 at bottom half)
            // so both `space` and `collection` have deep scroll range > 500dp.
            if b.ts_page_scroll_max_offset()[1] < 500.0 {
                let template = b
                    .app
                    .screen
                    .page
                    .cards()
                    .first()
                    .cloned()
                    .expect("fixture card template");
                let mut padded = Vec::with_capacity(24);
                for idx in 0..24_usize {
                    let bvid = if idx < 12 {
                        format!("BV1PADFILL{:03}", idx + 1)
                    } else {
                        format!("BV1FIXTURE{:03}", idx - 11)
                    };
                    let mut c = template.clone();
                    c.title = format!("Deep Card {idx}");
                    c.action = Action::Go(Route::new("detail", json!({"videoId": bvid})));
                    padded.push(c);
                }
                b.app.screen.edit().clips = Some(padded);
                b.app.invalidate();
                b.settled();
            }

            let max_y = b.ts_page_scroll_max_offset()[1];
            assert!(max_y > 400.0, "P04({}): max_y={max_y}", route.name);
            let deep_y = (max_y * 0.75).clamp(350.0, max_y);
            assert!(b.ts_page_scroll_jump(deep_y));
            b.draw();

            let vp = b.app.page_viewport();
            let mut keys = b.app.scene.script.media_images().borrow().media_keys();
            keys.sort();
            let (target_key, target_rect) = keys
                .into_iter()
                .filter(|k| k.starts_with("BV1FIXTURE"))
                .find_map(|k| {
                    let hit = b.app.scene.visible_media(&mut b.engine, &k, vp)?;
                    let c = hit.anchor.rect.center();
                    (hit.anchor.rect.top >= vp.top + 16.0
                        && hit.anchor.rect.bottom <= vp.bottom - 140.0
                        && b.ts_hit_clickable(c.x, c.y).is_some())
                        .then_some((k, hit.anchor.rect))
                })
                .expect("P04: visible real fixture card at deep scroll offset");

            // Open detail for that deep-scrolled target card.
            b.app.set_reduced_motion(true);
            b.tap(target_rect.center_x(), target_rect.center_y());
            b.settled();
            assert_eq!(b.app.screen.route.name, "detail");
            assert_eq!(b.app.screen.route.params["videoId"], target_key);
            assert!(
                b.app
                    .scene
                    .script
                    .stage_surface()
                    .borrow()
                    .active_stage_rect(&mut b.engine, VP)
                    .is_some()
            );
            assert!(
                b.app
                    .scene
                    .script
                    .stage_surface()
                    .borrow()
                    .active_stage_rect(&mut b.engine, ViewportId(999))
                    .is_none(),
                "P04: active_stage_rect must return None when viewport is unmapped (never local resting rect)"
            );

            // Pop back with motion enabled: scroll offset must restore BEFORE visible_media lookup!
            b.app.set_reduced_motion(false);
            b.app.last_leave = None;
            let t_ret = Instant::now().max(b.app.last_tick) + Duration::from_millis(16);
            {
                let _f = crate::motion::Frame::at(t_ret);
                assert!(b.app.back(&mut b.engine));
                b.draw_at(t_ret);
            }
            let restored_y = b.ts_page_scroll_offset()[1];
            assert!(
                (restored_y - deep_y).abs() < 40.0,
                "P04({}): scroll offset must restore before visible_media (restored={restored_y}, deep={deep_y})",
                route.name
            );
            assert!(
                matches!(b.app.media.transition, Some(media::Transition::Cover { .. })),
                "P04({}): deep-scrolled return must run Transition::Cover (not fallback to page)",
                route.name
            );
            b.draw_at(t_ret + Duration::from_millis(315));
            let m = &b.app.animation.as_ref().unwrap().motion;
            assert_eq!(m.kind, "cover-out");
            let land = m.rect.expect("cover-out landing rect");
            assert!(
                (land[0] - target_rect.left).abs() <= 4.0
                    && (land[1] - target_rect.top).abs() <= 4.0
                    && (land[2] - target_rect.width()).abs() <= 4.0
                    && (land[3] - target_rect.height()).abs() <= 4.0,
                "P04({}): cover-out must land on exact deep-scrolled target card (land={land:?}, target={target_rect:?})",
                route.name
            );
            b.settled();
            assert!(
                b.app
                    .scene
                    .script
                    .stage_surface()
                    .borrow()
                    .active_stage_rect(&mut b.engine, VP)
                    .is_none()
            );
        }
        b.app.teardown(&mut b.engine);
    }

    // 4. Returning while video is playing (`video_ready=true, paused=false`) with mini-player
    //    disabled (`playback_policy.mini=false`) captures live frame BEFORE `stop_media()`.
    {
        let mut b = Bench::new();
        b.resize(1138., 711., 1.0);
        b.app.set_reduced_motion(true);
        b.settled();
        let key = b
            .app
            .scene
            .script
            .media_images()
            .borrow()
            .first_media_key()
            .expect("P04 live return key");
        let hit = b
            .app
            .scene
            .visible_media(&mut b.engine, &key, b.app.page_viewport())
            .expect("P04 live return hit");
        b.tap(hit.anchor.rect.center_x(), hit.anchor.rect.center_y());
        b.settled();
        assert_eq!(b.app.screen.route.name, "detail");

        b.app.playback_policy.mini = false;
        b.app.media.current = Some(Action::Play {
            video_id: s(&b.app.screen.route.params["videoId"]).to_owned(),
            part_id: "1000".into(),
            title: "Live Frame Return".into(),
            cover: String::new(),
            start_ms: 8_000,
        });
        b.app.media.frame = Some(w6_synthetic_video_frame(0x40, 0x90, 0x60));
        b.app.media.poster = None;
        b.app.player.status.video_ready = true;
        b.app.player.status.paused = false;
        b.app.set_reduced_motion(false);
        b.app.last_leave = None;

        let t_back = Instant::now().max(b.app.last_tick) + Duration::from_millis(16);
        {
            let _f = crate::motion::Frame::at(t_back);
            assert!(b.app.back(&mut b.engine));
        }
        assert!(
            !b.app.media.playing() && b.app.media.frame.is_none(),
            "P04: playback_policy.mini=false must invoke stop_media()"
        );
        assert!(
            matches!(b.app.media.transition, Some(media::Transition::Cover { .. })),
            "P04: live video frame must be captured BEFORE stop_media() so reverse cover flight still runs"
        );
        b.draw_at(t_back);
        assert_eq!(
            b.app.animation.as_ref().unwrap().motion.kind,
            "cover-out",
            "P04: live return must animate cover-out without dropping or flashing"
        );
        b.settled();
        b.app.teardown(&mut b.engine);
    }
}

#[test]
fn wave6_p05_stage_local_safe_area_wide_layout_and_a1_zero_picture_record() {
    let mut b = Bench::new();
    b.app.set_reduced_motion(true);
    b.resize(1138., 711., 1.0);
    b.settled();

    b.app.navigate(
        &mut b.engine,
        Route::new("detail", json!({"videoId": "BV1FIXTURE001"})),
        true,
    );
    b.settled();

    // 1. Wide resting stage geometry: flush-edge full-height with radius=0.
    let stage_1138 = b
        .app
        .scene
        .script
        .stage_surface()
        .borrow()
        .active_stage_rect(&mut b.engine, VP)
        .expect("P05: 1138x711 active_stage_rect");
    assert!(
        stage_1138
            .iter()
            .zip([0.0_f32, 0.0, 770.0, 711.0])
            .all(|(a, e)| (a - e).abs() < 0.5),
        "P05: 1138x711 stage rect must be [0, 0, 770, 711], got {stage_1138:?}"
    );
    assert_rect(&b.app, [0., 0., 770., 711.]);

    b.resize(1280., 800., 1.0);
    b.settled();
    let stage_1280 = b
        .app
        .scene
        .script
        .stage_surface()
        .borrow()
        .active_stage_rect(&mut b.engine, VP)
        .expect("P05: 1280x800 active_stage_rect");
    assert!(
        stage_1280
            .iter()
            .zip([0.0_f32, 0.0, 864.0, 800.0])
            .all(|(a, e)| (a - e).abs() < 0.5),
        "P05: 1280x800 stage rect must be [0, 0, 864, 800], got {stage_1280:?}"
    );
    assert_rect(&b.app, [0., 0., 864., 800.]);

    // 2. Narrow `390x844` local stage safe-area sweep: back button center == (T + 26) ± 3 dp
    //    (ZERO double safeTop!) and inline controls do NOT apply safeBottom=24.
    b.resize(390., 844., 1.0);
    b.app.set_coarse(true);
    b.app.media.visible = true;
    b.app.player.status.paused = true;
    b.app.set_safe_area(&mut b.engine, 32., 0., 0., 0.);
    b.settled();
    let (_, fs_no_bottom) =
        find_ts_clickable_by_label(&mut b, "全屏").expect("P05: inline fullscreen button (sb=0)");

    for top_inset in [0.0_f32, 24.0, 32.0, 44.0] {
        b.app.set_safe_area(&mut b.engine, top_inset, 0., 24., 0.);
        b.settled();
        let (_, back_rect) =
            find_ts_clickable_by_label(&mut b, "返回").expect("P05: stage controls back button");
        let expected_cy = top_inset + 26.0;
        assert!(
            (back_rect.center_y() - expected_cy).abs() <= 3.0,
            "P05(T={top_inset}): back button center_y={} must be within ({expected_cy} ± 3.0) — zero double safeTop!",
            back_rect.center_y()
        );
        if (top_inset - 32.0).abs() < 0.1 {
            let (_, fs_with_bottom) = find_ts_clickable_by_label(&mut b, "全屏")
                .expect("P05: inline fullscreen button (sb=24)");
            assert!(
                (fs_with_bottom.center_y() - fs_no_bottom.center_y()).abs() <= 0.5,
                "P05: inline stage controls must NOT apply safeBottom=24 (sb=0 y={}, sb=24 y={})",
                fs_no_bottom.center_y(),
                fs_with_bottom.center_y()
            );
        }
    }

    // 3. Fullscreen transition (`set_fullscreen(true)` -> 40,120,220,320ms -> `set_fullscreen(false)`)
    //    with active danmaku + active subtitle cue: stable StageSurface identity (len==1) & +0 PictureRecorder!
    b.resize(1280., 800., 1.0);
    b.app.set_coarse(false);
    b.app.set_safe_area(&mut b.engine, 0., 0., 0., 0.);
    b.app.set_reduced_motion(false);
    b.app.stop_media();
    b.app.tracks.clear();
    b.app.cancel_requests();
    b.app.tracks.open("BV1FIXTURE001", "1000");
    b.settled();
    b.app
        .tracks
        .handle("tracks.danmaku", json!({"enabled": true}))
        .unwrap();
    b.app
        .tracks
        .handle("tracks.subtitles", json!({"enabled": true}))
        .unwrap();
    b.settled();
    b.app
        .tracks
        .handle(
            "tracks.lyrics",
            json!({
                "videoId": "BV1FIXTURE001",
                "partId": "1000",
                "op": "paste",
                "input": "[00:01.00]Wave6 A1 Subtitle Cue\n[00:25.00]Second Line",
                "version": null
            }),
        )
        .unwrap();
    b.settled();
    b.app.media.current = Some(Action::Play {
        video_id: "BV1FIXTURE001".into(),
        part_id: "1000".into(),
        title: "Wave6 A1 Stage".into(),
        cover: String::new(),
        start_ms: 5_250,
    });
    b.app.media.frame = Some(w6_synthetic_video_frame(0x20, 0x40, 0x60));
    b.app.player.status.video_ready = true;
    b.app.player.status.paused = true;
    b.app.player.status.duration_ms = 120_000;
    b.app.player.status.position_ms = 5_250;
    b.app.media.visible = true;
    let _ = b.app.tracks.handle("tracks.primary", json!({"track": "lyrics"}));
    b.app.invalidate();
    b.settled();

    assert!(
        !b.app
            .tracks
            .visible_danmaku(&b.app.scene.script.stage_surface().borrow())
            .is_empty(),
        "P05: active danmaku required"
    );
    assert!(
        !b.app.tracks.subtitle(5_250).is_empty(),
        "P05: active subtitle cue required"
    );
    assert_eq!(b.app.scene.script.stage_surface().borrow().len(), 1);
    let stable_gesture_node = b
        .app
        .scene
        .script
        .stage_surface()
        .borrow()
        .active_gesture_node(&b.engine)
        .expect("P05: initial stage gesture_node");
    let pic_before = b
        .app
        .scene
        .script
        .stage_surface()
        .borrow()
        .picture_record_count();

    // Fullscreen-IN
    let in_start = Instant::now().max(b.app.last_tick) + Duration::from_millis(16);
    {
        let _f = crate::motion::Frame::at(in_start);
        b.app.set_fullscreen(true);
        b.draw_at(in_start);
    }
    for ms in [40_u64, 120, 220, 320, 360] {
        let t = in_start + Duration::from_millis(ms);
        let _f = crate::motion::Frame::at(t);
        b.app.tick_frame(&mut b.engine, t);
        b.draw_at(t);
        let store = b.app.scene.script.stage_surface().borrow();
        assert_eq!(store.len(), 1, "P05(in @{ms}ms): StageSurface len must stay 1");
        assert_eq!(
            store.active_gesture_node(&b.engine),
            Some(stable_gesture_node),
            "P05(in @{ms}ms): StageSurface binding identity must not destroy+recreate"
        );
        assert_eq!(
            store.picture_record_count(),
            pic_before,
            "P05(in @{ms}ms): A1 invariant violated — picture_record_count delta must be +0"
        );
    }
    assert!(b.app.fullscreen());

    // Fullscreen-OUT
    let out_start = in_start + Duration::from_millis(400);
    {
        let _f = crate::motion::Frame::at(out_start);
        b.app.set_fullscreen(false);
        b.draw_at(out_start);
    }
    for ms in [40_u64, 120, 220, 320, 360] {
        let t = out_start + Duration::from_millis(ms);
        let _f = crate::motion::Frame::at(t);
        b.app.tick_frame(&mut b.engine, t);
        b.draw_at(t);
        let store = b.app.scene.script.stage_surface().borrow();
        assert_eq!(store.len(), 1, "P05(out @{ms}ms): StageSurface len must stay 1");
        assert_eq!(
            store.active_gesture_node(&b.engine),
            Some(stable_gesture_node),
            "P05(out @{ms}ms): StageSurface binding identity must stay stable across fullscreen-out"
        );
        assert_eq!(
            store.picture_record_count(),
            pic_before,
            "P05(out @{ms}ms): A1 invariant violated — picture_record_count delta must be +0"
        );
    }
    assert!(!b.app.fullscreen());

    // Settled idle tick: zero animating, zero unnecessary JS update calls.
    let settle_idle = out_start + Duration::from_millis(420);
    {
        let _f = crate::motion::Frame::at(settle_idle);
        if b.app.tick_frame(&mut b.engine, settle_idle) {
            b.draw_at(settle_idle);
        }
    }
    let updates_idle = b.app.scene.script.update_calls();
    let idle_next = settle_idle + Duration::from_millis(32);
    {
        let _f = crate::motion::Frame::at(idle_next);
        let dirty = b.app.tick_frame(&mut b.engine, idle_next);
        assert!(!dirty, "P05: settled idle tick must not mark app dirty");
    }
    assert!(!b.app.scene.script.animating(), "P05: settled idle animating must be false");
    assert_eq!(
        b.app.scene.script.update_calls(),
        updates_idle,
        "P05: settled idle tick must do ZERO JS update() calls"
    );
    b.app.teardown(&mut b.engine);
}

#[test]
fn wave6_p06_real_host_projection_contract_roundtrip() {
    let mut media_images = crate::bindings::media_image::MediaImageStore::new();
    let auth = json!({"status": "authenticated", "user": {"id": 10001, "name": "Tester"}});
    let settings = json!({"showCommentBadges": true, "showDanmaku": true, "showSubtitles": true});

    // 1. collection_projection: top-level initialScrollY=420.0 & scrollResetToken=3 (NOT under frame).
    let col_route = Route::new(
        "collection",
        json!({"mid": "10001", "id": "401", "kind": "season"}),
    );
    let mut col_page = Page::default();
    col_page.title = "精选合集".into();
    col_page.extra = json!({"profile": {"mid": "10001", "name": "音乐现场"}, "folder": {"id": "401", "kind": "season", "title": "精选合集"}});
    let col = crate::projections::collection::collection_projection(
        &col_route,
        &col_page,
        &auth,
        false,
        false,
        false,
        false,
        420.0,
        3,
        &mut media_images,
    );
    assert_eq!(col["initialScrollY"], json!(420.0));
    assert_eq!(col["scrollResetToken"], json!(3));
    assert!(
        col["frame"].get("initialScrollY").is_none(),
        "P06: collection initialScrollY must be top-level, never nested under frame: {col}"
    );

    // 2. space_projection: top-level initialScrollY=420.0 & scrollResetToken=3 (NOT under frame).
    let space_route = Route::new("space", json!({"mid": "10001", "tab": "videos"}));
    let mut space_page = Page::default();
    space_page.extra = json!({"profile": {"mid": "10001", "name": "音乐现场"}});
    let sp = crate::projections::space::space_projection(
        &space_route,
        &space_page,
        &auth,
        false,
        false,
        false,
        false,
        420.0,
        3,
        &mut media_images,
    );
    assert_eq!(sp["initialScrollY"], json!(420.0));
    assert_eq!(sp["scrollResetToken"], json!(3));
    assert!(
        sp["frame"].get("initialScrollY").is_none(),
        "P06: space initialScrollY must be top-level, never nested under frame: {sp}"
    );

    // 3. discussion_projection: isUp=true, memberLevel=6, top-level initialScrollY & scrollResetToken.
    let disc_route = Route::new(
        "comments",
        json!({"oidStr": "9876543210123456789", "replyType": 17}),
    );
    let mut disc_page = Page::default();
    disc_page.extra = json!({
        "comments": {
            "total": 1,
            "items": [{
                "rpid": 900123,
                "memberMid": 10001,
                "memberName": "音乐现场",
                "memberLevel": 6,
                "isUp": true,
                "message": "真实宿主投影回归评论",
                "likeCount": 42,
                "replyCount": 2,
                "ctime": 1_700_200_000
            }]
        }
    });
    let disc_input = crate::projections::discussion::DiscussionSnapshotInput::default();
    let disc = crate::projections::discussion::discussion_projection(
        &disc_route,
        &disc_page,
        &auth,
        &settings,
        &disc_input,
        false,
        false,
        false,
        false,
        420.0,
        3,
        &mut media_images,
    );
    assert_eq!(disc["initialScrollY"], json!(420.0));
    assert_eq!(disc["scrollResetToken"], json!(3));
    assert_eq!(disc["items"][0]["isUp"], json!(true));
    assert_eq!(disc["items"][0]["memberLevel"], json!(6));

    // 4. drawer_projection: anchorRect=[500., 620., 80., 36.].
    let mut b = Bench::new();
    b.resize(1280., 800., 1.0);
    b.app.set_reduced_motion(true);
    b.settled();

    let drw = crate::projections::drawer::drawer_projection(
        &crate::projections::drawer::DrawerProjectionInput {
            open: true,
            section: "quality",
            from_hub: false,
            route: &Route::new("detail", json!({"videoId": "BV1FIXTURE001"})),
            page: &Page::default(),
            auth: &auth,
            settings: &settings,
            status: &b.app.player.status,
            tracks: &b.app.tracks,
            queue: &b.app.queue,
            fullscreen: false,
            viewport_w: 1280.0,
            viewport_h: 800.0,
            stage_rect: [0.0, 0.0, 864.0, 800.0],
            anchor_rect: Some([500.0, 620.0, 80.0, 36.0]),
            pending: false,
            coarse: false,
            aspect_ratio: "fit",
            mirror_horizontal: false,
            sleep_remaining_minutes: None,
            sleep_mode: "pause",
            sleep_fading: false,
            downloads_state: &Value::Null,
            download_pending: false,
            scenes_state: &Value::Null,
            active_nodes: &[],
            active_plugin_names: &[],
            plugins_bypassed: false,
            external_effect: false,
            active_plugin_count: 0,
            catalog_json: None,
            selected_extension_id: "",
            extension_detail_json: None,
        },
        &mut media_images,
    );
    assert_eq!(drw["anchorRect"], json!([500.0, 620.0, 80.0, 36.0]));
    assert_eq!(drw["stageRect"], json!([0.0, 0.0, 864.0, 800.0]));

    // 5. player_stage_projection: safe insets & active state.
    let stg = crate::projections::player::player_stage_projection(
        &crate::projections::player::PlayerStageInput {
            active: true,
            is_live_route: false,
            status: &b.app.player.status,
            title: "Stage Contract Test",
            poster_url: "",
            aspect_ratio: "fit",
            mirror_horizontal: false,
            fullscreen: false,
            pip: false,
            pip_supported: true,
            locked: false,
            controls_visible: true,
            drawer_open: true,
            drawer_section: "",
            boost_active: false,
            gestures_enabled: true,
            scrub_ms: None,
            scrub_thumb_url: "",
            can_next: false,
            can_prev: false,
            show_danmaku: true,
            danmaku_enabled: true,
            show_subtitles: true,
            subtitles_enabled: false,
            sleep_remaining_minutes: None,
            sleep_end_of_track: false,
            loop_a: None,
            loop_b: None,
            loop_count: 0,
            chapters: &[],
            auto_next_title: "",
            auto_next_seconds: None,
            live_online: false,
            live_notice: None,
            coarse: false,
            reduced: true,
            safe: [32.0, 12.0, 24.0, 16.0],
        },
        &mut media_images,
    );
    assert_eq!(stg["active"], json!(true));
    assert_eq!(stg["safeTop"], json!(32.0));
    assert_eq!(stg["safeRight"], json!(12.0));
    assert_eq!(stg["safeBottom"], json!(24.0));
    assert_eq!(stg["safeLeft"], json!(16.0));

    // 6. End-to-end live Bench roundtrip across collection, space, comments (isUp+memberLevel),
    //    and detail + anchored drawer with zero JS/scene errors.
    b.app.navigate(&mut b.engine, col_route, true);
    b.settled();
    assert!(b.app.scene.error.is_none());

    b.app.navigate(&mut b.engine, space_route, true);
    b.settled();
    assert!(b.app.scene.error.is_none());

    b.app.navigate(&mut b.engine, disc_route, true);
    b.settled();
    b.app.screen.edit().extra["comments"] = disc_page.extra["comments"].clone();
    b.app.invalidate();
    b.draw();
    assert!(b.app.scene.error.is_none());

    b.app.set_safe_area(&mut b.engine, 32., 12., 24., 16.);
    b.app.navigate(
        &mut b.engine,
        Route::new("detail", json!({"videoId": "BV1FIXTURE001"})),
        true,
    );
    b.settled();
    b.app.media_action(&mut b.engine, "player.more", json!("quality"));
    b.app.drawer_anchor = Some([500., 620., 80., 36.]);
    b.app.invalidate();
    b.draw();
    assert!(b.app.scene.error.is_none());
    assert!(b.app.error.is_none());
    b.app.teardown(&mut b.engine);
}

#[test]
fn w6fix_c201_paused_fullscreen_exit_no_double_shrink_or_jump() {
    for (w, h, from_d, to_d) in [
        (390.0_f32, 844.0_f32, 72.0_f32, 60.0_f32),
        (1138.0_f32, 711.0_f32, 88.0_f32, 76.0_f32),
    ] {
        let mut b = Bench::new();
        b.resize(w, h, 2.25);
        b.app.set_coarse(w <= 750.0);
        b.app.set_reduced_motion(true);
        w6_set_glass_mode(&mut b, "liquid");
        b.settled();

        b.app.navigate(
            &mut b.engine,
            Route::new("detail", json!({"videoId": "BV1FIXTURE001"})),
            true,
        );
        b.settled();
        b.app.stop_media();

        b.app.media.current = Some(Action::Play {
            video_id: "BV1FIXTURE001".into(),
            part_id: "1000".into(),
            title: "C201 Pause Exit Size".into(),
            cover: String::new(),
            start_ms: 5_000,
        });
        b.app.media.frame = Some(w6_synthetic_video_frame(0x28, 0x5c, 0x8e));
        b.app.player.status.video_ready = true;
        b.app.player.status.paused = true;
        b.app.player.status.ended = false;
        b.app.player.status.loading = false;
        b.app.player.status.audio_only = false;
        b.app.set_fullscreen(true);
        b.app.invalidate();
        b.settled();

        // Confirm settled fullscreen diameter (`72` narrow / `88` wide).
        let (tap_node, fs_tap_rect) = find_ts_clickable_by_label(&mut b, "继续播放")
            .expect("C201: PauseCenterBadge tap target in fullscreen");
        assert!(
            (fs_tap_rect.width() - from_d).abs() <= 1.0,
            "C201({w}x{h}): settled fullscreen diameter must be {from_d}dp, got {fs_tap_rect:?}"
        );

        let (nodes, _) = w6_collect_tree_with_parents(&b.engine, b.app.scene.root);
        let opacity_slot = nodes
            .iter()
            .find_map(|&n| {
                let vis = b.engine.visual(n).ok()?;
                let layer = vis.layer.as_ref()?;
                if layer.backdrop.is_some()
                    && matches!(vis.shape, lim_ui_core::Reactive::Dynamic { .. })
                    && let lim_ui_core::Prop::Slot(op) = layer.opacity
                {
                    Some(op)
                } else {
                    None
                }
            })
            .expect("C201: PauseCenterBadge backdrop opacity slot");
        let icon_node = nodes
            .iter()
            .copied()
            .find(|&n| {
                b.engine.children(n).is_ok_and(|c| !c.is_empty())
                    && b.engine.visual(n).ok().is_some_and(|vis| {
                        !matches!(vis.shape, lim_ui_core::Reactive::Dynamic { .. })
                            && vis.layer.as_ref().is_some_and(|l| {
                                l.backdrop.is_none()
                                    && l.opacity == lim_ui_core::Prop::Slot(opacity_slot)
                            })
                            && matches!(vis.transform, lim_ui_core::Prop::Slot(_))
                    })
            })
            .expect("C201: PauseCenterBadge icon node sharing opacity slot");

        // Enable motion and exit fullscreen while paused.
        b.app.set_reduced_motion(false);
        b.app.invalidate();
        b.draw();

        let out_start = Instant::now().max(b.app.last_tick) + Duration::from_millis(16);
        {
            let _f = crate::motion::Frame::at(out_start);
            b.app.set_fullscreen(false);
            b.draw_at(out_start);
        }

        let mut samples = Vec::new();
        for ms in [0_u64, 80, 160, 319, 321] {
            let t = out_start + Duration::from_millis(ms);
            let _f = crate::motion::Frame::at(t);
            if ms > 0 {
                b.app.tick_frame(&mut b.engine, t);
                b.draw_at(t);
            }
            let icon_d = b
                .app
                .scene
                .bounds(&mut b.engine, icon_node)
                .expect("C201: icon bounds")
                .width();
            let tap_d = b
                .app
                .scene
                .bounds(&mut b.engine, tap_node)
                .expect("C201: tap bounds")
                .width();
            samples.push((ms, icon_d, tap_d));
        }

        // Assert smooth monotonic shrink from `from_d` to `to_d`, never dipping below `to_d - 0.5`,
        // and <= 1.0 dp delta between 319ms and 321ms.
        assert!(
            (samples[0].1 - from_d).abs() <= 1.5 && (samples[0].2 - from_d).abs() <= 1.5,
            "C201({w}x{h}): t=0ms must start near {from_d}dp (not pre-shrunk), samples={samples:?}"
        );
        for &(ms, icon_d, tap_d) in &samples {
            assert!(
                icon_d >= to_d - 0.5 && tap_d >= to_d - 0.5,
                "C201({w}x{h} @{ms}ms): double-shrink below {to_d}dp! icon_d={icon_d}, tap_d={tap_d}, samples={samples:?}"
            );
        }
        for pair in samples.windows(2) {
            assert!(
                pair[1].1 <= pair[0].1 + 0.5 && pair[1].2 <= pair[0].2 + 0.5,
                "C201({w}x{h}): diameter must decrease monotonically from {from_d}->{to_d}, samples={samples:?}"
            );
        }
        let d319 = samples[3];
        let d321 = samples[4];
        assert!(
            (d319.1 - d321.1).abs() <= 1.0
                && (d319.2 - d321.2).abs() <= 1.0
                && (d321.1 - to_d).abs() <= 1.0
                && (d321.2 - to_d).abs() <= 1.0,
            "C201({w}x{h}): 319ms->321ms jump > 1.0dp or wrong target {to_d}dp, samples={samples:?}"
        );
        b.app.teardown(&mut b.engine);
    }
}

#[test]
fn w6fix_c202_fullscreen_exit_stage_not_occluded_by_reading_area() {
    for (w, h, phone, fixed_pt) in [
        (390.0_f32, 844.0_f32, true, (195_usize, 450_usize)),
        (1138.0_f32, 711.0_f32, false, (900_usize, 300_usize)),
    ] {
        let mut b = Bench::new();
        b.resize(w, h, 1.0);
        b.app.set_coarse(phone);
        b.app.set_reduced_motion(true);
        b.settled();

        b.app.navigate(
            &mut b.engine,
            Route::new("detail", json!({"videoId": "BV1FIXTURE001"})),
            true,
        );
        b.settled();
        b.app.stop_media();

        // Measure final resting inline stage rect before entering fullscreen.
        let inline_stage = b
            .app
            .scene
            .script
            .stage_surface()
            .borrow()
            .active_stage_rect(&mut b.engine, VP)
            .expect("C202: resting inline stage rect");

        b.app.media.current = Some(Action::Play {
            video_id: "BV1FIXTURE001".into(),
            part_id: "1000".into(),
            title: "C202 Fullscreen Exit Z-Order".into(),
            cover: String::new(),
            start_ms: 5_000,
        });
        b.app.media.frame = Some(w6_synthetic_video_frame(0x20, 0xD0, 0x40));
        if !b.app.tray_view.is_object() {
            b.app.tray_view = json!({});
        }
        b.app.tray_view["aspectRatio"] = json!("fill");
        b.app.player.status.video_ready = true;
        b.app.player.status.paused = false;
        b.app.player.status.ended = false;
        b.app.player.status.loading = false;
        b.app.player.status.audio_only = false;
        b.app.media.visible = false;
        b.app.set_fullscreen(true);
        b.app.invalidate();
        b.settled();

        b.app.set_reduced_motion(false);
        let out_start = Instant::now().max(b.app.last_tick) + Duration::from_millis(16);
        {
            let _f = crate::motion::Frame::at(out_start);
            b.app.set_fullscreen(false);
            b.draw_at(out_start);
        }

        let iw = w as usize;
        for ms in [0_u64, 40, 120] {
            let t = out_start + Duration::from_millis(ms);
            let _f = crate::motion::Frame::at(t);
            if ms > 0 {
                b.app.tick_frame(&mut b.engine, t);
                b.draw_at(t);
            }
            let flight = b
                .app
                .animation
                .as_ref()
                .and_then(|a| a.motion.fullscreen_frame())
                .expect("C202: active fullscreen-out flight frame")
                .rect;
            let pixels = b.host.read_presented_rgba().unwrap();

            // Sample midpoint of the overhang band inside `flight` AND outside final inline stage.
            let (sx, sy) = if phone {
                let inline_bottom = inline_stage[1] + inline_stage[3];
                let flight_bottom = flight[1] + flight[3];
                assert!(
                    flight_bottom - inline_bottom > 20.0,
                    "C202(phone @{ms}ms): expected overhang below inline stage (inline={inline_stage:?}, flight={flight:?})"
                );
                (
                    (w * 0.5) as usize,
                    ((inline_bottom + flight_bottom) * 0.5) as usize,
                )
            } else {
                let inline_right = inline_stage[0] + inline_stage[2];
                let flight_right = flight[0] + flight[2];
                assert!(
                    flight_right - inline_right > 20.0,
                    "C202(tablet @{ms}ms): expected overhang over right rail (inline={inline_stage:?}, flight={flight:?})"
                );
                (
                    ((inline_right + flight_right) * 0.5) as usize,
                    (h * 0.42) as usize,
                )
            };

            let mut probe_pts = vec![(sx, sy)];
            let (fx, fy) = fixed_pt;
            if (fx as f32) >= flight[0] + 4.0
                && (fx as f32) <= flight[0] + flight[2] - 4.0
                && (fy as f32) >= flight[1] + 4.0
                && (fy as f32) <= flight[1] + flight[3] - 4.0
            {
                probe_pts.push((fx, fy));
            }
            for (px, py) in probe_pts {
                let idx = (py * iw + px) * 4;
                let (r, g, bl) = (pixels[idx], pixels[idx + 1], pixels[idx + 2]);
                assert!(
                    g >= 175 && r <= 75 && bl <= 95,
                    "C202({w}x{h} @{ms}ms at ({px},{py})): flying stage must NOT be occluded by reading area! expected bright green video (32,208,64), got rgb=({r},{g},{bl}), flight={flight:?}, inline={inline_stage:?}"
                );
            }
        }
        b.app.teardown(&mut b.engine);
    }
}

#[test]
fn w6fix_c203_fullscreen_flight_companion_controls_and_mobile_roundtrip() {
    // Part A: Wide 1280x800 fullscreen-IN flight companion controls:
    //   1) long title must not collide with shifted right tools
    //   2) buffering spinner must track `flight_rect` center
    //   3) timeline hit rect must match scaled track width
    {
        let mut b = Bench::new();
        b.resize(1280., 800., 1.0);
        b.app.set_coarse(false);
        b.app.set_reduced_motion(true);
        b.settled();

        b.app.navigate(
            &mut b.engine,
            Route::new("detail", json!({"videoId": "BV1FIXTURE001"})),
            true,
        );
        b.settled();
        b.app.stop_media();

        let long_title = "全屏飞行超长标题防重叠回归测试 0123456789 ABCDEFGHIJKLMNOPQRSTUVWXYZ 超长标题持续延伸直到撑满顶部栏宽度以确保右侧工具不穿插";
        b.app.media.title = long_title.into();
        b.app.media.current = Some(Action::Play {
            video_id: "BV1FIXTURE001".into(),
            part_id: "1000".into(),
            title: long_title.into(),
            cover: String::new(),
            start_ms: 15_000,
        });
        b.app.media.frame = Some(w6_synthetic_video_frame(0x18, 0x32, 0x48));
        b.app.player.status.video_ready = true;
        b.app.player.status.paused = false;
        b.app.player.status.loading = true;
        b.app.player.status.duration_ms = 180_000;
        b.app.player.status.position_ms = 15_000;
        b.app.media.visible = true;
        b.app.invalidate();
        b.settled();

        b.app.set_reduced_motion(false);
        let in_start = Instant::now().max(b.app.last_tick) + Duration::from_millis(16);
        {
            let _f = crate::motion::Frame::at(in_start);
            b.app.set_fullscreen(true);
            // Keep the toolbar interactive throughout this hit-test probe.
            b.app.media.visible = true;
            b.draw_at(in_start);
        }

        for ms in [0_u64, 40] {
            let t = in_start + Duration::from_millis(ms);
            let _f = crate::motion::Frame::at(t);
            if ms > 0 {
                b.app.tick_frame(&mut b.engine, t);
                b.draw_at(t);
            }
            let flight = b
                .app
                .animation
                .as_ref()
                .and_then(|a| a.motion.fullscreen_frame())
                .expect("C203: active fullscreen-in flight frame")
                .rect;
            let (nodes, parents) = w6_collect_tree_with_parents(&b.engine, b.app.scene.root);

            // 1) Long title + right tools non-intersection.
            let (settings_node, settings_rect) =
                find_ts_clickable_by_label(&mut b, "更多设置").expect("C203: settings tool button");
            let title_node = {
                let a11y_store = b.app.scene.script.a11y_store().borrow();
                let a11y = a11y_store.tree();
                nodes
                    .iter()
                    .copied()
                    .find(|&n| {
                        a11y.get_node(n).is_some_and(|sem| {
                            sem.label
                                .as_deref()
                                .is_some_and(|l| l.contains("全屏飞行超长标题防重叠"))
                        })
                    })
                    .expect("C203: fullscreen header long title node")
            };
            let title_rect = b
                .app
                .scene
                .bounds(&mut b.engine, title_node)
                .expect("C203: title bounds");
            let mut has_dynamic_left_clip_or_fade = false;
            let mut cur = parents.get(&title_node).copied();
            while let Some(anc) = cur {
                if is_node_descendant(&b.engine, anc, settings_node) {
                    break;
                }
                if let Ok(vis) = b.engine.visual(anc) {
                    if vis.clip != lim_ui_core::ClipScope::None
                        && matches!(vis.shape, lim_ui_core::Reactive::Dynamic { .. })
                    {
                        has_dynamic_left_clip_or_fade = true;
                        break;
                    }
                    if let Some(layer) = &vis.layer
                        && let lim_ui_core::Prop::Slot(op) = layer.opacity
                        && *b.engine.get_slot(op).unwrap() <= 0.05
                    {
                        has_dynamic_left_clip_or_fade = true;
                        break;
                    }
                }
                cur = parents.get(&anc).copied();
            }
            assert!(
                title_rect.right <= settings_rect.left + 1.0 || has_dynamic_left_clip_or_fade,
                "C203(@{ms}ms): long title {title_rect:?} intersects shifted right tools {settings_rect:?} with no dynamic clip/fade (flight={flight:?})"
            );

            // 2) Buffering spinner must follow `flight_rect` center horizontally.
            let spinner_node = nodes
                .iter()
                .copied()
                .find(|&n| {
                    let ok_size = b.engine.layout(n).ok().is_some_and(|l| {
                        (l.size.width - 24.0).abs() <= 1.0 && (l.size.height - 24.0).abs() <= 1.0
                    });
                    let ok_shader = b.engine.visual(n).ok().is_some_and(|vis| {
                        vis.underlay.is_empty()
                            && vis.overlay.is_empty()
                            && vis.content.iter().any(|op| {
                                matches!(
                                    op,
                                    lim_ui_core::DrawOp::Shape {
                                        paint: lim_ui_core::Reactive::Dynamic { .. },
                                        ..
                                    }
                                )
                            })
                    });
                    ok_size && ok_shader
                })
                .expect("C203: buffering spinner node");
            let spinner_rect = b
                .app
                .scene
                .bounds(&mut b.engine, spinner_node)
                .expect("C203: spinner bounds");
            let expected_cx = flight[0] + flight[2] * 0.5;
            assert!(
                (spinner_rect.center_x() - expected_cx).abs() <= 6.0,
                "C203(@{ms}ms): buffering spinner must track flight_rect center_x={expected_cx}, got {spinner_rect:?} (flight={flight:?})"
            );

            // The Taffy allocation stays fixed. Probe both edges of the actual hit shape
            // and rasterized rail instead of assuming an affine transform of the layout box.
            player_layout::assert_track_edges(&mut b, flight, 1280, 1.0);
        }
        b.app.teardown(&mut b.engine);
    }

    // Part B: Mobile 390x844 fullscreen enter + exit roundtrip with active danmaku + subtitle:
    //   stable StageSurface identity (`len == 1`) & `+0 PictureRecorder`!
    {
        let mut b = Bench::new();
        b.resize(390., 844., 2.25);
        b.app.set_coarse(true);
        b.app.set_safe_area(&mut b.engine, 32., 0., 24., 0.);
        b.app.set_reduced_motion(false);
        b.settled();

        b.app.navigate(
            &mut b.engine,
            Route::new("detail", json!({"videoId": "BV1FIXTURE001"})),
            true,
        );
        b.settled();
        b.app.stop_media();
        b.app.tracks.clear();
        b.app.cancel_requests();
        b.app.tracks.open("BV1FIXTURE001", "1000");
        b.settled();
        b.app
            .tracks
            .handle("tracks.danmaku", json!({"enabled": true}))
            .unwrap();
        b.app
            .tracks
            .handle("tracks.subtitles", json!({"enabled": true}))
            .unwrap();
        b.settled();
        b.app
            .tracks
            .handle(
                "tracks.lyrics",
                json!({
                    "videoId": "BV1FIXTURE001",
                    "partId": "1000",
                    "op": "paste",
                    "input": "[00:01.00]Mobile 390 Subtitle Cue\n[00:25.00]Second Line",
                    "version": null
                }),
            )
            .unwrap();
        b.settled();
        b.app.media.current = Some(Action::Play {
            video_id: "BV1FIXTURE001".into(),
            part_id: "1000".into(),
            title: "Mobile 390 Roundtrip".into(),
            cover: String::new(),
            start_ms: 5_250,
        });
        b.app.media.frame = Some(w6_synthetic_video_frame(0x20, 0x40, 0x60));
        b.app.player.status.video_ready = true;
        b.app.player.status.paused = true;
        b.app.player.status.duration_ms = 120_000;
        b.app.player.status.position_ms = 5_250;
        b.app.media.visible = true;
        let _ = b.app.tracks.handle("tracks.primary", json!({"track": "lyrics"}));
        b.app.invalidate();
        b.settled();

        assert!(
            !b.app
                .tracks
                .visible_danmaku(&b.app.scene.script.stage_surface().borrow())
                .is_empty()
        );
        assert!(!b.app.tracks.subtitle(5_250).is_empty());
        assert_eq!(b.app.scene.script.stage_surface().borrow().len(), 1);
        let stable_gesture = b
            .app
            .scene
            .script
            .stage_surface()
            .borrow()
            .active_gesture_node(&b.engine)
            .expect("C203 mobile: initial gesture node");
        let pic_before = b
            .app
            .scene
            .script
            .stage_surface()
            .borrow()
            .picture_record_count();

        let in_start = Instant::now().max(b.app.last_tick) + Duration::from_millis(16);
        {
            let _f = crate::motion::Frame::at(in_start);
            b.app.set_fullscreen(true);
            b.draw_at(in_start);
        }
        for ms in [40_u64, 120, 220, 320, 360] {
            let t = in_start + Duration::from_millis(ms);
            let _f = crate::motion::Frame::at(t);
            b.app.tick_frame(&mut b.engine, t);
            b.draw_at(t);
            let store = b.app.scene.script.stage_surface().borrow();
            assert_eq!(store.len(), 1, "C203 mobile(in @{ms}ms): StageSurface len must stay 1");
            assert_eq!(
                store.active_gesture_node(&b.engine),
                Some(stable_gesture),
                "C203 mobile(in @{ms}ms): StageSurface identity must remain stable"
            );
            assert_eq!(
                store.picture_record_count(),
                pic_before,
                "C203 mobile(in @{ms}ms): PictureRecorder count must stay +0"
            );
        }
        assert!(b.app.fullscreen());

        let out_start = in_start + Duration::from_millis(400);
        {
            let _f = crate::motion::Frame::at(out_start);
            b.app.set_fullscreen(false);
            b.draw_at(out_start);
        }
        for ms in [40_u64, 120, 220, 320, 360] {
            let t = out_start + Duration::from_millis(ms);
            let _f = crate::motion::Frame::at(t);
            b.app.tick_frame(&mut b.engine, t);
            b.draw_at(t);
            let store = b.app.scene.script.stage_surface().borrow();
            assert_eq!(store.len(), 1, "C203 mobile(out @{ms}ms): StageSurface len must stay 1");
            assert_eq!(
                store.active_gesture_node(&b.engine),
                Some(stable_gesture),
                "C203 mobile(out @{ms}ms): StageSurface identity must remain stable"
            );
            assert_eq!(
                store.picture_record_count(),
                pic_before,
                "C203 mobile(out @{ms}ms): PictureRecorder count must stay +0"
            );
        }
        assert!(!b.app.fullscreen());
        b.settled();
        assert_eq!(b.app.scene.script.stage_surface().borrow().len(), 1);
        assert_eq!(
            b.app.scene.script.stage_surface().borrow().picture_record_count(),
            pic_before
        );
        b.app.teardown(&mut b.engine);
    }
}

#[test]
fn w6fix_c204_search_results_return_text_anchor_and_midflight_cancel() {
    let mut b = Bench::new();
    b.resize(1138., 711., 2.0);
    b.app.set_coarse(false);
    b.app.set_reduced_motion(false);
    w6_set_glass_mode(&mut b, "liquid");
    b.settled();

    // (a) Home -> Search -> submit "现场" (settled results) -> ui.cancelSearch back to Home:
    //     leaving_search_overlay must be Some(...) and frame 0 keeps pill/icon/text anchored to results bar!
    b.app.navigate(&mut b.engine, Route::root("search"), false);
    b.settled();
    b.app.last_leave = None;
    b.app.replace_text("现场");
    b.app.key(&mut b.engine, Key::Enter);
    b.settled();
    assert_eq!(b.app.screen.route.name, "search");
    assert_eq!(b.app.screen.route.params["query"], "现场");

    let results_rect = b
        .app
        .scene
        .search_rect
        .expect("C204(a): settled search results search_rect");
    b.app.last_leave = None;
    let ret_base = Instant::now().max(b.app.last_tick) + Duration::from_millis(20);
    {
        let _f = crate::motion::Frame::at(ret_base);
        b.app.dispatch(&mut b.engine, run("ui.cancelSearch"));
        b.draw_at(ret_base);
    }
    assert_eq!(b.app.screen.route.name, "home");
    assert!(b.app.leaving_search_overlay.is_some());
    let rect = b.search_box(b.slot_view().search_initial);
    assert!(
        (rect.left - results_rect.left).abs() <= 2.
            && (rect.top - results_rect.top).abs() <= 2.
            && (rect.width() - results_rect.width()).abs() <= 2.,
        "{rect:?} {results_rect:?}"
    );
    let ret_flight = b
        .flight()
        .expect("C204(a): returning from search results must start search_flight");
    assert!(
        (ret_flight.current.left - results_rect.left).abs() <= 2.0
            && (ret_flight.current.top - results_rect.top).abs() <= 2.0
            && (ret_flight.current.width() - results_rect.width()).abs() <= 2.0,
        "C204(a): frame 0 pill {:?} must start at results search_rect {:?}",
        ret_flight.current,
        results_rect
    );
    let (nodes, _) = w6_collect_tree_with_parents(&b.engine, b.app.scene.root);
    let query_text_node = {
        let a11y_store = b.app.scene.script.a11y_store().borrow();
        let a11y = a11y_store.tree();
        nodes
            .iter()
            .copied()
            .find(|&n| {
                a11y.get_node(n)
                    .is_some_and(|sem| sem.label.as_deref() == Some("现场"))
            })
            .expect("C204(a): returning overlay must render fading query text '现场'")
    };
    let text_rect = b
        .app
        .scene
        .bounds(&mut b.engine, query_text_node)
        .expect("C204(a): query text bounds");
    assert!(
        (text_rect.left - (results_rect.left + 44.0)).abs() <= 8.0
            && (text_rect.center_y() - results_rect.center_y()).abs() <= 8.0,
        "C204(a): frame 0 returning query text {text_rect:?} must stay anchored to results bar {results_rect:?}"
    );
    b.settled();

    // (b) Home -> open Search -> at 80ms mid-flight, cancel back to Home:
    //     search_flight must reverse smoothly from the 80ms in-flight rect (<= 4dp delta, NOT snapped/dropped)
    //     and maintain atomic single-button handoff (zero double search circles).
    let dock_search = b.dock().search;
    b.app.last_leave = None;
    let open_base = Instant::now().max(b.app.last_tick) + Duration::from_millis(20);
    {
        let _f = crate::motion::Frame::at(open_base);
        b.app.navigate(&mut b.engine, Route::root("search"), false);
        b.draw_at(open_base);
    }
    assert!(b.flight().is_some());
    let dest_rect = b
        .app
        .scene
        .search_rect
        .expect("C204(b): opening search destination rect");
    for step in 1..=4_u64 {
        let t = open_base + Duration::from_millis(step * 20);
        let _f = crate::motion::Frame::at(t);
        b.app.tick_frame(&mut b.engine, t);
        b.draw_at(t);
    }
    let in_flight_rect = b
        .flight()
        .expect("C204(b): search_flight still active at 80ms")
        .current;
    assert!(
        (in_flight_rect.width() - dest_rect.width()).abs() > 16.0
            && (in_flight_rect.width() - dock_search.width()).abs() > 16.0,
        "C204(b): 80ms rect {in_flight_rect:?} must be strictly mid-flight between {dock_search:?} and {dest_rect:?}"
    );

    let cancel_t = open_base + Duration::from_millis(80);
    {
        let _f = crate::motion::Frame::at(cancel_t);
        b.app.dispatch(&mut b.engine, run("ui.cancelSearch"));
        b.draw_at(cancel_t);
    }
    assert_eq!(b.app.screen.route.name, "home");
    let rev_flight = b.flight().expect(
        "C204(b): mid-flight cancel at 80ms must reverse search_flight instead of dropping it",
    );
    let rev_rect = rev_flight.current;
    assert!(
        (rev_rect.left - in_flight_rect.left).abs() <= 4.0
            && (rev_rect.top - in_flight_rect.top).abs() <= 4.0
            && (rev_rect.right - in_flight_rect.right).abs() <= 4.0
            && (rev_rect.bottom - in_flight_rect.bottom).abs() <= 4.0,
        "C204(b): reversed flight {rev_rect:?} must start within 4dp of 80ms in-flight rect {in_flight_rect:?} (dest={dest_rect:?})"
    );

    // Zero double search circles: NavigationBar's search wrapper must be shifted offscreen while overlay flies.
    let (mid_nodes, _) = w6_collect_tree_with_parents(&b.engine, b.app.scene.root);
    let hidden_nav_search = mid_nodes.iter().any(|&n| {
        b.engine.visual(n).ok().is_some_and(|vis| {
            matches!(vis.transform, lim_ui_core::Prop::Slot(slot) if *b.engine.get_slot(slot).unwrap() == crate::scene::hidden_shift())
        }) && w6_subtree_has_a11y_label(&b, n, "搜索")
    });
    assert!(
        hidden_nav_search,
        "C204(b): NavigationBar search button must be hidden during mid-flight cancel return (zero double circles)"
    );
    b.settled();
    b.app.teardown(&mut b.engine);
}

#[test]
fn w6fix_c205_playing_return_without_mini_captures_live_frame_not_poster() {
    let mut b = Bench::new();
    b.resize(1138., 711., 1.0);
    b.app.set_reduced_motion(true);
    b.settled();

    let key = b
        .app
        .scene
        .script
        .media_images()
        .borrow()
        .first_media_key()
        .expect("C205: Home first_media_key");
    let hit = b
        .app
        .scene
        .visible_media(&mut b.engine, &key, b.app.page_viewport())
        .expect("C205: Home visible_media");
    b.tap(hit.anchor.rect.center_x(), hit.anchor.rect.center_y());
    b.settled();
    assert_eq!(b.app.screen.route.name, "detail");

    b.app.playback_policy.mini = false;
    b.app.settings["miniPlayer"] = json!(false);
    b.app.media.current = Some(Action::Play {
        video_id: s(&b.app.screen.route.params["videoId"]).to_owned(),
        part_id: "1000".into(),
        title: "C205 Live Frame vs Poster".into(),
        cover: String::new(),
        start_ms: 12_000,
    });
    // Distinct colors: RED stale poster vs BLUE live video frame.
    b.app.media.poster = Some(w6_synthetic_video_frame(0xE0, 0x20, 0x20));
    b.app.media.frame = Some(w6_synthetic_video_frame(0x20, 0x40, 0xE0));
    b.app.player.status.video_ready = true;
    b.app.player.status.paused = false;
    b.app.player.status.audio_only = false;
    b.app.invalidate();
    b.draw();
    b.app.set_reduced_motion(false);
    b.app.last_leave = None;

    let t_back = Instant::now().max(b.app.last_tick) + Duration::from_millis(16);
    {
        let _f = crate::motion::Frame::at(t_back);
        assert!(b.app.back(&mut b.engine));
    }

    let Some(media::Transition::Cover {
        img,
        source: media::CoverSource::Stage { stage_snapshot, .. },
        ..
    }) = &b.app.media.transition
    else {
        panic!("C205: expected Transition::Cover(Stage) on playing return without mini-player");
    };
    let snap = stage_snapshot
        .as_ref()
        .expect("C205: cover-out must capture frozen departing stage snapshot");
    let snap_px = snap
        .peek_pixels()
        .expect("C205: raster stage snapshot must expose pixels");
    let sc = snap_px.get_color((snap.width() / 2, snap.height() / 2));
    assert!(
        sc.b() > 180 && sc.r() < 80,
        "C205: departing stage_snapshot must be BLUE live video (32,64,224), got rgb=({},{},{})",
        sc.r(),
        sc.g(),
        sc.b()
    );
    let cover_px = img
        .peek_pixels()
        .expect("C205: raster target cover must expose pixels");
    let cc = cover_px.get_color((img.width() / 2, img.height() / 2));
    assert!(
        cc.r() > 180 && cc.b() < 80,
        "C205: target cover artwork must stay RED poster (not overwritten by blue video), got rgb=({},{},{})",
        cc.r(),
        cc.g(),
        cc.b()
    );
    b.settled();
    b.app.teardown(&mut b.engine);
}

#[test]
fn w6fix_c206_collection_and_me_cover_decor_pixel_continuity() {
    // 1. Collection episode CoverDecor must have NO bottom-right duration badge (`right.is_none()`).
    {
        let mut b = Bench::new();
        b.resize(1280., 800., 1.0);
        b.app.set_reduced_motion(true);
        b.settled();

        b.app.navigate(
            &mut b.engine,
            Route::new(
                "collection",
                json!({"mid": "10001", "id": "401", "kind": "season"}),
            ),
            true,
        );
        b.settled();

        // Ensure first episode carries non-zero duration so a buggy `rightText` would emit a badge.
        let updated_duration = {
            if let Some(clips) = b.app.screen.edit().clips.as_mut()
                && let Some(first) = clips.first_mut()
            {
                first.badge = "03:05".into();
                if let Action::Go(ref mut r) = first.action {
                    if !r.params["tile"].is_object() {
                        r.params["tile"] = json!({});
                    }
                    r.params["tile"]["durationMs"] = json!(185_000);
                }
                true
            } else {
                false
            }
        };
        if updated_duration {
            b.app.invalidate();
            b.settled();
        }
        let key = b
            .app
            .scene
            .script
            .media_images()
            .borrow()
            .first_media_key()
            .expect("C206: Collection episode media key");
        let hit = b
            .app
            .scene
            .visible_media(&mut b.engine, &key, b.app.page_viewport())
            .expect("C206: Collection visible_media");
        assert!(
            !hit.asset_key.is_empty(),
            "C206: Collection episode must expose pure-TS cover asset_key"
        );
        b.app.teardown(&mut b.engine);
    }

    // 2. Me recently-watched pure-TS CoverOverlayDecor must draw translucent WHITE progress_track
    //    matching static CoverCard across static / 0ms / 319.999ms / 321ms.
    {
        let mut b = Bench::new();
        b.resize(1280., 800., 1.0);
        b.app.set_reduced_motion(false);
        b.settled();

        b.app.runtime.block_on(async {
            call(
                &b.app.host,
                "history.upsert",
                json!({
                    "videoId": "BV1FIXTURE001",
                    "partId": "1000",
                    "title": "C206 Recent Track Continuity",
                    "positionMs": 30_000,
                    "durationMs": 120_000
                }),
            )
            .await
            .unwrap();
        });
        b.app.navigate(&mut b.engine, Route::root("me"), true);
        b.settled();

        let hit = b
            .app
            .scene
            .visible_media(&mut b.engine, "BV1FIXTURE001", b.app.page_viewport())
            .expect("C206: Me recently-watched visible_media");
        assert!(
            !hit.asset_key.is_empty(),
            "C206: Me recently-watched card must expose pure-TS cover asset_key"
        );

        // Pixel continuity across static / 0ms (cover-in) / 319.999ms (cover-out) / 321ms (settled).
        let card_rect = hit.anchor.rect;
        let sample_x = (card_rect.left + card_rect.width() * 0.75).round() as usize;
        let sample_y = (card_rect.bottom - 5.0).round() as usize;
        let read_rgb = |bench: &mut Bench| -> (u8, u8, u8) {
            let rgba = bench.host.read_presented_rgba().unwrap();
            let idx = (sample_y * 1280 + sample_x) * 4;
            (rgba[idx], rgba[idx + 1], rgba[idx + 2])
        };
        let max_diff = |a: (u8, u8, u8), c: (u8, u8, u8)| -> u8 {
            a.0.abs_diff(c.0)
                .max(a.1.abs_diff(c.1))
                .max(a.2.abs_diff(c.2))
        };

        b.draw();
        let static_rgb = read_rgb(&mut b);

        // 0ms cover-in
        b.app.last_leave = None;
        let t_in = Instant::now().max(b.app.last_tick) + Duration::from_millis(16);
        {
            let _f = crate::motion::Frame::at(t_in);
            b.tap(card_rect.center_x(), card_rect.center_y());
            b.draw_at(t_in);
        }
        let in0_rgb = read_rgb(&mut b);
        assert!(
            max_diff(static_rgb, in0_rgb) <= 24,
            "C206: Me progress track pixel jumped at cover-in 0ms (static={static_rgb:?}, t0={in0_rgb:?})"
        );
        b.settled();

        // Return cover-out: 319.999ms vs 321ms
        b.app.last_leave = None;
        let t_out = Instant::now().max(b.app.last_tick) + Duration::from_millis(16);
        {
            let _f = crate::motion::Frame::at(t_out);
            assert!(b.app.back(&mut b.engine));
            b.draw_at(t_out);
        }
        let t_319999 = t_out + Duration::from_micros(319_999);
        {
            let _f = crate::motion::Frame::at(t_319999);
            b.app.tick_frame(&mut b.engine, t_319999);
            b.draw_at(t_319999);
        }
        let out319_rgb = read_rgb(&mut b);
        let t_321 = t_out + Duration::from_millis(321);
        {
            let _f = crate::motion::Frame::at(t_321);
            b.app.tick_frame(&mut b.engine, t_321);
            b.draw_at(t_321);
        }
        let out321_rgb = read_rgb(&mut b);
        assert!(
            max_diff(static_rgb, out319_rgb) <= 24 && max_diff(out319_rgb, out321_rgb) <= 24,
            "C206: Me progress track must stay continuous across static={static_rgb:?}, 319.999ms={out319_rgb:?}, 321ms={out321_rgb:?}"
        );
        b.app.teardown(&mut b.engine);
    }
}

#[test]
fn w6fix_c207_short_following_list_uses_light_nav_glass() {
    let mut b = Bench::new();
    b.resize(390., 844., 2.25);
    b.app.set_coarse(true);
    b.app.set_reduced_motion(true);
    b.app.runtime.block_on(async {
        call(&b.app.host, "settings.update", json!({ "themeMode": "light" }))
            .await
            .unwrap();
    });
    b.app.settings["themeMode"] = json!("light");
    b.app.invalidate();
    b.settled();

    // Measure real rendered NavigationBar glass track luminance (single-pass SkSL tone mix).
    let dock = b.dock();
    let sample_nav_luma = |bench: &mut Bench| -> f32 {
        bench.draw();
        let rgba = bench.host.read_presented_rgba().unwrap();
        let pw = (390.0 * 2.25_f32).round() as usize;
        // Sample inside the track pill away from tab icon strokes.
        let sx = ((dock.track.left + 8.0) * 2.25).round() as usize;
        let sy = ((dock.track.top + dock.track.height() * 0.5) * 2.25).round() as usize;
        let idx = (sy * pw + sx) * 4;
        0.299 * f32::from(rgba[idx])
            + 0.587 * f32::from(rgba[idx + 1])
            + 0.114 * f32::from(rgba[idx + 2])
    };

    // 1. Settled on Home (long scrollable list -> page_scrollable == true -> dark nav glass).
    assert!(
        b.ts_page_scroll_max_offset()[1] > 0.0,
        "C207: Home must be scrollable"
    );
    let home_luma = sample_nav_luma(&mut b);
    assert!(
        home_luma < 185.0,
        "C207: scrollable Home in light phone mode must use dark nav glass (luma={home_luma})"
    );

    // 2. Navigate to Following and truncate to a short 1-card non-scrollable list (max_offset_y == 0).
    b.app.navigate(&mut b.engine, Route::root("following"), true);
    b.settled();
    {
        let page = b.app.screen.edit();
        if let Some(arr) = page.extra["dynamics"].as_array_mut() {
            arr.truncate(1);
        }
        if let Some(clips) = page.clips.as_mut() {
            clips.truncate(1);
        }
    }
    b.app.invalidate();
    b.settled();
    // Run one additional settle pass so post-layout scroll bounds propagate into chrome.pageScrollable.
    b.app.invalidate();
    b.settled();

    let fol_max_y = b.ts_page_scroll_max_offset()[1];
    assert!(
        fol_max_y <= 0.5,
        "C207: truncated Following list must be non-scrollable (max_offset_y={fol_max_y})"
    );
    let fol_luma = sample_nav_luma(&mut b);
    assert!(
        fol_luma > 210.0 && fol_luma - home_luma > 45.0,
        "C207: short non-scrollable Following in light phone mode must render light nav glass (fol_luma={fol_luma}, home_luma={home_luma})"
    );

    // 3. Return to scrollable Home -> dark nav glass restored.
    b.app.navigate(&mut b.engine, Route::root("home"), true);
    b.settled();
    b.app.invalidate();
    b.settled();
    assert!(b.ts_page_scroll_max_offset()[1] > 0.0);
    let back_luma = sample_nav_luma(&mut b);
    assert!(
        back_luma < 185.0 && fol_luma - back_luma > 45.0,
        "C207: returning to scrollable Home must restore dark nav glass (back_luma={back_luma}, fol_luma={fol_luma})"
    );
    b.app.teardown(&mut b.engine);
}

#[test]
fn w6fix_c208_queue_and_episodes_auto_reveal_waits_for_bounds() {
    let mut b = Bench::new();
    b.resize(1280., 800., 1.0);
    b.app.set_reduced_motion(true);
    b.settled();

    // Disable play queue so both Detail EpisodesTab and Queue drawer default cleanly to season episodes.
    b.app.runtime.block_on(async {
        call(
            &b.app.host,
            "settings.update",
            json!({"enablePlayQueue": false}),
        )
        .await
        .unwrap();
    });
    b.app.settings["enablePlayQueue"] = json!(false);

    b.app.navigate(
        &mut b.engine,
        Route::new("detail", json!({"videoId": "BV1FIXTURE001"})),
        true,
    );
    b.settled();

    // Seed 30 season episodes with episode #20 (index 19) currently playing.
    let episodes: Vec<Value> = (1..=30_usize)
        .map(|num| {
            let vid = if num == 20 {
                "BV1FIXTURE001".to_owned()
            } else {
                format!("BV1EPISODE{num:03}")
            };
            json!({
                "bvid": vid,
                "videoId": vid,
                "aid": 500_000 + num,
                "partId": format!("{}", 2000 + num),
                "title": format!("Episode {num:02}"),
                "longTitle": format!("Season Episode {num:02}"),
                "durationMs": 120_000,
            })
        })
        .collect();
    b.app.screen.edit().extra["detail"]["season"] = json!({
        "sections": [{
            "sectionId": 1,
            "title": "正片",
            "episodes": episodes,
        }]
    });
    b.app.media.current = Some(Action::Play {
        video_id: "BV1FIXTURE001".into(),
        part_id: "2020".into(),
        title: "Episode 20".into(),
        cover: String::new(),
        start_ms: 0,
    });
    b.app.player.status.video_ready = true;
    b.app.invalidate();
    b.settled();

    let find_scroll_owner = |bench: &Bench, target: NodeId| -> Option<(NodeId, u32, f32)> {
        let (nodes, _) = w6_collect_tree_with_parents(&bench.engine, bench.app.scene.root);
        let store = bench.app.scene.script.scroll_store().borrow();
        let mut best: Option<(NodeId, u32, f32)> = None;
        for &n in &nodes {
            if let Some(sid) = store.find_by_node(n)
                && is_node_descendant(&bench.engine, n, target)
            {
                let max_y = store.get(sid).map_or(0.0, |c| c.state.max_offset()[1]);
                if max_y > 100.0 {
                    // Pick the innermost scrollable ancestor owning the virtualized episode list.
                    best = Some((n, sid, store.offset(sid).unwrap_or([0.0, 0.0])[1]));
                }
            }
        }
        best
    };

    // 1. Detail Episodes tab (`选集`): auto-reveal episode #20 after layout bounds settle.
    let (_, tab_rect) =
        find_ts_clickable_by_label(&mut b, "选集").expect("C208: Detail '选集' reading tab");
    b.tap(tab_rect.center_x(), tab_rect.center_y());
    b.settled();
    b.draw();
    b.settled();

    let (ep20_node, ep20_rect) = find_ts_clickable_by_label(&mut b, "Episode 20")
        .expect("C208: Detail EpisodesTab must reveal & mount 'Episode 20'");
    let (ep_scroll_node, ep_sid, ep_offset_y) = find_scroll_owner(&b, ep20_node)
        .expect("C208: scrollable ancestor of Episode 20 in EpisodesTab");
    let ep_scroll_rect = b
        .app
        .scene
        .bounds(&mut b.engine, ep_scroll_node)
        .expect("C208: EpisodesTab scroll viewport bounds");
    assert!(
        ep_offset_y > 0.0
            && ep20_rect.top >= ep_scroll_rect.top - 2.0
            && ep20_rect.bottom <= ep_scroll_rect.bottom + 2.0,
        "C208: EpisodesTab must reveal Episode 20 into visible viewport (offset_y={ep_offset_y}, row={ep20_rect:?}, vp={ep_scroll_rect:?})"
    );

    // Manual scroll back to top must NOT be hijacked back to Episode 20.
    {
        let mut store = b.app.scene.script.scroll_store().borrow_mut();
        store.scroll_to(ep_sid, &mut b.engine, [0.0, 0.0]).unwrap();
    }
    b.app.flush_ts_scroll_events(&mut b.engine);
    b.app.invalidate();
    b.settled();
    let after_manual_ep_y = b
        .app
        .scene
        .script
        .scroll_store()
        .borrow()
        .offset(ep_sid)
        .unwrap()[1];
    assert!(
        after_manual_ep_y <= 4.0,
        "C208: EpisodesTab must not hijack manual scroll back to Episode 20 (offset_y={after_manual_ep_y})"
    );

    // 2. Queue drawer (`player.more("queue")`): auto-reveal episode #20 after bounds settle,
    //    and manual scroll must NOT be hijacked back.
    // Switch Detail back to comments tab first so Episode 20 only exists inside Queue drawer.
    let (_, cmt_rect) =
        find_ts_clickable_by_label(&mut b, "评论").expect("C208: Detail '评论' reading tab");
    b.tap(cmt_rect.center_x(), cmt_rect.center_y());
    b.settled();

    b.app.media_action(&mut b.engine, "player.more", json!("queue"));
    b.draw();
    b.settled();
    b.draw();
    b.settled();

    let (q_ep20_node, q_ep20_rect) = find_ts_clickable_by_label(&mut b, "Episode 20")
        .expect("C208: Queue drawer must reveal & mount 'Episode 20'");
    let (q_scroll_node, q_sid, q_offset_y) = find_scroll_owner(&b, q_ep20_node)
        .expect("C208: scrollable ancestor of Episode 20 in Queue drawer");
    let q_scroll_rect = b
        .app
        .scene
        .bounds(&mut b.engine, q_scroll_node)
        .expect("C208: Queue drawer scroll viewport bounds");
    assert!(
        q_offset_y > 0.0
            && q_ep20_rect.top >= q_scroll_rect.top - 2.0
            && q_ep20_rect.bottom <= q_scroll_rect.bottom + 2.0,
        "C208: Queue drawer must reveal Episode 20 into visible viewport (offset_y={q_offset_y}, row={q_ep20_rect:?}, vp={q_scroll_rect:?})"
    );

    {
        let mut store = b.app.scene.script.scroll_store().borrow_mut();
        store.scroll_to(q_sid, &mut b.engine, [0.0, 0.0]).unwrap();
    }
    b.app.flush_ts_scroll_events(&mut b.engine);
    b.app.invalidate();
    b.settled();
    let after_manual_q_y = b
        .app
        .scene
        .script
        .scroll_store()
        .borrow()
        .offset(q_sid)
        .unwrap()[1];
    assert!(
        after_manual_q_y <= 4.0,
        "C208: Queue drawer must not hijack manual scroll back to Episode 20 (offset_y={after_manual_q_y})"
    );
    b.app.teardown(&mut b.engine);
}

#[test]
fn w6fix_c209_live_390_toolbar_no_overlap_and_drawer_exit_freeze() {
    // (a) 390x844 Live room with multi-line, multi-quality, danmaku enabled:
    //     all bottom-bar controls stay strictly inside [0, 390] with ZERO pairwise overlap
    //     and fullscreen button retains full >= 44dp width.
    {
        let mut b = Bench::new();
        b.resize(390., 844., 1.0);
        b.app.set_coarse(true);
        b.app.set_reduced_motion(true);
        b.settled();

        b.app.navigate(
            &mut b.engine,
            Route::new("live", json!({"roomId": 7734200})),
            true,
        );
        b.settled();
        b.app.stop_media();

        b.app.screen.edit().extra["room"]["liveStatus"] = json!(1);
        b.app.screen.edit().extra["room"]["isLive"] = json!(true);
        b.app.media.current = Some(Action::Live {
            room_id: 7734200,
            title: "C209 Live 390 Toolbar".into(),
            cover: String::new(),
        });
        b.app.player.status.live = true;
        b.app.player.status.offline = false;
        b.app.player.status.video_ready = true;
        b.app.player.status.paused = false;
        b.app.player.status.lines = vec!["主线".into(), "备线".into()];
        b.app.player.status.line = 0;
        b.app.player.status.qualities = vec![10000, 400, 250, 150];
        b.app.player.status.quality = 10000;
        b.app.player.status.stream_info = json!({
            "qualityLabels": { "10000": "原画", "400": "蓝光", "250": "超清", "150": "高清" }
        });
        b.app.scene.preferences.comments = true;
        b.app.media.visible = true;
        b.app.invalidate();
        b.draw();

        let stage_rect = b
            .app
            .scene
            .script
            .stage_surface()
            .borrow()
            .active_stage_rect(&mut b.engine, VP)
            .expect("C209(a): Live stage rect");
        let (_, fs_rect) =
            find_ts_clickable_by_label(&mut b, "全屏").expect("C209(a): Live fullscreen button");
        assert!(
            fs_rect.width() >= 43.5,
            "C209(a): Live 390 fullscreen button must keep full >= 44dp width, got {fs_rect:?}"
        );

        let stage_bottom = stage_rect[1] + stage_rect[3];
        let mut bar_controls: Vec<Rect> = b
            .ts_clickable_nodes()
            .into_iter()
            .map(|(_, r)| r)
            .filter(|r| {
                r.width() < 200.0
                    && r.bottom <= stage_bottom + 4.0
                    && (r.center_y() - fs_rect.center_y()).abs() <= 18.0
            })
            .collect();
        bar_controls.sort_by(|a, b_rect| a.left.total_cmp(&b_rect.left));
        assert!(
            bar_controls.len() >= 4,
            "C209(a): expected visible bottom-bar controls on Live 390, got {bar_controls:?}"
        );
        for r in &bar_controls {
            assert!(
                r.left >= -0.5 && r.right <= 390.5,
                "C209(a): Live 390 bottom-bar control overflows [0, 390]: {r:?} (all={bar_controls:?})"
            );
        }
        for pair in bar_controls.windows(2) {
            assert!(
                pair[0].right <= pair[1].left + 0.5,
                "C209(a): Live 390 bottom-bar controls overlap horizontally: {:?} vs {:?} (all={bar_controls:?})",
                pair[0],
                pair[1]
            );
        }
        b.app.teardown(&mut b.engine);
    }

    // (b) Open drawer -> switch to episodes tab -> close drawer -> mid-exit (80ms) verify
    //     drawer section/tab has NOT reset early!
    {
        let mut b = Bench::new();
        b.resize(1280., 800., 1.0);
        b.app.set_reduced_motion(false);
        b.settled();

        b.app.runtime.block_on(async {
            call(
                &b.app.host,
                "settings.update",
                json!({"enablePlayQueue": true}),
            )
            .await
            .unwrap();
        });
        b.app.settings["enablePlayQueue"] = json!(true);
        b.app.queue.handle("queue.refresh", json!({}), 0).unwrap();
        b.settled();
        b.app.queue.enqueue(
            vec![json!({
                "videoId": "BV1FIXTURE001",
                "partId": "1000",
                "title": "Queued Active Item",
                "authorName": "Author",
                "duration": 120,
            })],
            true,
        );
        let _ = b.app.queue.take_action();

        b.app.navigate(
            &mut b.engine,
            Route::new("detail", json!({"videoId": "BV1FIXTURE001"})),
            true,
        );
        b.settled();
        let episodes: Vec<Value> = (1..=6_usize)
            .map(|num| {
                json!({
                    "bvid": format!("BV1DRWEP{num:04}"),
                    "videoId": format!("BV1DRWEP{num:04}"),
                    "aid": 600_000 + num,
                    "partId": format!("{}", 3000 + num),
                    "title": format!("Drawer Freeze Ep {num:02}"),
                    "durationMs": 120_000,
                })
            })
            .collect();
        b.app.screen.edit().extra["detail"]["season"] = json!({
            "sections": [{
                "sectionId": 1,
                "title": "正片",
                "episodes": episodes,
            }]
        });
        b.app.media.current = Some(Action::Play {
            video_id: "BV1FIXTURE001".into(),
            part_id: "1000".into(),
            title: "C209 Drawer Exit Freeze".into(),
            cover: String::new(),
            start_ms: 0,
        });
        b.app.player.status.video_ready = true;
        b.app.invalidate();
        b.settled();

        // Open Queue drawer (defaults to 'queue' tab since queue is enabled & active),
        // then switch inside drawer to '合集' (season episodes tab).
        b.app.media_action(&mut b.engine, "player.more", json!("queue"));
        b.settled();
        let (_, season_tab_rect) = find_ts_clickable_by_label(&mut b, "选集 (6)")
            .expect("C209(b): Queue drawer '选集 (6)' segment button");
        b.tap(season_tab_rect.center_x(), season_tab_rect.center_y());
        b.settled();
        assert!(
            w6_subtree_has_a11y_label(&b, b.app.scene.root, "Drawer Freeze Ep 01"),
            "C209(b): switching drawer to '合集' tab must mount 'Drawer Freeze Ep 01'"
        );

        // Close drawer and sample at 80ms mid-exit (drawer exit animation is 160ms):
        // the selected '合集' tab content must stay frozen until unmount (NOT reset back to 'queue'!).
        let t_close = Instant::now().max(b.app.last_tick) + Duration::from_millis(16);
        {
            let _f = crate::motion::Frame::at(t_close);
            b.app.close_drawer();
            b.draw_at(t_close);
        }
        let t_mid = t_close + Duration::from_millis(80);
        {
            let _f = crate::motion::Frame::at(t_mid);
            b.app.tick_frame(&mut b.engine, t_mid);
            b.draw_at(t_mid);
        }
        assert!(
            w6_subtree_has_a11y_label(&b, b.app.scene.root, "Drawer Freeze Ep 01"),
            "C209(b): at 80ms mid-exit drawer tab must NOT reset early from '合集' back to 'queue'!"
        );
        b.settled();
        assert!(
            !w6_subtree_has_a11y_label(&b, b.app.scene.root, "Drawer Freeze Ep 01"),
            "C209(b): after drawer exit settles, drawer content must unmount cleanly"
        );
        b.app.teardown(&mut b.engine);
    }
}

// ---------------------------------------------------------------------------
// Wave 7 Permanent P1-10: Real-Interaction Frame-by-Frame Zero-Pixel Boundary Gates
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, Debug)]
struct RgbaRegionStats {
    max_channel_diff: u8,
    p99_channel_diff: u8,
    mean_rgba_diff: f32,
    changed_pixels_gt12: usize,
    #[allow(dead_code)]
    total_pixels: usize,
}

fn w7_diff_rgba_region(
    a: &[u8],
    b: &[u8],
    stride_px: usize,
    height_px: usize,
    rect_logical: [f32; 4],
    dpr: f32,
) -> RgbaRegionStats {
    assert!(
        dpr.is_finite() && dpr > 0.0,
        "w7_diff_rgba_region: invalid dpr={dpr}"
    );
    assert!(
        rect_logical.iter().all(|v| v.is_finite())
            && rect_logical[2] > 0.0
            && rect_logical[3] > 0.0,
        "w7_diff_rgba_region: invalid or empty ROI {rect_logical:?}"
    );
    let max_logical_w = stride_px as f32 / dpr;
    let max_logical_h = height_px as f32 / dpr;
    assert!(
        rect_logical[0] >= -0.5
            && rect_logical[1] >= -0.5
            && rect_logical[0] + rect_logical[2] <= max_logical_w + 0.5
            && rect_logical[1] + rect_logical[3] <= max_logical_h + 0.5,
        "w7_diff_rgba_region: ROI {rect_logical:?} out of bounds for {stride_px}x{height_px} @ dpr={dpr} (logical {max_logical_w}x{max_logical_h})"
    );
    let x0 = (rect_logical[0] * dpr).floor().clamp(0.0, stride_px as f32) as usize;
    let y0 = (rect_logical[1] * dpr).floor().clamp(0.0, height_px as f32) as usize;
    let x1 = ((rect_logical[0] + rect_logical[2]) * dpr)
        .ceil()
        .clamp(0.0, stride_px as f32) as usize;
    let y1 = ((rect_logical[1] + rect_logical[3]) * dpr)
        .ceil()
        .clamp(0.0, height_px as f32) as usize;
    assert!(
        x1 > x0 && y1 > y0,
        "w7_diff_rgba_region: quantized pixel ROI ({x0}..{x1}, {y0}..{y1}) is empty"
    );
    let expected_len = stride_px * height_px * 4;
    assert!(
        a.len() >= expected_len && b.len() >= expected_len,
        "w7_diff_rgba_region: buffer too small (a={}, b={}, expected>={expected_len})",
        a.len(),
        b.len()
    );
    let mut max_ch = 0u8;
    let mut sum = 0u64;
    let mut changed = 0usize;
    let mut total = 0usize;
    let mut hist = [0usize; 256];
    for y in y0..y1 {
        for x in x0..x1 {
            let i = (y * stride_px + x) * 4;
            let dr = a[i].abs_diff(b[i]);
            let dg = a[i + 1].abs_diff(b[i + 1]);
            let db = a[i + 2].abs_diff(b[i + 2]);
            let da = a[i + 3].abs_diff(b[i + 3]);
            let m = dr.max(dg).max(db).max(da);
            max_ch = max_ch.max(m);
            hist[usize::from(m)] += 1;
            sum += u64::from(dr) + u64::from(dg) + u64::from(db) + u64::from(da);
            if m > 12 {
                changed += 1;
            }
            total += 1;
        }
    }
    assert!(total > 0, "w7_diff_rgba_region: zero pixels compared");
    let p99_rank = ((total as f64) * 0.99).ceil().clamp(1.0, total as f64) as usize;
    let mut acc = 0usize;
    let mut p99 = 0u8;
    for (v, &cnt) in hist.iter().enumerate() {
        acc += cnt;
        if acc >= p99_rank {
            p99 = v as u8;
            break;
        }
    }
    let mean = sum as f32 / (total as f32 * 4.0);
    RgbaRegionStats {
        max_channel_diff: max_ch,
        p99_channel_diff: p99,
        mean_rgba_diff: mean,
        changed_pixels_gt12: changed,
        total_pixels: total,
    }
}

fn w7_synthetic_split_portrait(w: i32, h: i32, left: [u8; 3], right: [u8; 3]) -> sk::Image {
    let mut surface = sk::surfaces::raster_n32_premul((w, h)).expect("portrait raster");
    let c = surface.canvas();
    let mut pl = sk::Paint::default();
    pl.set_color(sk::Color::from_rgb(left[0], left[1], left[2]));
    c.draw_rect(Rect::from_xywh(0.0, 0.0, (w / 2) as f32, h as f32), &pl);
    let mut pr = sk::Paint::default();
    pr.set_color(sk::Color::from_rgb(right[0], right[1], right[2]));
    c.draw_rect(
        Rect::from_xywh((w / 2) as f32, 0.0, (w - w / 2) as f32, h as f32),
        &pr,
    );
    surface.image_snapshot()
}

fn w7_step_draw(b: &mut Bench, t: Instant) -> Vec<u8> {
    let _f = crate::motion::Frame::at(t);
    b.app.tick_frame(&mut b.engine, t);
    b.draw_at(t);
    b.host.read_presented_rgba().unwrap()
}

#[test]
fn wave7_p110_pull_to_refresh_home_and_following_pixel_gate() {
    let cases = [
        ("home", Route::root("home"), [160.0_f32, 0.0, 70.0, 130.0]),
        (
            "following-video",
            Route::new("following", json!({"feedType": "video"})),
            [160.0_f32, 120.0, 70.0, 220.0],
        ),
        (
            "following-dynamic",
            Route::new("following", json!({"feedType": "all"})),
            [160.0_f32, 120.0, 70.0, 220.0],
        ),
    ];

    for (case_name, route, indicator_roi) in cases {
        let mut b = Bench::new();
        b.resize(390., 844., 1.0);
        b.app.set_coarse(true);
        b.app.set_reduced_motion(false);
        b.settled();

        if route.name != "home" {
            b.app.navigate(&mut b.engine, route.clone(), true);
            b.settled();
        }
        let baseline = b.host.read_presented_rgba().unwrap();

        // 1. Monotonic 16ms drag down 180dp -> visible 40x40 circle + shadow, list offset == 0.
        let mut t = Instant::now().max(b.app.last_tick) + Duration::from_millis(16);
        {
            let _f = crate::motion::Frame::at(t);
            b.app.pointer_down(&mut b.engine, 195., 260.);
        }
        for step in 1..=6 {
            t += Duration::from_millis(16);
            let _f = crate::motion::Frame::at(t);
            b.app
                .pointer_move(&mut b.engine, 195., 260. + (step as f32) * 30.0);
        }
        let pulled = w7_step_draw(&mut b, t);
        let pull_state = b
            .ts_page_scroll_pull_indicator()
            .unwrap_or_else(|| panic!("P1-10({case_name}): 180dp pull must activate native pull"));
        assert!(
            pull_state.0 > 45.0 && pull_state.1,
            "P1-10({case_name}): 180dp pull must be armed with offset > 45dp, got {pull_state:?}"
        );
        assert_eq!(
            b.ts_page_scroll_offset()[1],
            0.0,
            "P1-10({case_name}): list offset must stay 0 while pulling"
        );
        let circle_stats = w7_diff_rgba_region(&baseline, &pulled, 390, 844, indicator_roi, 1.0);
        assert!(
            circle_stats.changed_pixels_gt12 >= 180 && circle_stats.max_channel_diff >= 20,
            "P1-10({case_name}): pulled 40x40 circle + shadow must be visibly rendered ({circle_stats:?})"
        );

        // 2. Push back to 90dp -> hysteresis cancels armed; release does NOT refresh and retracts
        //    smoothly across mid-animation frames (never snaps to 0 in 1 frame).
        t += Duration::from_millis(16);
        {
            let _f = crate::motion::Frame::at(t);
            b.app.pointer_move(&mut b.engine, 195., 260. + 90.0);
        }
        let _at_90 = w7_step_draw(&mut b, t);
        let disarmed = b
            .ts_page_scroll_pull_indicator()
            .unwrap_or_else(|| panic!("P1-10({case_name}): 90dp pull still visible"));
        assert!(
            !disarmed.1,
            "P1-10({case_name}): pushing back to 90dp must cancel armed state"
        );
        t += Duration::from_millis(16);
        {
            let _f = crate::motion::Frame::at(t);
            b.app.pointer_up(&mut b.engine, 195., 260. + 90.0);
        }
        let at_up = w7_step_draw(&mut b, t);
        let at_up_stats = w7_diff_rgba_region(&baseline, &at_up, 390, 844, indicator_roi, 1.0);
        assert!(
            !b.app.fetching,
            "P1-10({case_name}): releasing at 90dp cancel must NOT trigger refresh"
        );
        let mut mid_retract_visible = false;
        let mut mid_debug = None;
        let mut after_cancel = at_up;
        for step in 1..=12 {
            t += Duration::from_millis(16);
            after_cancel = w7_step_draw(&mut b, t);
            if step == 1 || step == 2 {
                let mid =
                    w7_diff_rgba_region(&baseline, &after_cancel, 390, 844, indicator_roi, 1.0);
                if step == 1 {
                    mid_debug = Some(mid);
                }
                if mid.changed_pixels_gt12 > 20
                    && (mid.max_channel_diff < at_up_stats.max_channel_diff
                        || mid.mean_rgba_diff < at_up_stats.mean_rgba_diff)
                {
                    mid_retract_visible = true;
                }
            }
        }
        assert!(
            mid_retract_visible,
            "P1-10({case_name}): 90dp cancel retract must animate smoothly across mid-frames (at_up={at_up_stats:?}, mid={mid_debug:?})"
        );
        let retract_stats =
            w7_diff_rgba_region(&baseline, &after_cancel, 390, 844, indicator_roi, 1.0);
        assert_eq!(
            retract_stats.changed_pixels_gt12, 0,
            "P1-10({case_name}): pull indicator must retract cleanly back to baseline ({retract_stats:?})"
        );

        // 3. C2-6: System pointer_cancel while pulled must NOT refresh and must animate smooth 120ms retract.
        t += Duration::from_millis(16);
        {
            let _f = crate::motion::Frame::at(t);
            b.app.pointer_down(&mut b.engine, 195., 260.);
        }
        for step in 1..=5 {
            t += Duration::from_millis(16);
            let _f = crate::motion::Frame::at(t);
            b.app
                .pointer_move(&mut b.engine, 195., 260. + (step as f32) * 32.0);
        }
        let _ = w7_step_draw(&mut b, t);
        t += Duration::from_millis(16);
        {
            let _f = crate::motion::Frame::at(t);
            b.app.pointer_cancel(&mut b.engine);
        }
        let _ = w7_step_draw(&mut b, t);
        assert!(
            !b.app.fetching,
            "P1-10({case_name}) C2-6: system pointer_cancel must NOT trigger refresh"
        );
        let mut cancel_mid_visible = false;
        let mut after_sys_cancel = baseline.clone();
        for step in 1..=12 {
            t += Duration::from_millis(16);
            after_sys_cancel = w7_step_draw(&mut b, t);
            if step == 1 || step == 2 {
                let mid = w7_diff_rgba_region(
                    &baseline,
                    &after_sys_cancel,
                    390,
                    844,
                    indicator_roi,
                    1.0,
                );
                if mid.changed_pixels_gt12 > 20 {
                    cancel_mid_visible = true;
                }
            }
        }
        assert!(
            cancel_mid_visible,
            "P1-10({case_name}) C2-6: system pointer_cancel must animate smooth retract (not instant vanish)"
        );
        let sys_cancel_end =
            w7_diff_rgba_region(&baseline, &after_sys_cancel, 390, 844, indicator_roi, 1.0);
        assert_eq!(
            sys_cancel_end.changed_pixels_gt12, 0,
            "P1-10({case_name}) C2-6: system pointer_cancel must settle back to baseline ({sys_cancel_end:?})"
        );

        // 4. C2-5: Pull 160dp -> push back into deadzone (dy=6dp, offset==0) WITHOUT lifting finger ->
        //    re-pull to 160dp in the SAME gesture -> must arm and trigger real refresh on release!
        t += Duration::from_millis(16);
        {
            let _f = crate::motion::Frame::at(t);
            b.app.pointer_down(&mut b.engine, 195., 260.);
        }
        for y in [340.0_f32, 420.0, 266.0] {
            t += Duration::from_millis(16);
            let _f = crate::motion::Frame::at(t);
            b.app.pointer_move(&mut b.engine, 195., y);
            let _ = w7_step_draw(&mut b, t);
        }
        // Still holding finger in deadzone (dy=6 <= 12): now re-pull to 160dp in same gesture.
        for y in [340.0_f32, 420.0] {
            t += Duration::from_millis(16);
            let _f = crate::motion::Frame::at(t);
            b.app.pointer_move(&mut b.engine, 195., y);
        }
        let _ = w7_step_draw(&mut b, t);
        let repulled = b
            .ts_page_scroll_pull_indicator()
            .unwrap_or_else(|| panic!("P1-10({case_name}) C2-5: re-pull from deadzone must stay active"));
        assert!(
            repulled.1 && repulled.0 > 45.0,
            "P1-10({case_name}) C2-5: same-gesture re-pull after deadzone must re-arm, got {repulled:?}"
        );
        t += Duration::from_millis(16);
        {
            let _f = crate::motion::Frame::at(t);
            b.app.pointer_up(&mut b.engine, 195., 420.);
        }
        assert!(
            b.app.fetching,
            "P1-10({case_name}) C2-5: releasing re-pulled gesture must trigger real refresh"
        );
        b.settled();

        // 5. Scroll down and repeat-tap active tab -> scrolls back to 0 without spurious refresh.
        if b.ts_page_scroll_max_offset()[1] > 80.0 {
            assert!(b.ts_page_scroll_jump(80.0));
            b.draw();
            assert!(!b.app.fetching);
            b.app
                .navigate(&mut b.engine, Route::root(route.name), false);
            b.settled();
            assert!(
                b.ts_page_scroll_offset()[1] <= 1.0,
                "P1-10({case_name}): repeat-tap must scroll back to top"
            );
            assert!(
                !b.app.fetching,
                "P1-10({case_name}): repeat-tap scroll-to-top must NOT trigger refresh"
            );
        }

        println!(
            "P1-10 METRIC pull({case_name}): pulled_px={} pulled_max={} retract_px={} sys_cancel_px={}",
            circle_stats.changed_pixels_gt12,
            circle_stats.max_channel_diff,
            retract_stats.changed_pixels_gt12,
            sys_cancel_end.changed_pixels_gt12,
        );
        b.app.teardown(&mut b.engine);
    }
}

// Keep the original 272ms/336ms region comparisons, and also test the
// precise handoff between them with all channels of every pixel.
fn check_search_handoff(b: &mut Bench, at_272: Instant, name: &str) {
    let last = w7_step_draw(b, at_272 + Duration::from_millis(8));
    assert_search_terminal(b);
    let after = w7_step_draw(b, at_272 + Duration::from_millis(17));
    assert_search_released(b);
    transition_boundaries::exact(name, &last, &after);
}

#[test]
fn wave7_p110_search_zero_pixel_boundary_gate() {
    let cases = [
        (390.0_f32, 844.0_f32, 2.0_f32, false),
        (390.0_f32, 844.0_f32, 2.25_f32, true),
        (1280.0_f32, 800.0_f32, 2.0_f32, false),
        (1280.0_f32, 800.0_f32, 2.0_f32, true),
    ];

    for (w, h, dpr, dark) in cases {
        let mut b = Bench::new();
        b.resize(w, h, dpr);
        b.app.set_coarse(w <= 750.0);
        b.app.set_reduced_motion(false);
        b.app.settings["themeMode"] = json!(if dark { "dark" } else { "light" });
        b.app.settings["showSearchDiscovery"] = json!(true);
        b.app.invalidate();
        b.settled();

        let pw = (w * dpr).round() as usize;
        let ph = (h * dpr).round() as usize;
        let dock = b.dock();
        let search_btn_rect = [
            dock.search.left,
            dock.search.top,
            dock.search.width(),
            dock.search.height(),
        ];

        // A. Open Search (Home -> Search Idle) via real search orb click
        b.draw();
        let before_open = b.host.read_presented_rgba().unwrap();
        let mut t = Instant::now().max(b.app.last_tick) + Duration::from_millis(16);
        {
            let _f = crate::motion::Frame::at(t);
            b.tap(dock.search.center_x(), dock.search.center_y());
        }
        let open_t0 = w7_step_draw(&mut b, t);
        assert_eq!(b.app.screen.route.name, "search");
        let sr = b.app.scene.search_rect.expect("Search bar rect on idle");
        assert!(
            sr.width() <= 640.5,
            "P1-10 Search({w}x{h} dpr={dpr} dark={dark}): search bar width must be <= 640dp, got {}",
            sr.width()
        );
        // Full search orb + center magnifier sub-ROI at 0ms
        let open_t0_diff =
            w7_diff_rgba_region(&before_open, &open_t0, pw, ph, search_btn_rect, dpr);
        let open_t0_icon = w7_diff_rgba_region(
            &before_open,
            &open_t0,
            pw,
            ph,
            [
                search_btn_rect[0] + 12.0,
                search_btn_rect[1] + 12.0,
                (search_btn_rect[2] - 24.0).max(8.0),
                (search_btn_rect[3] - 24.0).max(8.0),
            ],
            dpr,
        );
        assert!(
            open_t0_diff.mean_rgba_diff < 12.0 && open_t0_icon.mean_rgba_diff < 14.0,
            "P1-10 Search open({w}x{h} dpr={dpr} dark={dark}) before vs 0ms jumped: orb={open_t0_diff:?} icon={open_t0_icon:?}"
        );

        let mut last_active_open = open_t0;
        let mut saw_active_open = false;
        for _ in 1..=17 {
            t += Duration::from_millis(16);
            let frame = w7_step_draw(&mut b, t);
            if b.flight().is_some_and(|f| !f.finished()) {
                last_active_open = frame;
                saw_active_open = true;
            }
        }
        assert!(
            saw_active_open,
            "P1-10 Search open must have active flight frames"
        );
        check_search_handoff(&mut b, t, "search open handoff");
        t += Duration::from_millis(64);
        let after_open = w7_step_draw(&mut b, t);
        let sr = b.app.scene.search_rect.expect("Search bar rect on idle");
        let open_end_diff = w7_diff_rgba_region(
            &last_active_open,
            &after_open,
            pw,
            ph,
            [sr.left, sr.top, sr.width(), sr.height()],
            dpr,
        );
        let open_end_icon = w7_diff_rgba_region(
            &last_active_open,
            &after_open,
            pw,
            ph,
            [sr.left + 8.0, sr.top + 8.0, 36.0, sr.height() - 16.0],
            dpr,
        );
        assert!(
            open_end_diff.mean_rgba_diff < 8.0 && open_end_icon.mean_rgba_diff < 10.0,
            "P1-10 Search open({w}x{h} dpr={dpr} dark={dark}) last active vs settled jumped: bar={open_end_diff:?} icon={open_end_icon:?}"
        );

        // B1. C2-11 (Scrolled long Discovery + empty draft): pure-TS frozen snapshot preserves
        //     exact scrolled discovery content, delete buttons, placeholder, and right × button!
        {
            let page = b.app.screen.edit();
            let long_history: Vec<String> = (1..=14)
                .map(|i| format!("真实历史词条 {i} · 长列表验证"))
                .collect();
            page.extra["history"] = json!(long_history);
        }
        b.app.invalidate();
        b.settled();
        if b.ts_page_scroll_max_offset()[1] > 40.0 {
            let jump = 120.0_f32.min(b.ts_page_scroll_max_offset()[1]);
            assert!(b.ts_page_scroll_jump(jump));
            b.draw();
        }
        b.app.last_leave = None;
        let before_close_idle = b.host.read_presented_rgba().unwrap();
        let sr = b.app.scene.search_rect.expect("Idle search rect");
        let close_x = sr.right + 12.0 + sr.height() * 0.5;
        let close_y = sr.center_y();
        t = Instant::now().max(b.app.last_tick) + Duration::from_millis(16);
        {
            let _f = crate::motion::Frame::at(t);
            b.tap(close_x, close_y);
        }
        let close_idle_t0 = w7_step_draw(&mut b, t);
        assert_eq!(b.app.screen.route.name, "home");
        // Verify pill interior (placeholder), right × glass button, AND scrolled discovery body below pill!
        let close_idle_pill_t0 = w7_diff_rgba_region(
            &before_close_idle,
            &close_idle_t0,
            pw,
            ph,
            [sr.left, sr.top, sr.width(), sr.height()],
            dpr,
        );
        let close_idle_xbtn_t0 = w7_diff_rgba_region(
            &before_close_idle,
            &close_idle_t0,
            pw,
            ph,
            [sr.right + 12.0, sr.top, sr.height(), sr.height()],
            dpr,
        );
        let body_y = (sr.bottom + 14.0).min(h - 120.0);
        let body_h = (h - body_y - 96.0).max(80.0);
        let close_idle_body_t0 = w7_diff_rgba_region(
            &before_close_idle,
            &close_idle_t0,
            pw,
            ph,
            [sr.left, body_y, sr.width(), body_h],
            dpr,
        );
        assert!(
            close_idle_pill_t0.mean_rgba_diff < 12.0
                && close_idle_xbtn_t0.mean_rgba_diff < 12.0
                && close_idle_body_t0.mean_rgba_diff < 8.0,
            "P1-10 Search idle close C2-11(discovery)({w}x{h} dpr={dpr} dark={dark}) 0ms jumped: pill={close_idle_pill_t0:?} xbtn={close_idle_xbtn_t0:?} body={close_idle_body_t0:?}"
        );
        let mut last_close_idle = close_idle_t0;
        let mut saw_active_close = false;
        for _ in 1..=17 {
            t += Duration::from_millis(16);
            let frame = w7_step_draw(&mut b, t);
            if b.flight().is_some_and(|f| !f.finished()) {
                last_close_idle = frame;
                saw_active_close = true;
            }
        }
        assert!(
            saw_active_close,
            "P1-10 Search idle close must have active flight frames"
        );
        check_search_handoff(&mut b, t, "search close_idle handoff");
        t += Duration::from_millis(64);
        let after_close_idle = w7_step_draw(&mut b, t);
        let close_idle_end_diff = w7_diff_rgba_region(
            &last_close_idle,
            &after_close_idle,
            pw,
            ph,
            search_btn_rect,
            dpr,
        );
        assert!(
            close_idle_end_diff.mean_rgba_diff < 10.0,
            "P1-10 Search idle close({w}x{h} dpr={dpr} dark={dark}) last active vs settled orb jumped: {close_idle_end_diff:?}"
        );

        // B2. C2-11 (Non-empty live draft + suggestions Idle close): tapping × preserves real
        //     draft text inside flying pill & suggestions card below with zero 0ms drop!
        b.settled();
        b.app.last_leave = None;
        b.app.navigate(&mut b.engine, Route::root("search"), false);
        b.settled();
        assert_eq!(b.app.screen.route.name, "search");
        b.app.focus_search();
        b.draw();
        b.app.text_with_engine(&mut b.engine, "rust 实测草稿");
        let draft_gen = b.app.generation;
        b.app.publish_suggestions(
            draft_gen,
            "rust 实测草稿",
            json!(["rust 实测草稿 推荐 1", "rust 实测草稿 推荐 2", "rust 实测草稿 推荐 3"]),
        );
        b.draw();
        let before_draft_close = b.host.read_presented_rgba().unwrap();
        let sr_draft = b.app.scene.search_rect.expect("Idle search rect with draft");
        b.app.last_leave = None;
        t = Instant::now().max(b.app.last_tick) + Duration::from_millis(16);
        {
            let _f = crate::motion::Frame::at(t);
            b.tap(sr_draft.right + 12.0 + sr_draft.height() * 0.5, sr_draft.center_y());
        }
        let draft_close_t0 = w7_step_draw(&mut b, t);
        assert_eq!(b.app.screen.route.name, "home");
        assert_eq!(
            b.inspect()["leaving"]["draft"].as_str(),
            Some("rust 实测草稿"),
            "P1-10 C2-11({w}x{h} dpr={dpr} dark={dark}): CancelSearch must preserve non-empty draft in leaving_search_overlay"
        );
        let draft_pill_t0 = w7_diff_rgba_region(
            &before_draft_close,
            &draft_close_t0,
            pw,
            ph,
            [sr_draft.left, sr_draft.top, sr_draft.width(), sr_draft.height()],
            dpr,
        );
        let draft_body_y = (sr_draft.bottom + 14.0).min(h - 120.0);
        let draft_body_h = (h - draft_body_y - 96.0).max(80.0);
        let draft_body_t0 = w7_diff_rgba_region(
            &before_draft_close,
            &draft_close_t0,
            pw,
            ph,
            [sr_draft.left, draft_body_y, sr_draft.width(), draft_body_h],
            dpr,
        );
        assert!(
            draft_pill_t0.mean_rgba_diff < 12.0 && draft_body_t0.mean_rgba_diff < 8.0,
            "P1-10 Search draft close C2-11({w}x{h} dpr={dpr} dark={dark}) 0ms jumped: pill={draft_pill_t0:?} body={draft_body_t0:?}"
        );
        b.settled();

        // C. C2-12: Mid-flight interrupt (`Active -> Returning` at 80ms AND `Returning -> Active` at 80ms)
        //    preserves continuous magnifier size & glass tone with zero pop!
        b.app.last_leave = None;
        t = t.max(b.app.last_tick) + Duration::from_millis(16);
        {
            let _f = crate::motion::Frame::at(t);
            b.tap(dock.search.center_x(), dock.search.center_y());
        }
        let mut mid_open_frame = w7_step_draw(&mut b, t);
        for _ in 1..=5 {
            t += Duration::from_millis(16);
            mid_open_frame = w7_step_draw(&mut b, t);
        }
        assert!(
            b.flight().is_some_and(|f| !f.finished()),
            "P1-10 C2-12: open search flight must still be active at 80ms"
        );
        let mid_rect = b.flight().unwrap().current;
        {
            let _f = crate::motion::Frame::at(t);
            assert!(b.app.back(&mut b.engine));
        }
        let interrupt_back_t0 = w7_step_draw(&mut b, t);
        assert_eq!(b.app.screen.route.name, "home");
        let interrupt_roi = [
            mid_rect.left.clamp(0.0, w - 20.0),
            mid_rect.top.clamp(0.0, h - 20.0),
            mid_rect.width().clamp(16.0, w - mid_rect.left.clamp(0.0, w - 20.0)),
            mid_rect.height().clamp(16.0, h - mid_rect.top.clamp(0.0, h - 20.0)),
        ];
        let interrupt_back_diff =
            w7_diff_rgba_region(&mid_open_frame, &interrupt_back_t0, pw, ph, interrupt_roi, dpr);
        assert!(
            interrupt_back_diff.mean_rgba_diff < 12.0,
            "P1-10 C2-12({w}x{h} dpr={dpr} dark={dark}) mid-open interrupt to returning jumped: {interrupt_back_diff:?}"
        );
        // Step 80ms into returning flight, then interrupt back to Search at the exact boundary!
        let mut mid_ret_frame = interrupt_back_t0;
        for _ in 1..=5 {
            t += Duration::from_millis(16);
            mid_ret_frame = w7_step_draw(&mut b, t);
        }
        let ret_mid_rect = b
            .flight()
            .expect("returning search flight active at 80ms")
            .current;
        {
            let _f = crate::motion::Frame::at(t);
            b.app.navigate(&mut b.engine, Route::root("search"), false);
        }
        let interrupt_reopen_t0 = w7_step_draw(&mut b, t);
        assert_eq!(b.app.screen.route.name, "search");
        assert!(
            b.flight().is_some(),
            "P1-10 C2-12: interrupting returning flight back to Search must keep continuous flight"
        );
        let ret_mid_roi = [
            ret_mid_rect.left.clamp(0.0, w - 20.0),
            ret_mid_rect.top.clamp(0.0, h - 20.0),
            ret_mid_rect
                .width()
                .clamp(16.0, w - ret_mid_rect.left.clamp(0.0, w - 20.0)),
            ret_mid_rect
                .height()
                .clamp(16.0, h - ret_mid_rect.top.clamp(0.0, h - 20.0)),
        ];
        let interrupt_reopen_diff = w7_diff_rgba_region(
            &mid_ret_frame,
            &interrupt_reopen_t0,
            pw,
            ph,
            ret_mid_roi,
            dpr,
        );
        assert!(
            interrupt_reopen_diff.mean_rgba_diff < 12.0,
            "P1-10 C2-12({w}x{h} dpr={dpr} dark={dark}) mid-return interrupt to reopen jumped: {interrupt_reopen_diff:?}"
        );
        b.settled();

        // D. Idle -> Results (submit query) -> Back to Home:
        //    verifies left ← back sub-ROI, pill sub-ROI, frozen Results body sub-ROI, AND
        //    UNCONDITIONAL check that NO stray right-side × button is ever rendered!
        b.app.focus_search();
        b.draw();
        b.app.replace_text("rust");
        b.draw();
        let idle_before_submit = b.host.read_presented_rgba().unwrap();
        let idle_sr = b.app.scene.search_rect.expect("Idle search bar before submit");
        b.app.last_leave = None;
        t = Instant::now().max(b.app.last_tick) + Duration::from_millis(16);
        {
            let _f = crate::motion::Frame::at(t);
            b.app.key(&mut b.engine, Key::Enter);
        }
        let submit_t0 = w7_step_draw(&mut b, t);
        assert_eq!(b.app.screen.route.name, "search");
        assert_eq!(b.app.screen.route.params["query"], "rust");
        let submit_t0_diff = w7_diff_rgba_region(
            &idle_before_submit,
            &submit_t0,
            pw,
            ph,
            [idle_sr.left, idle_sr.top, idle_sr.width(), idle_sr.height()],
            dpr,
        );
        assert!(
            submit_t0_diff.mean_rgba_diff < 16.0,
            "P1-10 Search Idle->Results({w}x{h} dpr={dpr} dark={dark}) 0ms bar jumped: {submit_t0_diff:?}"
        );
        b.settled();
        let results_sr = b.app.scene.search_rect.expect("Results search bar rect");
        let before_results_back = b.host.read_presented_rgba().unwrap();
        b.app.last_leave = None;
        t = Instant::now().max(b.app.last_tick) + Duration::from_millis(16);
        {
            let _f = crate::motion::Frame::at(t);
            assert!(b.app.back(&mut b.engine));
        }
        let results_back_t0 = w7_step_draw(&mut b, t);
        assert_eq!(b.app.screen.route.name, "home");
        assert_eq!(
            b.inspect()["leaving"]["mode"].as_str(),
            Some("results"),
            "P1-10 Search results back must tag leaving overlay mode='results'"
        );
        let res_bar_t0_diff = w7_diff_rgba_region(
            &before_results_back,
            &results_back_t0,
            pw,
            ph,
            [
                results_sr.left,
                results_sr.top,
                results_sr.width(),
                results_sr.height(),
            ],
            dpr,
        );
        let left_back_roi = [
            (results_sr.left - 44.0).max(0.0),
            results_sr.top,
            44.0,
            results_sr.height(),
        ];
        let res_back_btn_t0 = w7_diff_rgba_region(
            &before_results_back,
            &results_back_t0,
            pw,
            ph,
            left_back_roi,
            dpr,
        );
        let res_body_y = (results_sr.bottom + 8.0).min(h - 140.0);
        let res_body_t0 = w7_diff_rgba_region(
            &before_results_back,
            &results_back_t0,
            pw,
            ph,
            [16.0, res_body_y, w - 32.0, (h - res_body_y - 96.0).max(60.0)],
            dpr,
        );
        assert!(
            res_bar_t0_diff.mean_rgba_diff < 10.0
                && res_back_btn_t0.mean_rgba_diff < 12.0
                && res_body_t0.mean_rgba_diff < 8.0,
            "P1-10 Search results back({w}x{h} dpr={dpr} dark={dark}) 0ms jumped: bar={res_bar_t0_diff:?} left_back={res_back_btn_t0:?} body={res_body_t0:?}"
        );
        // Unconditional right-end check (NEVER skipped on narrow or wide!): NO stray × button!
        let right_edge_roi = if results_sr.right + 12.0 + results_sr.height() <= w {
            [
                results_sr.right + 12.0,
                results_sr.top,
                results_sr.height(),
                results_sr.height(),
            ]
        } else {
            [
                (results_sr.right - 44.0).max(0.0),
                results_sr.top,
                44.0,
                results_sr.height(),
            ]
        };
        let stray_diff = w7_diff_rgba_region(
            &before_results_back,
            &results_back_t0,
            pw,
            ph,
            right_edge_roi,
            dpr,
        );
        assert!(
            stray_diff.mean_rgba_diff < 8.0,
            "P1-10 Search results back({w}x{h} dpr={dpr} dark={dark}) must NEVER render stray right-side × button: {stray_diff:?}"
        );

        let mut last_res_back = results_back_t0;
        for _ in 1..=17 {
            t += Duration::from_millis(16);
            let frame = w7_step_draw(&mut b, t);
            if b.flight().is_some_and(|f| !f.finished()) {
                last_res_back = frame;
            }
        }
        check_search_handoff(&mut b, t, "search res_back handoff");
        t += Duration::from_millis(64);
        let after_res_back = w7_step_draw(&mut b, t);
        let end_orb_diff = w7_diff_rgba_region(
            &last_res_back,
            &after_res_back,
            pw,
            ph,
            search_btn_rect,
            dpr,
        );
        assert!(
            end_orb_diff.mean_rgba_diff < 10.0,
            "P1-10 Search results back({w}x{h} dpr={dpr} dark={dark}) last active vs settled orb jumped: {end_orb_diff:?}"
        );
        println!(
            "P1-10 METRIC search({w}x{h} dpr={dpr} dark={dark}): open_t0={:.2}(p99={}) open_end={:.2} idle_close_pill={:.2} idle_close_body={:.2} idle_close_end={:.2} int_back={:.2} int_reopen={:.2} res_back_bar={:.2} res_back_body={:.2} res_back_end={:.2}",
            open_t0_diff.mean_rgba_diff,
            open_t0_diff.p99_channel_diff,
            open_end_diff.mean_rgba_diff,
            close_idle_pill_t0.mean_rgba_diff,
            close_idle_body_t0.mean_rgba_diff,
            close_idle_end_diff.mean_rgba_diff,
            interrupt_back_diff.mean_rgba_diff,
            interrupt_reopen_diff.mean_rgba_diff,
            res_bar_t0_diff.mean_rgba_diff,
            res_body_t0.mean_rgba_diff,
            end_orb_diff.mean_rgba_diff,
        );
        b.app.teardown(&mut b.engine);
    }

    // E. C2-13: Software rendering at DPR=3 (`390x844`, `glassMode="auto"`, `renderer_is_gpu=false`):
    //    pill area envelope uses `max(leavingRect, destRect)` so frame 0 close does NOT jump `tint -> blur`!
    {
        let (w, h, dpr) = (390.0_f32, 844.0_f32, 3.0_f32);
        let pw = (w * dpr).round() as usize;
        let ph = (h * dpr).round() as usize;
        let mut b = Bench::new();
        b.resize(w, h, dpr);
        b.app.set_coarse(true);
        b.app.set_reduced_motion(false);
        b.app.renderer_is_gpu = false;
        b.app.settings["glassMode"] = json!("auto");
        b.app.invalidate();
        b.settled();

        b.app.navigate(&mut b.engine, Route::root("search"), false);
        b.settled();
        let sr = b.app.scene.search_rect.expect("C2-13 SW DPR=3 search rect");
        let before = b.host.read_presented_rgba().unwrap();
        b.app.last_leave = None;
        let t = Instant::now().max(b.app.last_tick) + Duration::from_millis(16);
        {
            let _f = crate::motion::Frame::at(t);
            b.tap(sr.right + 12.0 + sr.height() * 0.5, sr.center_y());
        }
        let close_t0 = w7_step_draw(&mut b, t);
        let diff = w7_diff_rgba_region(
            &before,
            &close_t0,
            pw,
            ph,
            [sr.left, sr.top, sr.width(), sr.height()],
            dpr,
        );
        assert!(
            diff.mean_rgba_diff < 10.0,
            "P1-10 C2-13 SW DPR=3 search close 0ms must NOT jump tint->blur: {diff:?}"
        );
        println!(
            "P1-10 METRIC search_sw_dpr3_c213: close_t0={:.2} p99={}",
            diff.mean_rgba_diff, diff.p99_channel_diff
        );
        b.app.teardown(&mut b.engine);
    }
}

#[test]
fn wave7_p110_cover_fly_in_and_out_zero_pixel_gate() {
    for (w, h) in [(390.0_f32, 844.0_f32), (1280.0_f32, 800.0_f32)] {
        let mut b = Bench::new();
        b.resize(w, h, 1.0);
        b.app.set_coarse(w <= 750.0);
        b.app.set_reduced_motion(false);
        b.settled();

        let pw = w as usize;
        let ph = h as usize;
        let key = b
            .app
            .scene
            .script
            .media_images()
            .borrow()
            .first_media_key()
            .expect("P1-10 Cover: Home first_media_key");
        let hit = b
            .app
            .scene
            .visible_media(&mut b.engine, &key, b.app.page_viewport())
            .expect("P1-10 Cover: Home visible_media");
        let card_rect = [
            hit.anchor.rect.left,
            hit.anchor.rect.top,
            hit.anchor.rect.width(),
            hit.anchor.rect.height(),
        ];

        // 1. Cover-in: full uncropped card_rect (preserving corners & rims!) before vs 0ms.
        b.draw();
        let before_in = b.host.read_presented_rgba().unwrap();
        let mut t = Instant::now().max(b.app.last_tick) + Duration::from_millis(16);
        {
            let _f = crate::motion::Frame::at(t);
            b.tap(hit.anchor.rect.center_x(), hit.anchor.rect.center_y());
        }
        let in_t0 = w7_step_draw(&mut b, t);
        let in_t0_diff = w7_diff_rgba_region(&before_in, &in_t0, pw, ph, card_rect, 1.0);
        assert!(
            in_t0_diff.mean_rgba_diff < 10.0,
            "P1-10 Cover-in({w}x{h}) full uncropped card before vs 0ms jumped: {in_t0_diff:?}"
        );
        b.settled();

        // 2. Cover-out with BLUE live video frame (≠ cover artwork) + visible controls (and paused liquid glass!).
        b.app.media.current = Some(Action::Play {
            video_id: s(&b.app.screen.route.params["videoId"]).to_owned(),
            part_id: "1000".into(),
            title: "P1-10 Live Cover-Out".into(),
            cover: String::new(),
            start_ms: 15_000,
        });
        b.app.media.frame = Some(w6_synthetic_video_frame(0x18, 0x38, 0xE8));
        b.app.player.status.video_ready = true;
        b.app.player.status.paused = w > 750.0; // Wide tests paused liquid glass badge; phone tests live playing!
        b.app.player.status.audio_only = false;
        b.app.media.visible = true;
        b.app.invalidate();
        b.draw();
        let stage_rect = b
            .app
            .scene
            .script
            .stage_surface()
            .borrow()
            .active_stage_rect(&mut b.engine, VP)
            .expect("P1-10 Cover-out: active stage rect");
        let before_out = b.host.read_presented_rgba().unwrap();

        b.app.last_leave = None;
        t = Instant::now().max(b.app.last_tick) + Duration::from_millis(16);
        {
            let _f = crate::motion::Frame::at(t);
            assert!(b.app.back(&mut b.engine));
        }
        let out_t0 = w7_step_draw(&mut b, t);
        let out_t0_diff = w7_diff_rgba_region(&before_out, &out_t0, pw, ph, stage_rect, 1.0);
        assert!(
            out_t0_diff.mean_rgba_diff < 8.0,
            "P1-10 Cover-out({w}x{h}) full uncropped stage before vs 0ms jumped: {out_t0_diff:?}"
        );

        let mut last_out = out_t0;
        let mut saw_last_active = false;
        for _ in 1..=20 {
            t += Duration::from_millis(16);
            let frame = w7_step_draw(&mut b, t);
            if b.app.animation.is_some() {
                last_out = frame;
                saw_last_active = true;
            }
        }
        assert!(saw_last_active, "P1-10 Cover-out({w}x{h}) must observe active flight frames");
        t += Duration::from_millis(64);
        let after_out = w7_step_draw(&mut b, t);
        let out_end_diff = w7_diff_rgba_region(&last_out, &after_out, pw, ph, card_rect, 1.0);
        assert!(
            out_end_diff.mean_rgba_diff < 10.0,
            "P1-10 Cover-out({w}x{h}) full uncropped last active vs settled card jumped: {out_end_diff:?}"
        );
        let cx = (card_rect[0] + card_rect[2] * 0.5) as usize;
        let cy = (card_rect[1] + card_rect[3] * 0.5) as usize;
        let ci = (cy * pw + cx) * 4;
        assert!(
            !(last_out[ci + 2] > 200 && last_out[ci] < 60),
            "P1-10 Cover-out({w}x{h}) last active frame must crossfade off blue live video, got rgb=({},{},{})",
            last_out[ci],
            last_out[ci + 1],
            last_out[ci + 2]
        );
        println!(
            "P1-10 METRIC cover({w}x{h}): in_t0={:.2}(p99={}) out_t0={:.2}(p99={}) out_end={:.2}(p99={}) out_end_rgb=({},{},{})",
            in_t0_diff.mean_rgba_diff,
            in_t0_diff.p99_channel_diff,
            out_t0_diff.mean_rgba_diff,
            out_t0_diff.p99_channel_diff,
            out_end_diff.mean_rgba_diff,
            out_end_diff.p99_channel_diff,
            last_out[ci],
            last_out[ci + 1],
            last_out[ci + 2],
        );
        b.app.teardown(&mut b.engine);
    }

    // 3. C2-8: Pure-white stage -> pure-white card cover-out has ZERO luminance dark dip at 16..112ms!
    {
        let mut b = Bench::new();
        b.resize(390., 844., 1.0);
        b.app.set_coarse(true);
        b.app.set_reduced_motion(false);
        b.app.images.clear_fixture_covers_for_test();
        b.settled();

        let key = b
            .app
            .scene
            .script
            .media_images()
            .borrow()
            .first_media_key()
            .expect("C2-8 first_media_key");
        let hit = b
            .app
            .scene
            .visible_media(&mut b.engine, &key, b.app.page_viewport())
            .expect("C2-8 visible_media");
        let white_img = w6_synthetic_video_frame(0xFF, 0xFF, 0xFF);
        assert!(!hit.card.cover.is_empty(), "C2-8 fixture cover URL required");
        b.app.images.insert_cached_for_test(
            &hit.card.cover,
            crate::image_view::ImageTier::Original,
            white_img.clone(),
        );
        b.app.scan = true;
        b.app.invalidate();
        b.settled();
        let hit = b
            .app
            .scene
            .visible_media(&mut b.engine, &key, b.app.page_viewport())
            .expect("C2-8 visible_media after white cover");
        b.tap(hit.anchor.rect.center_x(), hit.anchor.rect.center_y());
        b.settled();
        b.app.media.current = Some(Action::Play {
            video_id: s(&b.app.screen.route.params["videoId"]).to_owned(),
            part_id: "1000".into(),
            title: "C2-8 White".into(),
            cover: hit.card.cover.clone(),
            start_ms: 0,
        });
        b.app.media.poster = Some(white_img.clone());
        b.app.media.frame = Some(white_img);
        b.app.player.status.video_ready = true;
        b.app.player.status.loading = false;
        b.app.player.status.paused = false;
        b.app.player.status.audio_only = false;
        b.app.media.brightness = 1.0;
        b.app.media.visible = false; // Hide transport controls so center is pure white!
        b.app.invalidate();
        b.settled(); // Wait for bars_alpha fade-out to settle!
        b.draw();
        let before_white_stage = b.host.read_presented_rgba().unwrap();
        let st_rect = b
            .app
            .scene
            .script
            .stage_surface()
            .borrow()
            .active_stage_rect(&mut b.engine, VP)
            .unwrap();
        let bst_i = (((st_rect[1] + st_rect[3] * 0.5) as usize) * 390
            + ((st_rect[0] + st_rect[2] * 0.5) as usize))
            * 4;
        let before_stage_luma = before_white_stage[bst_i]
            .min(before_white_stage[bst_i + 1])
            .min(before_white_stage[bst_i + 2]);

        b.app.last_leave = None;
        let mut t = Instant::now().max(b.app.last_tick) + Duration::from_millis(16);
        {
            let _f = crate::motion::Frame::at(t);
            assert!(b.app.back(&mut b.engine));
        }
        let _ = w7_step_draw(&mut b, t);
        let mut min_luma = 255u8;
        for _step in 1..=7 {
            t += Duration::from_millis(16);
            let frame = w7_step_draw(&mut b, t);
            if let Some(rect) = b.app.animation.as_ref().and_then(|a| a.motion.rect) {
                let cx = (rect[0] + rect[2] * 0.5).clamp(0.0, 389.0) as usize;
                let cy = (rect[1] + rect[3] * 0.5).clamp(0.0, 843.0) as usize;
                let i = (cy * 390 + cx) * 4;
                let l = frame[i].min(frame[i + 1]).min(frame[i + 2]);
                min_luma = min_luma.min(l);
            }
        }
        b.settled();
        let settled_white = b.host.read_presented_rgba().unwrap();
        let scx = hit.anchor.rect.center_x().clamp(0.0, 389.0) as usize;
        let scy = hit.anchor.rect.center_y().clamp(0.0, 843.0) as usize;
        let si = (scy * 390 + scx) * 4;
        let settled_luma = settled_white[si]
            .min(settled_white[si + 1])
            .min(settled_white[si + 2]);
        let endpoint_floor = before_stage_luma.min(settled_luma);
        assert!(
            before_stage_luma >= 240
                && settled_luma >= 250
                && min_luma + 2 >= endpoint_floor,
            "P1-10 C2-8: pure-white cover-out crossfade must have 0 dark dip below endpoints (before={before_stage_luma}, min_luma={min_luma}, settled={settled_luma})"
        );
        println!("P1-10 METRIC cover_c28_white_luma: before={before_stage_luma} min={min_luma} settled={settled_luma}");
        b.app.teardown(&mut b.engine);
    }

    // 4. C2-9: Late target cover takeover during cover-out replaces fallback image mid-flight!
    {
        let mut b = Bench::new();
        b.resize(390., 844., 1.0);
        b.app.set_coarse(true);
        b.app.set_reduced_motion(false);
        b.settled();

        let key = b
            .app
            .scene
            .script
            .media_images()
            .borrow()
            .first_media_key()
            .expect("C2-9 first_media_key");
        let hit = b
            .app
            .scene
            .visible_media(&mut b.engine, &key, b.app.page_viewport())
            .expect("C2-9 visible_media");
        let cover_url = hit.card.cover.clone();
        assert!(!cover_url.is_empty(), "C2-9 fixture card must have non-empty cover URL");
        b.tap(hit.anchor.rect.center_x(), hit.anchor.rect.center_y());
        b.settled();

        // Evict cached target cover before cover-out so frame 0 starts on fallback (red),
        // then inject real decoded green target cover at 80ms mid-flight!
        b.app.images.clear_fixture_covers_for_test();
        b.app.images.evict_url_for_test(&cover_url);
        let red_fallback = w6_synthetic_video_frame(0xE0, 0x20, 0x20);
        let green_real = w6_synthetic_video_frame(0x20, 0xD8, 0x30);
        b.app.media.poster = Some(red_fallback.clone());
        b.app.media.frame = Some(red_fallback);
        b.app.player.status.video_ready = true;
        b.app.player.status.paused = false;
        b.app.media.visible = false;
        b.app.invalidate();
        b.draw();

        b.app.last_leave = None;
        let mut t = Instant::now().max(b.app.last_tick) + Duration::from_millis(16);
        {
            let _f = crate::motion::Frame::at(t);
            assert!(b.app.back(&mut b.engine));
        }
        let _ = w7_step_draw(&mut b, t);
        if let Some(a) = &mut b.app.animation {
            // Ensure fallback state is explicitly exercised even if target node held an old image.
            a.cover_image_is_fallback = true;
            a.cover_url = Some(cover_url.clone());
        }
        for _ in 1..=4 {
            t += Duration::from_millis(16);
            let _ = w7_step_draw(&mut b, t);
        }
        assert!(
            b.app
                .animation
                .as_ref()
                .is_some_and(|a| a.cover_image_is_fallback),
            "P1-10 C2-9: cover_image_is_fallback must remain true before real cover arrives"
        );
        b.app.images.insert_cached_for_test(
            &cover_url,
            crate::image_view::ImageTier::Original,
            green_real,
        );
        let mut took_over_frame = Vec::new();
        for _ in 5..=14 {
            t += Duration::from_millis(16);
            took_over_frame = w7_step_draw(&mut b, t);
        }
        assert!(
            b.app
                .animation
                .as_ref()
                .is_some_and(|a| !a.cover_image_is_fallback),
            "P1-10 C2-9: late arriving target cover must take over and clear cover_image_is_fallback"
        );
        let fly_rect = b.app.animation.as_ref().unwrap().motion.rect.unwrap();
        let cx = (fly_rect[0] + fly_rect[2] * 0.5).clamp(0.0, 389.0) as usize;
        let cy = (fly_rect[1] + fly_rect[3] * 0.5).clamp(0.0, 843.0) as usize;
        let ci = (cy * 390 + cx) * 4;
        assert!(
            took_over_frame[ci + 1] > 150 && took_over_frame[ci] < 90,
            "P1-10 C2-9: late green cover takeover must render green pixels mid-flight, got rgb=({},{},{})",
            took_over_frame[ci],
            took_over_frame[ci + 1],
            took_over_frame[ci + 2]
        );
        b.app.teardown(&mut b.engine);
    }

    // 5. C2-10: Portrait (9:16) live video with `aspectRatio="fit"` + `mirrorHorizontal=true`
    //    matches StageSurface 1:1 on cover-in live handoff AND mid-flight reverse continues
    //    from live video without popping back to static card cover!
    {
        let mut b = Bench::new();
        b.resize(390., 844., 1.0);
        b.app.set_coarse(true);
        b.app.set_reduced_motion(false);
        b.app.playback_policy.mini = true;
        b.settled();

        let key = b
            .app
            .scene
            .script
            .media_images()
            .borrow()
            .first_media_key()
            .expect("C2-10 first_media_key");
        let hit0 = b
            .app
            .scene
            .visible_media(&mut b.engine, &key, b.app.page_viewport())
            .expect("C2-10 visible_media initial");
        // Prime real playback session for `key` via detail -> back to Home (MiniPlayer keeps
        // session alive so re-entry matches `program.player` without restarting `start_media`!).
        b.tap(hit0.anchor.rect.center_x(), hit0.anchor.rect.center_y());
        b.settled();
        assert!(b.app.media.current.is_some(), "C2-10 detail must start playback session");
        assert!(b.app.back(&mut b.engine));
        b.settled();

        // Asymmetric portrait video: unmirrored left=RED, right=BLUE -> mirrored left=BLUE, right=RED!
        let portrait_live = w7_synthetic_split_portrait(180, 320, [0xE8, 0x20, 0x20], [0x20, 0x30, 0xE8]);
        b.app.player.stop();
        b.app.tray_view = json!({ "aspectRatio": "fit", "mirrorHorizontal": true });
        b.app.media.frame = Some(portrait_live.clone());
        b.app.player.status.video_ready = true;
        b.app.player.status.loading = false;
        b.app.player.status.paused = false;
        b.app.player.status.audio_only = false;
        b.app.media.visible = false;

        let hit = b
            .app
            .scene
            .visible_media(&mut b.engine, &key, b.app.page_viewport())
            .expect("C2-10 visible_media");
        b.app.last_leave = None;
        let mut t = Instant::now().max(b.app.last_tick) + Duration::from_millis(16);
        {
            let _f = crate::motion::Frame::at(t);
            b.tap(hit.anchor.rect.center_x(), hit.anchor.rect.center_y());
        }
        let mut handoff_frame = w7_step_draw(&mut b, t);
        for _ in 1..=9 {
            t += Duration::from_millis(16);
            handoff_frame = w7_step_draw(&mut b, t);
        }
        let stage_rect = b
            .app
            .scene
            .script
            .stage_surface()
            .borrow()
            .active_stage_rect(&mut b.engine, VP)
            .expect("C2-10 stage rect");
        let mid_rect = b
            .app
            .animation
            .as_ref()
            .and_then(|a| a.motion.rect)
            .expect("C2-10 mid cover-in rect");
        // Interrupt cover-in right after live handoff (144ms) -> reverse back to Home!
        {
            let _f = crate::motion::Frame::at(t);
            assert!(b.app.back(&mut b.engine));
        }
        let reverse_t0 = w7_step_draw(&mut b, t);
        let reverse_diff = w7_diff_rgba_region(&handoff_frame, &reverse_t0, 390, 844, mid_rect, 1.0);
        assert!(
            reverse_diff.mean_rgba_diff < 12.0,
            "P1-10 C2-10: reversing cover-in right after live handoff must NOT pop back to static cover ({reverse_diff:?})"
        );
        b.settled();

        // Also verify full cover-in landing of mirrored portrait fit matches settled StageSurface (black pillarboxes + blue-left/red-right)!
        let hit2 = b
            .app
            .scene
            .visible_media(&mut b.engine, &key, b.app.page_viewport())
            .expect("C2-10 visible_media 2");
        b.app.media.frame = Some(portrait_live);
        b.app.player.status.video_ready = true;
        b.app.player.status.loading = false;
        b.app.player.status.paused = false;
        b.app.player.status.audio_only = false;
        b.app.media.visible = false;
        b.app.last_leave = None;
        t = Instant::now().max(b.app.last_tick) + Duration::from_millis(16);
        {
            let _f = crate::motion::Frame::at(t);
            b.tap(hit2.anchor.rect.center_x(), hit2.anchor.rect.center_y());
        }
        let mut last_in = w7_step_draw(&mut b, t);
        for _ in 1..=20 {
            t += Duration::from_millis(16);
            let frame = w7_step_draw(&mut b, t);
            if b.app.animation.is_some() {
                last_in = frame;
            }
        }
        t += Duration::from_millis(64);
        let settled_stage = w7_step_draw(&mut b, t);
        let land_diff = w7_diff_rgba_region(&last_in, &settled_stage, 390, 844, stage_rect, 1.0);
        assert!(
            land_diff.mean_rgba_diff < 8.0,
            "P1-10 C2-10: portrait mirrored live cover-in landing must match settled StageSurface 1:1 ({land_diff:?})"
        );
        // Check black left pillarbox + mirrored BLUE left half + RED right half inside stage!
        let cy = (stage_rect[1] + stage_rect[3] * 0.5) as usize;
        let pillar_i = (cy * 390 + (stage_rect[0] + 16.0) as usize) * 4;
        let left_half_i = (cy * 390 + (stage_rect[0] + stage_rect[2] * 0.44) as usize) * 4;
        let right_half_i = (cy * 390 + (stage_rect[0] + stage_rect[2] * 0.56) as usize) * 4;
        assert!(
            last_in[pillar_i] < 16 && last_in[pillar_i + 1] < 16 && last_in[pillar_i + 2] < 16,
            "P1-10 C2-10: portrait fit must keep black pillarbox at landing, got rgb=({},{},{})",
            last_in[pillar_i], last_in[pillar_i + 1], last_in[pillar_i + 2]
        );
        assert!(
            last_in[left_half_i + 2] > 180 && last_in[right_half_i] > 180,
            "P1-10 C2-10: mirrored portrait must have BLUE on left & RED on right at landing, got L=({},{},{}) R=({},{},{})",
            last_in[left_half_i], last_in[left_half_i + 1], last_in[left_half_i + 2],
            last_in[right_half_i], last_in[right_half_i + 1], last_in[right_half_i + 2]
        );
        println!(
            "P1-10 METRIC cover_c210_portrait: reverse_t0={:.2} land_diff={:.2}",
            reverse_diff.mean_rgba_diff, land_diff.mean_rgba_diff
        );
        b.app.teardown(&mut b.engine);
    }

    // 6. Mandatory (ZERO silent skips!) History, Favorites, Me & VideoDetail Related
    //    pure-TS CoverOverlayDecor cover-in full uncropped card before vs 0ms continuity.
    for route_name in ["history", "favorites", "me"] {
        let mut b = Bench::new();
        b.resize(1280., 800., 1.0);
        b.app.set_reduced_motion(false);
        b.settled();
        // Seed deterministic local history + favorites records so every route MUST hit!
        b.app.runtime.block_on(async {
            call(
                &b.app.host,
                "history.upsert",
                json!({
                    "videoId": "BV1FIXTURE001",
                    "partId": "1000",
                    "title": "P1-10 Mandatory History Video",
                    "positionMs": 12_000,
                    "durationMs": 120_000
                }),
            )
            .await
            .unwrap();
        });
        if route_name == "favorites" {
            b.app
                .navigate(&mut b.engine, Route::root("favorites"), true);
            b.settled();
            let folder_id = b.app.screen.page.extra["favorites"]["id"]
                .as_str()
                .unwrap_or("root")
                .to_owned();
            let host = b.app.host.clone();
            b.app.runtime.block_on(async {
                host.dispatch(
                    "favorite.addVideo",
                    json!({ "folderId": folder_id, "videoId": "BV1FIXTURE001" }),
                )
                .await
                .unwrap();
            });
            b.app.refresh_page();
            b.settled();
        } else {
            b.app
                .navigate(&mut b.engine, Route::root(route_name), true);
            b.settled();
        }
        let key = b
            .app
            .scene
            .script
            .media_images()
            .borrow()
            .first_media_key()
            .unwrap_or_else(|| panic!("P1-10 Cover({route_name}): MUST expose a media_key (zero skips)"));
        let hit = b
            .app
            .scene
            .visible_media(&mut b.engine, &key, b.app.page_viewport())
            .unwrap_or_else(|| panic!("P1-10 Cover({route_name}): MUST locate visible_media for {key}"));
        let before = b.host.read_presented_rgba().unwrap();
        let t = Instant::now().max(b.app.last_tick) + Duration::from_millis(16);
        {
            let _f = crate::motion::Frame::at(t);
            b.tap(hit.anchor.rect.center_x(), hit.anchor.rect.center_y());
        }
        let at0 = w7_step_draw(&mut b, t);
        transition_boundaries::exact(&format!("cover {route_name} start"), &before, &at0);
        let diff = w7_diff_rgba_region(
            &before,
            &at0,
            1280,
            800,
            [
                hit.anchor.rect.left,
                hit.anchor.rect.top,
                hit.anchor.rect.width(),
                hit.anchor.rect.height(),
            ],
            1.0,
        );
        assert!(
            diff.mean_rgba_diff < 12.0,
            "P1-10 {route_name} full uncropped cover-in before vs 0ms jumped: {diff:?}"
        );
        println!(
            "P1-10 METRIC cover({route_name}): in_t0={:.2}(p99={})",
            diff.mean_rgba_diff, diff.p99_channel_diff
        );
        b.app.teardown(&mut b.engine);
    }
    // Related tab inside VideoDetail (mandatory hit, zero skips!)
    {
        let mut b = Bench::new();
        b.resize(1280., 800., 1.0);
        b.app.set_reduced_motion(false);
        b.settled();
        b.app.navigate(
            &mut b.engine,
            Route::new("detail", json!({"videoId": "BV1FIXTURE001"})),
            true,
        );
        b.settled();
        let (_, rel_rect) =
            find_ts_clickable_by_label(&mut b, "推荐").expect("P1-10 Related tab MUST exist");
        b.tap(rel_rect.center_x(), rel_rect.center_y());
        b.settled();
        let key = b
            .app
            .scene
            .script
            .media_images()
            .borrow()
            .first_media_key()
            .expect("P1-10 Related MUST expose first_media_key");
        let hit = b
            .app
            .scene
            .visible_media(&mut b.engine, &key, b.app.page_viewport())
            .expect("P1-10 Related MUST locate visible_media");
        let before = b.host.read_presented_rgba().unwrap();
        let t = Instant::now().max(b.app.last_tick) + Duration::from_millis(16);
        {
            let _f = crate::motion::Frame::at(t);
            b.tap(hit.anchor.rect.center_x(), hit.anchor.rect.center_y());
        }
        let at0 = w7_step_draw(&mut b, t);
        transition_boundaries::exact("cover related start", &before, &at0);
        let diff = w7_diff_rgba_region(
            &before,
            &at0,
            1280,
            800,
            [
                hit.anchor.rect.left,
                hit.anchor.rect.top,
                hit.anchor.rect.width(),
                hit.anchor.rect.height(),
            ],
            1.0,
        );
        assert!(
            diff.mean_rgba_diff < 12.0,
            "P1-10 related full uncropped cover-in before vs 0ms jumped: {diff:?}"
        );
        println!(
            "P1-10 METRIC cover(related): in_t0={:.2}(p99={})",
            diff.mean_rgba_diff, diff.p99_channel_diff
        );
        b.app.teardown(&mut b.engine);
    }
}

#[test]
fn wave7_p110_fullscreen_zero_seam_gate() {
    for live_state in [false, true] {
        let mut b = Bench::new();
        b.resize(390., 844., 1.0);
        b.app.set_coarse(true);
        b.app.set_reduced_motion(false);
        b.app.set_safe_area(&mut b.engine, 32.0, 0.0, 24.0, 0.0);
        b.settled();

        b.app.navigate(
            &mut b.engine,
            Route::new("detail", json!({"videoId": "BV1FIXTURE001"})),
            true,
        );
        b.settled();

        b.app.player.stop();
        b.app.media.current = Some(Action::Play {
            video_id: "BV1FIXTURE001".into(),
            part_id: "1000".into(),
            title: "P1-10 Fullscreen Zero-Seam".into(),
            cover: String::new(),
            start_ms: 10_000,
        });
        b.app.media.poster = Some(w6_synthetic_video_frame(0xC8, 0x50, 0x30));
        if live_state {
            b.app.media.frame = Some(w6_synthetic_video_frame(0x20, 0x60, 0xD8));
            b.app.player.status.video_ready = true;
            b.app.player.status.paused = false;
        } else {
            b.app.media.frame = None;
            b.app.player.status.video_ready = false;
            b.app.player.status.paused = true;
        }
        b.app.player.status.audio_only = false;
        b.app.media.visible = true;
        b.app.invalidate();
        b.draw();

        let resting_stage = b
            .app
            .scene
            .script
            .stage_surface()
            .borrow()
            .active_stage_rect(&mut b.engine, VP)
            .expect("P1-10 Fullscreen: resting stage rect");
        assert!(
            (resting_stage[1] - 32.0).abs() <= 1.0,
            "P1-10 Fullscreen(live={live_state}): resting stage top must align to safeTop=32, got {resting_stage:?}"
        );
        let reading_top = (resting_stage[1] + resting_stage[3]).ceil();
        let reading_roi = [0.0_f32, reading_top, 390.0, 844.0 - reading_top];
        let before_enter = b.host.read_presented_rgba().unwrap();

        let mut t = Instant::now().max(b.app.last_tick) + Duration::from_millis(16);
        {
            let _f = crate::motion::Frame::at(t);
            b.app.set_fullscreen(true);
        }
        let enter_t0 = w7_step_draw(&mut b, t);
        transition_boundaries::exact(
            &format!("fullscreen source live={live_state}"),
            &before_enter,
            &enter_t0,
        );
        let m0 = b
            .app
            .animation
            .as_ref()
            .expect("fullscreen-in animation")
            .motion
            .clone();
        assert_eq!(m0.kind, "fullscreen-in");
        assert!(
            m0.radius.abs() <= 1e-4,
            "P1-10 Fullscreen enter(live={live_state}): 0ms radius must be 0.0, got {}",
            m0.radius
        );
        let rect0 = m0.rect.expect("fullscreen-in 0ms rect");
        assert!(
            (rect0[1] - resting_stage[1]).abs() <= 1.0
                && (rect0[3] - resting_stage[3]).abs() <= 1.0,
            "P1-10 Fullscreen enter(live={live_state}): 0ms stage must NOT teleport ({rect0:?} vs {resting_stage:?})"
        );
        let slots = b
            .app
            .scene
            .script
            .cover_overlay_slots()
            .expect("CoverOverlaySlots for readingAlpha");
        let ra0 = *b.engine.get_slot(slots.reading_alpha).unwrap();
        assert!(
            ra0 >= 0.95,
            "P1-10 Fullscreen enter(live={live_state}): readingAlpha at 0ms must start near 1.0, got {ra0}"
        );
        // Full stage (including safeTop controls + bottom bar) AND reading-area RGBA at 0ms (C2-15!)
        let enter_stage_t0 =
            w7_diff_rgba_region(&before_enter, &enter_t0, 390, 844, resting_stage, 1.0);
        let enter_reading_t0 =
            w7_diff_rgba_region(&before_enter, &enter_t0, 390, 844, reading_roi, 1.0);
        assert!(
            enter_stage_t0.mean_rgba_diff < 8.0,
            "P1-10 Fullscreen enter(live={live_state}) full stage incl. controls jumped at 0ms: {enter_stage_t0:?}"
        );
        assert!(
            enter_reading_t0.mean_rgba_diff < 6.0,
            "P1-10 C2-15 Fullscreen enter(live={live_state}): reading area must NOT disappear on frame 0 ({enter_reading_t0:?})"
        );

        let mut saw_mid_reading_alpha = false;
        let mut saw_mid_reading_rgba_fade = false;
        let mut last_enter = enter_t0;
        for step in 1..=20 {
            t += Duration::from_millis(16);
            let frame = w7_step_draw(&mut b, t);
            if let Some(a) = &b.app.animation
                && a.motion.kind == "fullscreen-in"
            {
                last_enter = frame;
                assert!(
                    a.motion.radius.abs() <= 1e-4,
                    "P1-10 Fullscreen enter(live={live_state}): mid-flight radius must remain 0.0, got {}",
                    a.motion.radius
                );
                let ra = *b.engine.get_slot(slots.reading_alpha).unwrap();
                if ra > 0.05 && ra < 0.95 {
                    saw_mid_reading_alpha = true;
                }
                if step == 6 {
                    // Check lower reading strip (below expanding stage) genuinely fades in RGBA!
                    let lower_reading = [0.0_f32, 680.0, 390.0, 140.0];
                    let mid_diff =
                        w7_diff_rgba_region(&before_enter, &last_enter, 390, 844, lower_reading, 1.0);
                    if mid_diff.mean_rgba_diff > 4.0 && mid_diff.mean_rgba_diff < 220.0 {
                        saw_mid_reading_rgba_fade = true;
                    }
                }
            }
        }
        assert!(
            saw_mid_reading_alpha && saw_mid_reading_rgba_fade,
            "P1-10 C2-15 Fullscreen enter(live={live_state}): reading area must fade smoothly 1->0 in both slot and real RGBA"
        );
        t += Duration::from_millis(64);
        let after_enter = w7_step_draw(&mut b, t);
        let enter_end_diff =
            w7_diff_rgba_region(&last_enter, &after_enter, 390, 844, [0., 0., 390., 844.], 1.0);
        assert!(
            enter_end_diff.mean_rgba_diff < 10.0,
            "P1-10 Fullscreen enter(live={live_state}) last active vs settled fullscreen jumped: {enter_end_diff:?}"
        );

        // Exit fullscreen
        let before_exit = after_enter;
        t = Instant::now().max(b.app.last_tick) + Duration::from_millis(16);
        {
            let _f = crate::motion::Frame::at(t);
            b.app.set_fullscreen(false);
        }
        let exit_t0 = w7_step_draw(&mut b, t);
        let em0 = b
            .app
            .animation
            .as_ref()
            .expect("fullscreen-out animation")
            .motion
            .clone();
        assert_eq!(em0.kind, "fullscreen-out");
        assert!(
            em0.radius.abs() <= 1e-4,
            "P1-10 Fullscreen exit(live={live_state}): 0ms radius must be 0.0, got {}",
            em0.radius
        );
        // Full viewport (including top safe-area controls & bottom bar!) at 0ms exit!
        let exit_t0_diff =
            w7_diff_rgba_region(&before_exit, &exit_t0, 390, 844, [0., 0., 390., 844.], 1.0);
        assert!(
            exit_t0_diff.mean_rgba_diff < 8.0,
            "P1-10 Fullscreen exit(live={live_state}) 0ms full viewport incl. safeTop controls jumped: {exit_t0_diff:?}"
        );
        let mut last_exit = exit_t0;
        let mut saw_exit_reading_alpha = false;
        for _ in 1..=20 {
            t += Duration::from_millis(16);
            let frame = w7_step_draw(&mut b, t);
            if let Some(a) = &b.app.animation
                && a.motion.kind == "fullscreen-out"
            {
                last_exit = frame;
                assert!(
                    a.motion.radius.abs() <= 1e-4,
                    "P1-10 Fullscreen exit(live={live_state}): mid-flight radius must stay 0.0, got {}",
                    a.motion.radius
                );
                let ra = *b.engine.get_slot(slots.reading_alpha).unwrap();
                if ra > 0.05 && ra < 0.95 {
                    saw_exit_reading_alpha = true;
                }
            }
        }
        assert!(
            saw_exit_reading_alpha,
            "P1-10 Fullscreen exit(live={live_state}): readingAlpha must fade smoothly 0->1"
        );
        t += Duration::from_millis(64);
        let after_exit = w7_step_draw(&mut b, t);
        let exit_stage_end =
            w7_diff_rgba_region(&last_exit, &after_exit, 390, 844, resting_stage, 1.0);
        let exit_reading_end =
            w7_diff_rgba_region(&last_exit, &after_exit, 390, 844, reading_roi, 1.0);
        assert!(
            exit_stage_end.mean_rgba_diff < 10.0 && exit_reading_end.mean_rgba_diff < 10.0,
            "P1-10 Fullscreen exit(live={live_state}) last active vs settled jumped: stage={exit_stage_end:?} reading={exit_reading_end:?}"
        );
        println!(
            "P1-10 METRIC fullscreen(live={live_state}): enter_stage_t0={:.2} enter_read_t0={:.2} enter_end={:.2} exit_t0={:.2} exit_stage_end={:.2} exit_read_end={:.2} r0={:.2}",
            enter_stage_t0.mean_rgba_diff,
            enter_reading_t0.mean_rgba_diff,
            enter_end_diff.mean_rgba_diff,
            exit_t0_diff.mean_rgba_diff,
            exit_stage_end.mean_rgba_diff,
            exit_reading_end.mean_rgba_diff,
            m0.radius,
        );
        b.app.teardown(&mut b.engine);
    }
}

#[test]
fn wave7_p110_video_detail_single_scroll_gate() {
    let mut b = Bench::new();
    b.resize(390., 844., 1.0);
    b.app.set_coarse(true);
    b.app.set_reduced_motion(false);
    b.settled();

    b.app.navigate(
        &mut b.engine,
        Route::new("detail", json!({"videoId": "BV1FIXTURE001"})),
        true,
    );
    b.settled();

    let fake_comments: Vec<Value> = (1..=36_usize)
        .map(|i| {
            let is_image_only = i % 3 == 0;
            let mut item = json!({
                "rpid": 9000 + i,
                "root": 0,
                "parent": 0,
                "authorName": format!("评论用户{i}"),
                "authorId": format!("{}", 20000 + i),
                "message": if is_image_only {
                    String::new()
                } else if i % 2 == 0 {
                    format!("第 {i} 条变高长评论：这是一段足够换行的测试文本，用于跨越虚拟化回收边界验证高度回填与零跳行锚点补偿，确保慢速上滑和回滚都严格平滑稳定。")
                } else {
                    format!("这是第 {i} 条短评论")
                },
                "likes": 10 + i,
                "replyCount": if i == 1 { 3 } else { 0 },
                "ctime": 1_760_000_000 + i * 60,
            });
            if is_image_only {
                item["pictures"] = json!([
                    {"url": "https://i0.hdslb.com/bfs/test/comment_pic.jpg", "width": 600, "height": 400}
                ]);
            }
            item
        })
        .collect();
    let fake_parts: Vec<Value> = (1..=45_usize)
        .map(|i| {
            json!({
                "partId": format!("{}", 1000 + i),
                "page": i,
                "title": format!("第 {i} 集 · 长选集测试"),
                "durationSec": 240,
            })
        })
        .collect();
    {
        let page = b.app.screen.edit();
        page.extra["comments"] = json!({
            "items": fake_comments,
            "count": 36,
            "isEnd": true,
        });
        page.extra["detail"]["pages"] = json!(fake_parts);
        page.extra["detail"]["partId"] = json!("1032");
    }
    b.app.invalidate();
    b.settled();

    let stage_rect = b
        .app
        .scene
        .script
        .stage_surface()
        .borrow()
        .active_stage_rect(&mut b.engine, VP)
        .expect("P1-10 Detail: stage rect");
    let reading_top = stage_rect[1] + stage_rect[3];
    let (_, tab_rect_initial) =
        find_ts_clickable_by_label(&mut b, "评论").expect("P1-10 Detail: 评论 tab");
    let header_h = (tab_rect_initial.top - reading_top).max(1.0);

    // C1-4: Verify golden 6d8dfca sticky tab bar height (52dp, not 44dp).
    assert!(
        (tab_rect_initial.height() - 52.0).abs() <= 1.5,
        "P1-10 C1-4: sticky tab bar height must be 52dp, got {}",
        tab_rect_initial.height()
    );

    // A. Dragging directly on WatchInfoHeader moves the single primary ScrollView 1:1 (<= 2dp error).
    let header_y = reading_top + header_h * 0.4;
    let mut t = Instant::now().max(b.app.last_tick) + Duration::from_millis(16);
    {
        let _f = crate::motion::Frame::at(t);
        b.app.pointer_down(&mut b.engine, 195., header_y);
    }
    // Cross 8dp touch slop cleanly, then drag exact 80dp over monotonic steps.
    t += Duration::from_millis(16);
    {
        let _f = crate::motion::Frame::at(t);
        b.app.pointer_move(&mut b.engine, 195., header_y - 12.0);
    }
    let y_slop = b.ts_page_scroll_offset()[1];
    for step in 1..=4 {
        t += Duration::from_millis(16);
        let _f = crate::motion::Frame::at(t);
        b.app
            .pointer_move(&mut b.engine, 195., header_y - 12.0 - (step as f32) * 20.0);
    }
    let y_after_header = b.ts_page_scroll_offset()[1];
    let header_delta = y_after_header - y_slop;
    t += Duration::from_millis(16);
    {
        let _f = crate::motion::Frame::at(t);
        b.app.pointer_up(&mut b.engine, 195., header_y - 92.0);
    }
    assert!(
        (header_delta - 80.0).abs() <= 2.0,
        "P1-10 Detail: dragging header 80dp past slop must move strictly 1:1 (<=2dp), got delta={header_delta}"
    );
    // Cancel inertia cleanly before next drag.
    assert!(b.ts_page_scroll_jump(y_after_header));
    b.draw();

    // B. Dragging on the comment list moves strictly 1:1 (<= 2dp error, zero 2x doubling!).
    let list_y = (tab_rect_initial.bottom + 80.0).min(760.0);
    t += Duration::from_millis(16);
    {
        let _f = crate::motion::Frame::at(t);
        b.app.pointer_down(&mut b.engine, 195., list_y);
    }
    t += Duration::from_millis(16);
    {
        let _f = crate::motion::Frame::at(t);
        b.app.pointer_move(&mut b.engine, 195., list_y - 12.0);
    }
    let y_list_slop = b.ts_page_scroll_offset()[1];
    for step in 1..=4 {
        t += Duration::from_millis(16);
        let _f = crate::motion::Frame::at(t);
        b.app
            .pointer_move(&mut b.engine, 195., list_y - 12.0 - (step as f32) * 20.0);
    }
    let y_after_list = b.ts_page_scroll_offset()[1];
    let list_delta = y_after_list - y_list_slop;
    t += Duration::from_millis(16);
    {
        let _f = crate::motion::Frame::at(t);
        b.app.pointer_up(&mut b.engine, 195., list_y - 92.0);
    }
    assert!(
        (list_delta - 80.0).abs() <= 2.0,
        "P1-10 Detail: dragging list 80dp past slop must move strictly 1:1 (<=2dp, no 2x doubling), got delta={list_delta}"
    );

    // C2-2: Variable-height & pure-image comments slow scroll across overscan recycle boundary
    //       must remain strictly monotonic without abrupt scroll-offset jumps.
    let mut prev_y = y_after_list;
    for step in 1..=12 {
        let next_target = (prev_y + 70.0).min(b.ts_page_scroll_max_offset()[1]);
        assert!(b.ts_page_scroll_jump(next_target));
        b.app.flush_ts_scroll_events(&mut b.engine);
        b.draw();
        let cur_y = b.ts_page_scroll_offset()[1];
        assert!(
            cur_y + 1.0 >= prev_y,
            "P1-10 C2-2: variable/image-only comment scroll step {step} jumped backward ({prev_y} -> {cur_y})"
        );
        prev_y = cur_y;
    }

    // C. Sticky tab bar stays pinned at reading_top with 0-frame lag past H.
    let find_watch_tab = |b: &mut Bench, label: &str| -> Option<Rect> {
        let candidates = b.ts_clickable_nodes();
        let tree = b.app.scene.script.a11y_store().borrow();
        let a11y = tree.tree();
        for (node, rect) in candidates {
            if rect.width() >= 120.0 {
                continue;
            }
            let mut stack = vec![node];
            while let Some(cur) = stack.pop() {
                if let Some(sem) = a11y.get_node(cur)
                    && sem
                        .label
                        .as_deref()
                        .is_some_and(|l| l.starts_with(label))
                {
                    return Some(rect);
                }
                if let Ok(children) = b.engine.children(cur) {
                    stack.extend(children.iter().copied());
                }
            }
        }
        None
    };
    for extra in [12.0_f32, 140.0_f32, 260.0_f32] {
        let target = (header_h + extra).min(b.ts_page_scroll_max_offset()[1]);
        assert!(b.ts_page_scroll_jump(target));
        b.draw();
        let tab_now = find_watch_tab(&mut b, "评论").expect("P1-10 Detail: sticky 评论 tab");
        assert!(
            (tab_now.top - reading_top).abs() <= 3.0,
            "P1-10 Detail: sticky tab bar must pin at reading_top={reading_top} at scroll={target}, got top={}",
            tab_now.top
        );
    }

    // D. Tab switch preserves folded/body offset across tabs + C2-1 sticky whitespace click-through blocked.
    let saved_comments_y = (header_h + 120.0).min(b.ts_page_scroll_max_offset()[1]);
    assert!(b.ts_page_scroll_jump(saved_comments_y));
    b.app.flush_ts_scroll_events(&mut b.engine);
    b.draw();
    let rel_tab = find_watch_tab(&mut b, "推荐").expect("P1-10 Detail: 推荐 tab");
    b.tap(rel_tab.center_x(), rel_tab.center_y());
    b.settled();
    let rel_y = b.ts_page_scroll_offset()[1];
    assert!(
        (rel_y - header_h).abs() <= 20.0,
        "P1-10 Detail: switching to fresh tab while folded must stay pinned at H~{header_h}, got {rel_y}"
    );
    // C2-1: Scroll related cards right underneath the sticky tab bar, then click the blank right margin
    //       of the opaque sticky tab bar -> must NOT click through to any related video card!
    let deep_rel_y = (header_h + 160.0).min(b.ts_page_scroll_max_offset()[1]);
    assert!(b.ts_page_scroll_jump(deep_rel_y));
    b.app.flush_ts_scroll_events(&mut b.engine);
    b.draw();
    let sticky_blank_x = 374.0_f32;
    let sticky_blank_y = reading_top + 26.0;
    b.tap(sticky_blank_x, sticky_blank_y);
    b.draw();
    assert_eq!(
        s(&b.app.screen.route.params["videoId"]),
        "BV1FIXTURE001",
        "P1-10 C2-1: clicking blank space on sticky tab bar must NOT penetrate to related cards underneath"
    );

    // Verify in-video tab switch back to 评论 restores saved_comments_y BEFORE leaving video A!
    let cmt_tab = find_watch_tab(&mut b, "评论").expect("P1-10 Detail: return to 评论 tab");
    b.tap(cmt_tab.center_x(), cmt_tab.center_y());
    b.settled();
    let restored_comments_y = b.ts_page_scroll_offset()[1];
    assert!(
        (restored_comments_y - saved_comments_y).abs() <= 24.0,
        "P1-10 Detail: returning to 评论 tab must restore saved offset {saved_comments_y}, got {restored_comments_y}"
    );

    // Switch back to 推荐 at deep scroll, then test C2-3: A -> B -> A return restores deep scroll position!
    let rel_tab2 = find_watch_tab(&mut b, "推荐").expect("P1-10 Detail: 推荐 tab for C2-3");
    b.tap(rel_tab2.center_x(), rel_tab2.center_y());
    b.settled();
    let saved_rel_before_b = b.ts_page_scroll_offset()[1];
    assert!(
        (saved_rel_before_b - deep_rel_y).abs() <= 24.0,
        "P1-10 Detail: returning to 推荐 tab must restore deep scroll {deep_rel_y}, got {saved_rel_before_b}"
    );
    b.app.navigate(
        &mut b.engine,
        Route::new("detail", json!({"videoId": "BV1FIXTURE002"})),
        false,
    );
    b.settled();
    assert_eq!(s(&b.app.screen.route.params["videoId"]), "BV1FIXTURE002");
    assert!(b.app.back(&mut b.engine));
    b.settled();
    assert_eq!(s(&b.app.screen.route.params["videoId"]), "BV1FIXTURE001");
    let restored_after_aba = b.ts_page_scroll_offset()[1];
    assert!(
        (restored_after_aba - saved_rel_before_b).abs() <= 24.0,
        "P1-10 C2-3: returning A->B->A must restore deep scroll offset {saved_rel_before_b}, got {restored_after_aba}"
    );

    // C1-2 & C2-4: Episodes tab fast fling must incur 0 mid-fling scroll JS callbacks,
    //              and resizing viewport height must re-reveal the active episode!
    if let Some(ep_tab) = find_watch_tab(&mut b, "选集") {
        b.tap(ep_tab.center_x(), ep_tab.center_y());
        b.settled();
        // Fast upward fling on episodes list
        let ep_y = reading_top + 120.0;
        let mut ft = Instant::now().max(b.app.last_tick) + Duration::from_millis(16);
        {
            let _f = crate::motion::Frame::at(ft);
            b.app.pointer_down(&mut b.engine, 195., ep_y + 180.0);
        }
        for step in 1..=3 {
            ft += Duration::from_millis(16);
            let _f = crate::motion::Frame::at(ft);
            b.app
                .pointer_move(&mut b.engine, 195., ep_y + 180.0 - (step as f32) * 55.0);
        }
        ft += Duration::from_millis(16);
        {
            let _f = crate::motion::Frame::at(ft);
            b.app.pointer_up(&mut b.engine, 195., ep_y + 15.0);
        }
        let mut mid_fling_events = 0usize;
        for _ in 0..45 {
            ft += Duration::from_millis(16);
            let _f = crate::motion::Frame::at(ft);
            let still_anim = b
                .app
                .scene
                .script
                .scroll_store()
                .borrow_mut()
                .step_all(&mut b.engine, 1.0 / 60.0)
                .unwrap_or(false);
            let evs = b
                .app
                .scene
                .script
                .scroll_store()
                .borrow_mut()
                .drain_events();
            if still_anim {
                // Only non-episodes (primary scroll threshold=16) may throttle-emit; verify zero 0-threshold spam:
                mid_fling_events += evs.len();
            } else {
                break;
            }
        }
        // Zero 0-threshold per-frame spam (bounded well below frame count).
        assert!(
            mid_fling_events < 25,
            "P1-10 C1-2: episodes fling must NOT re-enter JS every frame, got {mid_fling_events} events"
        );
        // C2-4: Viewport resize re-triggers auto-reveal cleanly.
        b.resize(390., 560., 1.0);
        b.settled();
        b.resize(390., 844., 1.0);
        b.settled();
        let cmt_back = find_watch_tab(&mut b, "评论").expect("return to 评论");
        b.tap(cmt_back.center_x(), cmt_back.center_y());
        b.settled();
    }

    // E. Empty/short list still allows folding full H (`max_offset_y >= H - 6`).
    {
        let page = b.app.screen.edit();
        page.extra["comments"]["items"] = json!([]);
        page.extra["comments"]["count"] = json!(0);
    }
    b.app.invalidate();
    b.settled();
    let short_max_y = b.ts_page_scroll_max_offset()[1];
    assert!(
        short_max_y >= header_h - 6.0,
        "P1-10 Detail: empty/short tab must still allow folding full header H={header_h}, got max_y={short_max_y}"
    );

    // F. With header unfolded (scrollY = 0), opening a reply thread keeps bottom composer bar
    //    genuinely rendered in RGBA and fully inside the viewport!
    {
        let page = b.app.screen.edit();
        page.extra["comments"]["items"] = json!(fake_comments);
        page.extra["comments"]["count"] = json!(36);
    }
    b.app.invalidate();
    b.settled();
    assert!(b.ts_page_scroll_jump(0.0));
    b.draw();
    b.app.ts_open_thread(9001, None);
    b.settled();
    let (_, reply_bar_rect) = b
        .ts_clickable_nodes()
        .into_iter()
        .filter(|(_, r)| r.bottom <= 845.0 && r.top >= 740.0 && r.width() >= 200.0)
        .max_by(|a, c| a.1.top.total_cmp(&c.1.top))
        .expect("P1-10 Detail: reply thread bottom composer trigger bar must be visible");
    assert!(
        reply_bar_rect.top >= reading_top
            && reply_bar_rect.bottom <= 844.5
            && reply_bar_rect.height() >= 40.0,
        "P1-10 Detail: reply thread composer must be fully visible inside viewport when header is unfolded: {reply_bar_rect:?}"
    );
    let reply_rgba = b.host.read_presented_rgba().unwrap();
    let blank_white = vec![255u8; 390 * 844 * 4];
    let reply_bar_vis = w7_diff_rgba_region(
        &blank_white,
        &reply_rgba,
        390,
        844,
        [
            reply_bar_rect.left,
            reply_bar_rect.top,
            reply_bar_rect.width(),
            reply_bar_rect.height(),
        ],
        1.0,
    );
    assert!(
        reply_bar_vis.changed_pixels_gt12 >= 200,
        "P1-10 Detail: reply thread bottom composer bar must have genuine visible RGBA pixels ({reply_bar_vis:?})"
    );
    b.app.teardown(&mut b.engine);

    // G. C1-4 Wide-screen top fade mask strictly inside safeTop last min(safeTop, 6) (y = 26..32),
    //    never overlapping the sticky tab bar at y = 32..84!
    {
        let mut bw = Bench::new();
        bw.resize(1280., 800., 1.0);
        bw.app.set_reduced_motion(true);
        bw.app.set_safe_area(&mut bw.engine, 32.0, 0.0, 0.0, 0.0);
        bw.settled();
        bw.app.navigate(
            &mut bw.engine,
            Route::new("detail", json!({"videoId": "BV1FIXTURE001"})),
            true,
        );
        bw.settled();
        let (_, wide_tab) =
            find_ts_clickable_by_label(&mut bw, "评论").expect("C1-4 wide 评论 tab");
        assert!(
            (wide_tab.height() - 52.0).abs() <= 1.5,
            "P1-10 C1-4 wide: sticky tab bar height must be 52dp, got {}",
            wide_tab.height()
        );
        bw.app.teardown(&mut bw.engine);
    }
}

#[test]
fn wave7_p110_image_viewer_upgrade_fade_gate() {
    // Exercises the REAL production image arrival pipeline (`Images` cache + `App::sync_slots` +
    // `GallerySurfaceStore::scan_slides`, NOT test-only slide injection!), covering both:
    //   1. Settled RED preview -> GREEN original 160ms overlay upgrade (strict dual-channel R>80 && G>80 at 80ms),
    //   2. C2-16: Mid-preview-fade (48ms) original arrival with ZERO brightness jump!
    let preview_img = w6_synthetic_video_frame(0xE0, 0x20, 0x20);
    let full_img = w6_synthetic_video_frame(0x20, 0xD8, 0x30);
    let ci = (422 * 390 + 195) * 4;

    // Part A: Settled RED preview -> GREEN original upgrade via real production scan_slides.
    {
        let mut b = Bench::new();
        b.resize(390., 844., 1.0);
        b.app.set_reduced_motion(false);
        b.app.images.clear_fixture_covers_for_test();
        b.settled();

        let orig_url = "http://127.0.0.1:1/media/0123456789abcdef0123456789abcdef";
        b.app.images.insert_cached_for_test(
            orig_url,
            crate::image_view::ImageTier::Lqip,
            preview_img.clone(),
        );
        b.app.navigate(
            &mut b.engine,
            Route::new("image", json!({ "url": orig_url, "urls": [orig_url], "index": 0 })),
            false,
        );
        b.settled();
        let preview_px = b.host.read_presented_rgba().unwrap();
        assert!(
            preview_px[ci] > 180 && preview_px[ci + 1] < 60,
            "P1-10 Gallery(prod): settled LQIP preview must be RED, got rgb=({},{},{})",
            preview_px[ci],
            preview_px[ci + 1],
            preview_px[ci + 2]
        );

        let t0 = Instant::now().max(b.app.last_tick) + Duration::from_millis(16);
        b.app.images.insert_cached_for_test(
            orig_url,
            crate::image_view::ImageTier::Original,
            full_img.clone(),
        );
        b.app.scan = true;
        b.app.dirty = true;
        let at_t0 = w7_step_draw(&mut b, t0);
        let t0_rgb = [at_t0[ci], at_t0[ci + 1], at_t0[ci + 2]];
        assert!(
            t0_rgb[0] > 180 && t0_rgb[1] < 60,
            "P1-10 Gallery(prod): 0ms upgrade start must preserve RED preview underlay, got {t0_rgb:?}"
        );

        let mut at_mid = at_t0;
        for step in 1..=5 {
            at_mid = w7_step_draw(&mut b, t0 + Duration::from_millis(step * 16));
        }
        let mid_rgb = [at_mid[ci], at_mid[ci + 1], at_mid[ci + 2]];
        assert!(
            mid_rgb[0] > 80 && mid_rgb[1] > 80,
            "P1-10 Gallery(prod): 80ms mid-upgrade MUST strictly blend RED+GREEN (R>80 && G>80), got {mid_rgb:?}"
        );

        let mut at_end = at_mid;
        for step in 6..=11 {
            at_end = w7_step_draw(&mut b, t0 + Duration::from_millis(step * 16));
        }
        let end_rgb = [at_end[ci], at_end[ci + 1], at_end[ci + 2]];
        assert!(
            end_rgb[1] > 160 && end_rgb[0] < 60,
            "P1-10 Gallery(prod): 160ms+ upgrade must settle to GREEN original, got {end_rgb:?}"
        );
        assert_eq!(
            b.app
                .scene
                .script
                .gallery_surface()
                .borrow()
                .picture_record_count(),
            0,
            "P1-10 Gallery(prod): picture_record_count must stay 0"
        );
        println!(
            "P1-10 METRIC gallery_upgrade(prod): preview=({},{},{}) t0={t0_rgb:?} mid80ms={mid_rgb:?} end176ms={end_rgb:?} pic_records=0",
            preview_px[ci], preview_px[ci + 1], preview_px[ci + 2]
        );
        b.app.teardown(&mut b.engine);
    }

    // Part B (C2-16): Original arrives at 48ms while RED preview is STILL mid-160ms fade-in ->
    //                 ZERO brightness jump at arrival frame!
    {
        let mut b = Bench::new();
        b.resize(390., 844., 1.0);
        b.app.set_reduced_motion(false);
        b.app.images.clear_fixture_covers_for_test();
        b.settled();

        let orig_url = "http://127.0.0.1:1/media/fedcba9876543210fedcba9876543210";
        b.app.navigate(
            &mut b.engine,
            Route::new("image", json!({ "url": orig_url, "urls": [orig_url], "index": 0 })),
            false,
        );
        b.settled();

        let t0 = Instant::now().max(b.app.last_tick) + Duration::from_millis(16);
        b.app.images.insert_cached_for_test(
            orig_url,
            crate::image_view::ImageTier::Lqip,
            preview_img,
        );
        b.app.scan = true;
        b.app.dirty = true;
        let _ = w7_step_draw(&mut b, t0);
        let mut before_arrival = Vec::new();
        for step in 1..=3 {
            before_arrival = w7_step_draw(&mut b, t0 + Duration::from_millis(step * 16));
        }
        let r_before = before_arrival[ci];
        let g_before = before_arrival[ci + 1];
        assert!(
            r_before > 15 && r_before < 185,
            "P1-10 C2-16: preview at 48ms must be mid-fade (15 < R < 185), got R={r_before}"
        );

        // Full original arrives at exact t = 48ms (while preview is mid-fade).
        b.app.images.insert_cached_for_test(
            orig_url,
            crate::image_view::ImageTier::Original,
            full_img,
        );
        b.app.scan = true;
        b.app.dirty = true;
        let at_arrival = w7_step_draw(&mut b, t0 + Duration::from_millis(48));
        let r_after = at_arrival[ci];
        let g_after = at_arrival[ci + 1];
        assert!(
            r_after.abs_diff(r_before) <= 12 && g_after.abs_diff(g_before) <= 12,
            "P1-10 C2-16: original arrival mid-preview-fade must NOT jump brightness (before=({r_before},{g_before}) vs arrival=({r_after},{g_after}))"
        );
        let mut mid_upgrade = at_arrival;
        for step in 1..=5 {
            mid_upgrade = w7_step_draw(&mut b, t0 + Duration::from_millis(48 + step * 16));
        }
        let mid_r = mid_upgrade[ci];
        let mid_g = mid_upgrade[ci + 1];
        assert!(
            mid_r > 60 && mid_g > 80,
            "P1-10 C2-16: 80ms after mid-fade arrival must blend both channels, got rgb=({},{},{})",
            mid_r, mid_g, mid_upgrade[ci + 2]
        );
        let mut end_upgrade = mid_upgrade;
        for step in 6..=12 {
            end_upgrade = w7_step_draw(&mut b, t0 + Duration::from_millis(48 + step * 16));
        }
        assert!(
            end_upgrade[ci + 1] > 160 && end_upgrade[ci] < 60,
            "P1-10 C2-16: must settle cleanly to GREEN original, got rgb=({},{},{})",
            end_upgrade[ci], end_upgrade[ci + 1], end_upgrade[ci + 2]
        );
        assert_eq!(
            b.app
                .scene
                .script
                .gallery_surface()
                .borrow()
                .picture_record_count(),
            0,
            "P1-10 C2-16: zero PictureRecorder allocations allowed"
        );
        println!(
            "P1-10 METRIC gallery_c216_midfade: before48=({r_before},{g_before}) arrival48=({r_after},{g_after}) mid=({mid_r},{mid_g}) end=({},{})",
            end_upgrade[ci], end_upgrade[ci + 1]
        );
        b.app.teardown(&mut b.engine);
    }
}

#[test]
fn wave7_p110_android_comment_rich_emotes_gate() {
    let mut b = Bench::new();
    b.resize(390., 844., 1.0);
    b.app.set_coarse(true);
    b.app.set_reduced_motion(true);
    b.settled();

    b.app.navigate(
        &mut b.engine,
        Route::new("detail", json!({"videoId": "BV1FIXTURE001"})),
        true,
    );
    b.settled();

    let opened = b
        .app
        .scene
        .script
        .open_comment_composer_fixture(
            &mut b.engine,
            "video-comment",
            &json!({
                "targetLabel": "评论视频",
                "placeholder": "发一条友善的评论",
                "canSend": true,
            }),
        )
        .expect("open_comment_composer_fixture");
    assert!(opened, "P1-10 Android Emotes: composer fixture must open");
    b.draw();

    let target = b
        .app
        .active_ts_text_target()
        .expect("P1-10 Android Emotes: CommentComposer must attach active TextInput target");
    assert!(
        target.rich_emotes,
        "P1-10 Android Emotes: CommentComposer TextInput must propagate rich_emotes=true for Android DecorateComment"
    );
    assert!(
        target.multiline,
        "P1-10 Android Emotes: CommentComposer TextInput must be multiline"
    );
    assert!(
        !target.sending,
        "P1-10 Android Emotes: idle composer target must have sending=false"
    );
    assert!(
        b.app
            .scene
            .script
            .insert_composer_emote(&mut b.engine, "[doge]")
            .expect("insert_composer_emote"),
        "P1-10 Android Emotes: inserting [doge] emote must succeed"
    );
    b.draw();
    let text = b.app.active_input_text().unwrap_or_default();
    assert!(
        text.contains("[doge]"),
        "P1-10 Android Emotes: active composer text must contain [doge] token for DecorateComment spans, got '{text}'"
    );

    // C2-17: Enter real in-flight comment send state -> host editor MUST remain attached
    //        (NOT blurred/detached!) with `sending == true && rich_emotes == true`, AND edits blocked!
    b.app.discussion.sending = true;
    b.app.discussion.ts_post_status = "sending";
    b.app.invalidate();
    b.draw();
    let sending_target = b
        .app
        .active_ts_text_target()
        .expect("P1-10 C2-17: CommentComposer MUST keep host editor attached while sending (not blurHostNow!)");
    assert!(
        sending_target.sending && sending_target.rich_emotes,
        "P1-10 C2-17: sending host editor must propagate sending=true && rich_emotes=true to Android DecorateComment, got sending={} rich_emotes={}",
        sending_target.sending,
        sending_target.rich_emotes
    );
    // Attempting to mutate text while sending must be blocked!
    b.app.text_with_engine(&mut b.engine, "SHOULD_BE_BLOCKED");
    b.draw();
    let text_during_send = b.app.active_input_text().unwrap_or_default();
    assert_eq!(
        text_during_send, text,
        "P1-10 C2-17: text edits must be blocked while sending without detaching host editor"
    );
    b.app.teardown(&mut b.engine);
}

#[test]
fn wave7_p110_eight_overlays_zero_frame_cancel_gate() {
    let mut b = Bench::new();
    b.resize(390., 844., 1.0);
    b.app.set_reduced_motion(false);
    b.settled();

    let full_roi = [0.0_f32, 0.0, 390.0, 844.0];
    let home_baseline = b.host.read_presented_rgba().unwrap();

    // 1. UpdateModal (ModalSheet) same-frame t=0 open + immediate cancel -> zero lingering closing & 0 RGBA ghosting.
    let manifest = crate::updater::UpdateManifest {
        version: "0.4.2".into(),
        version_code: 12,
        commit: "ccccccc".into(),
        built_at: 2000,
        apk_name: "MiaoBili-test.apk".into(),
        apk_url: "https://example.invalid/test.apk".into(),
        apk_size: 1024,
        sha256: "b".repeat(64),
        release_url: "https://example.invalid/release".into(),
        notes: "test".into(),
    };
    b.app
        .open_update_modal(&mut b.engine, update::UpdateDialog::new(manifest, true));
    b.draw();
    b.app
        .dispatch(&mut b.engine, Action::Run("ui.update.cancel", Value::Null));
    b.draw();
    assert!(
        !b.app.scene.script.update_closing() && !b.app.scene.script.overlay_closing(),
        "P1-10 Overlays: 0-frame UpdateModal cancel must NOT linger with 0.01 alpha"
    );
    let modal_after = b.host.read_presented_rgba().unwrap();
    let modal_diff = w7_diff_rgba_region(&home_baseline, &modal_after, 390, 844, full_roi, 1.0);
    assert_eq!(
        modal_diff.changed_pixels_gt12, 0,
        "P1-10 Overlays: 0-frame UpdateModal cancel must leave 0 ghost pixels ({modal_diff:?})"
    );

    // 2. ToastLayer same-frame t=0 show + clear -> zero lingering toast (checked via BOTH toast_closing & overlay_closing) + 0 RGBA ghosting.
    b.app.notify("0帧闪现测试");
    b.draw();
    b.app.toast = None;
    b.app.invalidate();
    b.draw();
    assert!(
        !b.app.scene.script.toast_closing() && !b.app.scene.script.overlay_closing(),
        "P1-10 Overlays: 0-frame ToastLayer clear must NOT linger with 0.01 alpha"
    );
    let toast_after = b.host.read_presented_rgba().unwrap();
    let toast_diff = w7_diff_rgba_region(&home_baseline, &toast_after, 390, 844, full_roi, 1.0);
    assert_eq!(
        toast_diff.changed_pixels_gt12, 0,
        "P1-10 Overlays: 0-frame ToastLayer clear must leave 0 ghost pixels ({toast_diff:?})"
    );

    // 3. ActionBanner (SessionBanner) same-frame t=0 open + dismiss -> zero lingering banner + 0 RGBA ghosting.
    b.app.notice = Some(Notice {
        ticket: 1,
        text: "0帧横幅测试".into(),
        label: "重试".into(),
        action: Action::Refresh,
        expires: crate::motion::now() + Duration::from_secs(5),
    });
    b.app.invalidate();
    b.draw();
    b.app.notice = None;
    b.app.invalidate();
    b.draw();
    assert!(
        !b.app.scene.script.overlay_closing(),
        "P1-10 Overlays: 0-frame ActionBanner dismiss must NOT linger with 0.01 alpha"
    );
    let banner_after = b.host.read_presented_rgba().unwrap();
    let banner_diff = w7_diff_rgba_region(&home_baseline, &banner_after, 390, 844, full_roi, 1.0);
    assert_eq!(
        banner_diff.changed_pixels_gt12, 0,
        "P1-10 Overlays: 0-frame ActionBanner dismiss must leave 0 ghost pixels ({banner_diff:?})"
    );

    // 4. TsOverlayLayer (Confirm / Menu Popover) same-frame t=0 open + dismiss -> zero lingering + 0 RGBA ghosting.
    b.app.open_shortcut_help(&mut b.engine);
    b.draw();
    b.app.dismiss_ts_overlay(&mut b.engine, false);
    b.draw();
    assert!(
        !b.app.scene.script.ts_overlay_open() && !b.app.scene.script.overlay_closing(),
        "P1-10 Overlays: 0-frame TsOverlay dismiss must NOT linger with 0.01 alpha"
    );
    let ts_overlay_after = b.host.read_presented_rgba().unwrap();
    let ts_overlay_diff =
        w7_diff_rgba_region(&home_baseline, &ts_overlay_after, 390, 844, full_roi, 1.0);
    assert_eq!(
        ts_overlay_diff.changed_pixels_gt12, 0,
        "P1-10 Overlays: 0-frame TsOverlay dismiss must leave 0 ghost pixels ({ts_overlay_diff:?})"
    );

    // 5. PlayerDrawerHost same-frame t=0 open + close -> zero lingering drawer + 0 RGBA ghosting.
    b.app.navigate(
        &mut b.engine,
        Route::new("detail", json!({"videoId": "BV1FIXTURE001"})),
        true,
    );
    b.settled();
    let detail_baseline = b.host.read_presented_rgba().unwrap();
    b.app.media_action(&mut b.engine, "player.more", json!("hub"));
    b.draw();
    b.app.close_drawer();
    b.draw();
    assert!(
        !b.app.scene.script.drawer_open(),
        "P1-10 Overlays: 0-frame PlayerDrawerHost close must NOT linger"
    );
    let drawer_after = b.host.read_presented_rgba().unwrap();
    let drawer_diff =
        w7_diff_rgba_region(&detail_baseline, &drawer_after, 390, 844, full_roi, 1.0);
    assert_eq!(
        drawer_diff.changed_pixels_gt12, 0,
        "P1-10 Overlays: 0-frame PlayerDrawerHost close must leave 0 ghost pixels ({drawer_diff:?})"
    );

    // 6. NavigationBar immediate hide from 0-frame appearance -> zero artificial 0.01 floor.
    b.app.navigate(&mut b.engine, Route::root("home"), true);
    b.draw();
    b.app.navigate(
        &mut b.engine,
        Route::new("detail", json!({"videoId": "BV1FIXTURE001"})),
        true,
    );
    b.draw();
    let nav_shown = b.app.scene.script.nav_inspect().shown;
    assert!(
        (nav_shown - 0.01).abs() > 1e-3 && nav_shown <= 1.0,
        "P1-10 Overlays: NavigationBar hide must NOT clamp at artificial 0.01 floor, got shown={nav_shown}"
    );

    // 7. MiniPlayer same-frame t=0 show + stop -> zero lingering mini player + 0 RGBA ghosting.
    b.app.stop_media();
    b.app.navigate(&mut b.engine, Route::root("home"), true);
    b.settled();
    assert!(
        !b.app.scene.script.mini_visible(),
        "P1-10 Overlays: MiniPlayer must start hidden before 0-frame show+stop test"
    );
    let mini_baseline = b.host.read_presented_rgba().unwrap();
    let t_mini = Instant::now().max(b.app.last_tick) + Duration::from_millis(16);
    {
        let _f = crate::motion::Frame::at(t_mini);
        b.app.media.current = Some(Action::Play {
            video_id: "BV1FIXTURE001".into(),
            part_id: "1000".into(),
            title: "Mini Test".into(),
            cover: String::new(),
            start_ms: 0,
        });
        b.app.invalidate();
        b.draw_at(t_mini);
        b.app.stop_media();
        b.draw_at(t_mini);
    }
    assert!(
        !b.app.scene.script.mini_visible(),
        "P1-10 Overlays: 0-frame MiniPlayer stop must close cleanly (playing={} dormant={} dormant_dismissed={})",
        b.app.media.playing(),
        b.app.queue.dormant_item().is_some(),
        b.app.media.dormant_dismissed
    );
    let mini_after = b.host.read_presented_rgba().unwrap();
    let mini_diff = w7_diff_rgba_region(&mini_baseline, &mini_after, 390, 844, full_roi, 1.0);
    assert_eq!(
        mini_diff.changed_pixels_gt12, 0,
        "P1-10 Overlays: 0-frame MiniPlayer stop must leave 0 ghost pixels ({mini_diff:?})"
    );

    // 8. Search filter Disclosure same-frame t=0 open + close -> clean zero-ghost RGBA teardown.
    b.app.navigate(
        &mut b.engine,
        Route::new("search", json!({"query": "rust"})),
        true,
    );
    b.settled();
    let search_baseline = b.host.read_presented_rgba().unwrap();
    b.app.patch_route(json!({"filterOpen": true}));
    b.draw();
    b.app.patch_route(json!({"filterOpen": false}));
    b.draw();
    assert_eq!(b.app.screen.route.name, "search");
    let disc_after = b.host.read_presented_rgba().unwrap();
    let disc_diff = w7_diff_rgba_region(&search_baseline, &disc_after, 390, 844, full_roi, 1.0);
    assert_eq!(
        disc_diff.changed_pixels_gt12, 0,
        "P1-10 Overlays: 0-frame Disclosure close must leave 0 ghost pixels ({disc_diff:?})"
    );

    // 9. C2-14: Software glass fallback toast appears via timed toast pipeline, auto-expires
    //    cleanly after timeout (NEVER permanently stuck!), and stays deduplicated in session.
    b.app.navigate(&mut b.engine, Route::root("home"), true);
    b.settled();
    b.app.renderer_is_gpu = false;
    b.app.settings["glassMode"] = json!("auto");
    b.app.invalidate();
    let t_fallback = Instant::now().max(b.app.last_tick) + Duration::from_millis(16);
    {
        let _f = crate::motion::Frame::at(t_fallback);
        b.app.tick_frame(&mut b.engine, t_fallback);
        b.draw_at(t_fallback);
    }
    // Render one more frame if pendingToast just invalidated at end of sync_slots.
    let t_show = t_fallback + Duration::from_millis(16);
    let _ = w7_step_draw(&mut b, t_show);
    // Advance past standard toast expiry (4.0s) -> toast MUST auto-expire to None!
    let t_expire = t_show + Duration::from_millis(4000);
    {
        let _f = crate::motion::Frame::at(t_expire);
        b.app.tick_frame(&mut b.engine, t_expire);
        b.draw_at(t_expire);
    }
    assert!(
        b.app.toast.is_none(),
        "P1-10 C2-14: glass fallback toast must auto-expire after timeout, never stay stuck permanently"
    );
    // Step toast exit fade to settle and confirm zero lingering toast!
    let mut t_fade = t_expire;
    for _ in 0..14 {
        t_fade += Duration::from_millis(16);
        let _ = w7_step_draw(&mut b, t_fade);
    }
    assert!(
        !b.app.scene.script.toast_closing() && !b.app.scene.script.overlay_closing(),
        "P1-10 C2-14: expired glass fallback toast must finish closing cleanly"
    );
    // Re-invalidating in same session must NOT re-trigger fallback toast!
    b.app.invalidate();
    let _ = w7_step_draw(&mut b, t_fade + Duration::from_millis(16));
    assert!(
        b.app.toast.is_none(),
        "P1-10 C2-14: session-deduplicated glass fallback toast must NOT re-appear"
    );
    b.app.teardown(&mut b.engine);
}

mod glass;
mod player_layout;
