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
            let panel = detail_panel(host, request).await?;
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
    p.blocks
        .iter()
        .find_map(|block| match block {
            Block::Grid(cards) => Some(cards.as_slice()),
            _ => None,
        })
        .expect("missing media grid")
}

fn hero(p: &Page) -> &Card {
    let Block::Hero(hero) = &p.blocks[0] else {
        panic!("missing media cover")
    };
    hero
}

fn controls(p: &Page) -> impl Iterator<Item = &Button> {
    p.blocks.iter().flat_map(|block| match block {
        Block::Buttons(items) | Block::Row { buttons: items, .. } => items.as_slice(),
        _ => &[],
    })
}

fn action<'a>(p: &'a Page, label: &str) -> &'a Action {
    &controls(p)
        .find(|b| b.label.starts_with(label))
        .unwrap_or_else(|| panic!("missing {label} on {}", p.title))
        .action
}

fn route(a: &Action) -> &Route {
    match a {
        Action::Go(r) | Action::Replace(r) => r,
        _ => panic!("expected navigation, got {a:?}"),
    }
}

fn row_routes(p: &Page) -> impl Iterator<Item = &Route> {
    p.blocks.iter().filter_map(|block| match block {
        Block::Row {
            action: Action::Go(r),
            ..
        } => Some(r),
        _ => None,
    })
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
    let day = crate::search_ui::click(first.next.as_ref().unwrap(), "一天内");
    let narrowed = route(&day);
    assert!(narrowed.params["cursor"].is_null() && narrowed.params["page"].is_null());
    let reset_action = crate::search_ui::click(narrowed, "重置筛选");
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
        let section = load(&host, route(&crate::search_ui::click(&query, label)))
            .await
            .unwrap();
        let dest = if target == "live" {
            route(&cards(&section)[0].action)
        } else {
            row_routes(&section).next().unwrap()
        };
        assert_eq!(dest.name, target);
        assert!(dest.params["_search"].is_object());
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
        let target = row_routes(&page).next().unwrap();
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
    assert!(matches!(action(&first, "投币"), Action::Confirm(..)));
    execute(&host, action(&first, "点赞")).await;
    execute(&host, action(&first, "稍后再看")).await;
    let selected = route(action(&first, "P3"));
    let part = load(&host, selected).await.unwrap();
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
    assert!(row_routes(&pgc).any(|r| r.params["videoId"] == "ep216795"));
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
    let list = route(action(&first, "查看 1 条回复"));
    let thread = load(&host, list).await.unwrap();
    let Action::Input { submit, .. } = action(&thread, "回复楼主") else {
        panic!()
    };
    let Action::Run(method, payload) = submit.as_ref() else {
        panic!()
    };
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
    let feed = load(&host, &Route::new("following", json!({"feedType":"all"})))
        .await
        .unwrap();
    let entry = route(action(&feed, "评论 45"));
    assert_eq!(entry.params["oidStr"], "1029384756192837466");
    let comments = load(&host, entry).await.unwrap();
    assert_eq!(comments.extra["comments"]["replyType"], 17);
    let like = action(&comments, "赞 ");
    assert!(matches!(like,Action::Run("comments.like",v) if v["oidStr"]=="1029384756192837466"));
    execute(&host, like).await;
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
    let feed = load(
        &host,
        &Route::new("following", json!({"feedType":"all","hostMid":"19001"})),
    )
    .await
    .unwrap();
    let article = load(&host, route(action(&feed, "阅读全文"))).await.unwrap();
    assert!(
        article
            .blocks
            .iter()
            .any(|b| matches!(b,Block::Hero(c) if !c.cover.is_empty()))
    );
    assert!(feed.blocks.iter().any(|block|matches!(block,Block::Grid(grid) if grid.iter().any(|c|route(&c.action).params["videoId"]=="ep216794"))));
    let live = load(
        &host,
        &Route::new("live", json!({"parentAreaId":2,"areaId":86})),
    )
    .await
    .unwrap();
    let room = load(&host, route(&cards(&live)[0].action)).await.unwrap();
    assert!(matches!(
        hero(&room).action,
        Action::Live {
            room_id: 400086,
            ..
        }
    ));
    let space = load(
        &host,
        &Route::new("space", json!({"mid":10001,"tab":"collections"})),
    )
    .await
    .unwrap();
    let collection = row_routes(&space).find(|r| r.name == "collection").unwrap();
    assert_eq!(cards(&load(&host, collection).await.unwrap()).len(), 3);
    let blocked = route(action(&space, "投稿")).clone();
    run(
        &host,
        "blocklist.addUp",
        json!({"mid":10001,"name":"音乐现场"}),
    )
    .await
    .unwrap();
    let creator = load(&host, &blocked).await.unwrap();
    assert!(controls(&creator).any(|b| b.label == "取消屏蔽"));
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
    assert_eq!(row_routes(&users).count(), 2);
    assert!(row_routes(&users).all(|r| num(&r.params["mid"]) != 10001));
    let live = load(
        &host,
        &Route::new("search", json!({"query":"直播","tab":"live"})),
    )
    .await
    .unwrap();
    assert_eq!(live.extra["total"], 2);
    assert!(items(&live.extra["items"]).is_empty());
    assert!(!live.blocks.iter().any(|b| matches!(b, Block::Grid(_))));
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
    assert!(!hidden.blocks.iter().any(|b| matches!(b, Block::Empty(_))));
    assert_eq!(hidden.next.unwrap().params["cursor"], "page-2");
}

