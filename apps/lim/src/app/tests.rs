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
        app.scene.hit(158., 124.).unwrap().action,
        Action::Go(Route { name: "detail", .. })
    ));
    tap(&mut app, 62., 524.);
    settled(&mut app, c);
    assert_eq!(app.screen.route.name, "search");
    assert!(app.wants_text());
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
    app.resize(390., 616., 1.);
    let mut surface = surfaces::raster_n32_premul((390, 616)).unwrap();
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
    tap(&mut app, 176., 104.);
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
    assert_rect(&app, [0., 0., 864., 800.]);
    let original = app.media.current.clone();
    app.key(Key::Space);
    app.set_fullscreen(true);
    app.draw(c).unwrap();
    assert_rect(&app, [0., 0., 1280., 800.]);
    app.dispatch(Action::Run("player.more", json!("quality")));
    app.draw(c).unwrap();
    assert_rect(&app, [0., 0., 1280., 800.]);
    assert!(app.key(Key::Back));
    app.draw(c).unwrap();
    assert!(app.fullscreen());
    assert!(app.key(Key::Back));
    app.draw(c).unwrap();
    assert!(!app.fullscreen());
    assert_rect(&app, [0., 0., 864., 800.]);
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
        assert!(app.wants_text());
        let target = app.scene.search_rect.unwrap();
        let center = app
            .scene
            .engine
            .get_slot(app.scene.search_shift)
            .unwrap()
            .map_point(target.center());
        assert!(matches!(
            app.scene.hit(center.x, center.y).map(|v| v.action),
            Some(Action::Run("ui.focus", _))
        ));
    }
    let after = app.scene.engine.viewport_stats(VP).unwrap();
    assert_eq!(before.total_plan_compiles, after.total_plan_compiles);
    assert_eq!(before.total_layout_passes, after.total_layout_passes);
    let r = app.scene.search_rect.unwrap();
    tap(&mut app, r.right + 38., r.center_y());
    assert_eq!(app.screen.route.name, "home");
    assert!(!app.wants_text());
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
fn home_tab_restores_shared_feed_and_only_scrolls_to_top() {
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
    assert!(!app.fetching);
    assert_eq!(app.screen.page.extra["test"], true);
    app.dispatch(Action::Refresh);
    assert!(app.fetching);
    let request = app.generation;
    app.navigate(Route::root("home"), false);
    assert_eq!(app.generation, request, "re-tap must not restart a refresh");
    assert_eq!(app.screen.route.params["freshIdx"], 2);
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
fn home_pull_requires_a_new_contact_at_rest_at_the_top() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = App::new(dir.path().into(), true).unwrap();
    app.set_coarse(true);
    app.resize(390., 616., 1.);
    let mut raster = surfaces::raster_n32_premul((390, 616)).unwrap();
    settled(&mut app, raster.canvas());
    let generation = app.generation;

    // Returning to the top mid-drag never turns the same drag into a pull.
    assert!(app.scene.scroll("page", |s| Ok(s.jump_to([0., 110.])?)));
    app.pointer_down(70., 140.);
    app.pointer_move(70., 270.);
    assert_eq!(app.scene.lanes["page"].state.offset()[1], 0.);
    app.pointer_move(70., 430.);
    assert!(app.pointer.as_ref().unwrap().pull_indicator().is_none());
    app.pointer_up(70., 430.);

    // Touching a moving list at offset zero is a brake, even if it stops
    // between the Down and the first vertical Move.
    app.scene
        .scroll("page", |s| Ok(s.animate_to([0., 80.], 120., 22.)?));
    assert!(app.scene.lanes["page"].state.is_animating());
    app.pointer_down(70., 140.);
    app.scene.scroll("page", |s| {
        s.cancel();
        Ok(())
    });
    app.pointer_move(70., 310.);
    app.pointer_up(70., 310.);

    // Scrolling away from the top disqualifies a later reversal as well.
    app.pointer_down(70., 140.);
    app.pointer_move(70., 90.);
    app.pointer_move(70., 200.);
    app.pointer_move(70., 340.);
    app.pointer_up(70., 340.);
    assert_eq!(app.generation, generation);
    assert!(!app.fetching);
}

