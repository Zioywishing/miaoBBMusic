//! Pure non-drawing data projections and host-authoritative action resolvers
//! for `Live` directory and `Live` room real-time chat.
//!
//! Architecture invariants:
//! - Zero Skia/UiEngine drawing, zero Chinese UI copy, zero raw URLs/paths/tokens.
//! - Replaces temporary `src/live_ui.rs`.

#![forbid(unsafe_code)]

use serde_json::{Value, json};

use crate::{
    bindings::{media_image::MediaImageStore, ui_intents::LiveActionOp},
    model::{Action, Page, Route},
    playback::Status,
};
use super::{decimal_id, first, list, normalize_timestamp_ms, num, s};

const MAX_LIVE_DANMAKU_CHARS: usize = 40;

#[derive(Debug, Clone, PartialEq)]
pub(crate) enum LiveHostCommand {
    Action(Action),
    SelectQuality(u32),
    SelectLine(usize),
    ToggleDanmaku,
    SendDanmaku { room_id: u64, msg: String },
    None,
}

fn is_authenticated(auth: &Value) -> bool {
    auth["status"] == "authenticated" || (auth["status"].is_null() && num(&auth["user"]["id"]) > 0)
}

fn project_frame(page: &Page) -> Value {
    if page.extra["frame"].is_object() {
        page.extra["frame"].clone()
    } else {
        json!({ "x": 0.0, "y": 0.0, "width": 0.0, "height": 0.0, "top": 0.0, "bottom": 0.0 })
    }
}

fn page_load_failure(page: &Page, loading: bool) -> Value {
    if loading {
        return Value::Null;
    }
    page.failure
        .as_deref()
        .map(str::trim)
        .filter(|m| !m.is_empty())
        .map_or(Value::Null, |message| {
            json!({ "phase": "initial", "message": message, "retryable": true })
        })
}

fn is_room_mode(route: &Route, page: &Page) -> bool {
    num(&route.params["roomId"]) > 0 || page.extra["room"].is_object()
}

fn normalize_area_value(value: &Value) -> String {
    let raw = decimal_id(value);
    if raw.is_empty() || raw == "0" || !raw.bytes().all(|b| b.is_ascii_digit()) {
        "0".to_owned()
    } else {
        raw
    }
}

fn normalize_area_str(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed == "0" {
        return Some("0".to_owned());
    }
    parse_positive_decimal(trimmed).map(|n| n.to_string())
}

fn area_children(parent: &Value) -> &[Value] {
    if parent["subAreas"].is_array() { list(&parent["subAreas"]) } else { list(&parent["children"]) }
}

fn normalize_chat_status(raw: &str) -> &'static str {
    match raw.trim() {
        "connecting" => "connecting",
        "connected" => "connected",
        "disconnected" => "disconnected",
        "error" => "error",
        _ => "idle",
    }
}

fn sanitize_hex_color(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.len() == 7 && trimmed.starts_with('#') && trimmed[1..].bytes().all(|b| b.is_ascii_hexdigit()) {
        trimmed.to_ascii_lowercase()
    } else {
        String::new()
    }
}

fn project_parent_areas(page: &Page) -> Vec<Value> {
    list(&page.extra["areas"])
        .iter()
        .filter_map(|area| {
            let id_num = num(&area["id"]);
            let name = s(&area["name"]);
            if id_num == 0 || name.is_empty() {
                return None;
            }
            let children: Vec<Value> = area_children(area)
                .iter()
                .filter_map(|sub| {
                    let sub_num = num(&sub["id"]);
                    let sub_name = s(&sub["name"]);
                    (sub_num > 0 && !sub_name.is_empty())
                        .then(|| json!({ "id": sub_num.to_string(), "name": sub_name }))
                })
                .collect();
            Some(json!({ "id": id_num.to_string(), "name": name, "children": children }))
        })
        .collect()
}

