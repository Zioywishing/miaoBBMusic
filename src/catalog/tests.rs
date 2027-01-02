//! Exercise the presenters against NativeHost and its in-process fixture
//! adapter. No catalog DTOs or gateway URLs are fabricated by this test.
use super::*;
use miaobb_native_host::{HostConfig, NativeHost};

async fn fixture() -> (tempfile::TempDir, Host) {
    let dir = tempfile::tempdir().unwrap();
    let host = NativeHost::new(HostConfig {
        data_dir: dir.path().to_owned(),
        platform: "desktop".into(),
        source_mode: Some("fixture".into()),
    })
    .await
    .unwrap();
    (dir, host)
}

// Exercise the production bundle on the test owner before crossing the
// asynchronous boundary. Fixtures mutate their settings between requests.
async fn load(host: &Host, route: &Route) -> Result<Page> {
    cached_load(host, route, ReadResources::default()).await
}
async fn cached_load(host: &Host, route: &Route, resources: ReadResources) -> Result<Page> {
    if route.name == "detail" {
        let data = fetch_detail(host, route).await?;
        let mut page = data.present(&crate::script::Script::new().unwrap().program())?;
        if let Some(request) = DetailEvent::panel_request(&page) {
            let panel = detail_panel(host, request).await;
            DetailEvent::merge_panel(&mut page, panel);
        }
        return Ok(page);
    }
    let settings = if matches!(route.name, "home" | "ranking" | "search") {
        call(host, "app.getStoredState", json!({"key":"settings"})).await?["value"].clone()
    } else {
        Value::Null
    };
    let program = crate::script::Script::new().unwrap().program();
    let writer = crate::app::session::Writer::new(
        program.clone(),
        tokio::runtime::Handle::current(),
        host.clone(),
        crate::wakeup::WakeupHub::new(),
    );
    let request = plan(&program, route, &settings, resources)
        .and_then(|p| p.submit(|category| writer.category(category)));
    tokio::time::timeout(std::time::Duration::from_secs(10),async {
        let pending=super::load(host,route,request,&program);
        tokio::pin!(pending);
        loop{
            tokio::select! {
                page=&mut pending=>return page,
                _=tokio::time::sleep(std::time::Duration::from_millis(1))=>{ if let Some(reply)=writer.poll(){reply?;} }
            }
        }
    }).await.expect("catalog receipt timed out")
}

async fn detail_supplement(host: &Host, route: &Route, extra: &Value) -> Result<Value> {
    let program = crate::script::Script::new().unwrap().program();
    let query = comment_query(&program, route, extra)?;
    super::detail_supplement(host, route, extra, query).await
}

fn cards(p: &Page) -> &[Card] {
    p.clips.as_deref().expect("missing media grid")
}

fn hero(p: &Page) -> &Card {
    p.poster.as_ref().expect("missing media cover")
}

fn route(a: &Action) -> &Route {
    match a {
        Action::Go(r) | Action::Replace(r) => r,
        _ => panic!("expected navigation, got {a:?}"),
    }
}

async fn execute(host: &Host, action: &Action) {
    let Action::Run(method, payload) = action else {
        panic!("expected a host operation");
    };
    run(host, method, payload.clone()).await.unwrap();
}

#[tokio::test]
async fn home_preserves_independent_refresh_and_page_cursors() {
    let (_dir, host) = fixture().await;
    let initial = load(&host, &Route::root("home")).await.unwrap();
    assert_eq!(initial.extra["showHomeCategories"], false);
    assert_eq!(initial.extra["category"], "rcmd");
    assert_eq!(cards(&initial).len(), 6);
    assert!(cards(&initial)[0].cover.starts_with("http://127.0.0.1:"));
    let detail = route(&cards(&initial)[0].action);
    assert_eq!(detail.params["tile"]["bvid"], detail.params["videoId"]);
    assert_eq!(detail.params["authorId"], "10001");
    call(&host, "settings.update", json!({"showHomeCategories":true}))
        .await
        .unwrap();
    let home = load(
        &host,
        &Route::new("home", json!({"category":"music","freshIdx":9})),
    )
    .await
    .unwrap();
    let next = home.next.as_ref().unwrap();
    assert_eq!(next.params["page"], 2);
    assert_eq!(next.params["freshIdx"], 9);
    assert_eq!(next.params["category"], "music");
    let second = load(&host, next).await.unwrap();
    assert!(second.next.is_none());
    assert_ne!(
        route(&cards(&second)[0].action).params["videoId"],
        detail.params["videoId"]
    );
    let controls: FeedPlan = crate::script::Script::new()
        .unwrap()
        .program()
        .feed(&feed_input(
            next,
            &json!({"showHomeCategories":true,"lastFeedCategory":home.extra["category"]}),
        ))
        .unwrap();
    let tabs = controls.buttons(next.name);
    let changed = route(&tabs.iter().find(|b| b.label == "游戏").unwrap().action);
    assert!(changed.params["page"].is_null());
    assert_eq!(changed.params["category"], "rank_game");
    let restored = load(&host, &Route::root("home")).await.unwrap();
    assert_eq!(restored.extra["category"], "music");
}

#[tokio::test]
async fn rankings_expose_all_issues_and_retry_failures() {
    let (_dir, host) = fixture().await;
    let weekly = load(&host, &Route::new("ranking", json!({"board":"weekly"})))
        .await
        .unwrap();
    assert_eq!(items(&weekly.extra["weeklyIssues"]).len(), 3);
    let vm = crate::script::Script::new().unwrap().program();
    let menu = |params: &Route| {
        vm.feed::<FeedPlan>(&feed_input(params, &Value::Null))
            .unwrap()
    };
    let boards = menu(&Route::new("ranking", json!({"board":"weekly"})));
    let (choices, _) = boards
        .picker
        .unwrap()
        .choices(items(&weekly.extra["weeklyIssues"]));
    let target = route(
        &choices
            .iter()
            .find(|b| b.label == "第 370 期 · 深夜不插电合辑")
            .unwrap()
            .action,
    );
    assert_eq!(target.params["weeklyNumber"], 370);
    assert_eq!(target.params["weeklyName"], "2026第370期 04.24 - 04.30");
    let older = load(&host, target).await.unwrap();
    assert_eq!(older.extra["chartLabel"], "第 370 期 往期精选");
    let mut cached = target.clone();
    let selected = items(&weekly.extra["weeklyIssues"])
        .iter()
        .find(|item| num(&item["number"]) == 370)
        .unwrap();
    let resources = ReadResources {
        issues: json!([selected]),
        ..Default::default()
    };
    cached.params["_skipWeeklyIssues"] = json!(true);
    let retained = cached_load(&host, &cached, resources).await.unwrap();
    assert_eq!(retained.extra["weeklyIssues"], json!([selected]));
    let saved = menu(&cached);
    let (choices, name) = saved
        .picker
        .as_ref()
        .unwrap()
        .choices(items(&retained.extra["weeklyIssues"]));
    assert!(
        choices
            .iter()
            .any(|v| v.active && route(&v.action).params["weeklyNumber"] == 370)
    );
    assert_eq!(name, target.params["weeklyName"]);
    assert_eq!(
        route(
            &saved
                .buttons("ranking")
                .iter()
                .find(|b| b.label == "音乐")
                .unwrap()
                .action
        )
        .params,
        json!({"board":"rank_music"})
    );
    let bad = Route::new("ranking", json!({"board":"weekly","weeklyNumber":99999}));
    assert!(load(&host, &bad).await.is_err());
}