#[tokio::test]
async fn follow_groups_preserve_special_ids_and_protect_system_groups() {
    let (_dir, host) = fixture().await;
    let initial = load(&host, &Route::root("groups")).await.unwrap();
    let all: Vec<_> = row_routes(&initial).collect();
    assert_eq!(all.len(), 3);
    assert_eq!(controls(&initial).filter(|b| b.label == "删除").count(), 1);
    let special = load(&host, all[0]).await.unwrap();
    assert_eq!(special.extra["items"][0]["mid"], "10001");
    let assign = route(action(&special, "设置分组"));
    let selected = load(&host, assign).await.unwrap();
    assert_eq!(selected.extra["tagIds"], json!([-10, 101]));
    // Group checkbox toggles must emit local ui.control (never Action::Replace)
    // so checking a box updates immediately without a blank screen or RPC.
    let Action::Run("ui.control", toggled_params) = action(&selected, "音乐现场") else {
        panic!(
            "expected ui.control toggle, got {:?}",
            action(&selected, "音乐现场")
        );
    };
    assert_eq!(toggled_params["kind"], "tagSelection");
    assert_eq!(toggled_params["ids"], json!([-10]));
    let toggled = load(
        &host,
        &Route::new(
            assign.name,
            merge(
                &assign.params,
                json!({"selectedTagIds":toggled_params["ids"]}),
            ),
        ),
    )
    .await
    .unwrap();
    assert_eq!(
        action(&toggled, "取消"),
        &Action::Run("ui.control", json!({"kind":"tagSelection","ids":null}))
    );
    let save = action(&toggled, "保存");
    assert!(
        matches!(save,Action::Run("relation.setUserTags",payload) if payload["tagIds"] == json!([-10]))
    );
    execute(&host, save).await;
    let updated = load(&host, assign).await.unwrap();
    assert_eq!(updated.extra["tagIds"], json!([-10]));
    let Action::Run("ui.control", reset_params) = action(&updated, "默认分组") else {
        panic!(
            "expected ui.control reset, got {:?}",
            action(&updated, "默认分组")
        );
    };
    assert_eq!(reset_params["kind"], "tagSelection");
    assert_eq!(reset_params["ids"], json!([]));
    let reset = load(
        &host,
        &Route::new(
            assign.name,
            merge(
                &assign.params,
                json!({"selectedTagIds":reset_params["ids"]}),
            ),
        ),
    )
    .await
    .unwrap();
    execute(&host, action(&reset, "保存")).await;
    assert_eq!(
        load(&host, assign).await.unwrap().extra["tagIds"],
        json!([0])
    );
    let members = load(&host, all[1]).await.unwrap();
    assert_eq!(items(&members.extra["items"]).len(), 2);
    run(&host, "relation.createTag", json!({"name":"我的分组"}))
        .await
        .unwrap();
    let changed = load(&host, &Route::root("groups")).await.unwrap();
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
    assert!(
        !comments
            .blocks
            .iter()
            .any(|b| matches!(b, Block::Buttons(bs) if bs.iter().any(|x| x.label == "表情")))
    );
    let live = load(
        &host,
        &Route::new("live", json!({"parentAreaId":2,"areaId":86})),
    )
    .await
    .unwrap();
    let followed = route(action(&live, "我的关注"));
    assert_eq!(followed.params["tab"], "followed");
    assert!(followed.params["parentAreaId"].is_null());
    assert!(followed.params["areaId"].is_null());
    assert!(
        load(&host, &Route::root("image"))
            .await
            .unwrap()
            .blocks
            .is_empty()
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
    let album = route(action(&feed, "评论 19"));
    assert_eq!(album.params, json!({"replyType":11,"oidStr":"300011"}));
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
