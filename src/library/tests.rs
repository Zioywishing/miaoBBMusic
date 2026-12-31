use super::*;
use miaobb_native_host::{HostConfig, NativeHost};
use tempfile::TempDir;

async fn load(host: &Host, route: &Route) -> Result<Page> {
    super::load(host, route, &controller::fixture_controller()).await
}

async fn run(host: &Host, method: &str, payload: Value) -> Result<String> {
    if method == "settings.update" {
        return call(host, method, payload).await.map(|_| String::new());
    }
    super::run(host, method, payload, &controller::fixture_controller()).await
}

async fn fixture() -> (TempDir, Host) {
    let dir = tempfile::tempdir().unwrap();
    let host = NativeHost::new(HostConfig {
        data_dir: dir.path().into(),
        platform: "desktop".into(),
        source_mode: Some("fixture".into()),
    })
    .await
    .unwrap();
    (dir, host)
}

async fn view(host: &Host, name: &'static str, params: Value) -> Page {
    load(host, &Route::new(name, params)).await.unwrap()
}

fn buttons(p: &Page) -> impl Iterator<Item = &Button> {
    p.folders
        .create
        .iter()
        .chain(p.folders.menu.iter().filter_map(|slot| match slot {
            MenuSlot::Bound(b) => Some(b),
            _ => None,
        }))
        .chain(
            p.folders
                .nodes
                .iter()
                .chain(&p.folders.videos)
                .flat_map(|hit| &hit.buttons),
        )
        .chain(activity_rows(p).flat_map(|(_, hit)| hit.remove.iter()))
}
fn button<'a>(p: &'a Page, label: &str) -> &'a Action {
    &buttons(p)
        .find(|b| b.label == label)
        .unwrap_or_else(|| panic!("Missing {label} on {}", p.title))
        .action
}

fn rows(p: &Page) -> impl Iterator<Item = (&str, &Action)> {
    p.folders
        .nodes
        .iter()
        .chain(&p.folders.videos)
        .map(|hit| (hit.title.as_str(), &hit.open))
        .chain(activity_rows(p).map(|(item, hit)| (s(&item["title"]), &hit.open)))
}
fn shelf_menu(page: &Page, route: Route, name: &str) -> Action {
    let vm = crate::script::Script::new().unwrap().program();
    let mut menus = crate::m4_projection::CardMenus::default();
    let action = match route.name {
        "history" => {
            crate::m4_projection::resolve_history_action(
                &HistoryActionOp::OpenCloudMenu { anchor: None },
                &vm,
                &mut menus,
                &route,
                page,
                true,
            )
            .0
        }
        "later" => {
            crate::m4_projection::resolve_watch_later_action(
                &WatchLaterActionOp::OpenCleanMenu { anchor: None },
                &vm,
                &mut menus,
                &route,
                page,
                true,
            )
            .0
        }
        _ => Action::None,
    };
    match action {
        Action::Menu(buttons) => buttons
            .into_iter()
            .find(|b| b.label == name)
            .map(|b| b.action)
            .unwrap_or_else(|| panic!("Missing menu: {name}")),
        _ => panic!("Missing menu: {name}"),
    }
}

use crate::bindings::media_image::MediaImageStore;
use crate::bindings::ui_intents::{
    DownloadActionOp, FavoritesActionOp, HistoryActionOp, LoginActionOp, SettingsActionOp,
    WatchLaterActionOp,
};
use crate::m2_projection::{
    downloads_projection, login_projection, resolve_download_action, resolve_login_action,
    resolve_settings_action, settings_projection,
};

fn method_of(action: &Action) -> Option<&'static str> {
    match action {
        Action::Run(name, _) => Some(*name),
        Action::Input { submit, .. } | Action::Confirm(_, submit) => method_of(submit),
        _ => None,
    }
}

fn command(actions: &[Action], name: &str) -> Option<Action> {
    actions.iter().find_map(|action| match action {
        Action::Menu(items) => items
            .iter()
            .find(|item| method_of(&item.action) == Some(name))
            .map(|item| item.action.clone()),
        _ if method_of(action) == Some(name) => Some(action.clone()),
        _ => None,
    })
}

fn setting_hits(page: &Page, section: &str) -> Vec<Action> {
    let mut media = MediaImageStore::new();
    let route = Route::new("settings", json!({"section": section}));
    let proj = settings_projection(
        &route,
        &page.extra["auth"],
        &page.extra["settings"],
        page,
        false,
        false,
        false,
        &[],
        &mut media,
    );
    let mut actions = Vec::new();
    match section {
        "appearance" => {
            actions.push(Action::Run("settings.update", json!({"themeMode": "dark"})));
            actions.push(resolve_settings_action(
                &SettingsActionOp::OpenSelectMenu { key: "glassMode" },
                page,
                &page.extra["settings"],
                &[],
            ));
        }
        "content" => {
            actions.push(Action::Run(
                "settings.update",
                json!({"showHomeCategories": true}),
            ));
            actions.push(Action::Run(
                "settings.update",
                json!({"showSearchHistory": false}),
            ));
        }
        "playback" => {
            for key in [
                "preferredVideoQualityWifi",
                "preferredVideoQualityCellular",
                "preferredAudioQuality",
                "preferredLiveQuality",
            ] {
                actions.push(resolve_settings_action(
                    &SettingsActionOp::OpenSelectMenu { key },
                    page,
                    &page.extra["settings"],
                    &[],
                ));
            }
        }
        "storage" => {
            if proj["cacheLabel"].is_string() {
                actions.push(resolve_settings_action(
                    &SettingsActionOp::ClearCache,
                    page,
                    &page.extra["settings"],
                    &[],
                ));
            }
        }
        "backup" => {
            actions.push(resolve_settings_action(
                &SettingsActionOp::ImportBackup,
                page,
                &page.extra["settings"],
                &[],
            ));
            actions.push(resolve_settings_action(
                &SettingsActionOp::ExportBackup,
                page,
                &page.extra["settings"],
                &[],
            ));
        }
        "diagnostics" => {
            if proj["diagnostics"]["ready"] == true {
                actions.push(Action::Run("ui.update.check", json!({})));
                actions.push(resolve_settings_action(
                    &SettingsActionOp::CopyDiagnostics,
                    page,
                    &page.extra["settings"],
                    &[],
                ));
            }
        }
        "blocklist" => {
            if proj["blocklist"]["ready"] == true {
                actions.push(resolve_settings_action(
                    &SettingsActionOp::AddBlockUp { mid: None },
                    page,
                    &page.extra["settings"],
                    &[],
                ));
                actions.push(resolve_settings_action(
                    &SettingsActionOp::AddBlockKeyword {
                        pattern: "test".into(),
                        is_regex: false,
                    },
                    page,
                    &page.extra["settings"],
                    &[],
                ));
            }
        }
        _ => {}
    }
    actions
}