#[test]
fn home_pull_uses_the_lit_indicator_and_allows_retraction_until_release() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = App::new(dir.path().into(), true).unwrap();
    app.set_coarse(true);
    app.resize(1138., 711., 1.);
    let mut raster = surfaces::raster_n32_premul((1138, 711)).unwrap();
    settled(&mut app, raster.canvas());
    let indicator = |app: &App| {
        app.pointer
            .as_ref()
            .and_then(Pointer::pull_indicator)
            .map(|v| v.1)
    };
    app.pointer_down(300., 150.);
    for (dy, expected) in [
        (12., None),
        (119., Some(false)),
        (120., Some(true)),
        (91., Some(true)),
        (90., Some(false)),
        (110., Some(false)),
    ] {
        app.pointer_move(300., 150. + dy);
        assert_eq!(indicator(&app), expected, "pull {dy}");
        assert_eq!(app.scene.lanes["page"].state.offset()[1], 0.);
        assert!(!app.fetching);
    }
    app.pointer_up(300., 260.);
    assert!(!app.fetching);
    app.pointer_down(300., 150.);
    app.pointer_move(300., 305.);
    app.pointer_up(300., 235.); // Last motion only arrives with Up.
    assert!(!app.fetching);
    app.pointer_down(300., 150.);
    app.pointer_move(300., 305.);
    app.pointer_cancel();
    assert_eq!(indicator(&app), None);
    assert!(!app.fetching);

    app.pointer_down(300., 150.);
    app.pointer_move(300., 280.);
    app.pointer_move(300., 250.);
    assert_eq!(indicator(&app), Some(true));
    assert!(!app.fetching);
    app.pointer_up(300., 250.);
    assert!(app.fetching);
    assert_eq!(app.screen.route.params["freshIdx"], 2);
    assert_eq!(indicator(&app), None);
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
    assert!(app.search_flight.is_some());
    assert_eq!(app.animation.as_ref().unwrap().motion.kind, "none");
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
    let original = app.scene.hit(154., 110.).unwrap().action;
    app.navigate(Route::new("comments", json!({"oid":42})), false);
    app.draw(c).unwrap();
    assert!(app.previous.is_some() && app.outgoing.is_none());
    assert_eq!(app.scene.hit(154., 110.).unwrap().action, Action::Back);
    settled(&mut app, c);
    app.last_leave = None;
    assert!(app.back());
    app.draw(c).unwrap();
    assert!(app.leaving_dialog.is_some() && app.outgoing.is_none());
    assert_eq!(app.scene.hit(154., 110.).unwrap().action, original);
    settled(&mut app, c);
    assert!(app.leaving_dialog.is_none());
}

#[test]
fn menu_dpad_navigation_skips_the_scrim_and_wraps() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = App::new(dir.path().into(), true).unwrap();
    app.resize(390., 844., 1.);
    app.set_reduced_motion(true);
    let mut raster = surfaces::raster_n32_premul((390, 844)).unwrap();
    let c = raster.canvas();
    settled(&mut app, c);
    let option = |v| Button::new("选项", Action::Run("ui.params", json!({"picked":v})));
    app.dispatch(Action::Menu(vec![option(1), option(2), option(3)]));
    app.draw(c).unwrap();
    let focused = |a: &App| a.scene.actions[&a.scene.order[a.focus.unwrap()]].clone();
    assert!(app.key(Key::Down));
    assert_eq!(focused(&app), option(1).action);
    assert!(app.key(Key::Up));
    assert_eq!(focused(&app), option(3).action);
    app.key(Key::ShiftTab);
    assert_eq!(focused(&app), option(2).action);
    app.key(Key::Enter);
    assert_eq!(app.screen.route.params["picked"], 2);
}

#[test]
fn returning_to_a_waiting_qr_can_complete_on_first_load() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = App::new(dir.path().into(), true).unwrap();
    app.set_reduced_motion(true);
    app.navigate(Route::root("login"), true);
    let id = app.generation;
    let mut page = Page::default();
    page.extra = json!({"auth":{"status":"authenticated","user":{"id":42}}});
    app.receive(Event::Loaded(id, Ok(page.clone()), false));
    assert_eq!(
        app.screen.route.name, "login",
        "an already signed-in visit stays put"
    );
    app.screen.page = Page::default().into();
    page.extra["qrCompleted"] = true.into();
    app.receive(Event::Loaded(id, Ok(page), false));
    assert_eq!(app.screen.route.name, "search");
    assert_eq!(app.auth["user"]["id"], 42);
}

#[test]
fn glass_mounts_remain_bounded_and_search_returns_to_the_same_feed() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = App::new(dir.path().into(), true).unwrap();
    let mut surface = surfaces::raster_n32_premul((390, 844)).unwrap();
    app.resize(390., 844., 1.);
    app.set_coarse(true);
    app.set_reduced_motion(true);
    let c = surface.canvas();
    settled(&mut app, c);
    let page = app.screen.page.clone();
    let modes = ["liquid", "liquidPerformance", "blur", "tint"];
    let mut slots = Vec::new();
    for i in 0..modes.len() * 2 {
        app.settings["glassMode"] = json!(modes[i % modes.len()]);
        app.invalidate();
        app.draw(c).unwrap();
        assert_eq!(
            app.scene.glass.liquid_count() + app.navigation.liquid_count(),
            if modes[i % modes.len()].starts_with("liquid") {
                2
            } else {
                0
            }
        );
        slots.push(app.scene.engine.slot_count());
        assert!(matches!(
            app.scene.hit(319., 794.).unwrap().action,
            Action::Go(Route { name: "search", .. })
        ));
    }
    assert_eq!(slots[..modes.len()], slots[modes.len()..]);
    let frames = app.scene.layers.clone();
    for y in [12., 36., 60., 84., 48., 0.] {
        app.scene.scroll("page", |s| {
            s.jump_to([0., y])?;
            Ok(())
        });
        app.moved();
        app.draw(c).unwrap();
        assert_eq!(app.scene.layers, frames);
        let point = crate::chrome::Dock::at(390., 844., [0.; 4], true)
            .search
            .center();
        assert!(matches!(
            app.scene.hit(point.x, point.y).map(|v| v.action),
            Some(Action::Go(Route { name: "search", .. }))
        ));
    }
    tap(&mut app, 319., 794.);
    settled(&mut app, c);
    assert!(app.search_background.is_some());
    assert!(app.wants_text());
    app.replace_text("现场");
    app.key(Key::Enter);
    settled(&mut app, c);
    assert!(app.search_background.is_none());
    assert_eq!(app.screen.route.params["query"], "现场");
    assert!(app.scene.search_rect.unwrap().top < 32.);
    assert!(app.back());
    settled(&mut app, c);
    assert!(std::rc::Rc::ptr_eq(&page, &app.screen.page));
    tap(&mut app, 319., 794.);
    settled(&mut app, c);
    assert_eq!(app.screen.page.extra["history"][0], "现场");
    assert!(app.scene.lanes.contains_key("search-history"));
    let r = app.scene.search_rect.unwrap();
    tap(&mut app, r.right + 36., r.center_y());
    assert!(!app.wants_text() && app.screen.route.name == "home");
}