fn project_room_card(item: &Value, media_images: &mut MediaImageStore) -> Option<Value> {
    let room_num = num(&item["roomId"]);
    if room_num == 0 {
        return None;
    }
    let cover_raw = first(item, &["coverResourceId", "coverUrl", "cover"]);
    let face_raw = first(
        item,
        &["avatarResourceId", "avatarUrl", "faceResourceId", "faceUrl", "face"],
    );
    Some(json!({
        "roomId": room_num.to_string(),
        "title": s(&item["title"]),
        "uname": s(&item["uname"]),
        "uid": decimal_id(&item["uid"]),
        "coverAsset": media_images.register_asset(cover_raw),
        "faceAsset": media_images.register_asset(face_raw),
        "areaName": s(&item["areaName"]),
        "cateName": s(&item["cateName"]),
        "parentAreaName": s(&item["parentAreaName"]),
        "online": num(&item["online"]),
        "liveStatus": num(&item["liveStatus"]),
        "isLive": item["isLive"] == true,
    }))
}

fn project_directory(
    route: &Route,
    page: &Page,
    auth: &Value,
    loading: bool,
    appending: bool,
    media_images: &mut MediaImageStore,
) -> Value {
    let tab = if s(&route.params["tab"]) == "followed" { "followed" } else { "popular" };
    let selected_parent_id = normalize_area_value(&route.params["parentAreaId"]);
    let selected_area_id = if selected_parent_id == "0" { "0".to_owned() } else { normalize_area_value(&route.params["areaId"]) };
    let raw_rooms = if page.extra["items"].is_array() { list(&page.extra["items"]) } else { list(&page.extra["rooms"]) };
    let rooms: Vec<Value> = raw_rooms.iter().filter_map(|item| project_room_card(item, media_images)).collect();
    json!({
        "tab": tab,
        "authenticated": is_authenticated(auth),
        "loading": loading,
        "appending": appending,
        "hasMore": page.next.is_some(),
        "selectedParentId": selected_parent_id,
        "selectedAreaId": selected_area_id,
        "parentAreas": project_parent_areas(page),
        "rooms": rooms,
    })
}

fn project_chat_messages(page: &Page, auth_mid: u64) -> Vec<Value> {
    list(&page.extra["messages"])
        .iter()
        .enumerate()
        .filter_map(|(index, msg)| {
            let text = s(&msg["text"]);
            if text.is_empty() {
                return None;
            }
            let raw_id = s(&msg["id"]);
            let id = if raw_id.is_empty() { format!("live-msg-{index}") } else { raw_id.to_owned() };
            let kind = if s(&msg["kind"]) == "superchat" { "superchat" } else { "danmaku" };
            let uid_num = num(&msg["uid"]);
            let uid = if uid_num > 0 { uid_num.to_string() } else { decimal_id(&msg["uid"]) };
            let price = msg["price"]
                .as_u64()
                .or_else(|| msg["price"].as_f64().filter(|v| v.is_finite() && *v >= 0.0).map(|v| v.round() as u64))
                .or_else(|| s(&msg["price"]).parse::<u64>().ok())
                .unwrap_or(0);
            let ts_val = if msg["timestampMs"].is_null() { &msg["timestamp"] } else { &msg["timestampMs"] };
            Some(json!({
                "id": id, "kind": kind, "uid": uid, "uname": s(&msg["uname"]), "text": text,
                "color": sanitize_hex_color(s(&msg["color"])), "price": price,
                "isSelf": msg["isSelf"] == true || (auth_mid > 0 && uid_num == auth_mid),
                "timestampMs": normalize_timestamp_ms(ts_val),
            }))
        })
        .collect()
}

