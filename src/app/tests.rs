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
            surface.canvas().clear(sk::Color::from_rgb(0x66, 0x77, 0x88));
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
        let now = Instant::now().max(self.app.last_tick);
        let _frame = crate::motion::Frame::at(now);
        self.app.prepare_scene(&mut self.engine, true).unwrap();
        self.app.maybe_autofill();
        let mut gpu = GpuImportContext::raster(self.host.pump().gpu_generation());
        self.app.run_gpu_import(&mut self.engine, &mut gpu).unwrap();
        let bg = self.app.background_color();
        self.host.draw_frame(&mut self.engine, bg).unwrap();
    }

    fn settled(&mut self) {
        let until = Instant::now() + Duration::from_secs(12);
        loop {
            if self.tick() {
                self.draw();
            }
            if self.app.settled() && !self.tick() {
                break;
            }
            assert!(
                Instant::now() < until,
                "timeout on {}",
                self.app.screen.route.name
            );
            thread::sleep(Duration::from_millis(8));
        }
        assert!(self.app.error.is_none(), "{:?}", self.app.error);
    }

    fn tap(&mut self, x: f32, y: f32) {
        self.app.pointer_down(&mut self.engine, x, y);
        self.app.pointer_up(&mut self.engine, x, y);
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
    let keys = b
        .app
        .screen
        .page
        .blocks
        .iter()
        .filter_map(|blk| match blk {
            Block::Grid(c) => Some(c.len()),
            _ => None,
        })
        .sum::<usize>();
    assert_eq!(keys, 12, "tall view must auto-fill");
    assert!(matches!(
        b.app.scene.hit(&mut b.engine, 158., 124.).unwrap().action,
        Action::Go(Route { name: "detail", .. })
    ));
    b.tap(62., 524.);
    b.settled();
    assert_eq!(b.app.screen.route.name, "search");
    assert!(b.app.wants_text());
    b.app.replace_text("现场x");
    b.app.key(&mut b.engine, Key::Backspace);
    assert_eq!(b.app.input_text(), Some("现场"));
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
    assert!(matches!(
        b.app.scene.hit(&mut b.engine, 36., 80.).unwrap().action,
        Action::Go(Route { name: "detail", .. })
    ));
    assert_eq!(b.app.scene.lanes["page"].state.offset(), [0., 0.]);
}