fn login_hit(page: &Page, method: &str) -> Action {
    let mut media = MediaImageStore::new();
    let proj = login_projection(
        &page.extra["auth"],
        &page.extra["settings"],
        page,
        false,
        false,
        &mut media,
    );
    let op = match method {
        "auth.pollQrLogin" => {
            assert_eq!(proj["hasQr"], true, "expected active QR for poll");
            LoginActionOp::PollQr
        }
        "auth.startQrLogin" => LoginActionOp::StartQr,
        "auth.logout" => {
            assert_eq!(proj["status"], "authenticated");
            LoginActionOp::Logout
        }
        other => panic!("unexpected login method {other}"),
    };
    let action = resolve_login_action(&op, page);
    let run = match &action {
        Action::Confirm(_, a) => a.as_ref(),
        _ => &action,
    };
    let Action::Run(_, payload) = run else {
        panic!("unexpected account hit")
    };
    assert_eq!(
        payload["loginGeneration"],
        page.account.generation.unwrap().to_string()
    );
    action
}

fn mounted_downloads(page: &Page) -> Vec<Action> {
    let mut media = MediaImageStore::new();
    let proj = downloads_projection(
        &Route::root("downloads"),
        page,
        false,
        true,
        false,
        &mut media,
    );
    let mut actions = vec![Action::Menu(
        [1u64, 2, 5, 10, 20]
            .into_iter()
            .map(|gb| {
                Button::new(
                    format!("上限 {gb} GB"),
                    resolve_download_action(&DownloadActionOp::SetQuota { quota_gb: gb }, page),
                )
            })
            .collect(),
    )];
    for item in list(&proj["items"]) {
        let id = s(&item["id"]).to_owned();
        if item["operation"] == "play" {
            actions.push(resolve_download_action(
                &DownloadActionOp::Play { id: id.clone() },
                page,
            ));
        }
        if item["removeKind"] == "delete" {
            actions.push(resolve_download_action(&DownloadActionOp::Remove { id }, page));
        } else if item["removeKind"] == "cancel" {
            actions.push(resolve_download_action(&DownloadActionOp::Cancel { id }, page));
        }
    }
    actions
}
fn setting_hit(page: &Page, section: &str, key: &str, value: Value, label: Option<&str>) -> Action {
    let hits = setting_hits(page, section);
    let matches = |action: &Action| matches!(action,Action::Run("settings.update",patch) if patch[key]==value);
    hits.into_iter()
        .find_map(|action| match action {
            Action::Menu(items) => items
                .into_iter()
                .find(|item| Some(item.label.as_str()) == label && matches(&item.action))
                .map(|item| item.action),
            other if label.is_none() && matches(&other) => Some(other),
            _ => None,
        })
        .unwrap_or_else(|| panic!("missing {section}/{key}={value}"))
}

async fn execute(host: &Host, action: &Action) {
    let Action::Run(method, payload) = action else {
        panic!("Unexpected action {action:?}")
    };
    run(host, method, payload.clone()).await.unwrap();
}