#[tokio::test]
async fn search_restores_history_and_resets_all_page_cursors_on_filters() {
    let (_dir, host) = fixture().await;
    let idle = load(&host, &Route::root("search")).await.unwrap();
    assert_eq!(idle.extra["showSearchDiscovery"], false);
    assert!(items(&idle.extra["hot"]).is_empty());
    let query = Route::new("search", json!({"query":"现场"}));
    let first = load(&host, &query).await.unwrap();
    assert_eq!(first.next.as_ref().unwrap().params["cursor"], "page-2");
    let second = load(&host, first.next.as_ref().unwrap()).await.unwrap();
    assert_eq!(cards(&second).len(), 6);
    let day =
        crate::projections::search::click_control_for_test(first.next.as_ref().unwrap(), "一天内");
    let narrowed = route(&day);
    assert!(narrowed.params["cursor"].is_null() && narrowed.params["page"].is_null());
    let reset_action = crate::projections::search::click_control_for_test(narrowed, "重置筛选");
    let narrowed = load(&host, narrowed).await.unwrap();
    assert_eq!(cards(&narrowed).len(), 1);
    assert!(narrowed.next.is_none());
    let reset = load(&host, route(&reset_action)).await.unwrap();
    assert_eq!(cards(&reset).len(), 6);
    for (label, target) in [
        ("UP 主", "space"),
        ("番剧", "detail"),
        ("影视", "detail"),
        ("直播", "live"),
    ] {
        let selected = crate::projections::search::click_control_for_test(&query, label);
        let section = load(&host, route(&selected)).await.unwrap();
        let program = crate::script::Script::new().unwrap().program();
        let open_action = match crate::projections::search::resolve_search_action(
            &crate::bindings::ui_intents::SearchActionOp::OpenResult { index: 0 },
            &program,
            route(&selected),
            &section,
        ) {
            crate::projections::search::SearchResolution::Action(a) => a,
            _ => Action::None,
        };
        let first = &section.extra["items"][0];
        assert!(first.is_object());
        let expected = match target {
            "live" => json!({"roomId":first["roomId"]}),
            "detail" => json!({"videoId":format!("ss{}",num(&first["seasonId"]))}),
            "space" => json!({"mid":num(&first["mid"])}),
            _ => unreachable!(),
        };
        assert!(
            matches!(&open_action, Action::Go(r) if r.name == target && r.params == expected),
            "{label}: got {open_action:?}"
        );
        assert!(!matches!(&open_action, Action::Go(r) if r.params.get("_search").is_some()));
        if target == "space" {
            let following = first["following"] == true || first["isFollowing"] == true;
            let follow_action = match crate::projections::search::resolve_search_action(
                &crate::bindings::ui_intents::SearchActionOp::ToggleFollowUser {
                    index: 0,
                    mid: num(&first["mid"]).to_string(),
                    follow: !following,
                },
                &program,
                route(&selected),
                &section,
            ) {
                crate::projections::search::SearchResolution::Action(a) => a,
                _ => Action::None,
            };
            let intent = if following { "unfollow" } else { "follow" };
            assert!(matches!(
                follow_action,
                Action::Run("video.interact", ref v)
                    if v["targetMid"] == first["mid"] && v["action"] == intent
            ));
        }
    }
    call(
        &host,
        "settings.update",
        json!({"showSearchDiscovery":true}),
    )
    .await
    .unwrap();
    let idle = load(&host, &Route::root("search")).await.unwrap();
    assert_eq!(idle.extra["history"], json!(["现场"]));
    assert_eq!(items(&idle.extra["hot"]).len(), 2);
    run(&host, "search.history.remove", json!({"keyword":"现场"}))
        .await
        .unwrap();
    assert_eq!(
        call(&host, "search.history.list", json!({})).await.unwrap()["items"],
        json!([])
    );
}

#[tokio::test]
async fn discovery_plan_leaves_the_owner_before_io_and_reports_failures() {
    fn assert_send<T: Send>() {}
    assert_send::<LoadPlan>();
    let (_dir, host) = fixture().await;
    let search = Route::new("search", json!({"query":"现场"}));
    let program = crate::script::Script::new().unwrap().program();
    let error = super::load(&host, &search, Err("计划失败".into()), &program)
        .await
        .unwrap_err();
    assert_eq!(error, "计划失败");
    assert_eq!(
        call(&host, "search.history.list", json!({})).await.unwrap()["items"],
        json!([])
    );
    let settings = json!({"showSearchHistory":false,"showSearchDiscovery":true});
    let request = plan(&program, &search, &settings, Default::default());
    let page = super::load(&host, &search, request, &program)
        .await
        .unwrap();
    assert_eq!(cards(&page).len(), 6);
    let idle = Route::root("search");
    let request = plan(&program, &idle, &settings, Default::default());
    let hot = super::load(&host, &idle, request, &program).await.unwrap();
    assert_eq!(hot.extra["history"], json!([]));
    assert_eq!(items(&hot.extra["hot"]).len(), 2);
    let history = load(&host, &idle).await.unwrap();
    assert_eq!(history.extra["history"], json!(["现场"]));
    assert!(items(&history.extra["hot"]).is_empty());
}

#[tokio::test]
async fn link_plan_keeps_ids_and_explicit_zero_without_tracking_fields() {
    let (_dir, host) = fixture().await;
    for (query, name, params) in [
        (
            "https://www.bilibili.com/video/BV1FIXTURE001?t=0&p=2&from=share#ignore",
            "detail",
            json!({"videoId":"BV1FIXTURE001","partNumber":2,"startMs":0}),
        ),
        (
            "https://live.bilibili.com/18446744073709551615?from=share",
            "live",
            json!({"roomId":u64::MAX}),
        ),
        (
            "https://space.bilibili.com/9007199254740993?from=share",
            "space",
            json!({"mid":9007199254740993_u64}),
        ),
    ] {
        let page = load(&host, &Route::new("search", json!({"query":query})))
            .await
            .unwrap();
        let (label, action) = page.link.as_ref().unwrap().target.as_ref().unwrap();
        assert_eq!(
            label,
            match name {
                "detail" => "打开 BV1FIXTURE001  ·  P2",
                "live" => "进入直播间 18446744073709551615",
                "space" => "进入个人空间",
                _ => unreachable!(),
            }
        );
        let target = route(action);
        assert_eq!(target.name, name);
        assert_eq!(target.params, params);
    }
    assert_eq!(
        call(&host, "search.history.list", json!({})).await.unwrap()["items"],
        json!([])
    );
}