#[test]
fn me_opens_a_settings_section_and_returns_without_top_level_navigation() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = App::new(dir.path().into(), true).unwrap();
    app.resize(390., 844., 1.);
    app.set_reduced_motion(true);
    let mut surface = surfaces::raster_n32_premul((390, 844)).unwrap();
    let c = surface.canvas();
    settled(&mut app, c);
    tap(&mut app, 243., 794.);
    settled(&mut app, c);
    assert_eq!(app.screen.route.name, "me");
    for name in [
        "history",
        "favorites",
        "downloads",
        "later",
        "plugins",
        "settings",
    ] {
        assert!(
            app.scene
                .actions
                .values()
                .any(|a| matches!(a,Action::Go(r) if r.name==name))
        );
    }
    let id = app
        .scene
        .order
        .iter()
        .find(
            |node| matches!(app.scene.actions.get(node),Some(Action::Go(r)) if r.name=="settings"),
        )
        .copied()
        .unwrap();
    let pt = app.scene.bounds(id).unwrap().center();
    tap(&mut app, pt.x, pt.y);
    settled(&mut app, c);
    assert!(
        !app.scene
            .actions
            .values()
            .any(|a| matches!(a,Action::Go(r) if r.name=="home"))
    );
    tap(&mut app, 100., 208.);
    settled(&mut app, c);
    assert_eq!(app.screen.route.params["section"], "appearance");
    assert!(
        app.scene
            .actions
            .values()
            .any(|a| matches!(a,Action::Menu(opts) if opts.len()==5))
    );
    assert!(app.back());
    settled(&mut app, c);
    assert!(app.screen.route.params["section"].is_null());
    assert!(app.back());
    assert_eq!(app.screen.route.name, "me");
}

#[test]
fn navigation_keeps_the_same_nodes_and_drag_through_page_rebuilds() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = App::new(dir.path().into(), true).unwrap();
    app.set_coarse(true);
    app.set_reduced_motion(true);
    for (w, h) in [(390., 844.), (1138., 711.)] {
        app.resize(w, h, 1.);
        let mut raster = surfaces::raster_n32_premul((w as i32, h as i32)).unwrap();
        let c = raster.canvas();
        settled(&mut app, c);
        let dock = app.navigation.dock(w, h, app.safe, true);
        let pts: [sk::Point; 4] = std::array::from_fn(|i| dock.button(i).center());
        let ids = |app: &mut App| pts.map(|p| app.scene.hit(p.x, p.y).unwrap().node);
        let initial = ids(&mut app);
        let before = app.stack.len();
        app.pointer_down(pts[0].x, pts[0].y);
        app.draw(c).unwrap();
        let stats = app.scene.engine.viewport_stats(VP).unwrap();
        app.pointer_move((pts[1].x + pts[2].x) / 2., (pts[1].y + pts[2].y) / 2.);
        app.draw(c).unwrap();
        assert_eq!(app.navigation.inspect()["position"], 1.5);
        assert_eq!(
            app.scene
                .engine
                .viewport_stats(VP)
                .unwrap()
                .total_layout_passes,
            stats.total_layout_passes
        );
        assert_eq!(app.stack.len(), before);
        app.invalidate();
        app.draw(c).unwrap();
        assert_eq!(ids(&mut app), initial);
        assert!(app.navigation.tracking());
        app.pointer_move(pts[3].x, pts[3].y);
        app.pointer_move(pts[1].x, pts[1].y);
        assert_eq!(app.screen.route.name, "home");
        app.pointer_up(pts[1].x, pts[1].y);
        assert_eq!(app.screen.route.name, "following");
        assert_eq!(app.stack.len(), before + 1);
        settled(&mut app, c);
        assert_eq!(ids(&mut app), initial);
        for i in [2, 3, 0] {
            tap(&mut app, pts[i].x, pts[i].y);
            settled(&mut app, c);
            assert_eq!(app.screen.route.name, crate::chrome::TABS[i]);
            assert_eq!(ids(&mut app), initial);
            assert_eq!(app.navigation.inspect()["position"], i as f32);
        }
    }
}