#[tokio::test]
async fn qr_is_kept_for_polling_and_not_shared_between_hosts() {
    let (_dir, host) = fixture().await;
    let (_other_dir, other) = fixture().await;
    for h in [&host, &other] {
        run(h, "auth.logout", json!({})).await.unwrap();
    }
    let waiting = view(&host, "login", Value::Null).await;
    assert_eq!(waiting.refresh_ms, Some(2000));
    assert!(waiting.failure.is_none() && waiting.issues.is_empty() && waiting.cards().is_empty());
    let image = waiting.account.qr.as_ref().unwrap();
    assert!(!format!("{waiting:?}").contains(image));
    assert!(image.starts_with("http://127.0.0.1:"));
    let svg = reqwest::get(image).await.unwrap().text().await.unwrap();
    assert!(svg.contains("<svg"));
    assert!(!svg.contains("fixture-key"));
    assert_eq!(waiting.extra["auth"]["status"], "waiting");
    assert_eq!(
        snapshot(&other).await.unwrap()["auth"]["status"],
        "anonymous"
    );
    assert!(matches!(
        &login_hit(&waiting, "auth.pollQrLogin"),
        Action::Run("auth.pollQrLogin", _)
    ));
    account::set_deadlines(&host, true).await;
    let expired = view(&host, "login", Value::Null).await;
    assert_eq!(expired.refresh_ms, None);
    assert_eq!(expired.extra["auth"]["status"], "expired");
    execute(&host, &login_hit(&expired, "auth.startQrLogin")).await;
    {
        let vm = crate::script::Script::new().unwrap().program();
        let mut media = MediaImageStore::new();
        let mut menus = crate::m4_projection::CardMenus::default();
        let later_page = view(&other, "later", Value::Null).await;
        let proj = crate::m4_projection::watch_later_projection(
            &vm,
            &Route::root("later"),
            &later_page,
            false,
            false,
            true,
            false,
            0.0,
            &mut media,
        );
        assert!(proj["gate"].is_object());
        let (go_login, _) = crate::m4_projection::resolve_watch_later_action(
            &WatchLaterActionOp::GoLogin,
            &vm,
            &mut menus,
            &Route::root("later"),
            &later_page,
            true,
        );
        assert!(matches!(go_login, Action::Go(r) if r.name == "login"));
    }
    account::set_deadlines(&host, false).await;
    let account = view(&host, "login", Value::Null).await;
    assert_eq!(account.refresh_ms, None);
    assert_eq!(account.extra["qrCompleted"], true);
    let revisit = view(&host, "login", Value::Null).await;
    assert!(revisit.extra["qrCompleted"].is_null());
    assert_eq!(account.extra["auth"]["user"]["name"], "喵春");
    // The desktop fixture deliberately has a non-numeric account id. No
    // space capability may be issued from that id, or by parsing its prefix.
    let mut profile = account.clone();
    profile.extra["auth"]["user"]["id"] = json!("fixture-user");
    let mut media = MediaImageStore::new();
    let p_non_numeric = login_projection(
        &profile.extra["auth"],
        &profile.extra["settings"],
        &profile,
        false,
        false,
        &mut media,
    );
    assert!(
        p_non_numeric["user"]["mid"]
            .as_str()
            .unwrap_or_default()
            .parse::<u64>()
            .is_err()
    );
    profile.extra["auth"]["user"]["id"] = json!(u64::MAX.to_string());
    let p_max = login_projection(
        &profile.extra["auth"],
        &profile.extra["settings"],
        &profile,
        false,
        false,
        &mut media,
    );
    assert_eq!(
        p_max["user"]["mid"].as_str(),
        Some(u64::MAX.to_string().as_str())
    );
    assert!(matches!(
        &login_hit(&account, "auth.logout"),
        Action::Confirm(..)
    ));
    assert_eq!(
        snapshot(&other).await.unwrap()["auth"]["status"],
        "anonymous"
    );
}

#[tokio::test]
async fn local_picker_folder_and_backup_round_trip() {
    let (dir, host) = fixture().await;
    run(
        &host,
        "favorite.createFolder",
        json!({"parentId":"root","name":"现场"}),
    )
    .await
    .unwrap();
    let p = view(&host, "favorites", Value::Null).await;
    let Action::Go(folder) = rows(&p).find(|(name, _)| *name == "现场").unwrap().1 else {
        panic!()
    };
    let mut input = folder.params.clone();
    input["pick"] = json!("BV1FIXTURE001");
    let picker = view(&host, "favorites", input).await;
    execute(&host, button(&picker, "收藏")).await;
    let saved = load(&host, folder).await.unwrap();
    assert!(rows(&saved).any(|(title, action)| title.contains("晴天")
        && matches!(action,Action::Go(r) if r.params["videoId"] == "BV1FIXTURE001")));
    let path = dir.path().join("backup.json");
    run(&host, "library.exportJson", json!({"path":path}))
        .await
        .unwrap();
    let original = std::fs::read(&path).unwrap();
    assert!(
        run(&host, "library.exportJson", json!({"path":path}))
            .await
            .is_err()
    );
    assert_eq!(original, std::fs::read(&path).unwrap());
    let m3u = dir.path().join("set.m3u8");
    run(
        &host,
        "library.exportM3u8",
        json!({"path":m3u,"nodeId":folder.params["folderId"]}),
    )
    .await
    .unwrap();
    assert!(
        std::fs::read_to_string(m3u)
            .unwrap()
            .contains("BV1FIXTURE001")
    );
    let (_dir2, other) = fixture().await;
    run(&other, "library.importJson", json!({"path":path}))
        .await
        .unwrap();
    assert_eq!(
        snapshot(&other).await.unwrap()["favoriteVideos"][0]["id"],
        "BV1FIXTURE001"
    );
}

#[tokio::test]
async fn cloud_picker_and_subscribed_folders_respect_ownership() {
    let (_dir, host) = fixture().await;
    let choose = view(
        &host,
        "favorites",
        json!({"tab":"cloud","pick":"BV1FIXTURE001"}),
    )
    .await;
    assert!(
        matches!(button(&choose,"取消收藏"),Action::Run("cloudFavorites.deal",v) if v["delFolderIds"] == json!([3709891227_u64]))
    );
    assert_eq!(rows(&choose).count(), 2);
    execute(&host, button(&choose, "收藏")).await;
    let p = view(&host, "favorites", json!({"tab":"cloud"})).await;
    let Action::Go(folder) = rows(&p)
        .find(|(label, _)| label.contains("公开古典音乐"))
        .unwrap()
        .1
    else {
        panic!()
    };
    let public = load(&host, folder).await.unwrap();
    assert!(rows(&public).count() > 0);
    assert!(
        !buttons(&public).any(|b| matches!(b.label.as_str(), "清理失效视频" | "移除" | "整理"))
    );
    let own = view(
        &host,
        "favorites",
        json!({"tab":"cloud","folderId":3709891227_u64}),
    )
    .await;
    let Action::Go(transfer) = button(&own, "整理") else {
        panic!()
    };
    let targets = load(&host, transfer).await.unwrap();
    assert_eq!(rows(&targets).count(), 1);
    execute(&host, button(&targets, "复制到此")).await;
}