#[tokio::test]
async fn short_link_retains_part_timestamp_and_canonical_media_identity() {
    let (_dir, host) = fixture().await;
    for url in [
        "https://www.bilibili.com/video/BV1FIXTURE001?p=2&t=45",
        "分享 https://b23.tv/fixture。",
    ] {
        let (_, jump) = search_jump(&host, url).await.unwrap().unwrap();
        let entry = load(&host, route(&jump)).await.unwrap();
        assert!(
            matches!(&hero(&entry).action,Action::Play{part_id,start_ms:45000,video_id,..} if part_id=="1001" && video_id=="BV1FIXTURE001")
        );
    }
    for (url, name) in [
        ("b23.tv/live12345", "live"),
        ("b23.tv/space946974", "space"),
        ("ep216794", "detail"),
        ("av100001", "detail"),
    ] {
        let (_, jump) = search_jump(&host, url).await.unwrap().unwrap();
        assert_eq!(route(&jump).name, name);
    }
    for input in [
        "普通关键词",
        "epoch",
        "https://example.org/video/BV1FIXTURE001",
        "https://b23.tv.example.org/q",
        "https://name@b23.tv/q",
    ] {
        assert!(search_jump(&host, input).await.is_none());
    }
}

#[tokio::test]
async fn detail_cover_is_independent_of_optional_panels_and_settings() {
    let (_dir, host) = fixture().await;
    let r = Route::new("detail", json!({"videoId":"BV1FIXTURE002"}));
    let first = load(&host, &r).await.unwrap();
    assert_eq!(first.extra["supplemented"], false);
    assert_eq!(items(&first.extra["detail"]["staff"]).len(), 3);
    let authed = json!({"status": "authenticated", "user": {"id": 99999}});
    let queue = crate::queue::Queue::new(host.clone(), tokio::runtime::Handle::current());
    let coin_cmd = crate::projections::watch::resolve_watch_action(
        &crate::bindings::ui_intents::WatchActionOp::Interact {
            action: "coin",
            multiply: 1,
            select_like: false,
        },
        &r,
        &first,
        &authed,
        &queue,
        0,
        false,
    );
    assert!(matches!(
        coin_cmd,
        crate::projections::watch::WatchHostCommand::Action(Action::Run("video.interact", ref p))
            if p["action"] == "coin"
    ));
    let crate::projections::watch::WatchHostCommand::Action(like) =
        crate::projections::watch::resolve_watch_action(
            &crate::bindings::ui_intents::WatchActionOp::Interact {
                action: "like",
                multiply: 1,
                select_like: false,
            },
            &r,
            &first,
            &authed,
            &queue,
            0,
            false,
        )
    else {
        panic!("missing like action")
    };
    execute(&host, &like).await;
    let item = json!({
        "videoId": "BV1FIXTURE002",
        "aid": first.extra["detail"]["aid"],
        "auth": authed,
    });
    // This particular fixture already belongs to Watch Later. The visible
    // action must remove it first. A second check should now offer Add.
    for (expected_present, method) in [(true, "watchLater.remove"), (false, "watchLater.add")] {
        let state = crate::projections::card_facts::state(&host, &item).await;
        assert_eq!(state["inWatchLater"], expected_present, "{state:?}");
        let payload = json!({"videoId": "BV1FIXTURE002", "bvid": "BV1FIXTURE002", "aid": first.extra["detail"]["aid"]});
        execute(&host, &Action::Run(method, payload.clone())).await;
        crate::projections::card_facts::changed(&host, method, &payload);
    }
    let crate::projections::watch::WatchHostCommand::Action(Action::Replace(selected)) =
        crate::projections::watch::resolve_watch_action(
            &crate::bindings::ui_intents::WatchActionOp::SelectPart {
                part_id: "1002".into(),
            },
            &r,
            &first,
            &authed,
            &queue,
            0,
            false,
        )
    else {
        panic!("P3 select part failed")
    };
    let part = load(&host, &selected).await.unwrap();
    assert_eq!(part.extra["partId"], "1002");
    let updated = detail_supplement(&host, &r, &first.extra).await.unwrap();
    assert_eq!(updated["supplemented"], true);
    assert_eq!(updated["comments"]["pinned"]["rpid"], 900001);
    assert_eq!(items(&updated["related"]).len(), 6);
    assert_eq!(items(&updated["tags"]).len(), 4);
    assert!(items(&updated["chapters"]).is_empty());
    call(
        &host,
        "settings.update",
        json!({"showRelated":false,"showComments":false,"showVideoChapters":true}),
    )
    .await
    .unwrap();
    let first = load(&host, &r).await.unwrap();
    let updated = detail_supplement(&host, &r, &first.extra).await.unwrap();
    assert!(updated["comments"].is_null());
    assert!(items(&updated["related"]).is_empty());
    assert!(!items(&updated["chapters"]).is_empty());
    let pgc = load(&host, &Route::new("detail", json!({"videoId":"ss24439"})))
        .await
        .unwrap();
    assert!(matches!(&hero(&pgc).action,Action::Play{video_id,..} if video_id=="ep216794"));
    let route = Route::new("detail", json!({"videoId":"ss24439","watchQueue":"season"}));
    assert!(matches!(
        crate::projections::watch::resolve_watch_action(
            &crate::bindings::ui_intents::WatchActionOp::SelectEpisode {
                episode_id: "ep216795".into(),
            },
            &route,
            &pgc,
            &authed,
            &queue,
            0,
            false,
        ),
        crate::projections::watch::WatchHostCommand::Action(Action::Go(ref r))
            if r.params["videoId"] == "ep216795"
    ));
}

#[tokio::test]
async fn watch_comment_cursor_appends_without_reloading_other_panels_and_sort_resets() {
    let (_dir, host) = fixture().await;
    let mut route = Route::new("detail", json!({"videoId":"BV1FIXTURE001"}));
    let entry = load(&host, &route).await.unwrap();
    let mut first = detail_supplement(&host, &route, &entry.extra)
        .await
        .unwrap();
    assert_eq!(first["commentSort"], "hot");
    // The fixture repeats its main reply on every cursor. Reuse a different
    // native reply as an earlier row to exercise partial page overlap.
    let earlier = first["comments"]["items"][0]["repliesPreview"][0].clone();
    assert_eq!(earlier["rpid"], 900003);
    first["comments"]["items"]
        .as_array_mut()
        .unwrap()
        .insert(0, earlier);
    let previous = first["comments"].clone();
    route.params["commentNext"] = previous["next"].clone();
    let more = detail_supplement(&host, &route, &first).await.unwrap();
    assert_eq!(more["comments"]["items"], previous["items"]);
    assert_eq!(more["comments"]["pinned"], previous["pinned"]);
    assert_eq!(more["comments"]["next"], 2);
    assert_eq!(more["comments"]["isEnd"], true);
    for key in [
        "partId",
        "startMs",
        "related",
        "tags",
        "chapters",
        "cloudProgress",
    ] {
        assert_eq!(more[key], first[key]);
    }
    // A WBI offset alone is a cursor even with next=0.
    route.params["commentNext"] = json!(0);
    route.params["commentOffset"] = json!("opaque:0");
    let offset = detail_supplement(&host, &route, &more).await.unwrap();
    assert_eq!(offset["comments"]["items"], previous["items"]);
    route.params["commentSort"] = json!("time");
    route.params["commentNext"] = json!(9);
    let sorted = detail_supplement(&host, &route, &offset).await.unwrap();
    assert_eq!(sorted["commentSort"], "time");
    assert_eq!(sorted["comments"]["next"], 1);
    assert_eq!(items(&sorted["comments"]["items"]).len(), 1);
    assert_eq!(sorted["comments"]["items"][0]["rpid"], 900002);
}