#[test]
fn navigation_ignores_search_crossings_cancels_and_returning_to_the_origin() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = App::new(dir.path().into(), true).unwrap();
    app.set_coarse(true);
    app.resize(390., 620., 1.);
    let mut raster = surfaces::raster_n32_premul((390, 620)).unwrap();
    let c = raster.canvas();
    settled(&mut app, c);
    app.scene.scroll("page", |s| Ok(s.jump_to([0., 150.])?));
    app.moved();
    app.draw(c).unwrap();
    settled(&mut app, c);
    let dock = app.navigation.dock(app.w, app.h, app.safe, true);
    let home = dock.button(0).center();
    let me = dock.button(3).center();
    let old = app.scene.lanes["page"].state.offset();
    for release in [Some(dock.search.center()), Some(home), None] {
        app.pointer_down(home.x, home.y);
        app.pointer_move(me.x, me.y);
        if let Some(pt) = release {
            app.pointer_move(pt.x, pt.y);
            app.pointer_up(pt.x, pt.y);
        } else {
            app.pointer_cancel()
        }
        settled(&mut app, c);
        assert_eq!(app.screen.route.name, "home");
        assert!(!app.navigation.tracking());
        assert_eq!(app.navigation.inspect()["position"], 0.);
        assert_eq!(app.scene.lanes["page"].state.offset(), old);
    }
    tap(&mut app, me.x, me.y);
    settled(&mut app, c);
    assert_eq!(app.screen.route.name, "me");
    assert_eq!(app.navigation.dock(app.w, app.h, app.safe, true), dock);
    assert!(app.back());
    settled(&mut app, c);
    assert_eq!(app.navigation.dock(app.w, app.h, app.safe, true), dock);
    assert_eq!(app.scene.lanes["page"].state.offset(), old);
    app.pointer_down(home.x, home.y);
    app.pointer_move(me.x, me.y);
    app.resize(1024., 720., 1.);
    app.pointer_up(me.x, me.y);
    assert_eq!(app.screen.route.name, "home");
    assert!(!app.navigation.tracking());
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
    let dir = tempfile::tempdir().unwrap();
    let mut app = App::new(dir.path().into(), true).unwrap();
    app.resize(390., 844., 1.);
    app.set_reduced_motion(true);
    let mut raster = surfaces::raster_n32_premul((390, 844)).unwrap();
    let canvas = raster.canvas();
    settled(&mut app, canvas);
    let system = Route::new("messages", json!({"tab":"system"}));
    let counts = |app: &App| {
        app.runtime
            .block_on(call(&app.host, "messages.unread", json!({})))
            .unwrap()
    };
    let initial = counts(&app);
    assert_eq!(initial["system"], 1);
    assert_eq!(initial["total"], 7);
    app.navigate(system.clone(), false);
    let deadline = Instant::now() + Duration::from_secs(4);
    while app.loading {
        app.tick();
        assert!(Instant::now() < deadline);
        thread::sleep(Duration::from_millis(3));
    }
    assert_eq!(app.screen.page.extra["readCursor"], "9007199254740993");
    assert_eq!(counts(&app), initial);
    // A response that arrives after switching away must not clear anything.
    app.navigate(Route::root("messages"), true);
    settled(&mut app, canvas);
    assert_eq!(counts(&app), initial);
    let before = app.inbox.epoch;
    app.navigate(system, true);
    settled(&mut app, canvas);
    let after = counts(&app);
    assert_eq!(after["system"], 0);
    assert_eq!(after["total"], 6);
    assert_eq!(after["reply"], initial["reply"]);
    assert_eq!(app.inbox.counts, after);
    assert_eq!(app.screen.page.extra["unread"], after);
    app.receive(Event::Unread(before, Ok(initial)));
    assert_eq!(app.inbox.counts, after);
    let epoch = app.inbox.epoch;
    for _ in 0..3 {
        app.invalidate();
        app.draw(canvas).unwrap();
    }
    assert_eq!(app.inbox.epoch, epoch);
    assert!(!app.inbox.pending);
}

#[test]
fn failed_receipt_preserves_counts_and_does_not_retry_on_redraw() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = App::new(dir.path().into(), true).unwrap();
    app.resize(390., 844., 1.);
    app.set_reduced_motion(true);
    let mut raster = surfaces::raster_n32_premul((390, 844)).unwrap();
    let canvas = raster.canvas();
    settled(&mut app, canvas);
    app.navigate(Route::new("messages", json!({"tab":"system"})), false);
    let deadline = Instant::now() + Duration::from_secs(4);
    while app.loading {
        app.tick();
        assert!(Instant::now() < deadline);
        thread::sleep(Duration::from_millis(3));
    }
    app.screen.edit().extra["readCursor"] = json!("1");
    app.draw(canvas).unwrap();
    settled(&mut app, canvas);
    assert_eq!(app.inbox.counts["system"], 1);
    assert_eq!(app.inbox.counts["total"], 7);
    assert!(app.notice.as_ref().unwrap().text.contains("同步失败"));
    app.dispatch(run("ui.notice"));
    settled(&mut app, canvas);
    assert_eq!(app.inbox.counts["system"], 0);
}