#[tokio::test]
async fn local_and_cloud_progress_use_the_correct_media_identity() {
    let (_dir, host) = fixture().await;
    call(&host,"history.upsert",json!({"videoId":"BV1FIXTURE001","partId":"1000","title":"历史测试","positionMs":40500,"durationMs":60000})).await.unwrap();
    let p = view(&host, "history", Value::Null).await;
    assert!(
        matches!(rows(&p).next().unwrap().1,Action::Go(r) if r.name=="detail" && r.params["partId"]=="1000" && r.params["startMs"]==40500)
    );
    execute(&host, button(&p, "移除")).await;
    assert_eq!(rows(&view(&host, "history", Value::Null).await).count(), 0);
    let cloud = view(&host, "history", json!({"tab":"cloud"})).await;
    assert!(
        rows(&cloud).any(
            |(_, a)| matches!(a,Action::Go(r) if r.name=="live" && r.params["roomId"]==22637261)
        )
    );
    assert!(rows(&cloud).any(|(_,a)| matches!(a,Action::Go(r) if r.params["videoId"]=="ep216794" && r.params["startMs"]==420000)));
    assert!(rows(&cloud).any(|(_,a)| matches!(a,Action::Go(r) if r.params["videoId"]=="BV1FIXTURE002" && r.params["startMs"]==0)));
    execute(
        &host,
        &shelf_menu(
            &cloud,
            Route::new("history", json!({"tab":"cloud"})),
            "暂停记录云端历史",
        ),
    )
    .await;
    assert_eq!(
        call(&host, "history.cloudShadowGet", json!({}))
            .await
            .unwrap()["paused"],
        true
    );
    let search = view(
        &host,
        "history",
        json!({"tab":"cloud","business":"pgc","keyword":"人生"}),
    )
    .await;
    assert_eq!(rows(&search).count(), 1);
    let later = view(&host, "later", json!({"pending":true})).await;
    assert_eq!(rows(&later).count(), 1);
    assert!(matches!(rows(&later).next().unwrap().1,Action::Go(r) if r.params["startMs"]==90000));
    let Action::Confirm(_, clear) = &shelf_menu(
        &later,
        Route::new("later", json!({"pending":true})),
        "清空列表",
    ) else {
        panic!()
    };
    execute(&host, clear).await;
    assert_eq!(rows(&view(&host, "later", Value::Null).await).count(), 0);
}

#[tokio::test]
async fn message_links_preserve_root_and_full_width_dynamic_id() {
    let (_dir, host) = fixture().await;
    let p = view(&host, "messages", Value::Null).await;
    let control = |icon: &str| {
        p.messages
            .iter()
            .zip(list(&p.extra["items"]))
            .flat_map(|(binding, item)| binding.controls(item))
            .find(|(_, id, _, _)| *id == icon)
            .unwrap()
            .3
    };
    let Action::Go(reply_route) = control("reply") else {
        panic!("expected direct navigation on reply button")
    };
    assert_eq!(reply_route.name, "detail");
    assert_eq!(reply_route.params["videoId"], "BV1FIXTURE001");
    assert_eq!(reply_route.params["tab"], "comments");
    assert_eq!(reply_route.params["watchSide"], "comments");
    assert_eq!(reply_route.params["watchMobile"], "comments");
    assert_eq!(reply_route.params["focusRootRpid"], 900002);
    assert_eq!(reply_route.params["focusRpid"], 900003);
    assert_eq!(reply_route.params["autoReply"], true);
    execute(&host, &control("like")).await;
    let likes = view(&host, "messages", json!({"tab":"like"})).await;
    assert!(likes.messages.iter().zip(list(&likes.extra["items"])).any(|(binding,item)|matches!(binding.cover(item),Action::Go(r) if r.name=="dynamic" && r.params["dynamicId"]=="9876543210123456789")));
    for tab in ["at", "system"] {
        assert!(
            !view(&host, "messages", json!({"tab":tab}))
                .await
                .messages
                .is_empty()
        );
    }
}