#[tokio::test]
async fn comments_keep_full_dynamic_ids_and_reply_thread_targets() {
    let (_dir, host) = fixture().await;
    let first = load(
        &host,
        &Route::new("comments", json!({"videoId":"BV1FIXTURE001"})),
    )
    .await
    .unwrap();
    assert_eq!(first.extra["comments"]["oidStr"], "100001");
    let view = Route::new("comments", json!({"videoId":"BV1FIXTURE001"}));
    assert!(first.cards().is_empty() && first.issues.is_empty());
    let authed = json!({"status": "authenticated", "user": {"id": 99999}});
    assert!(matches!(
        crate::projections::discussion::resolve_discussion_action(
            &crate::bindings::ui_intents::DiscussionActionOp::OpenThread {
                root_rpid: 900001,
                highlight_rpid: None,
            },
            &view,
            &first,
            &authed,
            None,
            None,
            &[],
        ),
        crate::projections::discussion::DiscussionHostCommand::OpenThread {
            root_rpid: 900001,
            ..
        }
    ));
    let list = Route::new(
        "comments",
        json!({"oidStr": first.extra["comments"]["oidStr"], "replyType": first.extra["comments"]["replyType"], "root": 900001}),
    );
    let thread = load(&host, &list).await.unwrap();
    let crate::projections::discussion::DiscussionHostCommand::PostComment {
        mut target,
        root_rpid,
        parent_rpid,
        ..
    } = crate::projections::discussion::resolve_discussion_action(
        &crate::bindings::ui_intents::DiscussionActionOp::PostComment {
            message: "测试回复".into(),
            root_rpid: Some(900001),
            parent_rpid: Some(900001),
        },
        &list,
        &thread,
        &authed,
        None,
        Some(&thread.extra["comments"]["root"]),
        items(&thread.extra["comments"]["items"]),
    )
    else {
        panic!("missing post comment command")
    };
    target["root"] = json!(root_rpid.unwrap_or(900001));
    target["parent"] = json!(parent_rpid.unwrap_or(900001));
    let payload = &target;
    let method = "comments.post";
    assert_eq!(payload["root"], list.params["root"]);
    assert_eq!(payload["parent"], list.params["root"]);
    assert!(
        run(&host, method, merge(payload, json!({"message":"  "})))
            .await
            .is_err()
    );
    run(&host, method, merge(payload, json!({"message":"测试回复"})))
        .await
        .unwrap();
    let feed_route = Route::new("following", json!({"feedType":"all"}));
    let feed = load(&host, &feed_route).await.unwrap();
    let dyn_with_45 = items(&feed.extra["dynamics"])
        .iter()
        .find(|d| d["commentCount"] == 45)
        .expect("评论 45");
    let dyn_id = dyn_with_45["id"]
        .as_str()
        .map(str::to_owned)
        .unwrap_or_else(|| dyn_with_45["id"].to_string());
    let Action::Go(entry) = crate::projections::following::resolve_following_action(
        &crate::bindings::ui_intents::FollowingActionOp::DynamicCard(
            crate::bindings::ui_intents::DynamicCardOp::OpenDynamicComments { dynamic_id: dyn_id },
        ),
        &feed_route,
        &feed,
        &feed.extra["auth"],
    ) else {
        panic!("expected comments route for 评论 45");
    };
    assert_eq!(entry.name, "comments");
    assert_eq!(entry.params["oidStr"], "1029384756192837466");
    let comments = load(&host, &entry).await.unwrap();
    assert_eq!(comments.extra["comments"]["replyType"], 17);
    let first_rpid = num(&comments.extra["comments"]["items"][0]["rpid"]);
    let crate::projections::discussion::DiscussionHostCommand::Action(like) =
        crate::projections::discussion::resolve_discussion_action(
            &crate::bindings::ui_intents::DiscussionActionOp::ToggleLike {
                rpid: first_rpid,
                liked: true,
            },
            &entry,
            &comments,
            &json!({"status": "authenticated", "user": {"id": 1}}),
            None,
            None,
            &[],
        )
    else {
        panic!("expected comments.like action");
    };
    assert!(
        matches!(&like, Action::Run("comments.like", v) if v["oidStr"] == "1029384756192837466")
    );
    execute(&host, &like).await;
    let disabled = Route::new("comments", json!({"oidStr":"120002","replyType":17}));
    assert!(
        load(&host, &disabled)
            .await
            .unwrap_err()
            .contains("关闭评论区")
    );
}

