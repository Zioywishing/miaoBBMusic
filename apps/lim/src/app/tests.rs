use super::*;
use skia_safe::surfaces;
use std::{thread, time::Instant};

fn settled(app: &mut App, c: &sk::Canvas) {
    let until = Instant::now() + Duration::from_secs(12);
    loop {
        if app.tick() {
            app.draw(c).unwrap();
        }
        if app.settled() && !app.tick() {
            break;
        }
        assert!(
            Instant::now() < until,
            "timeout on {}",
            app.screen.route.name
        );
        thread::sleep(Duration::from_millis(8));
    }
    assert!(app.error.is_none(), "{:?}", app.error);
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
fn tap(app: &mut App, x: f32, y: f32) {
    app.pointer_down(x, y);
    app.pointer_up(x, y);
}
#[test]
fn real_shell_pagination_search_ime_back_and_density() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = App::new(dir.path().into(), true).unwrap();
    let mut raster = surfaces::raster_n32_premul((1280, 800)).unwrap();
    let c = raster.canvas();
    app.resize(1280., 800., 1.);
    settled(&mut app, c);
    let keys = app
        .screen
        .page
        .blocks
        .iter()
        .filter_map(|b| match b {
            Block::Grid(c) => Some(c.len()),
            _ => None,
        })
        .sum::<usize>();
    assert_eq!(keys, 12, "tall view must auto-fill");
    assert!(matches!(
        app.scene.hit(80., 124.).unwrap().action,
        Action::Go(Route { name: "detail", .. })
    ));
    tap(&mut app, 620., 30.);
    settled(&mut app, c);
    assert_eq!(app.screen.route.name, "search");
    assert!(app.key(Key::Search));
    app.replace_text("现场x");
    app.key(Key::Backspace);
    assert_eq!(app.input_text(), Some("现场"));
    app.key(Key::Enter);
    settled(&mut app, c);
    assert_eq!(app.screen.route.params["query"], "现场");
    assert!(!app.wants_text());
    assert!(app.key(Key::Back));
    settled(&mut app, c);
    assert_eq!(app.screen.route.name, "home");
    app.resize(390., 844., 2.);
    app.set_coarse(true);
    let mut mobile = surfaces::raster_n32_premul((780, 1688)).unwrap();
    settled(&mut app, mobile.canvas());
    assert!(matches!(
        app.scene.hit(36., 80.).unwrap().action,
        Action::Go(Route { name: "detail", .. })
    ));
    assert_eq!(app.scene.lanes["page"].state.offset(), [0., 0.]);
}
#[test]
fn momentum_survives_rebuild_and_menu_intercepts_background_input() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = App::new(dir.path().into(), true).unwrap();
    app.set_reduced_motion(true);
    app.set_coarse(true);
    app.resize(390., 844., 1.);
    let mut surface = surfaces::raster_n32_premul((390, 844)).unwrap();
    let c = surface.canvas();
    app.navigate(Route::root("settings"), true);
    settled(&mut app, c);
    app.pointer_down(280., 600.);
    app.pointer_move(280., 494.);
    assert!(app.scene.lanes["page"].state.is_dragging());
    let y = app.scene.lanes["page"].state.offset()[1];
    assert!(y > 0.);
    app.invalidate();
    app.draw(c).unwrap();
    app.pointer_move(280., 380.);
    assert!(app.scene.lanes["page"].state.offset()[1] > y);
    app.pointer_up(280., 380.);
    app.scene.scroll("page", |s| {
        s.cancel();
        Ok(())
    });
    let pos = app.scene.lanes["page"].state.offset();
    app.dispatch(Action::Menu(vec![Button::new("设置", Action::Back)]));
    app.draw(c).unwrap();
    app.pointer_move(82., 100.);
    app.wheel(180.);
    assert_eq!(app.scene.lanes["page"].state.offset(), pos);
    assert!(app.key(Key::Escape));
    assert!(app.modal.is_none());
    app.draw(c).unwrap();
    assert_eq!(app.scene.lanes["page"].state.offset(), pos);
}
#[test]
fn search_stale_results_and_non_ascii_selection() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = App::new(dir.path().into(), true).unwrap();
    app.navigate(Route::root("search"), true);
    app.focus_search();
    app.replace_text("🐈中文");
    app.key(Key::Left);
    app.key(Key::Backspace);
    assert_eq!(app.input_text(), Some("🐈文"));
    app.replace_text("新名字");
    app.receive(Event::Suggested(
        app.generation,
        "旧名字".into(),
        json!(["旧名字"]),
    ));
    assert!(app.screen.route.params["_suggestions"].is_null());
    let generation = app.generation;
    app.navigate(Route::root("settings"), true);
    app.receive(Event::Loaded(
        generation,
        Ok(Page {
            title: "late".into(),
            ..Default::default()
        }),
        false,
    ));
    assert_ne!(app.screen.page.title, "late");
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
    let mut app = App::new(dir.path().into(), true).unwrap();
    app.set_reduced_motion(true);
    app.resize(1280., 800., 1.);
    let mut surface = surfaces::raster_n32_premul((1280, 800)).unwrap();
    let c = surface.canvas();
    settled(&mut app, c);
    tap(&mut app, 120., 146.);
    settled(&mut app, c);
    let until = Instant::now() + Duration::from_secs(8);
    while !app.player.status.video_ready || app.media.serial.is_none() {
        if app.tick() {
            app.draw(c).unwrap()
        }
        assert!(Instant::now() < until, "{:?}", app.player.status);
        thread::sleep(Duration::from_millis(8));
    }
    assert!(app.in_stage());
    assert_rect(&app, [32., 113., 816., 432.]);
    let original = app.media.current.clone();
    app.key(Key::Space);
    app.set_fullscreen(true);
    app.draw(c).unwrap();
    assert_rect(&app, [0., 0., 1280., 800.]);
    app.dispatch(Action::Run("player.more", json!("quality")));
    app.draw(c).unwrap();
    assert_rect(&app, [0., 0., 920., 800.]);
    assert!(app.key(Key::Back));
    app.draw(c).unwrap();
    assert!(app.fullscreen());
    assert!(app.key(Key::Back));
    app.draw(c).unwrap();
    assert!(!app.fullscreen());
    assert_rect(&app, [32., 113., 816., 432.]);
    app.set_pip(true);
    app.draw(c).unwrap();
    assert!(app.pip());
    app.key(Key::Escape);
    assert!(!app.pip());
    assert_eq!(original, app.media.current);
    app.dispatch(Action::Run("player.seek", json!({"ms":4000})));
    assert!(app.player.status.position_ms >= 3900);
    app.dispatch(run("player.screenshot"));
    assert!(
        dir.path()
            .join("screenshots")
            .read_dir()
            .unwrap()
            .next()
            .is_some()
    );
    app.back();
    app.draw(c).unwrap();
    assert!(app.video_rect().is_none());
    assert_eq!(original, app.media.current);
    app.dispatch(run("player.close"));
    assert!(!app.media.playing());
}