#[tokio::test]
async fn settings_and_quota_write_through_native_host() {
    let (_dir, host) = fixture().await;
    let p = view(&host, "settings", Value::Null).await;
    execute(
        &host,
        &setting_hit(&p, "appearance", "themeMode", json!("dark"), None),
    )
    .await;
    let playback = view(&host, "settings", json!({"tab":"playback"})).await;
    execute(
        &host,
        &setting_hit(
            &playback,
            "playback",
            "preferredVideoQualityWifi",
            json!("720p"),
            Some("720P"),
        ),
    )
    .await;
    let settings = snapshot(&host).await.unwrap();
    assert_eq!(settings["settings"]["preferredVideoQualityWifi"], "720p");
    assert_eq!(
        settings["settings"]["preferredVideoQualityCellular"],
        "720p"
    );
    assert_eq!(settings["settings"]["enablePlayQueue"], false);
    assert_eq!(settings["settings"]["themeMode"], "dark");
    assert_eq!(settings["settings"]["followSystem"], false);
    let downloads = view(&host, "downloads", Value::Null).await;
    let hits = mounted_downloads(&downloads);
    let quota = hits
        .iter()
        .find_map(|a| match a {
            Action::Menu(items) => items.iter().find(|b| b.label == "上限 5 GB"),
            _ => None,
        })
        .unwrap();
    assert!(
        matches!(&quota.action,Action::Run("downloads.setQuota",p) if p["quotaBytes"]==5_u64*1024_u64.pow(3))
    );
    execute(&host, &quota.action).await;
    assert_eq!(
        call(&host, "downloads.list", json!({})).await.unwrap()["quotaBytes"],
        5_u64 * 1024_u64.pow(3)
    );
    for tab in ["content", "blocklist", "storage", "diagnostics"] {
        let loaded = view(&host, "settings", json!({"tab":tab})).await;
        assert!(loaded.failure.is_none() && loaded.issues.is_empty() && loaded.cards().is_empty());
        let hits = setting_hits(&loaded, tab);
        if tab == "storage" {
            assert_eq!(hits.len(), 1);
            assert!(loaded.extra["storage"]["mediaCacheBytes"].is_number());
            assert!(loaded.extra["downloads"]["items"].is_array());
            assert!(
                matches!(command(&hits,"cache.clear"),Some(Action::Confirm(prompt,_)) if prompt=="清理临时媒体缓存？已下载的离线文件将保留。")
            );
        } else {
            assert!(
                hits.len() > 1,
                "{tab} missing interactive controls: {hits:?}"
            );
        }
    }
    for tab in ["pgc", "timeline"] {
        let page = view(&host, "favorites", json!({"tab":tab})).await;
        assert!(page.failure.is_none() && page.issues.is_empty() && page.cards().is_empty());
        let vm = crate::script::Script::new().unwrap().program();
        let mut media = MediaImageStore::new();
        let mut menus = crate::m4_projection::CardMenus::default();
        let route = Route::new("favorites", json!({"tab":tab}));
        let proj = crate::m4_projection::favorites_projection(
            &vm, &route, &page, false, false, true, false, 0.0, &mut media,
        );
        if tab == "pgc" {
            assert!(!proj["pgc"]["items"].as_array().unwrap().is_empty());
            let (open, _) = crate::m4_projection::resolve_favorites_action(
                &FavoritesActionOp::OpenSeason { index: 0 },
                &vm,
                &mut menus,
                &route,
                &page,
                false,
                true,
            );
            assert!(matches!(open, Action::Go(r) if r.name == "detail"));
            let (menu_act, _) = crate::m4_projection::resolve_favorites_action(
                &FavoritesActionOp::OpenSeasonMenu {
                    index: 0,
                    anchor: None,
                },
                &vm,
                &mut menus,
                &route,
                &page,
                false,
                true,
            );
            let Action::Menu(menu) = menu_act else {
                panic!("expected season menu");
            };
            let item = &page.extra["items"][0];
            assert_eq!(menu.len(), 4);
            for (i, b) in menu.iter().take(3).enumerate() {
                assert!(
                    matches!(&b.action,Action::Run("pgc.followStatusUpdate",v) if v["seasonId"]==item["seasonId"]&&v["status"]==i+1)
                );
                assert_eq!(b.active, item["followStatus"] == i + 1);
            }
            assert!(
                matches!(&menu[3].action,Action::Confirm(prompt,a) if prompt.contains(s(&item["title"])) && matches!(&**a,Action::Run("pgc.follow",v) if v["follow"]==false&&v["seasonId"]==item["seasonId"]))
            );
        } else {
            assert!(!proj["timeline"]["items"].as_array().unwrap().is_empty());
            let (open, _) = crate::m4_projection::resolve_favorites_action(
                &FavoritesActionOp::OpenEpisode { index: 0 },
                &vm,
                &mut menus,
                &route,
                &page,
                false,
                true,
            );
            assert!(matches!(open, Action::Go(r) if r.name == "detail"));
        }
    }
}

#[tokio::test]
async fn mbx_routes_do_not_use_the_retired_registry() {
    let (_dir, host) = fixture().await;
    for route in ["plugin", "plugins"] {
        let screen = view(&host, route, json!({})).await;
        assert!(screen.failure.is_none() && screen.issues.is_empty() && screen.cards().is_empty());
    }
}

#[tokio::test]
async fn default_cloud_selection_can_import_without_invalid_items() {
    let (_dir, host) = fixture().await;
    let cloud = view(&host, "favorites", json!({"tab":"cloud"})).await;
    assert_eq!(list(&cloud.extra["folders"]).len(), 3);
    let folder_id = &cloud.extra["folderId"];
    assert_eq!(*folder_id, cloud.extra["folders"][0]["id"]);
    assert_eq!(list(&cloud.extra["items"]).len(), 15);
    assert!(matches!(button(&cloud, "导入到本地"), Action::Menu(_)));
    run(
        &host,
        "cloudFavorites.importLocal",
        json!({"folderId":folder_id,"parentId":"root","name":"本地副本"}),
    )
    .await
    .unwrap();
    let local = view(&host, "favorites", Value::Null).await;
    let first = &local.extra["favorites"]["children"][0];
    assert_eq!(first["name"], "本地副本");
    assert_eq!(first["id"], local.extra["folderId"]);
    assert_eq!(list(&first["videoIds"]).len(), 14);
    assert!(
        !list(&first["videoIds"])
            .iter()
            .any(|v| v == "BV1EXPIRED000")
    );
    let ids: Vec<_> = rows(&local)
        .filter_map(|(_, a)| match a {
            Action::Go(r) if r.name == "detail" => Some(r.params["videoId"].clone()),
            _ => None,
        })
        .collect();
    assert_eq!(ids, list(&first["videoIds"]));
    let second = run(
        &host,
        "cloudFavorites.importLocal",
        json!({"folderId":folder_id,"targetId":first["id"]}),
    )
    .await
    .unwrap();
    assert!(second.starts_with("已导入 0 个视频，跳过 15 个"));
    let saved = snapshot(&host).await.unwrap();
    assert_eq!(list(&saved["favoriteVideos"]).len(), 14);
    run(&host, "auth.logout", json!({})).await.unwrap();
    let public = view(
        &host,
        "favorites",
        json!({"tab":"cloud","folderId":folder_id,"readOnly":true}),
    )
    .await;
    assert!(public.extra["folders"].is_null());
    assert_eq!(list(&public.extra["items"]).len(), 15);
    assert!(!buttons(&public).any(|b| b.label == "移除"));
}