#[tokio::test]
async fn dynamic_articles_profiles_live_and_collections_are_navigable() {
    let (_dir, host) = fixture().await;
    let feed_route = Route::new("following", json!({"feedType":"all","hostMid":"19001"}));
    let feed = load(&host, &feed_route).await.unwrap();
    let auth = json!({"status": "authenticated", "user": {"id": 1}});
    let full = items(&feed.extra["dynamics"])
        .iter()
        .find_map(|d| {
            let id = d["id"]
                .as_str()
                .map(str::to_owned)
                .unwrap_or_else(|| d["id"].to_string());
            match crate::projections::following::resolve_following_action(
                &crate::bindings::ui_intents::FollowingActionOp::DynamicCard(
                    crate::bindings::ui_intents::DynamicCardOp::OpenDynamic { dynamic_id: id },
                ),
                &feed_route,
                &feed,
                &auth,
            ) {
                Action::Go(r) if matches!(r.name, "dynamic" | "article") => Some(r),
                _ => None,
            }
        })
        .expect("阅读全文");
    let article = load(&host, &full).await.unwrap();
    let pic_action = crate::projections::dynamic::resolve_dynamic_action(
        &crate::bindings::ui_intents::DynamicActionOp::OpenImage {
            index: 0,
            orig: false,
        },
        &full,
        &article,
        &auth,
    );
    assert!(
        matches!(pic_action, Action::Go(r) if r.name == "image" && !s(&r.params["url"]).is_empty())
    );
    let has_pgc = items(&feed.extra["dynamics"]).iter().any(|d| {
        let id = d["id"]
            .as_str()
            .map(str::to_owned)
            .unwrap_or_else(|| d["id"].to_string());
        matches!(
            crate::projections::following::resolve_following_action(
                &crate::bindings::ui_intents::FollowingActionOp::DynamicCard(
                    crate::bindings::ui_intents::DynamicCardOp::OpenDynamicAttachment {
                        dynamic_id: id,
                        attachment_index: 0,
                        orig: false,
                    },
                ),
                &feed_route,
                &feed,
                &auth,
            ),
            Action::Go(r) if r.name == "detail" && r.params["videoId"] == "ep216794"
        )
    });
    assert!(has_pgc);
    let live_route = Route::new("live", json!({"parentAreaId":2,"areaId":86}));
    let live = load(&host, &live_route).await.unwrap();
    let first_room_id = live.extra["items"][0]["roomId"].as_u64().unwrap();
    let crate::projections::live::LiveHostCommand::Action(Action::Go(room)) =
        crate::projections::live::resolve_live_action(
            &crate::bindings::ui_intents::LiveActionOp::OpenRoom {
                room_id: first_room_id,
            },
            &live_route,
            &live,
            &json!({"status": "guest"}),
            &crate::playback::Status::default(),
            false,
        )
    else {
        panic!("missing live open room action")
    };
    let room = load(&host, &room).await.unwrap();
    assert!(matches!(
        hero(&room).action,
        Action::Live {
            room_id: 400086,
            ..
        }
    ));
    let space_route = Route::new("space", json!({"mid":10001,"tab":"collections"}));
    let space = load(&host, &space_route).await.unwrap();
    let Action::Go(collection) = crate::projections::space::resolve_space_action(
        &crate::bindings::ui_intents::SpaceActionOp::OpenFolder { index: 0 },
        &space_route,
        &space,
        &auth,
    ) else {
        panic!("expected collection route");
    };
    assert_eq!(collection.name, "collection");
    assert_eq!(cards(&load(&host, &collection).await.unwrap()).len(), 3);
    let Action::Replace(blocked) = crate::projections::space::resolve_space_action(
        &crate::bindings::ui_intents::SpaceActionOp::SelectTab { tab: "videos" },
        &space_route,
        &space,
        &auth,
    ) else {
        panic!("expected space videos tab");
    };
    assert_eq!(blocked.params["mid"], 10001);
    run(
        &host,
        "blocklist.addUp",
        json!({"mid":10001,"name":"音乐现场"}),
    )
    .await
    .unwrap();
    let creator = load(&host, &blocked).await.unwrap();
    let unblock = crate::projections::space::resolve_space_action(
        &crate::bindings::ui_intents::SpaceActionOp::ToggleBlock {
            mid: "10001".into(),
            block: false,
        },
        &blocked,
        &creator,
        &auth,
    );
    assert!(
        matches!(unblock, Action::Run("blocklist.removeUp", v) if v["mid"] == 10001),
        "取消屏蔽"
    );
    let stale = Route::new("space", json!({"mid":10002,"tab":"videos"}));
    let stale_unblock = crate::projections::space::resolve_space_action(
        &crate::bindings::ui_intents::SpaceActionOp::ToggleBlock {
            mid: "10001".into(),
            block: false,
        },
        &stale,
        &creator,
        &auth,
    );
    assert_eq!(stale_unblock, Action::None);
    call(
        &host,
        "blocklist.addKeyword",
        json!({"pattern":"live$","isRegex":true}),
    )
    .await
    .unwrap();
    let home = load(&host, &Route::root("home")).await.unwrap();
    assert!(
        cards(&home)
            .iter()
            .all(|c| !c.title.to_lowercase().ends_with("live")
                && route(&c.action).params["authorId"] != "10001")
    );
}

#[tokio::test]
async fn hidden_results_keep_source_totals_and_next_page() {
    let (_dir, host) = fixture().await;
    for mid in [10001, 20088] {
        run(
            &host,
            "blocklist.addUp",
            json!({"mid":mid,"name":"屏蔽测试"}),
        )
        .await
        .unwrap();
    }
    call(
        &host,
        "blocklist.addKeyword",
        json!({"pattern":"吉他","isRegex":false}),
    )
    .await
    .unwrap();
    let users = load(
        &host,
        &Route::new("search", json!({"query":"现场","tab":"user"})),
    )
    .await
    .unwrap();
    assert_eq!(users.extra["total"], 3);
    assert_eq!(items(&users.extra["items"]).len(), 2);
    let program = crate::script::Script::new().unwrap().program();
    let mut media_images = crate::bindings::media_image::MediaImageStore::new();
    let projected = crate::projections::search::search_page_projection(
        &program,
        &Route::new("search", json!({"query":"现场","tab":"user"})),
        &users,
        "现场",
        false,
        false,
        false,
        false,
        true,
        true,
        0.,
        false,
        0.,
        &mut media_images,
    );
    let visible: Vec<_> = projected["users"]
        .as_array()
        .unwrap()
        .iter()
        .map(|u| num(&u["mid"]))
        .collect();
    assert_eq!(visible.len(), 2);
    assert!(!visible.contains(&10001));
    let live = load(
        &host,
        &Route::new("search", json!({"query":"直播","tab":"live"})),
    )
    .await
    .unwrap();
    assert_eq!(live.extra["total"], 2);
    assert!(items(&live.extra["items"]).is_empty());
    assert!(live.clips.is_none());
    call(
        &host,
        "blocklist.addKeyword",
        json!({"pattern":".+","isRegex":true}),
    )
    .await
    .unwrap();
    let hidden = load(&host, &Route::new("search", json!({"query":"现场"})))
        .await
        .unwrap();
    assert!(items(&hidden.extra["items"]).is_empty());
    assert!(hidden.cards().is_empty() && hidden.issues.is_empty());
    assert_eq!(hidden.next.unwrap().params["cursor"], "page-2");
}