fn project_room(route: &Route, page: &Page, auth: &Value, pending: bool, media_images: &mut MediaImageStore) -> Value {
    let room = &page.extra["room"];
    if !room.is_object() {
        return Value::Null;
    }
    let room_num = num(&room["roomId"]).max(num(&route.params["roomId"]));
    let short_num = num(&room["shortId"]);
    let cover_raw = first(room, &["coverResourceId", "coverUrl", "keyframeUrl", "cover"]);
    let face_raw = first(room, &["avatarResourceId", "avatarUrl", "faceResourceId", "faceUrl", "face"]);
    let live_status = num(&room["liveStatus"]);
    let auth_mid = num(&auth["user"]["id"]);
    json!({
        "roomId": if room_num > 0 { room_num.to_string() } else { String::new() },
        "shortId": if short_num > 0 { short_num.to_string() } else { String::new() },
        "uid": decimal_id(&room["uid"]), "uname": s(&room["uname"]),
        "faceAsset": media_images.register_asset(face_raw),
        "title": s(&room["title"]), "description": s(&room["description"]),
        "areaName": s(&room["areaName"]), "cateName": s(&room["cateName"]),
        "parentAreaName": s(&room["parentAreaName"]),
        "online": num(&room["online"]), "liveStatus": live_status,
        "isLive": room["isLive"] == true,
        "coverAsset": media_images.register_asset(cover_raw),
        "isFollowed": room["following"] == true || room["isFollowing"] == true || room["isFollowed"] == true,
        "followPending": pending || room["followPending"] == true,
        "authenticated": is_authenticated(auth),
        "chatStatus": normalize_chat_status(first(&page.extra, &["danmakuStatus", "chatStatus"])),
        "sending": pending || page.extra["sending"] == true,
        "messages": project_chat_messages(page, auth_mid),
    })
}

fn patch_directory_route(route: &Route, updates: &[(&str, Value)]) -> Route {
    let mut map = route.params.as_object().cloned().unwrap_or_default();
    for key in ["offset", "next", "cursor", "page", "roomId"] {
        map.remove(key);
    }
    for (key, value) in updates {
        if value.is_null() { map.remove(*key); } else { map.insert((*key).to_owned(), value.clone()); }
    }
    Route::new("live", Value::Object(map))
}

fn area_exists_in_page(page: &Page, parent_id: &str, area_id: &str) -> bool {
    if parent_id == "0" { return area_id == "0"; }
    let Some(parent) = list(&page.extra["areas"]).iter().find(|a| num(&a["id"]) > 0 && num(&a["id"]).to_string() == parent_id) else {
        return false;
    };
    area_id == "0" || area_children(parent).iter().any(|c| num(&c["id"]) > 0 && num(&c["id"]).to_string() == area_id)
}

fn parse_positive_decimal(raw: &str) -> Option<u64> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || !trimmed.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    trimmed.parse::<u64>().ok().filter(|&n| n > 0)
}

/// Builds the read-only `LiveProjection` JSON matching `app/contracts/live.ts`.
#[allow(clippy::too_many_arguments)]
pub(crate) fn live_projection(
    route: &Route, page: &Page, auth: &Value, stage_json: Option<Value>, fullscreen: bool,
    loading: bool, pending: bool, appending: bool, coarse: bool, initial_scroll_y: f32,
    scroll_reset_token: u64, media_images: &mut MediaImageStore,
) -> Value {
    let room_mode = is_room_mode(route, page);
    let directory = if room_mode { Value::Null } else { project_directory(route, page, auth, loading, appending, media_images) };
    let room = if room_mode { project_room(route, page, auth, pending, media_images) } else { Value::Null };
    json!({
        "frame": project_frame(page), "mode": if room_mode { "room" } else { "directory" },
        "loading": loading, "pending": pending, "coarse": coarse, "fullscreen": fullscreen,
        "loadFailure": page_load_failure(page, loading), "directory": directory, "room": room,
        "stage": stage_json.unwrap_or(Value::Null),
        "initialScrollY": if initial_scroll_y.is_finite() { initial_scroll_y.max(0.0) } else { 0.0 },
        "scrollResetToken": scroll_reset_token,
    })
}