#[test]
fn cover_only_frames_reuse_the_same_page_and_plan() {
    let dir = tempfile::tempdir().unwrap();
    let pixels = vec![192u8; 320 * 180 * 4];
    let src = lim_image::image_from_rgba8888(320, 180, true, &pixels).unwrap();
    let jpeg = src.encode(None, sk::EncodedImageFormat::JPEG, 90).unwrap();
    std::fs::write(dir.path().join("fixture-cover.jpg"), jpeg.as_bytes()).unwrap();
    let mut app = App::new(dir.path().into(), true).unwrap();
    app.resize(390., 844., 1.);
    app.set_coarse(true);
    let mut raster = surfaces::raster_n32_premul((390, 844)).unwrap();
    let c = raster.canvas();
    settled(&mut app, c);
    tap(&mut app, 64., 80.);
    app.draw(c).unwrap();
    let nodes = app.scene.layers.clone();
    let before = app.scene.engine.viewport_stats(VP).unwrap();
    let mut last_width = 0.;
    for ms in [35, 85, 130, 180, 220, 260] {
        let clock = Instant::now() - Duration::from_millis(ms);
        let Some(media::Transition::Cover { start, .. }) = &mut app.media.transition else {
            panic!("missing cover")
        };
        *start = clock;
        app.animation.as_mut().unwrap().start = clock;
        // A queue or subtitle update should not tear down an in-flight cover.
        app.invalidate();
        app.draw(c).unwrap();
        let motion = &app.animation.as_ref().unwrap().motion;
        assert_eq!(motion.kind, "cover-in");
        let width = motion.rect.unwrap()[2];
        assert!(width > last_width);
        last_width = width;
        assert_eq!(nodes, app.scene.layers);
    }
    let after = app.scene.engine.viewport_stats(VP).unwrap();
    assert_eq!(after.total_layout_passes, before.total_layout_passes);
    assert_eq!(after.total_plan_compiles, before.total_plan_compiles);
    app.set_reduced_motion(true);
    app.tick();
    app.draw(c).unwrap();
    assert!(app.media.transition.is_none() && app.animation.is_none());
}