#[tokio::test]
async fn follow_groups_preserve_special_ids_and_protect_system_groups() {
    use crate::bindings::ui_intents::GroupsActionOp;
    use crate::projections::groups::resolve_groups_action;

    let (_dir, host) = fixture().await;
    let root_route = Route::root("groups");
    let initial = load(&host, &root_route).await.unwrap();
    let all: Vec<Route> = items(&initial.extra["groups"])
        .iter()
        .map(|tag| {
            let tag_id = tag["tagId"].as_i64().unwrap();
            let Action::Go(r) =
                resolve_groups_action(&GroupsActionOp::OpenGroup { tag_id }, &root_route, &initial)
            else {
                panic!("expected groups route for {tag_id}");
            };
            assert_eq!(r.name, "groups");
            assert_eq!(r.params["tagId"], tag["tagId"]);
            r
        })
        .collect();
    assert_eq!(all.len(), 3);
    // System groups (tagId <= 0) must be protected from delete/rename.
    let mut allowed_deletes = Vec::new();
    for tag in items(&initial.extra["groups"]) {
        let tag_id = tag["tagId"].as_i64().unwrap();
        if let Action::Run("relation.deleteTag", v) = resolve_groups_action(
            &GroupsActionOp::DeleteGroup { tag_id },
            &root_route,
            &initial,
        ) {
            allowed_deletes.push(v["tagId"].clone());
        }
    }
    assert_eq!(allowed_deletes, vec![json!(101)]);
    let special = load(&host, &all[0]).await.unwrap();
    assert_eq!(special.extra["items"][0]["mid"], "10001");
    let Action::Go(assign) = resolve_groups_action(
        &GroupsActionOp::OpenAssign {
            mid: "10001".into(),
        },
        &all[0],
        &special,
    ) else {
        panic!("expected assign route");
    };
    let selected = load(&host, &assign).await.unwrap();
    assert_eq!(selected.extra["tagIds"], json!([-10, 101]));
    let save = resolve_groups_action(
        &GroupsActionOp::SetUserTags {
            fid: "10001".into(),
            tag_ids: vec![-10],
        },
        &assign,
        &selected,
    );
    assert!(
        matches!(&save, Action::Run("relation.setUserTags", p) if p["tagIds"] == json!([-10]) && p["fid"] == 10001)
    );
    execute(&host, &save).await;
    let updated = load(&host, &assign).await.unwrap();
    assert_eq!(updated.extra["tagIds"], json!([-10]));
    let save = resolve_groups_action(
        &GroupsActionOp::SetUserTags {
            fid: "10001".into(),
            tag_ids: vec![0],
        },
        &assign,
        &updated,
    );
    assert!(matches!(&save, Action::Run("relation.setUserTags", p) if p["tagIds"] == json!([0])));
    execute(&host, &save).await;
    assert_eq!(
        load(&host, &assign).await.unwrap().extra["tagIds"],
        json!([0])
    );
    let members = load(&host, &all[1]).await.unwrap();
    assert_eq!(items(&members.extra["items"]).len(), 2);
    run(&host, "relation.createTag", json!({"name":"我的分组"}))
        .await
        .unwrap();
    let changed = load(&host, &root_route).await.unwrap();
    let id = &changed.extra["groups"][3]["tagId"];
    run(
        &host,
        "relation.renameTag",
        json!({"tagId":id,"name":"重命名"}),
    )
    .await
    .unwrap();
    let changed = load(&host, &Route::root("groups")).await.unwrap();
    assert_eq!(changed.extra["groups"][3]["name"], "重命名");
    run(&host, "relation.deleteTag", json!({"tagId":id}))
        .await
        .unwrap();
    let original = load(&host, &Route::root("groups")).await.unwrap();
    assert_eq!(original.extra["groups"], initial.extra["groups"]);
}

#[tokio::test]
async fn detail_keeps_independent_results_when_comments_fail_or_are_hidden() {
    let (_dir, host) = fixture().await;
    call(
        &host,
        "settings.update",
        json!({"showVideoChapters":true,"showComments":false}),
    )
    .await
    .unwrap();
    let route = Route::new(
        "detail",
        json!({"videoId":"BV1FIXTURE001","tab":"summary","focusRpid":"900001"}),
    );
    let mut entry = load(&host, &route).await.unwrap();
    assert_eq!(entry.extra["summary"]["status"], "available");
    assert_eq!(
        entry.extra["summary"]["outline"][0]["partOutline"][1]["timestamp"],
        75
    );
    let focused = detail_supplement(&host, &route, &entry.extra)
        .await
        .unwrap();
    assert_eq!(focused["comments"]["pinned"]["rpid"], 900001);
    entry.extra["detail"]["aid"] = json!(120002);
    let disabled = detail_supplement(&host, &route, &entry.extra)
        .await
        .unwrap();
    assert!(s(&disabled["commentsError"]).contains("关闭评论区"));
    assert!(disabled["comments"].is_null());
    assert!(!items(&disabled["related"]).is_empty());
    assert!(!items(&disabled["chapters"]).is_empty());
}

#[tokio::test]
async fn resume_prefers_a_recent_local_seek_and_respects_explicit_links() {
    let (_dir, host) = fixture().await;
    call(
        &host,
        "settings.update",
        json!({"syncCloudHistory":true,"resumePlayback":true}),
    )
    .await
    .unwrap();
    let id = "BV1FIXTURE001";
    call(
        &host,
        "history.upsert",
        json!({"videoId":id,"partId":"1002","positionMs":12_000}),
    )
    .await
    .unwrap();
    let (_, direct) = search_jump(&host, id).await.unwrap().unwrap();
    let r = route(&direct);
    let mut entry = load(&host, r).await.unwrap();
    // Fresh local seek (< 60s) immediately wins without blocking detail() on video.cloudProgress.
    assert!(entry.extra["cloudProgress"].is_null());
    assert_eq!(entry.extra["progressChecked"], true);
    assert_eq!(entry.extra["cloudResumePending"], false);
    assert_eq!(entry.extra["relationLoaded"], false);
    assert!(
        matches!(&hero(&entry).action,Action::Play{part_id,start_ms:12_000,..} if part_id == "1002")
    );
    // The sample server reports an 88 s progress point, longer than its
    // synthetic 60 s parts. Give the first part a duration where it is valid.
    entry.extra["detail"]["parts"][0]["durationMs"] = json!(180_000);
    let fresh = detail_supplement(&host, r, &entry.extra).await.unwrap();
    assert_eq!(fresh["partId"], "1002");
    assert_eq!(fresh["relationLoaded"], true);
    assert!(fresh["detail"]["relation"].is_object());
    entry.extra["resume"]["watchedAt"] = json!(1);
    let stale = detail_supplement(&host, r, &entry.extra).await.unwrap();
    apply_detail_supplement(&mut entry, stale);
    // The initial play decision is stable even when the local seek ages out.
    assert_eq!(entry.extra["partId"], "1002");
    assert!(
        matches!(&hero(&entry).action,Action::Play{part_id,start_ms:12_000,..} if part_id == "1002")
    );
    // Only a new playback request may use an aged-out seek. Exercise the
    // real TS plan, media resolver and page commit, not a panel re-evaluation.
    let mut data = fetch_detail(&host, r).await.unwrap();
    data.data["parts"][0]["durationMs"] = json!(180_000);
    data.previous["watchedAt"] = json!(1);
    let mut entry = data
        .present(&crate::script::Script::new().unwrap().program())
        .unwrap();
    let mut payload = json!({
        "videoId":id, "partId":entry.extra["partId"], "startMs":entry.extra["startMs"],
        "cloudResume":build_cloud_resume_payload(&entry.extra),
    });
    let (lease, outcome) = crate::media::resolve_media_with_cloud_resume(&host, &mut payload)
        .await
        .unwrap();
    let outcome = outcome.unwrap();
    assert!(crate::media::apply_cloud_resume(&mut entry, &outcome));
    assert!(!crate::media::apply_cloud_resume(&mut entry, &outcome));
    drop(lease);
    assert_eq!(entry.extra["cloudProgress"]["positionMs"], 88_000);
    assert_eq!(entry.extra["partId"], "1000");
    assert!(
        matches!(&hero(&entry).action,Action::Play{part_id,start_ms:88_000,..} if part_id == "1000")
    );
    let explicit = Route::new("detail", json!({"videoId":id,"startMs":0}));
    let mut restart = load(&host, &explicit).await.unwrap();
    let extra = detail_supplement(&host, &explicit, &restart.extra)
        .await
        .unwrap();
    apply_detail_supplement(&mut restart, extra);
    assert!(restart.extra["cloudProgress"].is_null());
    assert!(
        matches!(&hero(&restart).action,Action::Play{part_id,start_ms:0,..} if part_id=="1000")
    );
    for pos in [4_999, 50_000] {
        call(
            &host,
            "history.upsert",
            json!({"videoId":id,"partId":"1001","positionMs":pos}),
        )
        .await
        .unwrap();
        let fresh = load(&host, r).await.unwrap();
        assert_eq!(fresh.extra["partId"], "1000");
        assert_eq!(fresh.extra["startMs"], 0);
        assert_eq!(fresh.extra["cloudResumePending"], true);
    }
}

