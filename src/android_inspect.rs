//! Opt-in fixture inspection for ADB black-box interaction tests. Never built
//! into a normal app. Reads mounted geometry from the `UiEngine` owned by
//! `AndroidAppDriver`; there is no action dispatcher and zero `unsafe` code.

#![forbid(unsafe_code)]

use crate::app::{App, navigation::Modal};
use crate::model::Action;
use lim_ui_core::UiEngine;
use serde_json::{Value, json};

fn safe_props(v: &Value) -> Value {
    // Avoid text, credentials, media URLs, identifiers from accounts, etc.
    const FIELDS: &[&str] = &[
        "glassMode",
        "showSearchHistory",
        "section",
        "showFollowingNav",
        "showRankingNav",
        "showLiveNav",
        "showMessagesNav",
        "showDownloadsNav",
        "showComments",
        "showCommentBadges",
        "showRelated",
        "enableMiniPlayer",
        "enablePlayerGestures",
        "autoRotateFullscreen",
        "enablePlayQueue",
        "restoreQueueOnLaunch",
        "preferredVideoQuality",
        "preferredVideoQualityWifi",
        "preferredVideoQualityCellular",
        "preferredAudioQuality",
        "subtitlePreferredLan",
        "showDanmaku",
        "showSubtitles",
        "showVideoChapters",
        "sessionExpired",
        "navOpen",
        "blocklistOpen",
        "shortcutsOpen",
        "storageOpen",
        "diagnosticsOpen",
        "watchBrowse",
        "watchInfo",
        "watchTab",
        "part",
        "issue",
        "player",
        "commentSort",
        "panel",
        "action",
        "shortcuts",
        "sortMode",
        "orderType",
        "folderId",
        "nodeId",
        "sectionId",
        "tab",
        "standalone",
        "feedType",
        "order",
        "sort",
        "category",
        "board",
        "type",
        "section",
        "mode",
        "page",
        "freshIdx",
        "qualityMenu",
        "showHomeCategories",
        "showSearchDiscovery",
        "themeMode",
        "navigationMode",
        "watchSide",
        "watchMobile",
        "watchQueue",
        "watchCommentsSeen",
        "autoNext",
        "drawerManageScenes",
        "descriptionOpen",
        "expandedInfo",
        "aspectRatio",
        "mirrorHorizontal",
        "index",
        "startMs",
        "enabled",
        "value",
        "key",
        "op",
        "speed",
        "kind",
        "folder",
        "line",
        "task",
        "actionId",
        "cancelTask",
        "saveArtifact",
        "preset",
        "delta",
        "partId",
        "id",
        "rooms",
        "roomId",
        "extension",
        "method",
        "settingsSection",
        "autoReply",
        "liked",
        "like",
    ];
    if !v.is_object() {
        return match v {
            Value::Bool(_) | Value::Number(_) => v.clone(),
            Value::String(t)
                if t.len() <= 38
                    && t.bytes()
                        .all(|c| c.is_ascii_alphanumeric() || b".-_".contains(&c)) =>
            {
                v.clone()
            }
            _ => Value::Null,
        };
    }
    let mut out = serde_json::Map::new();
    for &key in FIELDS {
        let val = safe_props_scalar(&v[key]);
        if !val.is_null() {
            out.insert(key.into(), val);
        }
    }
    Value::Object(out)
}

fn safe_props_scalar(v: &Value) -> Value {
    if v.is_object() || v.is_array() {
        Value::Null
    } else {
        safe_props(v)
    }
}

fn describe(action: &Action) -> (String, Value) {
    let (name, props) = match action {
        Action::Go(r) => (format!("go.{}", r.name), safe_props(&r.params)),
        Action::Replace(r) => (format!("replace.{}", r.name), safe_props(&r.params)),
        Action::Back => ("back".into(), Value::Null),
        Action::Refresh => ("refresh".into(), Value::Null),
        Action::Play {
            part_id, start_ms, ..
        } => ("play".into(), json!({"partId":part_id,"startMs":start_ms})),
        Action::Live { .. } => ("live".into(), Value::Null),
        Action::Run(key, v) => (key.to_string(), safe_props(v)),
        Action::Menu(b) => (
            "menu".into(),
            json!(
                b.iter()
                    .take(16)
                    .map(|b| describe(&b.action).0)
                    .collect::<Vec<_>>()
            ),
        ),
        Action::Confirm(_, a) => (format!("confirm.{}", describe(a).0), Value::Null),
        Action::Input { submit, .. } => (format!("input.{}", describe(submit).0), Value::Null),
        Action::None => ("slider".into(), Value::Null),
    };
    (name, props)
}