#[test]
fn momentum_survives_rebuild_and_menu_intercepts_background_input() {
    let mut b = Bench::new();
    b.app.set_reduced_motion(true);
    b.app.set_coarse(true);
    b.resize(390., 616., 1.);
    b.app
        .navigate(&mut b.engine, Route::root("settings"), true);
    b.settled();
    b.app.pointer_down(&mut b.engine, 280., 600.);
    b.app.pointer_move(&mut b.engine, 280., 494.);
    assert!(b.app.scene.lanes["page"].state.is_dragging());
    let y = b.app.scene.lanes["page"].state.offset()[1];
    assert!(y > 0.);
    b.app.invalidate();
    b.draw();
    b.app.pointer_move(&mut b.engine, 280., 380.);
    assert!(b.app.scene.lanes["page"].state.offset()[1] > y);
    b.app.pointer_up(&mut b.engine, 280., 380.);
    b.app.scene.scroll(&mut b.engine, "page", |s| {
        s.cancel();
        Ok(())
    });
    let pos = b.app.scene.lanes["page"].state.offset();
    b.app
        .dispatch(&mut b.engine, Action::Menu(vec![Button::new("设置", Action::Back)]));
    b.draw();
    b.app.pointer_move(&mut b.engine, 82., 100.);
    b.app.wheel(&mut b.engine, 180.);
    assert_eq!(b.app.scene.lanes["page"].state.offset(), pos);
    assert!(b.app.key(&mut b.engine, Key::Escape));
    assert!(b.app.modal.is_none());
    b.draw();
    assert_eq!(b.app.scene.lanes["page"].state.offset(), pos);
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
    b.app.receive(
        &mut b.engine,
        Event::Suggested(generation, "旧名字".into(), json!(["旧名字"])),
    );
    assert!(b.app.screen.route.params["_suggestions"].is_null());
    let generation = b.app.generation;
    b.app
        .navigate(&mut b.engine, Route::root("settings"), true);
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
    b.app
        .dispatch(&mut b.engine, Action::Run("player.seek", json!({"ms":4000})));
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
fn menu_motion_is_retained_and_dismissible_during_entry() {
    let mut b = Bench::new();
    b.resize(390., 844., 1.);
    b.settled();
    b.app
        .dispatch(&mut b.engine, Action::Menu(vec![Button::new("首页", Action::Back)]));
    b.draw();
    let nodes = b.app.scene.layers.clone();
    assert!(b.app.popup.active());
    b.draw();
    assert_eq!(b.app.scene.layers, nodes);
    b.app.key(&mut b.engine, Key::Escape);
    b.draw();
    assert!(b.app.modal.is_none() && b.app.popup.closing().is_some());
    b.settled();
    assert!(b.app.popup.closing().is_none() && !b.app.popup.active());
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
    assert_eq!(b.app.stack.len(), 1);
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
fn drawer_returns_to_same_section_after_nested_menu_and_dialog() {
    let mut b = Bench::new();
    b.app.media.current = Some(Action::Play {
        video_id: "BV1FIXTURE001".into(),
        part_id: "1000".into(),
        title: "Fixture".into(),
        cover: String::new(),
        start_ms: 0,
    });
    b.app.modal = Some(Modal::Drawer("plugins".into()));
    b.app.offsets = Some(Offsets::from([("drawer", [0., 136.])]));
    let edit = Action::Input {
        label: "场景".into(),
        initial: "".into(),
        submit: Box::new(Action::Run("ui.params", json!({"draft":"$input"}))),
    };
    b.app.dispatch(
        &mut b.engine,
        Action::Menu(vec![Button::new("重命名", edit.clone())]),
    );
    b.app.dispatch(&mut b.engine, edit.clone());
    b.app.offsets = None;
    b.app.replace_text("测试");
    b.app.submit(&mut b.engine);
    assert_eq!(b.app.screen.route.params["draft"], "测试");
    assert!(matches!(&b.app.modal, Some(Modal::Drawer(s)) if s == "plugins"));
    assert_eq!(b.app.offsets.as_ref().unwrap()["drawer"], [0., 136.]);
    assert!(!b.app.wants_text());
    b.app
        .dispatch(&mut b.engine, Action::Confirm("确认？".into(), Box::new(edit)));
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
    b.resize(390., 844., 1.);
    b.settled();
    // Give a mounted row a parameter action to exercise real LIM hit routing,
    // transforms and the scroll recognizer without installing an Android APK.
    let node = b.app.scene.hit(&mut b.engine, 36., 80.).unwrap().node;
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
    b.app.pointer_down(&mut b.engine, 36., 80.);
    b.app.pointer_move(&mut b.engine, 38., 81.);
    assert_eq!(value.get(), None);
    b.app.pointer_cancel(&mut b.engine);
    assert_eq!(value.get(), None);
    b.tap(36., 80.);
    let tapped = value.take().unwrap();
    b.app.pointer_down(&mut b.engine, 36., 80.);
    b.app.pointer_move(&mut b.engine, 96., 83.);
    assert!(value.get().unwrap() > tapped);
    b.app.pointer_up(&mut b.engine, 108., 84.);
    assert!(value.take().unwrap() > tapped);
    assert_eq!(b.app.scene.lanes["page"].state.offset()[1], 0.);
    b.app.pointer_down(&mut b.engine, 36., 80.);
    b.app.pointer_move(&mut b.engine, 37., 58.);
    b.app.pointer_move(&mut b.engine, 60., 30.);
    assert!(b.app.scene.lanes["page"].state.is_dragging());
    b.app.pointer_up(&mut b.engine, 60., 30.);
    assert!(b.app.scene.lanes["page"].state.offset()[1] > 0.);
    assert_eq!(value.get(), None);
}

#[test]
fn tablet_tab_ticks_retain_content_and_hit_the_destination() {
    let mut b = Bench::new();
    b.resize(1138., 711., 1.);
    b.app.set_coarse(true);
    b.settled();
    // Use the mounted search link, as the real Android tap does.
    let link = |b: &mut Bench, name: &str| {
        let node = b
            .app
            .scene
            .order
            .iter()
            .find(|node| {
                matches!(b.app.scene.actions.get(node), Some(Action::Go(route)) if route.name == name)
            })
            .copied()
            .expect("navigation link");
        b.app.scene.bounds(&mut b.engine, node).unwrap()
    };
    let search = link(&mut b, "search");
    b.tap(search.center_x(), search.center_y());
    assert_eq!(b.app.screen.route.name, "search");
    // Keep I/O and actual user input out of the clock-only portion.
    b.app.generation += 1;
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
        let center = b
            .engine
            .get_slot(b.app.scene.search_shift)
            .unwrap()
            .map_point(target.center());
        assert!(matches!(
            b.app
                .scene
                .hit(&mut b.engine, center.x, center.y)
                .map(|v| v.action),
            Some(Action::Run("ui.focus", _))
        ));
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
        items.push(json!({"bvid":id,"videoId":id,"authorName":"作者","durationMs":85000}));
        page.blocks.push(Block::Row {
            title: format!("第 {i} 个视频 {}", "有长有短的标题".repeat(i % 5)),
            meta: String::new(),
            image: String::new(),
            action: Action::Go(Route::new("detail", json!({"videoId":id}))),
            buttons: vec![],
        });
    }
    page.extra = json!({"items":items});
    let mounted = |app: &App| {
        app.scene
            .actions
            .values()
            .filter_map(|action| {
                if let Action::Go(r) = action
                    && r.name == "detail"
                {
                    r.params["videoId"]
                        .as_str()?
                        .strip_prefix("BV")?
                        .parse::<usize>()
                        .ok()
                } else {
                    None
                }
            })
            .collect::<std::collections::HashSet<_>>()
    };
    b.app.invalidate();
    b.draw();
    let max_y = b.app.scene.lanes["page"].state.max_offset()[1];
    assert!(max_y > 4. * 711.);
    let first = mounted(&b.app);
    assert!(first.contains(&0) && first.len() < 40);
    b.app.scene.scroll(&mut b.engine, "page", |s| {
        s.jump_to([0., max_y])?;
        Ok(())
    });
    b.app.moved();
    b.draw();
    assert!((b.app.scene.lanes["page"].state.max_offset()[1] - max_y).abs() < 0.01);
    let last = mounted(&b.app);
    assert!(last.contains(&119) && !last.contains(&0) && last.len() < 40);
    b.app.screen.edit().blocks.truncate(3);
    b.app.screen.edit().extra["items"]
        .as_array_mut()
        .unwrap()
        .truncate(3);
    b.app.invalidate();
    b.draw();
    assert_eq!(b.app.scene.lanes["page"].state.offset()[1], 0.);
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
    b.app.scene.scroll(&mut b.engine, "page", |s| {
        s.jump_to([0., 110.])?;
        Ok(())
    });
    let old = b.app.screen.page.clone();
    let position = b.app.scene.lanes["page"].state.offset();
    b.app.navigate(&mut b.engine, Route::root("search"), false);
    b.settled();
    b.app.navigate(&mut b.engine, Route::root("home"), false);
    assert!(!b.app.fetching);
    assert!(std::rc::Rc::ptr_eq(&old, &b.app.screen.page));
    b.tick();
    b.draw();
    assert_eq!(b.app.scene.lanes["page"].state.offset(), position);
    assert!(std::rc::Rc::ptr_eq(&old, &b.app.screen.page));
    b.app.screen.edit().extra["test"] = true.into();
    assert!(old.extra["test"].is_null());
    b.app.navigate(&mut b.engine, Route::root("home"), false);
    assert_eq!(b.app.scene.lanes["page"].state.offset(), [0., 0.]);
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
    for previous in &mut b.app.stack {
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
    assert!(b.app.scene.scroll(&mut b.engine, "page", |s| Ok(s.jump_to([0., 110.])?)));
    b.app.pointer_down(&mut b.engine, 70., 140.);
    b.app.pointer_move(&mut b.engine, 70., 270.);
    assert_eq!(b.app.scene.lanes["page"].state.offset()[1], 0.);
    b.app.pointer_move(&mut b.engine, 70., 430.);
    assert!(b.app.pointer.as_ref().unwrap().pull_indicator().is_none());
    b.app.pointer_up(&mut b.engine, 70., 430.);

    // Touching a moving list at offset zero is a brake, even if it stops
    // between the Down and the first vertical Move.
    b.app
        .scene
        .scroll(&mut b.engine, "page", |s| Ok(s.animate_to([0., 80.], 120., 22.)?));
    assert!(b.app.scene.lanes["page"].state.is_animating());
    b.app.pointer_down(&mut b.engine, 70., 140.);
    b.app.scene.scroll(&mut b.engine, "page", |s| {
        s.cancel();
        Ok(())
    });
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
        assert_eq!(b.app.scene.lanes["page"].state.offset()[1], 0.);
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
    b.app
        .navigate(&mut b.engine, Route::root("history"), false);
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
            b.app.stack.last_mut().unwrap().edit().blocks.clear();
        }
        assert!(b.app.back(&mut b.engine));
        assert!(matches!(
            b.app.media.transition,
            Some(media::Transition::Cover { reverse: true, .. })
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
    let original = b.app.scene.hit(&mut b.engine, 154., 110.).unwrap().action;
    b.app.navigate(
        &mut b.engine,
        Route::new("comments", json!({"oid":42})),
        false,
    );
    b.draw();
    assert!(b.app.previous.is_some() && b.app.outgoing.is_none());
    assert_eq!(
        b.app.scene.hit(&mut b.engine, 154., 110.).unwrap().action,
        Action::Back
    );
    b.settled();
    b.app.last_leave = None;
    assert!(b.app.back(&mut b.engine));
    b.draw();
    assert!(b.app.leaving_dialog.is_some() && b.app.outgoing.is_none());
    assert_eq!(
        b.app.scene.hit(&mut b.engine, 154., 110.).unwrap().action,
        original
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
    let option = |v| Button::new("选项", Action::Run("ui.params", json!({"picked":v})));
    b.app.dispatch(
        &mut b.engine,
        Action::Menu(vec![option(1), option(2), option(3)]),
    );
    b.draw();
    let focused = |a: &App| a.scene.actions[&a.scene.order[a.focus.unwrap()]].clone();
    assert!(b.app.key(&mut b.engine, Key::Down));
    assert_eq!(focused(&b.app), option(1).action);
    assert!(b.app.key(&mut b.engine, Key::Up));
    assert_eq!(focused(&b.app), option(3).action);
    b.app.key(&mut b.engine, Key::ShiftTab);
    assert_eq!(focused(&b.app), option(2).action);
    b.app.key(&mut b.engine, Key::Enter);
    assert_eq!(b.app.screen.route.params["picked"], 2);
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
        assert_eq!(
            b.app.scene.glass.liquid_count() + b.app.navigation.liquid_count(),
            if modes[i % modes.len()].starts_with("liquid") {
                2
            } else {
                0
            }
        );
        slots.push(b.engine.slot_count());
        assert!(matches!(
            b.app.scene.hit(&mut b.engine, 319., 794.).unwrap().action,
            Action::Go(Route { name: "search", .. })
        ));
    }
    assert_eq!(slots[..modes.len()], slots[modes.len()..]);
    let frames = b.app.scene.layers.clone();
    for y in [12., 36., 60., 84., 48., 0.] {
        b.app.scene.scroll(&mut b.engine, "page", |s| {
            s.jump_to([0., y])?;
            Ok(())
        });
        b.app.moved();
        b.draw();
        assert_eq!(b.app.scene.layers, frames);
        let point = crate::chrome::Dock::at(390., 844., [0.; 4], true)
            .search
            .center();
        assert!(matches!(
            b.app
                .scene
                .hit(&mut b.engine, point.x, point.y)
                .map(|v| v.action),
            Some(Action::Go(Route { name: "search", .. }))
        ));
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
    assert!(b.app.scene.lanes.contains_key("search-history"));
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
    for name in [
        "history",
        "favorites",
        "downloads",
        "later",
        "plugins",
        "settings",
    ] {
        assert!(
            b.app
                .scene
                .actions
                .values()
                .any(|a| matches!(a, Action::Go(r) if r.name == name))
        );
    }
    let id = b
        .app
        .scene
        .order
        .iter()
        .find(|node| matches!(b.app.scene.actions.get(node), Some(Action::Go(r)) if r.name == "settings"))
        .copied()
        .unwrap();
    let pt = b.app.scene.bounds(&mut b.engine, id).unwrap().center();
    b.tap(pt.x, pt.y);
    b.settled();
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
    assert!(
        b.app
            .scene
            .actions
            .values()
            .any(|a| matches!(a, Action::Menu(opts) if opts.len() == 5))
    );
    assert!(b.app.back(&mut b.engine));
    b.settled();
    assert!(b.app.screen.route.params["section"].is_null());
    assert!(b.app.back(&mut b.engine));
    assert_eq!(b.app.screen.route.name, "me");
}

#[test]
fn navigation_keeps_the_same_nodes_and_drag_through_page_rebuilds() {
    let mut b = Bench::new();
    b.app.set_coarse(true);
    b.app.set_reduced_motion(true);
    for (w, h) in [(390., 844.), (1138., 711.)] {
        b.resize(w, h, 1.);
        b.settled();
        let dock = b.app.navigation.dock(w, h, b.app.safe, true);
        let pts: [sk::Point; 4] = std::array::from_fn(|i| dock.button(i).center());
        let ids = |b: &mut Bench| {
            pts.map(|p| b.app.scene.hit(&mut b.engine, p.x, p.y).unwrap().node)
        };
        let initial = ids(&mut b);
        let before = b.app.stack.len();
        b.app.pointer_down(&mut b.engine, pts[0].x, pts[0].y);
        b.draw();
        let stats = b.engine.viewport_stats(VP).unwrap();
        b.app.pointer_move(
            &mut b.engine,
            (pts[1].x + pts[2].x) / 2.,
            (pts[1].y + pts[2].y) / 2.,
        );
        b.draw();
        assert_eq!(b.app.navigation.inspect()["position"], 1.5);
        assert_eq!(
            b.engine.viewport_stats(VP).unwrap().total_layout_passes,
            stats.total_layout_passes
        );
        assert_eq!(b.app.stack.len(), before);
        b.app.invalidate();
        b.draw();
        assert_eq!(ids(&mut b), initial);
        assert!(b.app.navigation.tracking());
        b.app.pointer_move(&mut b.engine, pts[3].x, pts[3].y);
        b.app.pointer_move(&mut b.engine, pts[1].x, pts[1].y);
        assert_eq!(b.app.screen.route.name, "home");
        b.app.pointer_up(&mut b.engine, pts[1].x, pts[1].y);
        assert_eq!(b.app.screen.route.name, "following");
        assert_eq!(b.app.stack.len(), before + 1);
        b.settled();
        assert_eq!(ids(&mut b), initial);
        for i in [2, 3, 0] {
            b.tap(pts[i].x, pts[i].y);
            b.settled();
            assert_eq!(b.app.screen.route.name, crate::chrome::TABS[i]);
            assert_eq!(ids(&mut b), initial);
            assert_eq!(b.app.navigation.inspect()["position"], i as f32);
        }
    }
}

#[test]
fn navigation_ignores_search_crossings_cancels_and_returning_to_the_origin() {
    let mut b = Bench::new();
    b.app.set_coarse(true);
    b.resize(390., 620., 1.);
    b.settled();
    b.app
        .scene
        .scroll(&mut b.engine, "page", |s| Ok(s.jump_to([0., 150.])?));
    b.app.moved();
    b.draw();
    b.settled();
    let dock = b.app.navigation.dock(b.app.w, b.app.h, b.app.safe, true);
    let home = dock.button(0).center();
    let me = dock.button(3).center();
    let old = b.app.scene.lanes["page"].state.offset();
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
        assert!(!b.app.navigation.tracking());
        assert_eq!(b.app.navigation.inspect()["position"], 0.);
        assert_eq!(b.app.scene.lanes["page"].state.offset(), old);
    }
    b.tap(me.x, me.y);
    b.settled();
    assert_eq!(b.app.screen.route.name, "me");
    assert_eq!(
        b.app.navigation.dock(b.app.w, b.app.h, b.app.safe, true),
        dock
    );
    assert!(b.app.back(&mut b.engine));
    b.settled();
    assert_eq!(
        b.app.navigation.dock(b.app.w, b.app.h, b.app.safe, true),
        dock
    );
    assert_eq!(b.app.scene.lanes["page"].state.offset(), old);
    b.app.pointer_down(&mut b.engine, home.x, home.y);
    b.app.pointer_move(&mut b.engine, me.x, me.y);
    b.resize(1024., 720., 1.);
    b.app.pointer_up(&mut b.engine, me.x, me.y);
    assert_eq!(b.app.screen.route.name, "home");
    assert!(!b.app.navigation.tracking());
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
        crate::search_ui::transform(origin, dest, t)
            .map_rect(dest)
            .0
    };
    let close = |a: Rect, b: Rect| {
        assert!((a.center_x() - b.center_x()).abs() < 0.01);
        assert!((a.center_y() - b.center_y()).abs() < 0.01);
        assert!((a.width() - b.width()).abs() < 0.01);
    };
    close(sample(&mut flight, field, 0), from);
    let mut last = from;
    for ms in [24, 48, 72, 96, 120] {
        let next = sample(&mut flight, field, ms);
        assert!(next.width() > last.width() && next.top < last.top);
        last = next;
    }
    let raised_sample = sample(&mut flight, raised, 140);
    assert!(raised_sample.top < last.top && raised_sample.top > raised.top);
    assert!(raised_sample.width() > last.width());
    assert_eq!(flight.text_alpha(), 0.);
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
    b.app
        .navigate(&mut b.engine, Route::root("messages"), true);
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
    b.app
        .receive(&mut b.engine, Event::Unread(before, Ok(initial)));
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
        let tab = |b: &mut Bench, kind: &str| {
            let node = b
                .app
                .scene
                .actions
                .iter()
                .find_map(|(node, action)| match action {
                    Action::Replace(r) if r.name == "following" && r.params["feedType"] == kind => {
                        Some(*node)
                    }
                    _ => None,
                })
                .unwrap();
            b.app.scene.bounds(&mut b.engine, node).unwrap()
        };
        b.draw();
        let loading = tab(&mut b, "draw");
        assert!(b.app.scene.lanes.contains_key("following.ups"));
        let epoch = b.app.following.epoch;
        b.settled();
        assert_eq!(tab(&mut b, "draw"), loading);
        assert!(b.app.scene.actions.values().any(|a| matches!(a, Action::Go(r) if r.name == "space" && r.params["standalone"] == true && !crate::social_ui::is_drawer(r))));
        let creator = b
            .app
            .scene
            .actions
            .values()
            .find_map(|a| match a {
                Action::Go(r) if r.name == "space" && r.params["mid"] == "10001" => Some(r.clone()),
                _ => None,
            })
            .unwrap();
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
            assert_eq!(
                tab(&mut b, if key == "draw" { "all" } else { "draw" }).top,
                loading.top
            );
            b.settled();
            assert_eq!(b.app.following.epoch, epoch);
        }
        b.app.navigate(&mut b.engine, creator, false);
        b.settled();
        assert_eq!(
            b.app
                .scene
                .actions
                .values()
                .filter(|a| matches!(a, Action::Back))
                .count(),
            1
        );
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
    b.app.screen.stale = false;
    b.app.screen.edit().blocks.push(Block::Hero(crate::model::Card {
        title: "测试视频".into(),
        meta: String::new(),
        cover: String::new(),
        badge: String::new(),
        action: Action::None,
    }));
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
        assert_eq!(b.app.screen.route.params["watchSide"], key);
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
        Event::Mutated(generation, "comments.post", Err("失败".into())),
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
    b.app
        .navigate(&mut b.engine, Route::new("detail", json!({"videoId":"BV2"})), true);
    assert!(b.app.discussion.drafts.is_empty() && b.app.discussion.draft().is_none());
}

#[test]
fn watch_editor_scrolls_both_emote_lanes_without_moving_the_page() {
    let mut b = Bench::new();
    b.app.set_reduced_motion(true);
    b.app.force_dark();
    b.resize(1440., 900., 1.);
    b.settled();
    b.app.cancel_requests();
    b.app.screen = Screen::new(Route::new("detail", json!({"videoId":"BVtest"})));
    b.app.screen.stale = false;
    b.app.screen.edit().blocks.push(Block::Hero(crate::model::Card {
        title: "长列表测试".into(),
        meta: String::new(),
        cover: String::new(),
        badge: String::new(),
        action: Action::None,
    }));
    b.app.screen.edit().extra = json!({"detail":{"bvid":"BVtest","aid":42},"comments":{"items":[],"isEnd":true},"supplemented":true});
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
            b.app.pointer_move(&mut b.engine, r.center_x(), r.center_y());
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
    b.app.screen.edit().blocks.push(Block::Hero(crate::model::Card {
        title: "测试连续分页".into(),
        meta: String::new(),
        cover: String::new(),
        badge: String::new(),
        action: Action::None,
    }));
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
    let lane = b.app.scene.lanes["page"].node;
    assert_eq!(b.app.scene.bounds(&mut b.engine, lane).unwrap().top, 0.);
    let key = b
        .app
        .scene
        .images
        .iter()
        .find_map(|i| {
            i.card
                .as_ref()
                .map(|c| crate::scene::media_key(c).to_owned())
        })
        .unwrap();
    let (before, _, _) = b.app.scene.media(&mut b.engine, &key).unwrap();
    assert!(before.top >= 48.);
    b.app.scene.scroll(&mut b.engine, "page", |s| {
        s.jump_to([0., before.top - 12.])?;
        Ok(())
    });
    b.draw();
    let viewport = b.app.page_viewport();
    assert_eq!(viewport.top, 0.);
    let (after, _, _) = b
        .app
        .scene
        .visible_media(&mut b.engine, &key, viewport)
        .unwrap();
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
    let dock = b.app.navigation.dock(b.app.w, b.app.h, b.app.safe, true);
    b.app.navigate(&mut b.engine, Route::root("search"), false);
    b.settled();
    let y = b.app.scene.search_rect.unwrap().top;
    let full = b.app.scene.lanes["page"].state.viewport_size()[1];
    b.app.keyboard.update(310., 844., false);
    b.app.invalidate();
    b.draw();
    assert_eq!(b.app.h, 844.);
    assert_eq!(
        full - b.app.scene.lanes["page"].state.viewport_size()[1],
        310.
    );
    assert!(b.app.scene.search_rect.unwrap().top < y);
    b.app
        .dispatch(&mut b.engine, Action::Run("ui.cancelSearch", Value::Null));
    b.settled();
    assert_eq!(b.app.screen.route.name, "home");
    assert_eq!(b.app.scene.lanes["page"].state.viewport_size()[1], 844.);
    assert_eq!(
        b.app.navigation.dock(b.app.w, b.app.h, b.app.safe, true),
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
    b.app.modal = Some(Modal::Confirm("确认？".into(), Action::Back));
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
    b.app.sync_ime_host(&b.engine);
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
    assert!(!b.app.editor.all, "preedit highlight must not set editor.all");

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
    b.app.sync_ime_host(&b.engine);
    assert_eq!(
        b.app.host_io.ime_session().state().and_then(|s| s.selection),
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