#[tokio::test]
async fn resolve_media_with_cloud_resume_runs_concurrently_and_preserves_dirty_relation() {
    let (_dir, host) = fixture().await;
    call(
        &host,
        "settings.update",
        json!({"syncCloudHistory":true,"resumePlayback":true}),
    )
    .await
    .unwrap();
    let id = "BV1FIXTURE001";
    let r = Route::new("detail", json!({"videoId": id}));
    // Feed the fixture's 88s cloud position an eligible duration before
    // computing the plan. A stale position on P2 should yield to cloud P1.
    let mut data = fetch_detail(&host, &r).await.unwrap();
    data.data["parts"][0]["durationMs"] = json!(180_000);
    data.previous = json!({"partId":"1001","positionMs":12000,"watchedAt":1});
    let mut entry = data
        .present(&crate::script::Script::new().unwrap().program())
        .unwrap();
    assert_eq!(entry.extra["cloudResumePending"], true);
    assert_eq!(entry.extra["partId"], "1001");
    assert_eq!(entry.extra["relationLoaded"], false);
    assert!(entry.extra["detail"]["relation"].is_null());
    let mut play_payload = json!({
        "videoId": id, "partId": "1001", "startMs": 12_000, "quality": 64,
        "cloudResume": build_cloud_resume_payload(&entry.extra),
    });
    let (lease, cloud_res) =
        crate::media::resolve_media_with_cloud_resume(&host, &mut play_payload)
            .await
            .expect("media resolve failed");
    let source = json!({"sourceId":lease.info["sourceId"]});
    assert!(
        call(&host, "media.getSourceIdentity", source.clone())
            .await
            .is_ok()
    );
    drop(lease);
    assert!(
        call(&host, "media.getSourceIdentity", source)
            .await
            .is_err()
    );
    let cr = cloud_res.expect("cloud resume resolved");
    assert_eq!(cr.part_id, "1000");
    assert_eq!(cr.start_ms, 88_000);
    assert!(cr.part_changed);
    assert_eq!(cr.cloud_progress["positionMs"], 88_000);
    assert_eq!(play_payload["partId"], "1000");
    assert_eq!(play_payload["startMs"], 88_000);
    assert!(play_payload.get("cloudResume").is_none());

    // If user mutated relation before supplement arrives, apply_detail_supplement must preserve it!
    let supplement = detail_supplement(&host, &r, &entry.extra).await.unwrap();
    assert_eq!(supplement["detail"]["relation"]["liked"], false);
    entry.extra["detail"]["relation"]["liked"] = json!(true);
    entry.extra["_relationDirty"] = json!(true);
    assert!(supplement["cloudProgress"].is_null());
    let mut other = entry.clone();
    other.extra["_cloudPlan"]["requestId"] = json!(0);
    assert!(!crate::media::apply_cloud_resume(&mut other, &cr));
    assert!(crate::media::apply_cloud_resume(&mut entry, &cr));
    entry.extra["chapters"] = json!([{"fromMs":19000}]);
    apply_detail_supplement(&mut entry, supplement);
    assert_eq!(entry.extra["partId"], "1000");
    assert_eq!(entry.extra["startMs"], 88_000);
    assert_eq!(entry.extra["chapters"][0]["fromMs"], 19000);
    assert_eq!(entry.extra["cloudProgress"]["positionMs"], 88_000);
    assert_eq!(entry.extra["detail"]["relation"]["liked"], true);
    assert_eq!(entry.extra["detail"]["relation"]["coined"], 0);
}

#[tokio::test]
#[ignore = "requires live Bilibili access"]
async fn anonymous_real_media_keeps_its_identity_across_gateway_sessions() {
    // The gateway intentionally reuses a URL for identical upstream images
    // in one session. Two independent gateways guarantee different real
    // resource URLs without rewriting the image or its media identity.
    let dir = tempfile::tempdir().unwrap();
    let config = |name: &str| HostConfig {
        platform: "desktop".into(),
        data_dir: dir.path().join(name),
        source_mode: Some("bilibili".into()),
    };
    let listing = NativeHost::new(config("listing")).await.unwrap();
    let detail = NativeHost::new(config("detail")).await.unwrap();
    for source in [
        Route::root("home"),
        Route::new("search", json!({"query":"吉他"})),
    ] {
        let page = load(&listing, &source).await.unwrap();
        let item = &cards(&page)[0];
        let target = route(&item.action);
        let entry = load(&detail, target).await.unwrap();
        assert_eq!(entry.extra["detail"]["bvid"], target.params["videoId"]);
        assert_ne!(item.cover, hero(&entry).cover);
        for url in [&item.cover, &hero(&entry).cover] {
            let response = reqwest::get(url).await.unwrap().error_for_status().unwrap();
            assert!(response.bytes().await.unwrap().len() > 64);
        }
    }
}

#[test]
fn comment_retry_is_bounded_to_transient_network_errors() {
    for e in [
        "timeout",
        "加载超时，请重试",
        "502 Bad Gateway",
        "connection reset by peer",
    ] {
        assert!(transient_page_error(e));
    }
    for e in [
        "403 forbidden",
        "429",
        "-352 风控",
        "已关闭评论",
        "请先登录",
        "参数错误",
        "加载过于频繁",
    ] {
        assert!(!transient_page_error(e));
    }
}

#[tokio::test]
async fn comments_emotes_and_live_tabs_avoid_redundant_reloads() {
    let (_dir, host) = fixture().await;
    let comments = load(
        &host,
        &Route::new("comments", json!({"videoId":"BV1FIXTURE001"})),
    )
    .await
    .unwrap();
    assert!(comments.extra["comments"]["items"].is_array());
    let live_route = Route::new("live", json!({"parentAreaId":2,"areaId":86}));
    let live = load(&host, &live_route).await.unwrap();
    let crate::projections::live::LiveHostCommand::Action(Action::Replace(followed)) =
        crate::projections::live::resolve_live_action(
            &crate::bindings::ui_intents::LiveActionOp::SelectTab { tab: "followed" },
            &live_route,
            &live,
            &json!({"status": "guest"}),
            &crate::playback::Status::default(),
            false,
        )
    else {
        panic!("missing 我的关注 action")
    };
    assert_eq!(followed.params["tab"], "followed");
    assert!(followed.params["parentAreaId"].is_null());
    assert!(followed.params["areaId"].is_null());
    assert!(
        load(&host, &Route::root("image"))
            .await
            .unwrap()
            .has_projection()
            == false
    );
}