#[test]
fn following_rail_reserves_space_and_tabs_restore_content_without_fetching_again() {
    for (w, h) in [(390, 844), (1138, 711)] {
        let dir = tempfile::tempdir().unwrap();
        let mut app = App::new(dir.path().into(), true).unwrap();
        app.resize(w as f32, h as f32, 1.);
        app.set_reduced_motion(true);
        let mut raster = surfaces::raster_n32_premul((w, h)).unwrap();
        let canvas = raster.canvas();
        settled(&mut app, canvas);
        app.navigate(Route::root("following"), false);
        let tab = |app: &mut App, kind: &str| {
            let node = app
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
            app.scene.bounds(node).unwrap()
        };
        app.draw(canvas).unwrap();
        let loading = tab(&mut app, "draw");
        assert!(app.scene.lanes.contains_key("following.ups"));
        let epoch = app.following.epoch;
        settled(&mut app, canvas);
        assert_eq!(tab(&mut app, "draw"), loading);
        assert!(app.scene.actions.values().any(|a| matches!(a, Action::Go(r) if r.name=="space" && r.params["standalone"]==true && !crate::social_ui::is_drawer(r))));
        let creator = app
            .scene
            .actions
            .values()
            .find_map(|a| match a {
                Action::Go(r) if r.name == "space" && r.params["mid"] == "10001" => Some(r.clone()),
                _ => None,
            })
            .unwrap();
        let video = app.screen.page.clone();
        app.set_reduced_motion(false);
        for key in ["all", "draw", "video"] {
            app.navigate(Route::new("following", json!({"feedType":key})), true);
            assert!(app.previous.is_none());
            if key == "video" {
                assert!(!app.loading && !app.fetching);
                assert!(std::rc::Rc::ptr_eq(&video, &app.screen.page));
            }
            app.draw(canvas).unwrap();
            assert_eq!(
                tab(&mut app, if key == "draw" { "all" } else { "draw" }).top,
                loading.top
            );
            settled(&mut app, canvas);
            assert_eq!(app.following.epoch, epoch);
        }
        app.navigate(creator, false);
        settled(&mut app, canvas);
        assert_eq!(
            app.scene
                .actions
                .values()
                .filter(|a| matches!(a, Action::Back))
                .count(),
            1
        );
        assert!(app.back());
        settled(&mut app, canvas);
        assert!(std::rc::Rc::ptr_eq(&video, &app.screen.page));
    }
}

#[test]
fn watch_tabs_share_collapse_and_keep_the_long_list_behind_a_short_one() {
    let dir = tempfile::tempdir().unwrap();
    let mut a = App::new(dir.path().into(), true).unwrap();
    a.set_reduced_motion(true);
    a.resize(1138., 711., 1.);
    let mut raster = surfaces::raster_n32_premul((1138, 711)).unwrap();
    let c = raster.canvas();
    settled(&mut a, c);
    a.cancel_requests();
    a.screen = Screen::new(Route::new("detail", json!({"videoId":"BV1test"})));
    a.screen.stale = false;
    a.screen.edit().blocks.push(Block::Hero(crate::model::Card {
        title: "测试视频".into(),
        meta: String::new(),
        cover: String::new(),
        badge: String::new(),
        action: Action::None,
    }));
    let items=(1..60).map(|id|json!({"memberName":"作者","rpid":id,"message":"一条长评论".repeat(10),"replyCount":3})).collect::<Vec<_>>();
    a.screen.edit().extra = json!({"detail":{"bvid":"BV1test","aid":42,"parts":[{"id":"1"},{"id":"2"}]},"comments":{"items":items,"isEnd":true,"total":59,"oidStr":"42"},"supplemented":true});
    a.offsets = Some(Default::default());
    a.invalidate();
    a.draw(c).unwrap();
    const LIST: &str = "watch-side-comments";
    let click = |a: &mut App, key: &str| {
        let node = a
            .scene
            .actions
            .iter()
            .find_map(|(&node, v)| {
                matches!(v,Action::Run("watch.tab",p)if p["tab"]==key).then_some(node)
            })
            .unwrap();
        let r = a.scene.bounds(node).unwrap();
        assert!(r.top.abs() < 1., "tab must remain pinned: {r:?}");
        let center = r.center();
        tap(a, center.x, center.y);
        a.draw(c).unwrap();
        assert_eq!(a.screen.route.params["watchSide"], key);
    };
    let fold = a.scene.offsets()["watch.fold"][1];
    assert!(fold > 0.);
    let dy = fold + 2765.;
    a.scene.scroll(LIST, |s| {
        s.jump_to([0., dy])?;
        Ok(())
    });
    a.moved();
    a.draw(c).unwrap();
    let at = a.scene.lanes[LIST].state.offset();
    assert_eq!(at, [0., dy]);
    click(&mut a, "queue");
    assert!((a.scene.lanes["watch-side-queue"].state.offset()[1] - fold).abs() < 0.01);
    click(&mut a, "related");
    click(&mut a, "comments");
    assert_eq!(a.scene.lanes[LIST].state.offset(), at);
    let thread = a
        .scene
        .actions
        .values()
        .find(|v| matches!(v, Action::Run("watch.thread", _)))
        .unwrap()
        .clone();
    a.dispatch(thread);
    a.draw(c).unwrap();
    assert!(a.scene.lanes.contains_key("watch-thread"));
    assert!(a.back());
    a.draw(c).unwrap();
    assert_eq!(a.scene.lanes[LIST].state.offset(), at);
    assert!(a.discussion.thread.is_none());
    let p = crate::ui::Palette::new(false);
    let mut px = [0u8; 4];
    let fmt = sk::ImageInfo::new((1, 1), sk::ColorType::RGBA8888, sk::AlphaType::Premul, None);
    for y in [2, 80, 342, 570, 635, 705] {
        assert!(c.read_pixels(&fmt, &mut px, 4, (1135, y)));
        assert_eq!(
            &px[..3],
            &[p.surface.r(), p.surface.g(), p.surface.b()],
            "background seam at {y}"
        );
    }
}