#[test]
fn menu_motion_is_retained_and_dismissible_during_entry() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = App::new(dir.path().into(), true).unwrap();
    app.resize(390., 844., 1.);
    let mut raster = surfaces::raster_n32_premul((390, 844)).unwrap();
    let c = raster.canvas();
    settled(&mut app, c);
    app.dispatch(Action::Menu(vec![Button::new("首页", Action::Back)]));
    app.draw(c).unwrap();
    let nodes = app.scene.layers.clone();
    assert!(app.popup.active());
    app.draw(c).unwrap();
    assert_eq!(app.scene.layers, nodes);
    app.key(Key::Escape);
    app.draw(c).unwrap();
    assert!(app.modal.is_none() && app.popup.closing().is_some());
    settled(&mut app, c);
    assert!(app.popup.closing().is_none() && !app.popup.active());
    assert_eq!(app.screen.route.name, "home");
}

#[test]
fn tile_feedback_is_actionable_once_and_expires() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = App::new(dir.path().into(), true).unwrap();
    app.set_reduced_motion(true);
    app.resize(390., 844., 1.);
    let mut raster = surfaces::raster_n32_premul((390, 844)).unwrap();
    let c = raster.canvas();
    settled(&mut app, c);
    let hint = run("ui.loginHint");
    app.dispatch(hint.clone());
    app.draw(c).unwrap();
    assert_eq!(app.screen.route.name, "home");
    let rect = app
        .scene
        .actions
        .iter()
        .find_map(|(id, a)| (*a == run("ui.notice")).then_some(*id))
        .and_then(|id| app.scene.bounds(id))
        .unwrap();
    app.notice.as_mut().unwrap().expires = Instant::now();
    app.dispatch(run("ui.notice"));
    assert!(app.notice.is_none());
    assert_eq!(app.screen.route.name, "home");
    app.dispatch(hint);
    app.draw(c).unwrap();
    tap(&mut app, rect.center_x(), rect.center_y());
    assert_eq!(app.screen.route.name, "login");
    assert!(app.notice.is_none());
    app.dispatch(run("ui.notice"));
    assert_eq!(app.stack.len(), 1);
}

#[test]
fn fixture_author_block_can_be_undone() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = App::new(dir.path().into(), true).unwrap();
    app.set_reduced_motion(true);
    app.resize(390., 844., 1.);
    let mut raster = surfaces::raster_n32_premul((390, 844)).unwrap();
    let c = raster.canvas();
    settled(&mut app, c);
    let wait = |app: &mut App| {
        let until = Instant::now() + Duration::from_secs(4);
        while app.mutation.is_some() {
            if app.tick() {
                app.draw(c).unwrap()
            }
            assert!(Instant::now() < until);
            thread::sleep(Duration::from_millis(3));
        }
        settled(app, c);
    };
    app.dispatch(Action::Run(
        "blocklist.addUp",
        json!({"mid":10001,"name":"现场"}),
    ));
    wait(&mut app);
    assert_eq!(app.notice.as_ref().unwrap().label, "撤回");
    let host = app.host.clone();
    let list = |app: &App| {
        app.runtime
            .block_on(call(&host, "blocklist.get", json!({})))
            .unwrap()
            .to_string()
    };
    assert!(list(&app).contains("10001"));
    app.dispatch(run("ui.notice"));
    wait(&mut app);
    assert!(!list(&app).contains("10001"));
    assert!(app.notice.is_none());
}