/// Resolves a closed-enum `LiveActionOp` against authoritative host state.
pub(crate) fn resolve_live_action(
    op: &LiveActionOp,
    route: &Route,
    page: &Page,
    auth: &Value,
    status: &Status,
    locked: bool,
) -> LiveHostCommand {
    let in_live_stage = route.name == "live" && is_room_mode(route, page) && status.live && !locked;
    match op {
        LiveActionOp::SelectTab { tab } => match *tab {
            "popular" => LiveHostCommand::Action(Action::Replace(patch_directory_route(route, &[("tab", json!("popular"))]))),
            "followed" => LiveHostCommand::Action(Action::Replace(patch_directory_route(
                route,
                &[("tab", json!("followed")), ("parentAreaId", Value::Null), ("areaId", Value::Null)],
            ))),
            _ => LiveHostCommand::None,
        },
        LiveActionOp::SelectArea { parent_area_id, area_id } => {
            let (Some(parent), Some(area)) = (normalize_area_str(parent_area_id), normalize_area_str(area_id)) else {
                return LiveHostCommand::None;
            };
            if !area_exists_in_page(page, &parent, &area) {
                return LiveHostCommand::None;
            }
            if parent == "0" {
                return LiveHostCommand::Action(Action::Replace(patch_directory_route(
                    route,
                    &[("tab", json!("popular")), ("parentAreaId", Value::Null), ("areaId", Value::Null)],
                )));
            }
            let Some(parent_num) = parse_positive_decimal(&parent) else { return LiveHostCommand::None; };
            let area_param = if area == "0" { Value::Null } else if let Some(n) = parse_positive_decimal(&area) { json!(n) } else { return LiveHostCommand::None; };
            LiveHostCommand::Action(Action::Replace(patch_directory_route(
                route,
                &[("tab", json!("popular")), ("parentAreaId", json!(parent_num)), ("areaId", area_param)],
            )))
        }
        LiveActionOp::OpenRoom { room_id } if *room_id > 0 => {
            LiveHostCommand::Action(Action::Go(Route::new("live", json!({ "roomId": *room_id }))))
        }
        LiveActionOp::OpenRoom { .. } => LiveHostCommand::None,
        LiveActionOp::OpenAuthor { mid } => parse_positive_decimal(mid)
            .map_or(LiveHostCommand::None, |id| LiveHostCommand::Action(Action::Go(Route::new("space", json!({ "mid": id }))))),
        LiveActionOp::FollowAnchor { mid, follow } => {
            let Some(target_mid) = parse_positive_decimal(mid) else { return LiveHostCommand::None; };
            let room_uid = num(&page.extra["room"]["uid"]);
            if !is_authenticated(auth) || room_uid == 0 || target_mid != room_uid || num(&auth["user"]["id"]) == target_mid {
                return LiveHostCommand::None;
            }
            LiveHostCommand::Action(Action::Run(
                "video.interact",
                json!({ "targetMid": target_mid, "action": if *follow { "follow" } else { "unfollow" } }),
            ))
        }
        LiveActionOp::SendDanmaku { msg } => {
            if !is_authenticated(auth) || !is_room_mode(route, page) { return LiveHostCommand::None; }
            let room_id = { let p = num(&page.extra["room"]["roomId"]); if p > 0 { p } else { num(&route.params["roomId"]) } };
            let trimmed = msg.trim();
            let count = trimmed.chars().count();
            if room_id == 0 || count == 0 || count > MAX_LIVE_DANMAKU_CHARS { return LiveHostCommand::None; }
            LiveHostCommand::SendDanmaku { room_id, msg: trimmed.to_owned() }
        }
        LiveActionOp::SelectQuality { quality }
            if in_live_stage && *quality > 0 && status.qualities.contains(quality) =>
        {
            LiveHostCommand::SelectQuality(*quality)
        }
        LiveActionOp::SelectLine { index } if in_live_stage && *index < status.lines.len() => {
            LiveHostCommand::SelectLine(*index)
        }
        LiveActionOp::SelectQuality { .. } | LiveActionOp::SelectLine { .. } => {
            LiveHostCommand::None
        }
        LiveActionOp::ToggleDanmaku if in_live_stage => LiveHostCommand::ToggleDanmaku,
        LiveActionOp::ToggleDanmaku => LiveHostCommand::None,
        LiveActionOp::Refresh => LiveHostCommand::Action(Action::Refresh),
        LiveActionOp::LoadMore => LiveHostCommand::Action(Action::Run("ui.append", Value::Null)),
        LiveActionOp::GoLogin => LiveHostCommand::Action(Action::Go(Route::root("login"))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn authed(id: u64) -> Value {
        json!({ "status": "authenticated", "user": { "id": id, "name": "Tester" } })
    }

    fn guest() -> Value {
        json!({ "status": "guest" })
    }

    fn dir_page() -> Page {
        Page {
            extra: json!({
                "areas": [
                    { "id": 2, "name": "Games", "subAreas": [{ "id": 86, "name": "Action" }, { "id": 107, "name": "RPG" }] },
                    { "id": 1, "name": "Music", "subAreas": [] }
                ],
                "items": [{
                    "roomId": 21452505, "uid": 998877, "title": "Acoustic Night", "uname": "HostOne",
                    "coverUrl": "http://127.0.0.1:18080/media/cover-1", "avatarUrl": "http://127.0.0.1:18080/media/face-1",
                    "areaName": "Action", "parentAreaName": "Games", "online": 12500, "liveStatus": 1
                }]
            }),
            next: Some(Route::new("live", json!({ "page": 2 }))),
            ..Page::default()
        }
    }

    fn room_page() -> Page {
        Page {
            extra: json!({
                "room": {
                    "roomId": 7734200, "shortId": 773, "uid": 42001, "uname": "StudioHost",
                    "avatarUrl": "http://127.0.0.1:18080/media/anchor-face",
                    "coverUrl": "http://127.0.0.1:18080/media/anchor-cover",
                    "title": "Late Night Jam", "description": "Live session", "areaName": "Music",
                    "parentAreaName": "Entertainment", "online": 8420, "liveStatus": 1, "following": true
                },
                "danmakuStatus": "connected",
                "messages": [
                    { "id": "dm-1", "kind": "danmaku", "uid": 1001, "uname": "ViewerA", "text": "hello", "color": "#AABBCC", "timestamp": 1_700_000_100 },
                    { "id": "sc-1", "kind": "superchat", "uid": 50001, "uname": "Patron", "text": "great show", "color": "#e53935", "price": 50, "timestampMs": 1_700_000_200_000u64 }
                ]
            }),
            ..Page::default()
        }
    }

    #[test]
    fn projects_directory_and_masks_raw_urls() {
        let mut media = MediaImageStore::new();
        let route = Route::new("live", json!({ "tab": "popular", "parentAreaId": 2, "areaId": 86 }));
        let proj = live_projection(&route, &dir_page(), &authed(50001), None, false, false, false, false, false, 12.5, 3, &mut media);

        assert_eq!(proj["mode"], "directory");
        assert!(proj["room"].is_null());
        assert_eq!(proj["directory"]["selectedParentId"], "2");
        assert_eq!(proj["directory"]["selectedAreaId"], "86");
        assert_eq!(proj["directory"]["hasMore"], true);
        assert_eq!(proj["directory"]["parentAreas"][0]["children"][0]["id"], "86");
        let card = &proj["directory"]["rooms"][0];
        assert_eq!(card["online"], 12500);
        assert_eq!(card["liveStatus"], 1);
        assert!(card.get("onlineLabel").is_none());
        assert!(card["coverAsset"].as_str().unwrap().starts_with("m:"));
        assert!(card["faceAsset"].as_str().unwrap().starts_with("m:"));
        let dumped = proj.to_string();
        assert!(!dumped.contains("127.0.0.1") && !dumped.contains("/media/"));
    }

    #[test]
    fn projects_room_chat_stage_and_load_failure() {
        let mut media = MediaImageStore::new();
        let route = Route::new("live", json!({ "roomId": 7734200 }));
        let stage = json!({ "active": true, "live": true });
        let proj = live_projection(&route, &room_page(), &authed(50001), Some(stage.clone()), true, false, false, false, true, 0.0, 1, &mut media);

        assert_eq!(proj["mode"], "room");
        assert_eq!(proj["fullscreen"], true);
        assert_eq!(proj["stage"], stage);
        assert_eq!(proj["room"]["roomId"], "7734200");
        assert_eq!(proj["room"]["isFollowed"], true);
        assert_eq!(proj["room"]["chatStatus"], "connected");
        assert!(proj["room"]["coverAsset"].as_str().unwrap().starts_with("m:"));
        assert!(proj["room"]["faceAsset"].as_str().unwrap().starts_with("m:"));
        let msgs = proj["room"]["messages"].as_array().unwrap();
        assert_eq!(msgs.len(), 2);
        assert_eq!(msgs[0]["color"], "#aabbcc");
        assert_eq!(msgs[0]["timestampMs"], 1_700_000_100_000u64);
        assert_eq!(msgs[1]["kind"], "superchat");
        assert_eq!(msgs[1]["price"], 50);
        assert_eq!(msgs[1]["isSelf"], true);

        let failed_page = Page { failure: Some("timeout".into()), ..Page::default() };
        let failed = live_projection(&route, &failed_page, &guest(), None, false, false, false, false, false, 0.0, 0, &mut media);
        assert_eq!(failed["loadFailure"], json!({ "phase": "initial", "message": "timeout", "retryable": true }));
    }

    #[test]
    fn resolves_directory_actions_with_strict_validation() {
        let route = Route::new("live", json!({ "parentAreaId": 2, "areaId": 86, "page": 3 }));
        let page = dir_page();
        let auth = authed(50001);
        let status = Status::default();

        assert_eq!(resolve_live_action(&LiveActionOp::SelectTab { tab: "followed" }, &route, &page, &auth, &status, false),
            LiveHostCommand::Action(Action::Replace(Route::new("live", json!({ "tab": "followed" })))));
        assert_eq!(resolve_live_action(&LiveActionOp::SelectTab { tab: "bad" }, &route, &page, &auth, &status, false), LiveHostCommand::None);
        assert_eq!(resolve_live_action(&LiveActionOp::SelectArea { parent_area_id: "0".into(), area_id: "0".into() }, &route, &page, &auth, &status, false),
            LiveHostCommand::Action(Action::Replace(Route::new("live", json!({ "tab": "popular" })))));
        assert_eq!(resolve_live_action(&LiveActionOp::SelectArea { parent_area_id: "2".into(), area_id: "107".into() }, &route, &page, &auth, &status, false),
            LiveHostCommand::Action(Action::Replace(Route::new("live", json!({ "tab": "popular", "parentAreaId": 2, "areaId": 107 })))));
        assert_eq!(resolve_live_action(&LiveActionOp::SelectArea { parent_area_id: "99".into(), area_id: "0".into() }, &route, &page, &auth, &status, false), LiveHostCommand::None);
        assert_eq!(resolve_live_action(&LiveActionOp::SelectArea { parent_area_id: "2".into(), area_id: "999".into() }, &route, &page, &auth, &status, false), LiveHostCommand::None);
        assert_eq!(resolve_live_action(&LiveActionOp::OpenRoom { room_id: 0 }, &route, &page, &auth, &status, false), LiveHostCommand::None);
        assert_eq!(resolve_live_action(&LiveActionOp::OpenRoom { room_id: 7734200 }, &route, &page, &auth, &status, false),
            LiveHostCommand::Action(Action::Go(Route::new("live", json!({ "roomId": 7734200 })))));
        assert_eq!(resolve_live_action(&LiveActionOp::OpenAuthor { mid: "abc".into() }, &route, &page, &auth, &status, false), LiveHostCommand::None);
        assert_eq!(resolve_live_action(&LiveActionOp::OpenAuthor { mid: "42001".into() }, &route, &page, &auth, &status, false),
            LiveHostCommand::Action(Action::Go(Route::new("space", json!({ "mid": 42001 })))));
    }

    #[test]
    fn resolves_room_follow_danmaku_quality_and_line_actions() {
        let route = Route::new("live", json!({ "roomId": 7734200 }));
        let page = room_page();
        let auth = authed(50001);
        let status = Status { live: true, qualities: vec![10000, 400], lines: vec!["A".into(), "B".into()], ..Status::default() };

        assert_eq!(resolve_live_action(&LiveActionOp::FollowAnchor { mid: "42001".into(), follow: true }, &route, &page, &guest(), &status, false), LiveHostCommand::None);
        assert_eq!(resolve_live_action(&LiveActionOp::FollowAnchor { mid: "99999".into(), follow: true }, &route, &page, &auth, &status, false), LiveHostCommand::None);
        assert_eq!(resolve_live_action(&LiveActionOp::FollowAnchor { mid: "42001".into(), follow: false }, &route, &page, &auth, &status, false),
            LiveHostCommand::Action(Action::Run("video.interact", json!({ "targetMid": 42001, "action": "unfollow" }))));

        assert_eq!(resolve_live_action(&LiveActionOp::SendDanmaku { msg: "hi".into() }, &route, &page, &guest(), &status, false), LiveHostCommand::None);
        assert_eq!(resolve_live_action(&LiveActionOp::SendDanmaku { msg: "hi".into() }, &Route::root("live"), &dir_page(), &auth, &status, false), LiveHostCommand::None);
        assert_eq!(resolve_live_action(&LiveActionOp::SendDanmaku { msg: "   ".into() }, &route, &page, &auth, &status, false), LiveHostCommand::None);
        assert_eq!(resolve_live_action(&LiveActionOp::SendDanmaku { msg: "a".repeat(41) }, &route, &page, &auth, &status, false), LiveHostCommand::None);
        assert_eq!(resolve_live_action(&LiveActionOp::SendDanmaku { msg: "a".repeat(40) }, &route, &page, &auth, &status, false),
            LiveHostCommand::SendDanmaku { room_id: 7734200, msg: "a".repeat(40) });

        assert_eq!(resolve_live_action(&LiveActionOp::SelectQuality { quality: 400 }, &route, &page, &auth, &status, false), LiveHostCommand::SelectQuality(400));
        assert_eq!(resolve_live_action(&LiveActionOp::SelectQuality { quality: 400 }, &route, &page, &auth, &status, true), LiveHostCommand::None);
        assert_eq!(resolve_live_action(&LiveActionOp::SelectQuality { quality: 999 }, &route, &page, &auth, &status, false), LiveHostCommand::None);
        assert_eq!(resolve_live_action(&LiveActionOp::SelectLine { index: 1 }, &route, &page, &auth, &status, false), LiveHostCommand::SelectLine(1));
        assert_eq!(resolve_live_action(&LiveActionOp::SelectLine { index: 2 }, &route, &page, &auth, &status, false), LiveHostCommand::None);
        assert_eq!(resolve_live_action(&LiveActionOp::ToggleDanmaku, &route, &page, &auth, &status, false), LiveHostCommand::ToggleDanmaku);
        assert_eq!(resolve_live_action(&LiveActionOp::ToggleDanmaku, &Route::root("detail"), &page, &auth, &Status::default(), false), LiveHostCommand::None);
        assert_eq!(resolve_live_action(&LiveActionOp::Refresh, &route, &page, &auth, &status, false), LiveHostCommand::Action(Action::Refresh));
        assert_eq!(resolve_live_action(&LiveActionOp::LoadMore, &route, &page, &auth, &status, false), LiveHostCommand::Action(Action::Run("ui.append", Value::Null)));
        assert_eq!(resolve_live_action(&LiveActionOp::GoLogin, &route, &page, &auth, &status, false), LiveHostCommand::Action(Action::Go(Route::root("login"))));
    }
}