#[tokio::test]
async fn social_feed_categories_and_profile_reuse_use_the_production_owner() {
    let (_dir, host) = fixture().await;
    let owner = crate::script::Script::new().unwrap().program();
    let draw = Route::new("following", json!({"feedType":"draw","hostMid":"10001"}));
    let feed = super::load(
        &host,
        &draw,
        plan(&owner, &draw, &Value::Null, Default::default()),
        &owner,
    )
    .await
    .unwrap();
    let kinds: Vec<_> = items(&feed.extra["dynamics"])
        .iter()
        .map(|v| s(&v["kind"]))
        .collect();
    assert_eq!(kinds, ["draw", "word"]);
    let dyn_with_19 = items(&feed.extra["dynamics"])
        .iter()
        .find(|d| d["commentCount"] == 19)
        .expect("评论 19");
    let dyn_id_19 = dyn_with_19["id"]
        .as_str()
        .map(str::to_owned)
        .unwrap_or_else(|| dyn_with_19["id"].to_string());
    let Action::Go(album) = crate::projections::following::resolve_following_action(
        &crate::bindings::ui_intents::FollowingActionOp::DynamicCard(
            crate::bindings::ui_intents::DynamicCardOp::OpenDynamicComments {
                dynamic_id: dyn_id_19,
            },
        ),
        &draw,
        &feed,
        &json!({"status": "authenticated", "user": {"id": 1}}),
    ) else {
        panic!("expected comments route for 评论 19");
    };
    assert_eq!(album.name, "comments");
    assert_eq!(
        album.params,
        json!({"replyType":11,"oidStr":"300011","authorMid":feed.extra["dynamics"][0]["authorMid"],"commentCount":19})
    );
    let mut relation = Route::new(
        "space",
        json!({
            "mid":"10001","tab":"followings","_profile":{"mid":10001,"name":"伪造的路由资料"}
        }),
    );
    let first = super::load(
        &host,
        &relation,
        plan(
            &owner,
            &relation,
            &Value::Null,
            ReadResources {
                profile: json!({"mid":10001,"name":"缓存资料"}),
                ..Default::default()
            },
        ),
        &owner,
    )
    .await
    .unwrap();
    assert_eq!(first.extra["profile"]["name"], "缓存资料");
    relation.params["mid"] = json!(999999);
    let other = super::load(
        &host,
        &relation,
        plan(
            &owner,
            &relation,
            &Value::Null,
            ReadResources {
                profile: json!({"mid":10001,"name":"缓存资料"}),
                ..Default::default()
            },
        ),
        &owner,
    )
    .await
    .unwrap();
    assert_eq!(other.extra["profile"]["mid"], "999999");
    assert_eq!(other.extra["privacyHidden"], true);
    assert!(other.next.is_none());
}

#[tokio::test]
async fn dynamic_invalid_article_subject_cannot_borrow_the_list_comment_id() {
    let (_dir, host) = fixture().await;
    let owner = crate::script::Script::new().unwrap().program();
    let route = Route::new(
        "dynamic",
        json!({"dynamicId":"dyn-draw-2","commentIdStr":"300011","commentType":11,"kind":"draw","liked":true}),
    );
    let mut page = super::load(
        &host,
        &route,
        plan(&owner, &route, &Value::Null, Default::default()),
        &owner,
    )
    .await
    .unwrap();
    let projection = discussion_input(&route, &page.extra);
    assert!(projection["articleOid"].is_null());
    assert!(!projection.to_string().contains("dyn-draw-2"));
    let query = comment_query(&owner, &route, &page.extra).unwrap();
    assert!(!query.enabled && query.target.is_none());
    let extra = dynamic_supplement(&host, &route, &page.extra, query)
        .await
        .unwrap();
    assert!(extra["comments"].is_null());
    page.extra["article"]["commentIdStr"] = Value::Null;
    page.extra["article"]["commentType"] = Value::Null;
    let query = comment_query(&owner, &route, &page.extra).unwrap();
    assert_eq!(
        query.target,
        Some(json!({"oidStr":"300011","replyType":11}))
    );
}

#[tokio::test]
async fn social_album_comments_keep_identity_and_never_replace_article_mutations() {
    let (_dir, host) = fixture().await;
    let owner = crate::script::Script::new().unwrap().program();
    let route = Route::new(
        "dynamic",
        json!({
            "dynamicId":"1111","replyType":11,"oidStr":"9876543210123456789",
            "focusRootRpid":900002,"focusRpid":900003,"cookie":"private",
            "commentOffset":"/private/opaque-token","url":"https://private.invalid",
        }),
    );
    let mut page = super::load(
        &host,
        &route,
        plan(&owner, &route, &Value::Null, Default::default()),
        &owner,
    )
    .await
    .unwrap();
    let projection = discussion_input(&route, &page.extra);
    assert!(!projection.to_string().contains("private"));
    assert_eq!(projection["oid"], "9876543210123456789");
    let query = comment_query(&owner, &route, &page.extra).unwrap();
    let extra = dynamic_supplement(&host, &route, &page.extra, query)
        .await
        .unwrap();
    page.extra["article"]["liked"] = json!(true);
    apply_dynamic_supplement(&mut page, extra);
    assert_eq!(page.extra["article"]["id"], "1111");
    assert_eq!(page.extra["article"]["liked"], true);
    assert_eq!(page.extra["comments"]["oidStr"], "9876543210123456789");
    assert_eq!(page.extra["comments"]["replyType"], 11);
}

#[tokio::test]
async fn detail_widgets_bind_download_part_and_release_stale_summary() {
    let (_dir, host) = fixture().await;
    let route = Route::new(
        "detail",
        json!({"videoId":"BV1FIXTURE002","partId":"1002","tab":"download","quality":64,"page":2}),
    );
    let page = load(&host, &route).await.unwrap();
    assert!(page.poster.is_some() && page.cards().is_empty() && page.issues.is_empty());
    let queue = crate::queue::Queue::new(host.clone(), tokio::runtime::Handle::current());
    for audio_only in [false, true] {
        let cmd = crate::projections::watch::resolve_watch_action(
            &crate::bindings::ui_intents::WatchActionOp::StartInlineDownload {
                quality: 64,
                audio_only,
            },
            &route,
            &page,
            &json!({"status": "authenticated", "user": {"id": 1}}),
            &queue,
            0,
            false,
        );
        assert_eq!(
            cmd,
            crate::projections::watch::WatchHostCommand::StartInlineDownload {
                quality: 64,
                audio_only,
            }
        );
    }
    let route = Route::new("detail", json!({"videoId":"BV1FIXTURE002","tab":"summary"}));
    let data = fetch_detail(&host, &route).await.unwrap();
    let mut page = data
        .present(&crate::script::Script::new().unwrap().program())
        .unwrap();
    let request = DetailEvent::panel_request(&page).unwrap();
    let panel = detail_panel(&host, request).await;
    page.extra["partId"] = json!("1002");
    assert!(!DetailEvent::merge_panel(&mut page, panel));
    assert!(page.extra["summary"].is_null());
    let applied = load(&host, &route).await.unwrap();
    assert!(applied.extra["summary"].is_object());
    assert!(DetailEvent::panel_request(&applied).is_none());
}