#[test]
fn drawer_returns_to_same_section_after_nested_menu_and_dialog() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = App::new(dir.path().into(), true).unwrap();
    app.media.current = Some(Action::Play {
        video_id: "BV1FIXTURE001".into(),
        part_id: "1000".into(),
        title: "Fixture".into(),
        cover: String::new(),
        start_ms: 0,
    });
    app.modal = Some(Modal::Drawer("plugins".into()));
    app.offsets = Some(Offsets::from([("drawer", [0., 136.])]));
    let edit = Action::Input {
        label: "场景".into(),
        initial: "".into(),
        submit: Box::new(Action::Run("ui.params", json!({"draft":"$input"}))),
    };
    app.dispatch(Action::Menu(vec![Button::new("重命名", edit.clone())]));
    app.dispatch(edit.clone());
    app.offsets = None;
    app.replace_text("测试");
    app.submit();
    assert_eq!(app.screen.route.params["draft"], "测试");
    assert!(matches!(&app.modal,Some(Modal::Drawer(s)) if s=="plugins"));
    assert_eq!(app.offsets.as_ref().unwrap()["drawer"], [0., 136.]);
    assert!(!app.wants_text());
    app.dispatch(Action::Confirm("确认？".into(), Box::new(edit)));
    assert!(app.key(Key::Back));
    assert!(matches!(&app.modal,Some(Modal::Drawer(s)) if s=="plugins"));
    assert!(app.key(Key::Back));
    assert!(app.modal.is_none());
}

#[test]
fn touch_slider_resolves_the_axis_before_mutating() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = App::new(dir.path().into(), true).unwrap();
    app.set_reduced_motion(true);
    app.set_coarse(true);
    app.resize(390., 844., 1.);
    let mut surface = surfaces::raster_n32_premul((390, 844)).unwrap();
    settled(&mut app, surface.canvas());
    // Give a mounted row a parameter action to exercise real LIM hit routing,
    // transforms and the scroll recognizer without installing an Android APK.
    let node = app.scene.hit(36., 80.).unwrap().node;
    let value = std::rc::Rc::new(std::cell::Cell::new(None));
    let observer = value.clone();
    app.scene.sliders.insert(
        node,
        std::rc::Rc::new(move |v| {
            observer.set(Some(v));
            Action::None
        }),
    );
    app.scene.actions.insert(node, Action::None);
    app.pointer_down(36., 80.);
    app.pointer_move(38., 81.);
    assert_eq!(value.get(), None);
    app.pointer_cancel();
    assert_eq!(value.get(), None);
    tap(&mut app, 36., 80.);
    let tapped = value.take().unwrap();
    app.pointer_down(36., 80.);
    app.pointer_move(96., 83.);
    assert!(value.get().unwrap() > tapped);
    app.pointer_up(108., 84.);
    assert!(value.take().unwrap() > tapped);
    assert_eq!(app.scene.lanes["page"].state.offset()[1], 0.);
    app.pointer_down(36., 80.);
    app.pointer_move(37., 58.);
    app.pointer_move(60., 30.);
    assert!(app.scene.lanes["page"].state.is_dragging());
    app.pointer_up(60., 30.);
    assert!(app.scene.lanes["page"].state.offset()[1] > 0.);
    assert_eq!(value.get(), None);
}