#[tokio::test]
async fn settings_have_default_material_choices_and_private_diagnostics() {
    let (_dir, host) = fixture().await;
    let settings = view(&host, "settings", Value::Null).await;
    assert_eq!(settings.extra["settings"]["showHomeCategories"], false);
    assert_eq!(settings.extra["settings"]["glassMode"], "auto");
    assert_eq!(settings.extra["settings"]["enablePlayerGestures"], true);
    assert_eq!(settings.extra["settings"]["autoRotateFullscreen"], true);
    assert_eq!(settings.extra["settings"]["syncCloudHistory"], true);
    assert!(settings.extra["blocklist"]["keywords"].is_array());
    // Hub skips disk scan, downloads list, and diagnostics summary.
    assert!(settings.extra["storage"].is_null());
    assert!(settings.extra["downloads"].is_null());
    assert!(settings.extra["diagnostics"].is_null());
    let storage = view(&host, "settings", json!({"section":"storage"})).await;
    assert!(storage.extra["storage"]["mediaCacheBytes"].is_number());
    assert!(storage.extra["downloads"]["items"].is_array());
    assert!(storage.extra["blocklist"].is_null());
    assert!(storage.extra["diagnostics"].is_null());
    let diag = view(&host, "settings", json!({"section":"diagnostics"})).await;
    assert!(diag.extra["diagnostics"]["counts"].is_object());
    assert!(diag.extra["storage"].is_null());
    assert!(diag.extra["blocklist"].is_null());
    let Action::Run("ui.copy", data) =
        &command(&setting_hits(&diag, "diagnostics"), "ui.copy").unwrap()
    else {
        panic!()
    };
    let summary = s(&data["text"]);
    assert!(summary.starts_with("bilimili test v"));
    for private in ["fixture-user", "喵春", "Cookie", "127.0.0.1", "/home/"] {
        assert!(!summary.contains(private));
    }
    for (label, key) in [
        ("液态玻璃 · 性能", "liquidPerformance"),
        ("液态玻璃 · 质量", "liquid"),
    ] {
        execute(
            &host,
            &setting_hit(
                &settings,
                "appearance",
                "glassMode",
                json!(key),
                Some(label),
            ),
        )
        .await;
        assert_eq!(snapshot(&host).await.unwrap()["settings"]["glassMode"], key);
    }
    execute(
        &host,
        &setting_hit(
            &settings,
            "appearance",
            "glassMode",
            json!("tint"),
            Some("半透明底色"),
        ),
    )
    .await;
    execute(
        &host,
        &setting_hit(
            &settings,
            "content",
            "showHomeCategories",
            json!(true),
            None,
        ),
    )
    .await;
    let after = snapshot(&host).await.unwrap();
    assert_eq!(after["settings"]["showHomeCategories"], true);
    assert_eq!(after["settings"]["glassMode"], "tint");
    let _ = run(&host, "settings.update", json!({"glassMode":"invalid"})).await;
    assert_eq!(
        snapshot(&host).await.unwrap()["settings"]["glassMode"],
        "tint"
    );
    assert!(
        run(&host, "blocklist.addUp", json!({"mid":"invalid"}))
            .await
            .is_err()
    );
    assert!(
        run(
            &host,
            "blocklist.addKeyword",
            json!({"pattern":"[","isRegex":true})
        )
        .await
        .is_err()
    );
    run(
        &host,
        "blocklist.addKeyword",
        json!({"pattern":"广告","isRegex":false}),
    )
    .await
    .unwrap();
    let updated = view(&host, "settings", Value::Null).await;
    assert_eq!(updated.extra["blocklist"]["keywords"][0]["pattern"], "广告");
}

#[tokio::test]
async fn preferences_load_queries_only_section_relevant_rpcs() {
    let (_dir, host) = fixture().await;
    // Snapshot-only sections must never trigger storage, downloads, blocklist, or diagnostics RPCs.
    for section in ["appearance", "content", "playback", "shortcuts", "backup"] {
        let p = view(&host, "settings", json!({"section": section})).await;
        assert!(
            p.extra["settings"].is_object(),
            "{section} missing settings"
        );
        assert!(p.extra["storage"].is_null(), "{section} queried storage");
        assert!(
            p.extra["downloads"].is_null(),
            "{section} queried downloads"
        );
        assert!(
            p.extra["blocklist"].is_null(),
            "{section} queried blocklist"
        );
        assert!(
            p.extra["diagnostics"].is_null(),
            "{section} queried diagnostics"
        );
    }
    // Backup section still exposes import/export commands without querying storage usage.
    let backup = view(&host, "settings", json!({"section": "backup"})).await;
    assert!(matches!(
        command(&setting_hits(&backup, "backup"), "library.exportJson").unwrap(),
        Action::Input { .. }
    ));
    assert!(matches!(
        command(&setting_hits(&backup, "backup"), "library.importJson").unwrap(),
        Action::Input { .. }
    ));
    // Blocklist section fetches only snapshot + blocklist.
    let bl = view(&host, "settings", json!({"section": "blocklist"})).await;
    assert!(bl.extra["blocklist"]["keywords"].is_array());
    assert!(bl.extra["storage"].is_null());
    assert!(bl.extra["downloads"].is_null());
    assert!(bl.extra["diagnostics"].is_null());
    // Storage section fetches storage + downloads, not blocklist/diagnostics.
    let st = view(&host, "settings", json!({"section": "storage"})).await;
    assert!(st.extra["storage"]["mediaCacheBytes"].is_number());
    assert!(st.extra["downloads"]["items"].is_array());
    assert!(st.extra["blocklist"].is_null());
    assert!(st.extra["diagnostics"].is_null());
    // Diagnostics section fetches diagnostics, not storage/downloads/blocklist.
    let dg = view(&host, "settings", json!({"section": "diagnostics"})).await;
    assert!(dg.extra["diagnostics"]["appVersion"].is_string());
    assert!(dg.extra["storage"].is_null());
    assert!(dg.extra["downloads"].is_null());
    assert!(dg.extra["blocklist"].is_null());
}