#[test]
fn watch_editor_replaces_a_selection_and_deletes_a_whole_emote_with_either_keyboard() {
    let dir = tempfile::tempdir().unwrap();
    let mut a = App::new(dir.path().into(), true).unwrap();
    let target = json!({"name":"同学","payload":{"root":66,"parent":68,"aid":42}});
    a.dispatch(Action::Run("watch.compose", target));
    let (id, search, multi) = a.input_connection().unwrap();
    assert!(!search && multi);
    a.editable_snapshot(id, "甲🌾中乙".into(), [4, 1], [-1, -1])
        .unwrap();
    let face = Action::Run("watch.emote", json!({"text":"[妙啊]"}));
    a.dispatch(face.clone());
    assert_eq!(a.input_text(), Some("甲[妙啊]乙"));
    let (id, ..) = a.input_connection().unwrap();
    let corrected = a
        .editable_snapshot(id, "甲[妙啊乙".into(), [4, 4], [-1, -1])
        .unwrap()
        .unwrap();
    assert_eq!(
        (corrected.text.as_str(), corrected.selection.extent),
        ("甲乙", 1)
    );
    a.dispatch(face.clone());
    a.dispatch(face);
    a.key(Key::Backspace);
    assert_eq!(a.input_text(), Some("甲[妙啊]乙"));
    assert_eq!(a.discussion.emotes.recent.len(), 1);
    a.key(Key::Left);
    a.key(Key::Delete);
    a.key(Key::Enter);
    assert_eq!(a.input_text(), Some("甲\n乙"));
}

#[test]
fn watch_drafts_are_per_target_and_stay_until_acknowledged_or_leaving() {
    let dir = tempfile::tempdir().unwrap();
    let mut a = App::new(dir.path().into(), true).unwrap();
    a.set_reduced_motion(true);
    a.screen.route = Route::new("detail", json!({"videoId":"BV1"}));
    let reply = |id| {
        Action::Run(
            "watch.compose",
            json!({"name":"同学","payload":{"aid":42,"root":66,"parent":id}}),
        )
    };
    a.dispatch(reply(68));
    a.text("你好");
    a.dismiss();
    a.dispatch(reply(69));
    assert_eq!(a.input_text(), Some(""));
    a.text("另一个话题");
    a.dismiss();
    a.dispatch(reply(68));
    assert_eq!(a.input_text(), Some("你好"));
    a.send_comment();
    let payload = &a.mutation.as_ref().unwrap().1;
    assert_eq!(payload["message"], "回复 @同学：你好");
    assert_eq!(payload["parent"], 68);
    a.receive(Event::Mutated(
        a.generation,
        "comments.post",
        Err("失败".into()),
    ));
    assert!(a.discussion.failed && !a.discussion.sending);
    assert_eq!(a.input_text(), Some("你好"));
    a.send_comment();
    a.screen.edit().extra = json!({"comments":{"items":[{"rpid":66,"replyCount":2,"repliesPreview":[]}],"nextOffset":"page3"}});
    a.receive(Event::Posted(
        a.generation,
        json!({"rpid":1000,"memberName":"本人","message":"你好"}),
    ));
    let comments = &a.screen.page.extra["comments"];
    assert_eq!(comments["items"][0]["replyCount"], 3);
    assert_eq!(comments["items"][0]["repliesPreview"][0]["rpid"], 1000);
    assert_eq!(comments["nextOffset"], "page3");
    assert!(a.discussion.composer.is_none());
    assert_eq!(a.discussion.drafts.len(), 1);
    a.dispatch(reply(68));
    assert_eq!(a.input_text(), Some(""));
    a.dismiss();
    a.dispatch(reply(69));
    assert_eq!(a.input_text(), Some("另一个话题"));
    a.dismiss();
    a.navigate(Route::new("detail", json!({"videoId":"BV2"})), true);
    assert!(a.discussion.drafts.is_empty() && a.discussion.draft().is_none());
}