#[test]
fn tablet_tab_ticks_retain_content_and_hit_the_destination() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = App::new(dir.path().into(), true).unwrap();
    app.resize(1138., 711., 1.);
    app.set_coarse(true);
    let mut raster = surfaces::raster_n32_premul((1138, 711)).unwrap();
    let c = raster.canvas();
    settled(&mut app, c);
    // Use the mounted search link, as the real Android tap does.
    let link = |app: &mut App, name: &str| {
        let node = app.scene.order.iter().find(|node| {
            matches!(app.scene.actions.get(node), Some(Action::Go(route)) if route.name == name)
        }).copied().expect("navigation link");
        app.scene.bounds(node).unwrap()
    };
    let search = link(&mut app, "search");
    tap(&mut app, search.center_x(), search.center_y());
    assert_eq!(app.screen.route.name, "search");
    // Keep I/O and actual user input out of the clock-only portion.
    app.generation += 1;
    app.draw(c).unwrap();
    let nodes = app.scene.layers.clone();
    let before = app.scene.engine.viewport_stats(VP).unwrap();
    for ms in [12, 40, 90, 128] {
        let t = Instant::now() - Duration::from_millis(ms);
        app.animation.as_mut().unwrap().start = t;
        app.previous.as_mut().unwrap().1 = t;
        assert!(app.tick());
        assert!(!app.rebuild);
        app.draw(c).unwrap();
        assert_eq!(app.scene.layers, nodes);
        let history = link(&mut app, "history");
        assert!(matches!(
            app.scene
                .hit(history.center_x(), history.center_y())
                .unwrap()
                .action,
            Action::Go(Route {
                name: "history",
                ..
            })
        ));
    }
    let after = app.scene.engine.viewport_stats(VP).unwrap();
    assert_eq!(before.total_plan_compiles, after.total_plan_compiles);
    assert_eq!(before.total_layout_passes, after.total_layout_passes);
    let history = link(&mut app, "history");
    tap(&mut app, history.center_x(), history.center_y());
    assert_eq!(app.screen.route.name, "history");
    settled(&mut app, c);
}

#[test]
fn library_window_preserves_extent_and_reanchors_after_list_shrinks() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = App::new(dir.path().into(), true).unwrap();
    app.set_reduced_motion(true);
    app.set_coarse(true);
    app.resize(1138., 711., 1.);
    let mut surface = surfaces::raster_n32_premul((1138, 711)).unwrap();
    let c = surface.canvas();
    settled(&mut app, c);
    app.screen = Screen::new(Route::root("later"));
    app.screen.stale = false;
    let page = app.screen.edit();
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
    app.invalidate();
    app.draw(c).unwrap();
    let max_y = app.scene.lanes["page"].state.max_offset()[1];
    assert!(max_y > 4. * 711.);
    let first = mounted(&app);
    assert!(first.contains(&0) && first.len() < 40);
    app.scene.scroll("page", |s| {
        s.jump_to([0., max_y])?;
        Ok(())
    });
    app.moved();
    app.draw(c).unwrap();
    assert!((app.scene.lanes["page"].state.max_offset()[1] - max_y).abs() < 0.01);
    let last = mounted(&app);
    assert!(last.contains(&119) && !last.contains(&0) && last.len() < 40);
    app.screen.edit().blocks.truncate(3);
    app.screen.edit().extra["items"]
        .as_array_mut()
        .unwrap()
        .truncate(3);
    app.invalidate();
    app.draw(c).unwrap();
    assert_eq!(app.scene.lanes["page"].state.offset()[1], 0.);
    assert_eq!(mounted(&app), [0, 1, 2].into_iter().collect());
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
fn home_tab_restores_shared_feed_and_keeps_explicit_refresh() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = App::new(dir.path().into(), true).unwrap();
    app.set_reduced_motion(true);
    app.resize(390., 844., 1.);
    let mut surface = surfaces::raster_n32_premul((390, 844)).unwrap();
    let c = surface.canvas();
    settled(&mut app, c);
    app.scene.scroll("page", |s| {
        s.jump_to([0., 110.])?;
        Ok(())
    });
    let old = app.screen.page.clone();
    let position = app.scene.lanes["page"].state.offset();
    app.navigate(Route::root("search"), false);
    settled(&mut app, c);
    app.navigate(Route::root("home"), false);
    assert!(!app.fetching);
    assert!(std::rc::Rc::ptr_eq(&old, &app.screen.page));
    app.tick();
    app.draw(c).unwrap();
    assert_eq!(app.scene.lanes["page"].state.offset(), position);
    assert!(std::rc::Rc::ptr_eq(&old, &app.screen.page));
    app.screen.edit().extra["test"] = true.into();
    assert!(old.extra["test"].is_null());
    app.navigate(Route::root("home"), false);
    assert_eq!(app.scene.lanes["page"].state.offset(), [0., 0.]);
    app.navigate(Route::root("home"), false);
    assert!(app.fetching);
    settled(&mut app, c);
    app.navigate(Route::root("settings"), false);
    settled(&mut app, c);
    for previous in &mut app.stack {
        previous.stale = true;
    }
    app.navigate(Route::root("home"), false);
    assert!(app.fetching);
}