#[tokio::test]
async fn cloud_keep_folders_and_messages_keep_unread_skip_redundant_fetches() {
    let (_dir, host) = fixture().await;
    let first = view(&host, "favorites", json!({"tab": "cloud"})).await;
    let folder_id = first.extra["folders"][0]["id"].clone();
    let kept = view(
        &host,
        "favorites",
        json!({"tab": "cloud", "folderId": folder_id, "_keepFolders": true}),
    )
    .await;
    assert!(kept.extra["folders"].is_null());
    assert!(!list(&kept.extra["items"]).is_empty());

    let msg_kept = view(
        &host,
        "messages",
        json!({"tab": "reply", "_keepUnread": true}),
    )
    .await;
    assert!(msg_kept.extra["unread"].is_null());
    assert!(!list(&msg_kept.extra["items"]).is_empty());

    let supplied = json!({"reply": 2, "at": 0, "like": 0, "system": 0, "total": 2});
    let msg_supplied = view(
        &host,
        "messages",
        json!({"tab": "reply", "unread": supplied}),
    )
    .await;
    assert_eq!(msg_supplied.extra["unread"], supplied);

    // Local history supports both `keyword` and `query`; watch later supports `filter: "unwatched"`.
    let later = view(&host, "later", json!({"filter": "unwatched"})).await;
    assert_eq!(rows(&later).count(), 1);
    assert!(list(&later.extra["items"]).len() >= 2);
}

#[tokio::test]
async fn offline_download_completes_and_routes_to_the_requested_part() {
    let (_dir, host) = fixture().await;
    call(
        &host,
        "downloads.start",
        json!({"videoId":"BV1FIXTURE002","partId":"1002","title":"测试分集",
        "partTitle":"近景","durationMs":60000,"coverUrl":"fixture://no-cover","mode":"audio"}),
    )
    .await
    .unwrap();
    let completed = tokio::time::timeout(std::time::Duration::from_secs(5), async {
        loop {
            let downloads = view(&host, "downloads", Value::Null).await;
            match s(&downloads.extra["items"][0]["status"]) {
                "completed" => break downloads,
                "failed" => panic!("offline fixture download failed"),
                _ => assert_eq!(downloads.refresh_ms, Some(1500)),
            }
            tokio::time::sleep(std::time::Duration::from_millis(10)).await;
        }
    })
    .await
    .unwrap();
    assert_eq!(completed.refresh_ms, None);
    assert!(
        completed.failure.is_none() && completed.issues.is_empty() && completed.cards().is_empty()
    );
    let hits = mounted_downloads(&completed);
    assert!(hits.iter().any(|action|matches!(action,Action::Play{video_id,part_id,..} if video_id=="BV1FIXTURE002" && part_id=="1002")));
    let Action::Confirm(prompt, remove) = &command(&hits, "downloads.remove").unwrap() else {
        panic!()
    };
    assert_eq!(prompt, "删除此分集的离线文件？");
    execute(&host, remove).await;
    assert!(list(&view(&host, "downloads", Value::Null).await.extra["items"]).is_empty());
}

#[tokio::test]
async fn timeline_opens_the_season_when_an_episode_is_delayed() {
    let (_dir, host) = fixture().await;
    let timeline = view(&host, "favorites", json!({"tab":"timeline"})).await;
    let vm = crate::script::Script::new().unwrap().program();
    let mut menus = crate::m4_projection::CardMenus::default();
    let route = Route::new("favorites", json!({"tab":"timeline"}));
    let actions: Vec<Action> = (0..timeline.calendar.len())
        .map(|index| {
            crate::m4_projection::resolve_favorites_action(
                &FavoritesActionOp::OpenEpisode { index },
                &vm,
                &mut menus,
                &route,
                &timeline,
                false,
                true,
            )
            .0
        })
        .collect();
    let opens = |id: &str| {
        actions.iter().any(|action|
        matches!(action, Action::Go(r) if r.name == "detail" && r.params["videoId"] == id)
    )
    };
    assert!(opens("ss45002"), "delayed episode must open the season");
    assert!(opens("ep374625"), "published episode must open the episode");
    assert_eq!(list(&timeline.extra["days"]).len(), 13);
}

#[tokio::test]
async fn cloud_default_folder_can_change_intro_and_privacy_only() {
    let (_dir, host) = fixture().await;
    let p = view(&host, "favorites", json!({"tab":"cloud"})).await;
    let default = &p.extra["folders"][0];
    assert_eq!(default["isDefault"], true);
    let actions = &p
        .folders
        .nodes
        .iter()
        .find(|entry| entry.title == s(&default["title"]))
        .unwrap()
        .buttons;
    assert!(
        !actions
            .iter()
            .any(|b| matches!(b.label.as_str(), "重命名" | "删除"))
    );
    let Action::Input { submit, .. } = button(&p, "编辑简介") else {
        panic!()
    };
    let Action::Run(method, payload) = &**submit else {
        panic!()
    };
    let mut payload = payload.clone();
    payload["intro"] = json!("自定义简介");
    run(&host, method, payload).await.unwrap();
    let changed = view(&host, "favorites", json!({"tab":"cloud"})).await;
    let private = default["isPrivate"] == true;
    let Action::Confirm(_, toggle) = button(
        &changed,
        if private {
            "设为公开"
        } else {
            "设为私密"
        },
    ) else {
        panic!()
    };
    execute(&host, toggle).await;
    let after = view(&host, "favorites", json!({"tab":"cloud"})).await;
    let folder = &after.extra["folders"][0];
    assert_eq!(folder["isDefault"], true);
    assert_eq!(folder["title"], default["title"]);
    assert_eq!(folder["intro"], "自定义简介");
    assert_eq!(folder["isPrivate"], !private);
}