pub(super) fn snapshot(engine: &mut UiEngine, app: &mut App) -> Value {
    let mut ids = app.scene.order.clone();
    ids.extend(app.scene.sliders.keys().copied());
    let focus = app
        .focus
        .and_then(|i| app.scene.order.get(i))
        .and_then(|id| app.scene.actions.get(id))
        .map(describe);
    let mut targets = vec![];
    let dpr = app.dpr;
    for id in ids {
        let Some(r) = app.scene.bounds(engine, id) else {
            continue;
        };
        let l = r.left.max(0.);
        let t = r.top.max(0.);
        let w = r.right.min(app.w) - l;
        let h = r.bottom.min(app.h) - t;
        if w < 2. || h < 2. {
            continue;
        }
        // An overlay, a clipped scroller or another target may cover the center.
        let Some((x, y)) = [(0.5, 0.5), (0.22, 0.5), (0.8, 0.5), (0.5, 0.8), (0.5, 0.2)]
            .into_iter()
            .map(|(a, b)| (l + w * a, t + h * b))
            .find(|&(x, y)| {
                app.scene
                    .hit(engine, x, y)
                    .is_some_and(|target| target.binding_id == id)
            })
        else {
            continue;
        };
        let Some(a) = app.scene.actions.get(&id) else {
            continue;
        };
        let (name, props) = describe(a);
        targets.push(json!([
            name,
            props,
            (x * dpr).round() as i32,
            (y * dpr).round() as i32,
            (w * dpr).round() as i32,
            (h * dpr).round() as i32
        ]));
    }
    let p = &app.player.status;
    let modal = match &app.modal {
        Some(Modal::Input(_, _)) => "input".into(),
        Some(Modal::Confirm(_, _)) => "confirm".into(),
        Some(Modal::Menu(_, _)) => "menu".into(),
        Some(Modal::Drawer(s)) => format!("drawer.{s}"),
        Some(Modal::Update(_)) => "update".into(),
        None => String::new(),
    };
    let scroll: serde_json::Map<_, _> = app
        .scene
        .lanes
        .iter()
        .map(|(k, v)| {
            (
                k.to_string(),
                json!([v.state.offset(), v.state.max_offset()]),
            )
        })
        .collect();
    let mut ext = vec![];
    for item in app.extensions.items() {
        let st = &item["stats"];
        let task = app
            .controllers
            .task(item["id"].as_str().unwrap_or_default());
        ext.push(json!({"id":item["id"],"connected":item["connected"],"enabled":item["enabled"],
            "kind":item["kind"],"bundled":item["bundled"],"rollback":item["rollback"],
            "signed":item["signed"],"version":item["version"],"order":item["order"],
            "videoStatus":item["videoStatus"],"savedScenes":item["graph"]["saved"].as_array().map(Vec::len),
            "controllerRunning":task["running"],"controllerCancelled":task["cancelled"],
            "artifact":task["artifact"]["bytes"],"controllerError":task["failed"],
            "taskDone":item["task"].as_object().is_some_and(|t|!t.is_empty()),
            "windowsSkipped":st["windowsSkipped"],"windowErrors":st["windowErrors"],
            "scene":item["graph"]["active"],"blocks":st["blocks"],"misses":st["misses"],
            "ready":st["ready"],"running":item["running"],"error":!item["error"].as_str().unwrap_or("").is_empty(),
            "values":item["values"],"changed":st["changed"],"frames":st["frames"],"windowsReady":st["windowsReady"],
            "windowState":st["windowState"],"changedFrames":st["changedFrames"],"processedFrames":st["processedFrames"]}));
    }
    let part = match &app.media.current {
        Some(Action::Play { part_id, .. }) => Some(part_id),
        _ => None,
    };
    let mut state = json!({"unread":app.inbox.counts,"portalEpoch":app.following.epoch,"navigation":app.navigation.inspect(),"overlayCount":app.controllers.overlays(app.media.controller_epoch,p.position_ms).len(),"route":app.screen.route.name,"params":safe_props(&app.screen.route.params),
        "modal":modal,"focus":focus,"ready":app.settled(),"busy":app.loading||app.mutation.is_some(),
        "error":app.error.is_some(),"auth":app.auth["status"]=="authenticated","settings":safe_props(&app.settings),
        "suggestions":app.screen.route.params["_suggestions"].as_array().map_or(0,Vec::len),"editing":app.wants_text(),"length":app.editor.text.chars().count(),
        "full":app.fullscreen(),"locked":app.media.locked,"stage":app.in_stage(),"video":app.media.playing(),
        "part":part,"live":p.live,"offline":p.offline,"paused":p.paused,"frame":p.video_ready,
        "position":p.position_ms,"duration":p.duration_ms,"speed":p.speed,"volume":p.volume,"audioOnly":p.audio_only,
        "quality":p.quality,"line":p.line,"playerError":p.error.is_some(),
        "queue":app.queue.extra()["items"].as_array().map_or(0,Vec::len),
        "images":app.scene.images.len(),"bound":app.scene.images.iter().filter(|i|i.stage.has_visual()).count(),
        "width":(app.w*dpr).round(),"height":((app.h - app.keyboard.height).max(0.) * dpr).round(),
        "extensions":ext,"scroll":scroll,"targets":targets});
    if app.screen.route.name == "image" {
        state["galleryZoom"] = json!(app.scene.viewer.zoom());
    }
    state
}