#[test]
fn watch_editor_scrolls_both_emote_lanes_without_moving_the_page() {
    let dir = tempfile::tempdir().unwrap();
    let mut a = App::new(dir.path().into(), true).unwrap();
    a.set_reduced_motion(true);
    a.force_dark();
    let mut raster = surfaces::raster_n32_premul((1440, 900)).unwrap();
    let c = raster.canvas();
    settled(&mut a, c);
    a.cancel_requests();
    a.screen = Screen::new(Route::new("detail", json!({"videoId":"BVtest"})));
    a.screen.stale = false;
    a.screen.edit().blocks.push(Block::Hero(crate::model::Card {
        title: "长列表测试".into(),
        meta: String::new(),
        cover: String::new(),
        badge: String::new(),
        action: Action::None,
    }));
    a.screen.edit().extra = json!({"detail":{"bvid":"BVtest","aid":42},"comments":{"items":[],"isEnd":true},"supplemented":true});
    let items = (0..108)
        .map(|id| json!({"id":id,"isText":true,"text":format!("( •ᴗ• {id})")}))
        .collect::<Vec<_>>();
    let pack = json!({"name":"颜文字","emotes":items});
    a.discussion.emotes.packages = vec![pack; 20];
    let button = |a: &mut App, name: &'static str| {
        let node = a
            .scene
            .order
            .iter()
            .copied()
            .find(|node| matches!(a.scene.actions.get(node), Some(Action::Run(k,_)) if *k==name))
            .unwrap();
        a.scene.bounds(node).unwrap()
    };
    for (w, h, keyboard, lane) in [
        (390., 844., 304., "watch-mobile-comments"),
        (1440., 900., 0., "watch-side-comments"),
    ] {
        a.resize(w, h, 1.);
        a.keyboard.height = keyboard;
        a.keyboard.last = keyboard;
        a.dispatch(Action::Run(
            "watch.compose",
            json!({"payload":{"aid":42,"root":53,"parent":53},"name":"同学","quote":"有空再聊"}),
        ));
        a.replace_text("多行草稿\n继续输入");
        a.draw(c).unwrap();
        let send = button(&mut a, "watch.send");
        if w < 750. {
            assert!(send.bottom <= h - keyboard);
        } else {
            assert!(send.right < w * 0.75);
        }
        let original = a.scene.lanes[lane].state.offset();
        a.dispatch(run("watch.grid"));
        a.keyboard.height = 0.;
        a.draw(c).unwrap();
        if w < 750. {
            assert_eq!(button(&mut a, "watch.send"), send);
        }
        for (name, id, axis) in [
            ("watch.emote", "comment.emotes", 1),
            ("watch.package", "comment.packs", 0),
        ] {
            let r = button(&mut a, name);
            a.pointer_move(r.center_x(), r.center_y());
            a.wheel(126.);
            a.draw(c).unwrap();
            assert!(a.scene.lanes[id].state.offset()[axis] > 40., "{id}");
            assert_eq!(a.scene.lanes[lane].state.offset(), original);
        }
        a.dispatch(Action::Run("watch.package", json!(3)));
        a.draw(c).unwrap();
        assert_eq!(a.scene.lanes["comment.emotes"].state.offset()[1], 0.);
        assert!(a.scene.lanes["comment.packs"].state.offset()[0] > 40.);
        a.dismiss();
        a.draw(c).unwrap();
    }
}

#[test]
fn watch_motion_survives_retarget_and_honors_reduced_motion() {
    let mut scene = crate::scene::Scene::new().unwrap();
    let mut anim = crate::tabs::Motion::new(&mut scene.engine);
    anim.start(&scene.engine, false, [4., 24.], [96., 24.]);
    anim.sample(&mut scene.engine, false).unwrap();
    thread::sleep(Duration::from_millis(26));
    anim.sample(&mut scene.engine, false).unwrap();
    let mid = *scene.engine.get_slot(anim.indicator).unwrap();
    assert!(mid[0] > 4. && mid[0] < 96.);
    anim.start(&scene.engine, false, [96., 24.], [154., 24.]);
    anim.sample(&mut scene.engine, false).unwrap();
    assert_eq!(scene.engine.get_slot(anim.indicator).unwrap(), &mid);
    anim.sample(&mut scene.engine, true).unwrap();
    assert!(!anim.active());
    assert_eq!(*scene.engine.get_slot(anim.opacity).unwrap(), 1.);
    anim.slide(true, [20., 0.]);
    assert!(!anim.active());
}