#[tokio::test]
async fn replacing_ticket_invalidates_pending_manual_poll_and_old_logout() {
    let (_dir, host) = fixture().await;
    let account = view(&host, "login", Value::Null).await;
    let Action::Confirm(_, old_logout) = &login_hit(&account, "auth.logout") else {
        panic!("missing logout")
    };
    execute(&host, old_logout).await;
    let waiting = view(&host, "login", Value::Null).await;
    let Action::Run(method, data) = &login_hit(&waiting, "auth.pollQrLogin") else {
        panic!("missing poll")
    };
    run(&host, "auth.startQrLogin", json!({})).await.unwrap();
    assert!(run(&host, method, data.clone()).await.is_err());
    assert_eq!(snapshot(&host).await.unwrap()["auth"]["status"], "waiting");
    account::set_deadlines(&host, false).await;
    let signed = view(&host, "login", Value::Null).await;
    assert_eq!(signed.extra["qrCompleted"], true);
    let Action::Run(method, data) = old_logout.as_ref() else {
        panic!("missing logout command")
    };
    assert!(run(&host, method, data.clone()).await.is_err());
    assert_eq!(
        snapshot(&host).await.unwrap()["auth"]["status"],
        "authenticated"
    );
}

#[tokio::test]
async fn closed_owner_and_cancelled_requests_release_continuations() {
    let closed = Controller::new(|_| false);
    assert!(closed.decide::<Value>(json!({})).await.is_err());
    let dropped = Controller::new(|_| true);
    assert!(dropped.decide::<Value>(json!({})).await.is_err());
    let (send, mut receive) = tokio::sync::mpsc::channel(1);
    let controller = Controller::new(move |decision| send.try_send(decision).is_ok());
    let task = tokio::spawn(async move {
        controller
            .owner::<()>(|_| panic!("cancelled owner must not enter the VM"))
            .await
    });
    let decision = receive.recv().await.unwrap();
    task.abort();
    assert!(task.await.unwrap_err().is_cancelled());
    decision.resolve(&crate::script::Script::new().unwrap().program());
}

#[test]
fn cursor_projection_preserves_native_types_and_skips_private_fields() {
    let vm = crate::script::Script::new().unwrap().program();
    let cursor =
        json!({"max":u64::MAX,"viewAt":"9007199254740993","cursorBusiness":"live","hasMore":true});
    let mut p = page("历史");
    next_page(
        &vm,
        &mut p,
        "history",
        &json!({"tab":"cloud"}),
        &cursor,
        "cursor",
    )
    .unwrap();
    let next = p.next.take().unwrap();
    for key in ["max", "viewAt", "cursorBusiness"] {
        assert_eq!(next.params[key], cursor[key]);
    }
    next_page(&vm, &mut p, "history", &next.params, &cursor, "cursor").unwrap();
    assert!(p.next.is_none());
    let route = json!({"folderId":u64::MAX,"path":"private","token":"secret","source":"hidden","max":u64::MAX});
    assert_eq!(
        controller::params(&route),
        json!({"folderId":"18446744073709551615"})
    );
}

#[tokio::test]
async fn missing_cloud_folder_uses_the_loaded_target_for_actions_and_queries() {
    let (_dir, host) = fixture().await;
    for requested in [1, u64::MAX] {
        let params = json!({"tab":"cloud","folderId":requested});
        let page = view(&host, "favorites", params.clone()).await;
        let actual = number(&page.extra["folderId"]);
        assert_eq!(actual, number(&page.extra["folders"][0]["id"]));
        assert_ne!(actual, requested);
        assert_eq!(page.folders.videos.len(), list(&page.extra["items"]).len());
        assert!(page.failure.is_none() && page.issues.is_empty() && page.cards().is_empty());
        let Action::Go(transfer) = button(&page, "整理") else {
            panic!()
        };
        assert_eq!(transfer.params["srcFolderId"], actual);
        let Action::Confirm(_, remove) = button(&page, "移除") else {
            panic!()
        };
        assert!(
            matches!(&**remove,Action::Run("cloudFavorites.deal",v) if v["delFolderIds"]==json!([actual]))
        );
        let vm = crate::script::Script::new().unwrap().program();
        let mut menus = crate::m4_projection::CardMenus::default();
        let route = Route::new("favorites", params);
        for order in ["mtime", "view", "pubtime"] {
            let (act, _) = crate::m4_projection::resolve_favorites_action(
                &FavoritesActionOp::SetCloudOrder { order },
                &vm,
                &mut menus,
                &route,
                &page,
                false,
                true,
            );
            assert!(
                matches!(act, Action::Replace(r) if r.params["folderId"] == actual && r.params["order"] == order)
            );
        }
        let (prompt_act, _) = crate::m4_projection::resolve_favorites_action(
            &FavoritesActionOp::PromptCloudKeyword,
            &vm,
            &mut menus,
            &route,
            &page,
            false,
            true,
        );
        assert!(matches!(prompt_act, Action::Input { submit, .. } if matches!(&*submit, Action::Replace(r) if r.params["folderId"] == actual && r.params["keyword"] == "$input")));
    }
}