#[test]
fn navigation_interrupts_rapid_switches_and_never_animates_a_filter_pop() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = App::new(dir.path().into(), true).unwrap();
    let mut raster = surfaces::raster_n32_premul((1138, 711)).unwrap();
    app.resize(1138., 711., 1.);
    let c = raster.canvas();
    settled(&mut app, c);
    app.navigate(Route::root("search"), false);
    assert!(app.previous.is_some());
    app.draw(c).unwrap();
    assert_eq!(app.animation.as_ref().unwrap().motion.kind, "page");
    app.navigate(Route::root("history"), false);
    app.draw(c).unwrap();
    assert!(app.previous.is_none() && app.animation.is_none() && app.outgoing.is_none());
    assert!(!app.scene.script.animating() || app.loading);
    app.last_leave = None;
    app.navigate(Route::new("history", json!({"tab":"cloud"})), false);
    assert!(app.previous.is_none() && app.animation.is_none());
    assert!(app.back());
    assert!(app.previous.is_none() && app.outgoing.is_none());
    app.draw(c).unwrap();
    assert!(app.back());
    app.draw(c).unwrap();
    let motion = &app.animation.as_ref().unwrap().motion;
    assert!(
        !motion.back,
        "sibling pages use their order, not stack direction"
    );
    assert!(motion.incoming_dx < 0.);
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
        let mut app = App::new(dir.path().into(), true).unwrap();
        app.resize(390., 844., 1.);
        app.set_coarse(true);
        let mut raster = surfaces::raster_n32_premul((390, 844)).unwrap();
        let c = raster.canvas();
        settled(&mut app, c);
        tap(&mut app, 64., 80.);
        app.draw(c).unwrap();
        assert_eq!(app.animation.as_ref().unwrap().motion.kind, "cover-in");
        // Don't deliver autoplay or network events. Finish just the entry.
        app.media.transition = None;
        app.previous = None;
        app.last_leave = None;
        app.outgoing = None;
        app.animation = None;
        app.invalidate();
        app.draw(c).unwrap();
        assert!(!app.in_stage());
        if stale_target {
            app.stack.last_mut().unwrap().edit().blocks.clear();
        }
        assert!(app.back());
        assert!(matches!(
            app.media.transition,
            Some(media::Transition::Cover { reverse: true, .. })
        ));
        app.draw(c).unwrap();
        let motion = &app.animation.as_ref().unwrap().motion;
        if stale_target {
            assert_eq!(motion.kind, "page");
            assert!(app.media.transition.is_none());
        } else {
            assert_eq!(motion.kind, "cover-out");
            assert!(motion.back);
        }
    }
}

#[test]
fn comment_sheet_keeps_underlay_and_disables_input_when_leaving() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = App::new(dir.path().into(), true).unwrap();
    app.resize(1138., 711., 1.);
    let mut raster = surfaces::raster_n32_premul((1138, 711)).unwrap();
    let c = raster.canvas();
    settled(&mut app, c);
    let original = app.scene.hit(68., 110.).unwrap().action;
    app.navigate(Route::new("comments", json!({"oid":42})), false);
    app.draw(c).unwrap();
    assert!(app.previous.is_some() && app.outgoing.is_none());
    assert_eq!(app.scene.hit(68., 110.).unwrap().action, Action::Back);
    settled(&mut app, c);
    app.last_leave = None;
    assert!(app.back());
    app.draw(c).unwrap();
    assert!(app.leaving_dialog.is_some() && app.outgoing.is_none());
    assert_eq!(app.scene.hit(68., 110.).unwrap().action, original);
    settled(&mut app, c);
    assert!(app.leaving_dialog.is_none());
}