#[test]
fn watch_autofills_short_pages_with_mixed_cursors_and_threads_until_end() {
    let dir = tempfile::tempdir().unwrap();
    let mut a = App::new(dir.path().into(), true).unwrap();
    a.set_reduced_motion(true);
    a.resize(1350., 1260., 1.);
    let mut raster = surfaces::raster_n32_premul((1350, 1260)).unwrap();
    let c = raster.canvas();
    settled(&mut a, c);
    a.cancel_requests();
    let aid = 456_789_012_345_u64;
    a.screen = Screen::new(Route::new("detail", json!({"videoId":"BV1FIXTURE001"})));
    a.screen.stale = false;
    a.screen.edit().blocks.push(Block::Hero(crate::model::Card {
        title: "测试连续分页".into(),
        meta: String::new(),
        cover: String::new(),
        badge: String::new(),
        action: Action::None,
    }));
    a.screen.edit().extra = json!({"detail":{"bvid":"BV1FIXTURE001","aid":aid,"parts":[{"id":"1"}]},
        "comments":{"items":[{"rpid":980001,"message":"第一条"}],"isEnd":false,"total":4,"oidStr":aid.to_string(),"replyType":1,"next":0,"nextOffset":"cursor-b"},"supplemented":true});
    a.offsets = Some(Default::default());
    a.invalidate();
    a.draw(c).unwrap();
    let before = a.discussion.supplement;
    a.page_discussion();
    a.page_discussion();
    assert_eq!(a.discussion.supplement, before + 1);
    settled(&mut a, c);
    let comments = &a.screen.page.extra["comments"];
    assert_eq!(
        comments["isEnd"], true,
        "{}",
        a.screen.page.extra["commentsMoreError"]
    );
    assert_eq!(comments["items"].as_array().unwrap().len(), 4);
    assert_eq!(a.discussion.supplement, before + 3);
    assert!(a.screen.route.params["commentNext"].is_null());
    assert!(a.screen.route.params["commentOffset"].is_null());
    a.dispatch(Action::Run(
        "watch.thread",
        json!({"payload":{"aid":aid,"root":980001},"original":{"rpid":980001}}),
    ));
    settled(&mut a, c);
    let thread = a.discussion.thread.as_ref().unwrap();
    assert_eq!(thread.page["page"], 3, "{:?}", thread.error);
    assert_eq!(thread.page["items"].as_array().unwrap().len(), 3);
    assert_eq!(thread.page["hasMore"], false);
}

#[test]
fn home_insets_only_offset_initial_content_and_never_crop_a_cover_flight() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = App::new(dir.path().into(), true).unwrap();
    app.set_reduced_motion(true);
    app.resize(390., 844., 1.);
    app.set_safe_area(48., 0., 21., 0.);
    let mut surface = surfaces::raster_n32_premul((390, 844)).unwrap();
    let c = surface.canvas();
    settled(&mut app, c);
    let lane = app.scene.lanes["page"].node;
    assert_eq!(app.scene.bounds(lane).unwrap().top, 0.);
    let key = app
        .scene
        .images
        .iter()
        .find_map(|i| {
            i.card
                .as_ref()
                .map(|c| crate::scene::media_key(c).to_owned())
        })
        .unwrap();
    let (before, _, _) = app.scene.media(&key).unwrap();
    assert!(before.top >= 48.);
    app.scene.scroll("page", |s| {
        s.jump_to([0., before.top - 12.])?;
        Ok(())
    });
    app.draw(c).unwrap();
    let viewport = app.page_viewport();
    assert_eq!(viewport.top, 0.);
    let (after, _, _) = app.scene.visible_media(&key, viewport).unwrap();
    assert!((after.top - 12.).abs() < 1., "{before:?} -> {after:?}");
    app.freeze_page();
    assert!(app.outgoing.is_some());
}

#[test]
fn keyboard_only_shortens_the_owning_lane_even_when_cancel_precedes_ime_hide() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = App::new(dir.path().into(), true).unwrap();
    app.set_reduced_motion(true);
    app.resize(390., 844., 1.);
    app.set_safe_area(38., 0., 28., 0.);
    let mut surface = surfaces::raster_n32_premul((390, 844)).unwrap();
    let c = surface.canvas();
    settled(&mut app, c);
    let dock = app.navigation.dock(app.w, app.h, app.safe, true);
    app.navigate(Route::root("search"), false);
    settled(&mut app, c);
    let y = app.scene.search_rect.unwrap().top;
    let full = app.scene.lanes["page"].state.viewport_size()[1];
    app.keyboard.update(310., 844., false);
    app.invalidate();
    app.draw(c).unwrap();
    assert_eq!(app.h, 844.);
    assert_eq!(
        full - app.scene.lanes["page"].state.viewport_size()[1],
        310.
    );
    assert!(app.scene.search_rect.unwrap().top < y);
    app.dispatch(Action::Run("ui.cancelSearch", Value::Null));
    settled(&mut app, c);
    assert_eq!(app.screen.route.name, "home");
    assert_eq!(app.scene.lanes["page"].state.viewport_size()[1], 844.);
    assert_eq!(app.navigation.dock(app.w, app.h, app.safe, true), dock);
}
