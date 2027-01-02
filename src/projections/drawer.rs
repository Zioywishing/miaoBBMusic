//! Pure non-drawing data projections and host-authoritative action resolvers
//! for `PlayerDrawerHost`, `TrackPanel`, `DownloadDrawer`, and `ExtensionDrawer`.
//!
//! Architecture invariants:
//! - Zero Skia/UiEngine drawing, zero Chinese UI copy, zero raw URLs/paths/tokens.
//! - Replaces `src/drawer.rs`, `src/drawer_extensions.rs`, and `src/tracks/panel.rs`.

#![forbid(unsafe_code)]

use std::collections::HashSet;

use miaobb_native_core::infrastructure::storage::sqlite::MAX_AUDIO_SCENES;
use serde_json::{Map, Value, json};

use crate::{
    bindings::{media_image::MediaImageStore, ui_intents::DrawerActionOp},
    model::{Action, Page, Route},
    playback::Status,
    queue::Queue,
    tracks::Tracks,
};

use super::{cover, decimal_id, first, list, num, s, video_id};

const VALID_SECTIONS: [&str; 15] = [
    "hub", "quality", "line", "audio", "speed", "sleep", "plugins", "display",
    "info", "queue", "loop", "subtitles", "danmaku", "download", "extension",
];
const MAX_BATCH_DOWNLOADS: usize = 30;
const MAX_SCENE_NODES: usize = 16;
const MAX_SCENE_NAME_CHARS: usize = 32;
const MAX_BOOKMARK_LABEL_CHARS: usize = 128;
const MAX_DANMAKU_CHARS: usize = 100;
const MAX_SLEEP_MINUTES: u32 = 240;

/// Host command emitted by `resolve_drawer_action`.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum DrawerHostCommand {
    Action(Action),
    CloseDrawer,
    SelectSection(String),
    SetAspect(&'static str),
    SetMirror(bool),
    OpenExtension(String),
    SelectPart(String),
    SelectEpisode(String),
    SelectSeason(String),
    SelectSectionIndex(usize),
    SelectQueueRow(usize),
    None,
}

/// Pure non-drawing helper checking whether a live drawer section renders as a compact selector.
#[must_use]
pub(crate) fn is_live_selector(live: bool, section: &str) -> bool {
    live && matches!(section, "quality" | "line")
}

/// Input snapshot for projecting `PlayerDrawerProjection`.
pub(crate) struct DrawerProjectionInput<'a> {
    pub open: bool,
    pub section: &'a str,
    pub from_hub: bool,
    pub route: &'a Route,
    pub page: &'a Page,
    pub auth: &'a Value,
    pub settings: &'a Value,
    pub status: &'a Status,
    pub tracks: &'a Tracks,
    pub queue: &'a Queue,
    pub fullscreen: bool,
    pub viewport_w: f32,
    pub viewport_h: f32,
    pub stage_rect: [f32; 4],
    pub anchor_rect: Option<[f32; 4]>,
    pub pending: bool,
    pub coarse: bool,
    pub aspect_ratio: &'a str,
    pub mirror_horizontal: bool,
    pub sleep_remaining_minutes: Option<u64>,
    pub sleep_mode: &'a str,
    pub sleep_fading: bool,
    pub downloads_state: &'a Value,
    pub download_pending: bool,
    pub scenes_state: &'a Value,
    pub active_nodes: &'a [Value],
    pub active_plugin_names: &'a [String],
    pub plugins_bypassed: bool,
    pub external_effect: bool,
    pub active_plugin_count: usize,
    pub catalog_json: Option<Value>,
    pub selected_extension_id: &'a str,
    pub extension_detail_json: Option<Value>,
}

fn is_valid_section(section: &str, live: bool) -> bool {
    VALID_SECTIONS.contains(&section)
        && (!live
            || matches!(
                section,
                "hub" | "quality" | "line" | "display" | "info" | "sleep" | "plugins" | "extension"
            ))
}

fn normalize_section(raw: &str, live: bool) -> &'static str {
    let mapped = match raw.trim() {
        "audioQuality" => "audio",
        "timer" => "sleep",
        "scenes" | "audioScenes" => "plugins",
        "settings" => "display",
        "tracks" => "subtitles",
        other => other,
    };
    VALID_SECTIONS
        .iter()
        .copied()
        .find(|&c| c == mapped && is_valid_section(c, live))
        .unwrap_or("hub")
}

fn normalize_aspect(raw: &str) -> &'static str {
    match raw.trim() {
        "fill" => "fill",
        "16:9" => "16:9",
        "4:3" => "4:3",
        _ => "fit",
    }
}

fn sanitize_text(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return String::new();
    }
    let lower = trimmed.to_ascii_lowercase();
    let sensitive = [
        "://", "cookie", "sessdata", "authorization", "bearer ", "bili_jct",
        "access_key", "token=", "/home/", "/data/", "/users/",
    ]
    .iter()
    .any(|p| lower.contains(p))
        || trimmed.contains('\\');
    if sensitive { String::new() } else { trimmed.chars().take(200).collect() }
}

fn stream_number(a: &Value, b: &Value, key: &str) -> Option<f64> {
    [a, b].into_iter().find_map(|src| src[key].as_f64().filter(|n| n.is_finite() && *n > 0.0))
}

fn stream_u32(a: &Value, b: &Value, key: &str) -> Option<u32> {
    stream_number(a, b, key)
        .filter(|n| n.fract() == 0.0 && *n <= u32::MAX as f64)
        .map(|n| n as u32)
}

fn stream_codec<'a>(a: &'a Value, b: &'a Value, label: &str, raw: &str) -> &'a str {
    for src in [a, b] {
        for key in [label, raw] {
            let val = s(&src[key]);
            if !val.is_empty() {
                return val;
            }
        }
    }
    ""
}

fn canonical_episode_id(ep: &Value) -> String {
    if ep["isPgc"] == true {
        let ep_id = num(&ep["epId"]);
        if ep_id > 0 {
            return format!("ep{ep_id}");
        }
    }
    let explicit = first(ep, &["episodeId", "videoId", "id"]);
    if !explicit.is_empty() { explicit.to_owned() } else { decimal_id(&ep["epId"]) }
}

fn normalized_scene_node(node: &Value) -> Option<Value> {
    let (plugin, kind) = (s(&node["pluginId"]), s(&node["nodeId"]));
    if plugin.is_empty() || kind.is_empty() || plugin.eq_ignore_ascii_case("$host") {
        return None;
    }
    let mut out = json!({ "pluginId": plugin, "nodeId": kind });
    let mut params = Map::new();
    match &node["parameters"] {
        Value::Object(map) => {
            for (k, v) in map {
                if let Some(n) = v.as_f64().filter(|n| n.is_finite()) {
                    params.insert(k.clone(), json!(n));
                }
            }
        }
        Value::Array(arr) => {
            for (i, v) in arr.iter().enumerate() {
                if let Some(n) = v.as_f64().filter(|n| n.is_finite()) {
                    params.insert(i.to_string(), json!(n));
                }
            }
        }
        _ => {}
    }
    if !params.is_empty() {
        out["parameters"] = Value::Object(params);
    }
    if let Some(cfg) = node["configuration"].as_object().filter(|m| !m.is_empty()) {
        out["configuration"] = Value::Object(cfg.clone());
    }
    Some(out)
}

fn scene_matches_active(scene: &Value, active: &[Value]) -> bool {
    let nodes = list(&scene["nodes"]);
    !active.is_empty()
        && active.len() == nodes.len()
        && nodes.iter().zip(active).all(|(n, cur)| normalized_scene_node(n).as_ref() == Some(cur))
}

fn detail_value<'a>(route: &'a Route, page: &'a Page) -> &'a Value {
    let p_ui = &route.params["playerUi"];
    if p_ui["detail"].is_object() { &p_ui["detail"] }
    else if page.extra["detail"].is_object() { &page.extra["detail"] }
    else { &route.params["detail"] }
}

fn first_id(candidates: &[&Value]) -> String {
    candidates.iter().map(|v| decimal_id(v)).find(|v| !v.is_empty() && v != "0").unwrap_or_default()
}

fn current_video_id(route: &Route, page: &Page, qx: &Value) -> String {
    let d = detail_value(route, page);
    first_id(&[
        &route.params["playerUi"]["videoId"], &route.params["videoId"],
        &page.extra["videoId"], &d["videoId"], &d["bvid"], &qx["currentItem"]["videoId"],
    ])
}

fn current_part_id(route: &Route, page: &Page, qx: &Value) -> String {
    first_id(&[
        &route.params["playerUi"]["partId"], &route.params["partId"],
        &page.extra["partId"], &qx["currentItem"]["partId"],
    ])
}

fn raw_parts<'a>(route: &'a Route, page: &'a Page) -> &'a [Value] {
    let p_ui = &route.params["playerUi"];
    if p_ui["parts"].is_array() { list(&p_ui["parts"]) } else { list(&detail_value(route, page)["parts"]) }
}

fn raw_season<'a>(route: &'a Route, page: &'a Page) -> &'a Value {
    let p_ui = &route.params["playerUi"];
    if p_ui["season"].is_object() { &p_ui["season"] } else { &detail_value(route, page)["season"] }
}

fn raw_download_candidates<'a>(ds: &'a Value) -> &'a [Value] {
    if ds["downloadCandidates"].is_array() { list(&ds["downloadCandidates"]) }
    else if ds["candidates"].is_array() { list(&ds["candidates"]) }
    else { list(ds) }
}

fn candidate_status(item: &Value, mode: &str) -> String {
    let direct = s(&item[if mode == "audio" { "audioStatus" } else { "videoStatus" }]);
    if !direct.is_empty() { return direct.to_owned(); }
    let opt = s(&item["options"][mode]["status"]);
    if !opt.is_empty() { return opt.to_owned(); }
    let raw = s(&item["recordStatus"]);
    if !raw.is_empty() { raw.to_owned() } else { s(&item["status"]).to_owned() }
}

fn candidate_selectable(item: &Value, mode: &str) -> bool {
    if let Some(enabled) = item["options"][mode]["enabled"].as_bool() {
        return enabled;
    }
    let st = candidate_status(item, mode);
    st.is_empty()
        || st == "none"
        || (st == "failed" && {
            let ex = s(&item["existingMode"]);
            ex.is_empty() || ex == mode
        })
}

/// Pure non-drawing projection of `TracksPanelProjection`.
pub(crate) fn tracks_panel_projection(tracks: &Tracks) -> Value {
    let mut projected = tracks.projection_json();
    if let Some(obj) = projected.as_object_mut() {
        for key in [
            "settingsError", "catalogError", "danmakuError", "chaptersError",
            "lyricsError", "primaryCueError", "secondaryCueError", "editorError",
        ] {
            if let Some(raw) = obj.get(key).and_then(Value::as_str) {
                obj.insert(key.to_owned(), json!(sanitize_text(raw)));
            }
        }
    }
    projected
}

/// Pure non-drawing projection of `PlayerDrawerProjection`.
pub(crate) fn drawer_projection(
    input: &DrawerProjectionInput<'_>,
    media_images: &mut MediaImageStore,
) -> Value {
    let live = input.status.live;
    let section = normalize_section(input.section, live);
    let vw = if input.viewport_w.is_finite() { input.viewport_w.max(0.0) } else { 0.0 };
    let _vh = if input.viewport_h.is_finite() { input.viewport_h.max(0.0) } else { 0.0 };
    // The TS layout resolves the actual anchored or modal surface from its measured bounds.
    let selector = is_live_selector(live, section);
    let live_popup = selector && input.anchor_rect.is_some_and(|r| {
        r.iter().all(|v| v.is_finite()) && r[2] > 0. && r[3] > 0.
    });
    let split = input.fullscreen && !selector && vw >= 960.0;
    let embedded = !input.fullscreen && !selector && vw > 750.0;
    let docked_right = !selector && (split || embedded || input.fullscreen);

    let p_ui = &input.route.params["playerUi"];
    let (sup, obs) = (&p_ui["streamInfo"], &input.status.stream_info);
    let vq = stream_u32(sup, obs, "videoQuality").unwrap_or(input.status.quality);
    let aq = stream_u32(sup, obs, "audioQuality").unwrap_or(input.status.audio_quality);
    let vcodec = stream_codec(sup, obs, "videoCodecLabel", "videoCodec");
    let acodec = stream_codec(sup, obs, "audioCodecLabel", "audioCodec");
    let flac_fb = [sup, obs].into_iter().find_map(|v| v["audioFallbackReason"].as_str()) == Some("flac-to-aac");
    let hires = !flac_fb && (acodec.eq_ignore_ascii_case("Hi-Res FLAC")
        || (aq == 30251 && (acodec.is_empty() || acodec.eq_ignore_ascii_case("flac"))));
    let audio_only = input.status.audio_only || sup["audioOnly"] == true || obs["audioOnly"] == true;
    let audio_focus = p_ui["audioFocusMode"].as_bool().unwrap_or(input.status.audio_only);
    let offline = input.status.offline || sup["offline"] == true || obs["offline"] == true;
    let q_label = s(&p_ui["qualityLabel"]);
    let line_label = input.status.lines.get(input.status.line).map(|v| v.trim()).unwrap_or_default();
    let authenticated = input.auth["authenticated"] == true
        || matches!(s(&input.auth["status"]), "authenticated" | "signed_in");
    let qp = input.queue.panel();
    let qx = &qp.extra;
    let (cur_vid, cur_pid) = (current_video_id(input.route, input.page, qx), current_part_id(input.route, input.page, qx));

    let bookmarks: Vec<Value> = list(&qx["bookmarks"]).iter().map(|bm| json!({
        "id": decimal_id(&bm["id"]),
        "positionMs": bm["positionMs"].as_u64().or_else(|| bm["startMs"].as_u64()).unwrap_or(0),
        "label": s(&bm["label"]),
    })).collect();

    let cur_idx = qx["currentIndex"].as_i64().unwrap_or(-1);
    let q_items: Vec<Value> = list(&qx["items"]).iter().enumerate().map(|(i, it)| json!({
        "index": i, "videoId": video_id(it), "partId": decimal_id(&it["partId"]),
        "title": s(&it["title"]), "authorName": first(it, &["authorName", "creator"]),
        "durationMs": num(&it["durationMs"]), "coverAsset": media_images.register_asset(cover(it)),
        "current": cur_idx >= 0 && cur_idx as usize == i,
    })).collect();
    let q_enabled = qx["enabled"] == true || input.settings["enablePlayQueue"] == true || !q_items.is_empty();

    let parts: Vec<Value> = raw_parts(input.route, input.page).iter().enumerate().map(|(i, p)| {
        let pid = decimal_id(p.get("partId").unwrap_or(&p["id"]));
        json!({
            "id": pid, "pageNumber": p["pageNumber"].as_u64().unwrap_or((i + 1) as u64),
            "title": first(p, &["title", "label"]), "durationMs": num(&p["durationMs"]),
            "active": if cur_pid.is_empty() { i == 0 } else { pid == cur_pid },
        })
    }).collect();

    let detail = detail_value(input.route, input.page);
    let season = raw_season(input.route, input.page);
    let raw_secs = list(&season["sections"]);
    let play_sec = raw_secs.iter().position(|sec| {
        list(&sec["episodes"]).iter().any(|ep| !cur_vid.is_empty() && canonical_episode_id(ep) == cur_vid)
    }).unwrap_or(0);
    let sel_sec = input.route.params["drawerSeason"].as_u64().map(|v| v as usize)
        .filter(|&i| i < raw_secs.len()).unwrap_or(play_sec);
    let sections: Vec<Value> = raw_secs.iter().enumerate().map(|(i, sec)| json!({
        "index": i, "title": s(&sec["title"]), "count": list(&sec["episodes"]).len(), "active": i == sel_sec,
    })).collect();
    let episodes: Vec<Value> = raw_secs.get(sel_sec).map(|sec| list(&sec["episodes"])).unwrap_or(&[]).iter().map(|ep| {
        let eid = canonical_episode_id(ep);
        json!({
            "id": eid, "bvid": first(ep, &["bvid", "videoId"]), "aid": num(&ep["aid"]),
            "cid": decimal_id(ep.get("cid").unwrap_or(&ep["partId"])),
            "title": s(&ep["title"]), "longTitle": s(&ep["longTitle"]), "badge": s(&ep["badge"]),
            "durationMs": num(&ep["durationMs"]), "coverAsset": media_images.register_asset(cover(ep)),
            "active": !cur_vid.is_empty() && eid == cur_vid, "disabled": ep["disabled"] == true,
        })
    }).collect();
    let cur_sid = decimal_id(detail["pgc"].get("seasonId").or_else(|| season.get("seasonId")).unwrap_or(&Value::Null));
    let raw_seasons = if detail["seasons"].is_array() { list(&detail["seasons"]) } else { list(&season["seasons"]) };
    let seasons: Vec<Value> = raw_seasons.iter().map(|opt| {
        let sid = decimal_id(opt.get("seasonId").unwrap_or(&opt["id"]));
        json!({ "seasonId": sid, "title": first(opt, &["title", "seasonTitle"]), "active": !cur_sid.is_empty() && sid == cur_sid })
    }).collect();

    let chapters: Vec<Value> = if !input.settings["showVideoChapters"].as_bool().unwrap_or(true) {
        Vec::new()
    } else {
        let raw_ch = if p_ui["chapters"].is_array() { list(&p_ui["chapters"]) } else { list(&input.page.extra["chapters"]) };
        if !raw_ch.is_empty() {
            raw_ch.iter().enumerate().map(|(i, ch)| {
                let cid = decimal_id(&ch["id"]);
                json!({
                    "id": if cid.is_empty() { format!("chapter:{i}") } else { cid },
                    "title": s(&ch["title"]), "fromMs": num(&ch["fromMs"]), "toMs": num(&ch["toMs"]),
                    "coverAsset": media_images.register_asset(cover(ch)),
                })
            }).collect()
        } else {
            input.tracks.chapters_list().iter().enumerate().map(|(i, ch)| json!({
                "id": format!("chapter:{i}"), "title": ch.title, "fromMs": ch.from_ms, "toMs": ch.to_ms, "coverAsset": "",
            })).collect()
        }
    };

    let req_tab = s(&input.route.params["drawerQueueTab"]);

    let dl_error = [&input.downloads_state["downloadError"], &input.downloads_state["downloadCandidatesError"], &input.downloads_state["error"]]
        .into_iter().map(s).find(|v| !v.is_empty()).map(sanitize_text).unwrap_or_default();
    let dl_candidates: Vec<Value> = raw_download_candidates(input.downloads_state).iter().map(|it| {
        let (pid, vid, key) = (decimal_id(&it["partId"]), first(it, &["videoId", "bvid"]), first(it, &["key", "id"]));
        json!({
            "id": if key.is_empty() { format!("{vid}::{pid}") } else { key.to_owned() },
            "partId": pid, "videoId": vid, "title": first(it, &["displayTitle", "partTitle", "title"]),
            "durationMs": num(&it["durationMs"]), "current": it["isCurrent"] == true || it["current"] == true,
            "videoStatus": candidate_status(it, "video"), "audioStatus": candidate_status(it, "audio"),
        })
    }).collect();

    let norm_active: Vec<Value> = input.active_nodes.iter().filter_map(normalized_scene_node).collect();
    let active_nodes_json: Vec<Value> = input.active_nodes.iter().enumerate().map(|(i, n)| {
        let nid = first(n, &["id", "pluginId", "instanceId"]);
        let fallback = input.active_plugin_names.get(i).map(String::as_str).unwrap_or("");
        let name = first(n, &["name"]);
        json!({
            "id": if nid.is_empty() { format!("node:{i}") } else { nid.to_owned() },
            "name": if !name.is_empty() { name } else if !fallback.is_empty() { fallback } else { nid },
            "index": i,
        })
    }).collect();
    let scenes_json: Vec<Value> = list(&input.scenes_state["items"]).iter().map(|sc| json!({
        "id": decimal_id(&sc["id"]), "name": s(&sc["name"]),
        "nodeCount": list(&sc["nodes"]).len(), "active": scene_matches_active(sc, &norm_active),
    })).collect();

    let vol = if input.status.volume.is_finite() { input.status.volume.clamp(0.0, 1.0) } else { 1.0 };
    let spd = if input.status.speed.is_finite() && input.status.speed > 0.0 { input.status.speed } else { 1.0 };
    let live_quality_labels = input.status.stream_info["qualityLabels"].as_object();
    let v_quals: Vec<Value> = input
        .status
        .qualities
        .iter()
        .map(|&q| {
            let live_label = if live {
                live_quality_labels
                    .and_then(|m| m.get(&q.to_string()))
                    .and_then(Value::as_str)
                    .map(str::trim)
                    .unwrap_or("")
            } else {
                ""
            };
            json!({ "id": q, "label": live_label })
        })
        .collect();
    let a_quals: Vec<Value> = input
        .status
        .audio_qualities
        .iter()
        .map(|&q| json!({ "id": q, "label": "" }))
        .collect();

    let media_info = json!({
        "offline": offline, "live": live, "audioOnly": audio_only, "audioFocus": audio_focus,
        "quality": vq, "qualityLabel": q_label, "audioQuality": aq, "audioCodec": acodec,
        "videoCodec": vcodec, "width": stream_u32(sup, obs, "videoWidth").unwrap_or(0),
        "height": stream_u32(sup, obs, "videoHeight").unwrap_or(0),
        "fps": stream_number(sup, obs, "fps").unwrap_or(0.0), "lineLabel": line_label,
        "hires": hires, "flacFallback": flac_fb, "activeChainNames": input.active_plugin_names,
    });
    let queue_json = json!({
        "enabled": q_enabled, "ready": qx["ready"] == true, "updating": qp.updating,
        "resolving": qp.resolving,
        "error": qp.error.as_ref().map(|(e, _)| sanitize_text(e)).unwrap_or_default(),
        "playMode": match s(&qx["playMode"]) { "single" => "single", "shuffle" => "shuffle", _ => "order" },
        "autoNext": qx["autoNext"].as_bool().unwrap_or_else(|| input.settings["autoPlayNext"].as_bool().unwrap_or(true)),
        "requestedTab": req_tab, "currentIndex": cur_idx,
        "items": q_items, "parts": parts, "episodes": episodes, "seasons": seasons,
        "sections": sections, "selectedSectionIndex": sel_sec, "chapters": chapters,
    });
    let download_json = json!({
        "loading": input.downloads_state["downloadLoading"] == true || input.downloads_state["downloadCandidatesLoading"] == true || input.downloads_state["loading"] == true,
        "pending": input.download_pending || input.downloads_state["downloadPending"] == true,
        "error": dl_error,
        "qualities": if input.status.qualities.is_empty() { vec![80, 64, 32] } else { input.status.qualities.clone() },
        "defaultQuality": if vq > 0 { vq } else { 80 },
        "candidates": dl_candidates,
    });
    let plugins_json = json!({
        "loaded": input.scenes_state.is_object(), "capacity": MAX_AUDIO_SCENES,
        "bypassed": input.plugins_bypassed, "externalEffect": input.external_effect,
        "activeCount": input.active_plugin_count, "activeNodes": active_nodes_json,
        "scenes": scenes_json, "catalog": input.catalog_json.clone().unwrap_or(Value::Null),
        "selectedExtensionId": input.selected_extension_id,
        "extensionDetail": input.extension_detail_json.clone().unwrap_or(Value::Null),
    });

    let mut out = Map::new();
    out.insert("open".into(), json!(input.open));
    out.insert("section".into(), json!(section));
    out.insert("fromHub".into(), json!(input.from_hub));
    out.insert("live".into(), json!(live));
    out.insert("fullscreen".into(), json!(input.fullscreen));
    out.insert("embedded".into(), json!(embedded));
    out.insert("dockedRight".into(), json!(docked_right));
    out.insert("split".into(), json!(split));
    out.insert("livePopup".into(), json!(live_popup));
    let clean_anchor = input.anchor_rect.filter(|r| {
        r.iter().all(|v| v.is_finite()) && r[2] >= 0.0 && r[3] >= 0.0
    });
    out.insert("stageRect".into(), json!(input.stage_rect));
    out.insert("anchorRect".into(), json!(clean_anchor));
    out.insert("pending".into(), json!(input.pending));
    out.insert("authenticated".into(), json!(authenticated));
    out.insert("coarse".into(), json!(input.coarse));
    out.insert("positionMs".into(), json!(input.status.position_ms));
    out.insert("durationMs".into(), json!(input.status.duration_ms));
    out.insert("quality".into(), json!(vq));
    out.insert("qualityLabel".into(), json!(q_label));
    out.insert("videoQualities".into(), Value::Array(v_quals));
    out.insert("audioQuality".into(), json!(aq));
    out.insert("audioQualities".into(), Value::Array(a_quals));
    out.insert("liveLineIndex".into(), json!(input.status.line));
    out.insert("liveLines".into(), json!(input.status.lines));
    out.insert("speed".into(), json!(spd));
    out.insert("volume".into(), json!(vol));
    out.insert("muted".into(), json!(vol <= 0.0));
    out.insert("aspectRatio".into(), json!(normalize_aspect(input.aspect_ratio)));
    out.insert("mirrorHorizontal".into(), json!(input.mirror_horizontal));
    out.insert("audioOnly".into(), json!(audio_only));
    out.insert("audioFocus".into(), json!(audio_focus));
    out.insert("showDanmaku".into(), json!(input.settings["showDanmaku"].as_bool().unwrap_or(true)));
    out.insert("showSubtitles".into(), json!(input.settings["showSubtitles"].as_bool().unwrap_or(true)));
    out.insert("sleepRemainingMinutes".into(), json!(input.sleep_remaining_minutes));
    out.insert("sleepMode".into(), json!(input.sleep_mode));
    out.insert("sleepFading".into(), json!(input.sleep_fading));
    out.insert("loopA".into(), json!(p_ui.get("loopA").unwrap_or(&qx["loopA"]).as_u64()));
    out.insert("loopB".into(), json!(p_ui.get("loopB").unwrap_or(&qx["loopB"]).as_u64()));
    out.insert("loopCount".into(), json!(num(p_ui.get("loopCount").unwrap_or(&qx["loopCount"]))));
    out.insert("bookmarks".into(), Value::Array(bookmarks));
    out.insert("bookmarksLoading".into(), json!(qp.loading));
    out.insert("bookmarksSaving".into(), json!(qp.saving));
    out.insert("bookmarkError".into(), json!(qp.bookmark_error.as_ref().map(|(e, _)| sanitize_text(e)).unwrap_or_default()));
    out.insert("tracks".into(), tracks_panel_projection(input.tracks));
    out.insert("mediaInfo".into(), media_info);
    out.insert("queue".into(), queue_json);
    out.insert("download".into(), download_json);
    out.insert("plugins".into(), plugins_json);
    Value::Object(out)
}

fn is_hex_color(raw: &str) -> bool {
    let b = raw.as_bytes();
    b.len() == 7 && b[0] == b'#' && b[1..].iter().all(|c| c.is_ascii_hexdigit())
}

fn effective_active_nodes<'a>(active_nodes: &'a [Value], route: &'a Route, scenes: &'a Value) -> &'a [Value] {
    if !active_nodes.is_empty() { active_nodes }
    else if route.params["playerUi"]["activeNodes"].is_array() { list(&route.params["playerUi"]["activeNodes"]) }
    else { list(&scenes["activeNodes"]) }
}

fn validate_track_choice(track: Option<&str>, tj: &Value, secondary: bool) -> Option<Value> {
    let Some(raw) = track else { return secondary.then_some(Value::Null); };
    let has_local = tj["localLyrics"].is_object();
    if raw == "lyrics" { return has_local.then(|| json!("lyrics")); }
    if raw == "translation" {
        return (secondary && has_local && tj["localLyrics"]["bilingual"] == true).then(|| json!("translation"));
    }
    let idx = raw.strip_prefix("remote:")?.parse::<usize>().ok()?;
    list(&tj["choices"]).iter()
        .any(|c| c["kind"] == "remote" && c["index"].as_u64() == Some(idx as u64))
        .then(|| json!(idx))
}

fn queue_row_matches(qx: &Value, index: usize, vid: &str, pid: &str) -> bool {
    list(&qx["items"]).get(index).is_some_and(|r| video_id(r) == vid && decimal_id(&r["partId"]) == pid)
}

/// Host-authoritative action resolver and validator for all `DrawerActionOp` variants.
#[allow(clippy::too_many_arguments)]
pub(crate) fn resolve_drawer_action(
    op: &DrawerActionOp,
    route: &Route,
    page: &Page,
    status: &Status,
    tracks: &Tracks,
    queue: &Queue,
    downloads_state: &Value,
    active_nodes: &[Value],
    scenes_state: &Value,
) -> DrawerHostCommand {
    let qp = queue.panel();
    let qx = &qp.extra;
    let clamp_seek = |ms: u64| if status.duration_ms > 0 { ms.min(status.duration_ms) } else { ms };
    match op {
        DrawerActionOp::Close => DrawerHostCommand::CloseDrawer,
        DrawerActionOp::SelectSection { section } if is_valid_section(section, status.live) => {
            DrawerHostCommand::SelectSection(section.clone())
        }
        DrawerActionOp::SetAspect { ratio } => match *ratio {
            "fit" => DrawerHostCommand::SetAspect("fit"),
            "fill" => DrawerHostCommand::SetAspect("fill"),
            "16:9" => DrawerHostCommand::SetAspect("16:9"),
            "4:3" => DrawerHostCommand::SetAspect("4:3"),
            _ => DrawerHostCommand::None,
        },
        DrawerActionOp::SetMirror { enabled } => DrawerHostCommand::SetMirror(*enabled),
        DrawerActionOp::SetSleepMinutes { minutes } if *minutes <= MAX_SLEEP_MINUTES => {
            DrawerHostCommand::Action(Action::Run("player.timer", json!(minutes)))
        }
        DrawerActionOp::SetSleepStopAt { mode } => match *mode {
            "off" => DrawerHostCommand::Action(Action::Run("player.timer", json!(0))),
            "end-of-track" | "end-of-queue" if !status.live => {
                DrawerHostCommand::Action(Action::Run("player.timerEnd", json!(mode)))
            }
            _ => DrawerHostCommand::None,
        },
        DrawerActionOp::SetLoopA if !status.live => DrawerHostCommand::Action(qp.action("queue.loopA")),
        DrawerActionOp::SetLoopB if !status.live => DrawerHostCommand::Action(qp.action("queue.loopB")),
        DrawerActionOp::ClearLoop => DrawerHostCommand::Action(qp.action("queue.loopClear")),
        DrawerActionOp::AddBookmark { label } if !status.live && label.trim().chars().count() <= MAX_BOOKMARK_LABEL_CHARS => {
            DrawerHostCommand::Action(Action::Run("queue.bookmarkSave", json!({ "session": qp.session, "label": label.trim() })))
        }
        DrawerActionOp::RemoveBookmark { id } if list(&qx["bookmarks"]).iter().any(|b| decimal_id(&b["id"]) == *id) => {
            DrawerHostCommand::Action(Action::Run("queue.bookmarkRemove", json!({ "session": qp.session, "id": id })))
        }
        DrawerActionOp::SeekBookmark { ms } | DrawerActionOp::SeekChapter { ms } if !status.live => {
            DrawerHostCommand::Action(Action::Run("player.seek", json!({ "ms": clamp_seek(*ms) })))
        }
        DrawerActionOp::TracksDanmaku { enabled } => DrawerHostCommand::Action(Action::Run("tracks.danmaku", json!({ "enabled": enabled }))),
        DrawerActionOp::TracksSubtitles { enabled } => DrawerHostCommand::Action(Action::Run("tracks.subtitles", json!({ "enabled": enabled }))),
        DrawerActionOp::TracksChapters { enabled } => DrawerHostCommand::Action(Action::Run("tracks.chapters", json!({ "enabled": enabled }))),
        DrawerActionOp::TracksStyleToggle { key, value } if matches!(*key, "top" | "bottom" | "scroll" | "overlap") => {
            DrawerHostCommand::Action(Action::Run("tracks.style", json!({ "key": key, "value": value })))
        }
        DrawerActionOp::TracksStyleNumber { key, value } if value.is_finite() => {
            let clamped = match *key {
                "opacity" => value.clamp(0.2, 1.0),
                "area" => value.clamp(0.25, 1.0),
                "fontSize" => value.clamp(14.0, 28.0),
                "speed" => value.clamp(0.6, 1.6),
                _ => return DrawerHostCommand::None,
            };
            let rounded = (f64::from(clamped) * 100.0).round() / 100.0;
            DrawerHostCommand::Action(Action::Run("tracks.style", json!({ "key": key, "value": rounded })))
        }
        DrawerActionOp::TracksPrimary { track } => validate_track_choice(track.as_deref(), &tracks.projection_json(), false)
            .map_or(DrawerHostCommand::None, |v| DrawerHostCommand::Action(Action::Run("tracks.primary", json!({ "track": v })))),
        DrawerActionOp::TracksSecondary { track } => validate_track_choice(track.as_deref(), &tracks.projection_json(), true)
            .map_or(DrawerHostCommand::None, |v| DrawerHostCommand::Action(Action::Run("tracks.secondary", json!({ "track": v })))),
        DrawerActionOp::TracksOffset { ms } => DrawerHostCommand::Action(Action::Run("tracks.offset", json!({ "ms": (*ms).clamp(-5000, 5000) }))),
        DrawerActionOp::TracksRetry { target } if matches!(*target, "settings" | "catalog" | "danmaku" | "chapters" | "lyrics" | "primary" | "secondary") => {
            DrawerHostCommand::Action(Action::Run("tracks.retry", json!({ "target": target })))
        }
        DrawerActionOp::TracksManual => DrawerHostCommand::Action(Action::Run("tracks.manual", json!({}))),
        DrawerActionOp::TracksLyricOp { op: lop, line, input, version } => {
            if !matches!(*lop, "paste" | "file" | "export" | "rename" | "remove" | "line" | "translation" | "clearTranslation" | "time") {
                return DrawerHostCommand::None;
            }
            let tj = tracks.projection_json();
            let has_local = tj["localLyrics"].is_object();
            let stored_ver = tj["localLyrics"]["version"].as_u64();
            // A06: strict version binding whenever local lyrics exist; never backfill missing version.
            if *lop != "export" {
                match (has_local, stored_ver, *version) {
                    (true, Some(cur), Some(req)) if req == cur => {}
                    (true, Some(_), _) => return DrawerHostCommand::None,
                    (false, _, Some(_)) => return DrawerHostCommand::None,
                    _ => {}
                }
            }
            if matches!(*lop, "rename" | "remove") && !has_local { return DrawerHostCommand::None; }
            if matches!(*lop, "line" | "translation" | "clearTranslation" | "time")
                && (!has_local || line.is_none_or(|i| i >= list(&tj["cues"]).len()))
            {
                return DrawerHostCommand::None;
            }
            if *lop == "export" && list(&tj["cues"]).is_empty() {
                return DrawerHostCommand::None;
            }
            let (vid, pid) = (current_video_id(route, page, qx), current_part_id(route, page, qx));
            if vid.is_empty() && tj["hasVideo"] != true { return DrawerHostCommand::None; }
            let wire_op = if *lop == "clearTranslation" { "translation" } else { *lop };
            let mut payload = json!({
                "videoId": vid,
                "partId": pid,
                "op": wire_op,
                "version": version.map(Value::from).unwrap_or(Value::Null),
            });
            if let Some(idx) = *line { payload["line"] = json!(idx); }
            // B17: file import / export without pre-supplied path must emit Action::Input so Android
            // invokes native SAF pick_document and desktop invokes host pendingInput modal.
            if matches!(*lop, "file" | "export") && input.as_deref().is_none_or(|s| s.trim().is_empty()) {
                payload["input"] = json!("$input");
                let label = if *lop == "file" { "lyric.import" } else { "lyric.export" };
                return DrawerHostCommand::Action(Action::Input {
                    label: label.to_owned(),
                    initial: String::new(),
                    submit: Box::new(Action::Run("tracks.lyrics", payload)),
                });
            }
            if *lop == "clearTranslation" { payload["input"] = json!(""); }
            else if let Some(text) = input { payload["input"] = json!(text); }
            DrawerHostCommand::Action(Action::Run("tracks.lyrics", payload))
        }
        DrawerActionOp::SendDanmaku { text, mode, color } => {
            let trimmed = text.trim();
            let (vid, pid) = (current_video_id(route, page, qx), current_part_id(route, page, qx));
            if status.live || trimmed.is_empty() || trimmed.chars().count() > MAX_DANMAKU_CHARS
                || !matches!(*mode, 1 | 4 | 5) || !is_hex_color(color) || vid.is_empty() || pid.is_empty()
            {
                return DrawerHostCommand::None;
            }
            DrawerHostCommand::Action(Action::Run("danmaku.send", json!({
                "cid": pid, "partId": pid, "videoId": vid, "bvid": vid, "text": trimmed,
                "timeMs": status.position_ms, "color": color.to_ascii_uppercase(), "mode": mode, "fontSize": 25,
            })))
        }
        DrawerActionOp::DownloadStartBatch { quality, audio_only, part_ids } => {
            let allowed: &[u32] = if status.qualities.is_empty() { &[80u32, 64, 32] } else { status.qualities.as_slice() };
            if status.live || part_ids.is_empty() || part_ids.len() > MAX_BATCH_DOWNLOADS || (!*audio_only && !allowed.contains(quality)) {
                return DrawerHostCommand::None;
            }
            let mode = if *audio_only { "audio" } else { "video" };
            let (cands, parts, vid) = (raw_download_candidates(downloads_state), raw_parts(route, page), current_video_id(route, page, qx));
            let mut seen = HashSet::new();
            let mut items = Vec::with_capacity(part_ids.len());
            for pid in part_ids {
                if !seen.insert(pid.as_str()) { continue; }
                let mut target = if !cands.is_empty() {
                    let Some(found) = cands.iter().find(|c| decimal_id(&c["partId"]) == *pid || first(c, &["key", "id"]) == pid.as_str()) else { return DrawerHostCommand::None; };
                    if !candidate_selectable(found, mode) { return DrawerHostCommand::None; }
                    let mut t = found.clone();
                    if let Some(m) = t.as_object_mut() { m.remove("options"); }
                    t
                } else {
                    let Some(p) = parts.iter().find(|p| decimal_id(p.get("partId").unwrap_or(&p["id"])) == *pid) else { return DrawerHostCommand::None; };
                    if vid.is_empty() { return DrawerHostCommand::None; }
                    json!({ "videoId": vid, "partId": pid, "title": first(p, &["title", "label"]), "durationMs": num(&p["durationMs"]) })
                };
                target["mode"] = json!(mode);
                if !*audio_only { target["quality"] = json!(quality); }
                items.push(target);
            }
            if items.is_empty() { DrawerHostCommand::None }
            else { DrawerHostCommand::Action(Action::Run("player.downloadBatch", json!({ "items": items }))) }
        }
        DrawerActionOp::SceneSave { name } => {
            let trimmed = name.trim();
            let nodes: Vec<Value> = effective_active_nodes(active_nodes, route, scenes_state).iter().filter_map(normalized_scene_node).collect();
            if trimmed.is_empty() || trimmed.chars().count() > MAX_SCENE_NAME_CHARS || nodes.is_empty() || nodes.len() > MAX_SCENE_NODES {
                DrawerHostCommand::None
            } else {
                DrawerHostCommand::Action(Action::Run("audioScenes.save", json!({ "name": trimmed, "nodes": nodes })))
            }
        }
        DrawerActionOp::SceneRestore { id } if list(&scenes_state["items"]).iter().any(|sc| decimal_id(&sc["id"]) == *id) => {
            DrawerHostCommand::Action(Action::Run("audioScenes.restore", json!({ "id": id })))
        }
        DrawerActionOp::SceneDelete { id } if list(&scenes_state["items"]).iter().any(|sc| decimal_id(&sc["id"]) == *id) => {
            DrawerHostCommand::Action(Action::Run("audioScenes.remove", json!({ "id": id })))
        }
        DrawerActionOp::SceneOverwrite { id } => {
            let nodes: Vec<Value> = effective_active_nodes(active_nodes, route, scenes_state).iter().filter_map(normalized_scene_node).collect();
            let Some(sc) = list(&scenes_state["items"]).iter().find(|sc| decimal_id(&sc["id"]) == *id) else { return DrawerHostCommand::None; };
            if nodes.is_empty() || nodes.len() > MAX_SCENE_NODES { DrawerHostCommand::None }
            else { DrawerHostCommand::Action(Action::Run("audioScenes.save", json!({ "id": id, "name": s(&sc["name"]), "nodes": nodes }))) }
        }
        DrawerActionOp::SceneRename { id, name } => {
            let trimmed = name.trim();
            if trimmed.is_empty() || trimmed.chars().count() > MAX_SCENE_NAME_CHARS
                || !list(&scenes_state["items"]).iter().any(|sc| decimal_id(&sc["id"]) == *id)
            { DrawerHostCommand::None }
            else { DrawerHostCommand::Action(Action::Run("audioScenes.rename", json!({ "id": id, "name": trimmed }))) }
        }
        DrawerActionOp::SceneCopy { id, name } => {
            let trimmed = name.trim();
            let Some(sc) = list(&scenes_state["items"]).iter().find(|sc| decimal_id(&sc["id"]) == *id) else { return DrawerHostCommand::None; };
            let nodes = list(&sc["nodes"]);
            if trimmed.is_empty() || trimmed.chars().count() > MAX_SCENE_NAME_CHARS || nodes.is_empty() { DrawerHostCommand::None }
            else { DrawerHostCommand::Action(Action::Run("audioScenes.save", json!({ "name": trimmed, "nodes": nodes }))) }
        }
        DrawerActionOp::PluginBypass { enabled } => DrawerHostCommand::Action(Action::Run("player.pluginBypass", json!(enabled))),
        DrawerActionOp::PluginMove { id, delta } if *delta == -1 || *delta == 1 => {
            let nodes = effective_active_nodes(active_nodes, route, scenes_state);
            let Some(from) = nodes.iter().position(|n| first(n, &["id", "pluginId", "instanceId"]) == id.as_str()) else { return DrawerHostCommand::None; };
            let Some(to) = from.checked_add_signed(*delta as isize).filter(|&to| to < nodes.len()) else { return DrawerHostCommand::None; };
            DrawerHostCommand::Action(Action::Run("player.pluginMove", json!({ "from": from, "to": to })))
        }
        DrawerActionOp::OpenExtension { id } if !id.is_empty() && id.len() <= 128 && id.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-' | b'_')) => {
            DrawerHostCommand::OpenExtension(id.clone())
        }
        DrawerActionOp::QueuePlay { index, video_id: vid, part_id: pid } if queue_row_matches(qx, *index, vid, pid) => {
            DrawerHostCommand::Action(Action::Run("queue.play", json!({ "index": index, "videoId": vid, "partId": pid })))
        }
        DrawerActionOp::QueueRemove { index, video_id: vid, part_id: pid } if queue_row_matches(qx, *index, vid, pid) => {
            DrawerHostCommand::Action(Action::Run("queue.remove", json!({ "index": index, "videoId": vid, "partId": pid })))
        }
        DrawerActionOp::QueueMove { index, to, video_id: vid, part_id: pid }
            if *index != *to && *to < list(&qx["items"]).len() && queue_row_matches(qx, *index, vid, pid) =>
        {
            DrawerHostCommand::Action(Action::Run("queue.move", json!({ "index": index, "to": to, "videoId": vid, "partId": pid })))
        }
        DrawerActionOp::QueueClear if qx["enabled"] == true && !list(&qx["items"]).is_empty() => {
            DrawerHostCommand::Action(Action::Run("queue.clear", json!({})))
        }
        DrawerActionOp::SelectQueueRow { index } if *index < list(&qx["items"]).len() => {
            DrawerHostCommand::SelectQueueRow(*index)
        }
        DrawerActionOp::QueueCycleMode => DrawerHostCommand::Action(Action::Run("queue.mode", json!({}))),
        DrawerActionOp::QueueToggleAutoNext { enabled } => DrawerHostCommand::Action(Action::Run("queue.autoNext", json!({ "enabled": enabled }))),
        DrawerActionOp::EnqueueAllEpisodes => {
            let mut items: Vec<Value> = list(&raw_season(route, page)["sections"]).iter()
                .flat_map(|sec| list(&sec["episodes"]))
                .map(|ep| { let mut v = ep.clone(); v["videoId"] = json!(canonical_episode_id(ep)); v })
                .collect();
            if items.is_empty() {
                let vid = current_video_id(route, page, qx);
                if !vid.is_empty() {
                    items = raw_parts(route, page).iter().map(|p| json!({
                        "videoId": vid, "partId": decimal_id(p.get("partId").unwrap_or(&p["id"])),
                        "title": first(p, &["title", "label"]), "durationMs": num(&p["durationMs"]),
                    })).collect();
                }
            }
            if items.is_empty() { DrawerHostCommand::None }
            else { DrawerHostCommand::Action(Action::Run("ui.enqueueAll", json!({ "items": items }))) }
        }
        DrawerActionOp::SelectPart { part_id } if raw_parts(route, page).iter().any(|p| decimal_id(p.get("partId").unwrap_or(&p["id"])) == *part_id) => {
            DrawerHostCommand::SelectPart(part_id.clone())
        }
        DrawerActionOp::SelectEpisode { episode_id } if list(&raw_season(route, page)["sections"]).iter()
            .flat_map(|sec| list(&sec["episodes"])).any(|ep| canonical_episode_id(ep) == *episode_id) =>
        {
            DrawerHostCommand::SelectEpisode(episode_id.clone())
        }
        DrawerActionOp::SelectSeason { season_id } => {
            let (d, sec) = (detail_value(route, page), raw_season(route, page));
            let seasons = if d["seasons"].is_array() { list(&d["seasons"]) } else { list(&sec["seasons"]) };
            if seasons.iter().any(|o| decimal_id(o.get("seasonId").unwrap_or(&o["id"])) == *season_id) {
                DrawerHostCommand::SelectSeason(season_id.clone())
            } else { DrawerHostCommand::None }
        }
        DrawerActionOp::SelectSectionIndex { section_index } if *section_index < list(&raw_season(route, page)["sections"]).len() => {
            DrawerHostCommand::SelectSectionIndex(*section_index)
        }
        _ => DrawerHostCommand::None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use miaobb_native_host::{HostConfig, NativeHost};
    use tempfile::TempDir;
    use tokio::runtime::Handle;

    async fn test_env() -> (TempDir, Tracks, Queue) {
        let dir = tempfile::tempdir().unwrap();
        let host = NativeHost::new(HostConfig {
            platform: "desktop".into(),
            data_dir: dir.path().to_owned(),
            source_mode: Some("fixture".into()),
        }).await.unwrap();
        let program = crate::script::Script::new().unwrap().program();
        (dir, Tracks::new(host.clone(), Handle::current(), program), Queue::new(host, Handle::current()))
    }

    fn sample_page() -> Page {
        let mut page = Page::default();
        page.extra = json!({
            "videoId": "BV1TEST0001", "partId": "101",
            "detail": {
                "videoId": "BV1TEST0001", "title": "Concert",
                "parts": [{ "id": "101", "title": "Part 1", "durationMs": 60000 }, { "id": "102", "title": "Part 2", "durationMs": 90000 }],
                "seasons": [{ "seasonId": "s1", "title": "Season 1" }],
                "season": { "seasonId": "s1", "sections": [{ "title": "Main", "episodes": [
                    { "isPgc": true, "epId": 5001, "bvid": "BV1TEST0001", "partId": "101", "title": "EP 1",
                      "coverUrl": "http://127.0.0.1:9999/ep1.jpg", "durationMs": 60000 }
                ]}]}
            }
        });
        page
    }

    #[tokio::test]
    async fn layout_modes_and_projection_register_assets_without_raw_urls() {
        let (_dir, tracks, queue) = test_env().await;
        let route = Route::new("detail", json!({ "videoId": "BV1TEST0001", "partId": "101" }));
        let (page, auth, settings) = (sample_page(), json!({ "status": "authenticated" }), json!({ "showDanmaku": true, "showSubtitles": true, "enablePlayQueue": true }));
        let mut status = Status { live: true, quality: 10000, qualities: vec![10000, 400], lines: vec!["Line A".into(), "Line B".into()], line: 1, volume: 0.75, speed: 1.0, ..Status::default() };
        let mut media = MediaImageStore::new();
        let downloads = json!({ "downloadCandidates": [{ "key": "BV1TEST0001::101", "videoId": "BV1TEST0001", "partId": "101", "displayTitle": "P1", "isCurrent": true, "status": "none", "options": { "video": { "status": "none", "enabled": true }, "audio": { "status": "none", "enabled": true } } }] });
        let scenes = json!({ "items": [{ "id": "sc1", "name": "Studio", "nodes": [{ "pluginId": "eq.a", "nodeId": "eq" }] }] });
        let active_nodes = vec![json!({ "id": "eq.a", "pluginId": "eq.a", "nodeId": "eq", "name": "EQ" })];
        let names = vec!["EQ".to_owned()];

        let make = |section: &str, full: bool, vw: f32, st: &Status, m: &mut MediaImageStore| {
            drawer_projection(&DrawerProjectionInput {
                open: true, section, from_hub: true, route: &route, page: &page, auth: &auth,
                settings: &settings, status: st, tracks: &tracks, queue: &queue, fullscreen: full,
                viewport_w: vw, viewport_h: 720.0, stage_rect: [0.0, 0.0, 800.0, 450.0],
                anchor_rect: Some([700.0, 400.0, 80.0, 36.0]), pending: false, coarse: false,
                aspect_ratio: "16:9", mirror_horizontal: true, sleep_remaining_minutes: Some(30), sleep_mode: "timer",
                sleep_fading: false, downloads_state: &downloads, download_pending: false,
                scenes_state: &scenes, active_nodes: &active_nodes, active_plugin_names: &names,
                plugins_bypassed: false, external_effect: false, active_plugin_count: 1,
                catalog_json: None, selected_extension_id: "", extension_detail_json: None,
            }, m)
        };

        let live_pop = make("quality", true, 1280.0, &status, &mut media);
        assert_eq!((live_pop["livePopup"].clone(), live_pop["split"].clone(), live_pop["embedded"].clone()), (json!(true), json!(false), json!(false)));
        status.live = false;
        status.qualities = vec![80, 64];
        let split = make("danmaku", true, 1024.0, &status, &mut media);
        assert_eq!((split["split"].clone(), split["dockedRight"].clone(), split["livePopup"].clone()), (json!(true), json!(true), json!(false)));
        assert!(!split.to_string().contains("127.0.0.1"));
        assert!(split["queue"]["episodes"][0]["coverAsset"].as_str().unwrap().starts_with("m:"));
        assert_eq!(split["plugins"]["scenes"][0]["active"], true);
        let emb = make("queue", false, 900.0, &status, &mut media);
        assert_eq!((emb["embedded"].clone(), emb["split"].clone()), (json!(true), json!(false)));
        let sheet = make("hub", false, 600.0, &status, &mut media);
        assert_eq!((sheet["embedded"].clone(), sheet["dockedRight"].clone()), (json!(false), json!(false)));
        let tp = tracks_panel_projection(&tracks);
        assert_eq!(tp["hasVideo"], false);
        assert!(tp["choices"].is_array());
    }

    #[tokio::test]
    async fn resolver_enforces_authoritative_validation_across_ops() {
        let (_dir, tracks, queue) = test_env().await;
        let route = Route::new("detail", json!({
            "videoId": "BV1TEST0001", "partId": "101",
            "playerUi": { "activeNodes": [{ "id": "p1", "pluginId": "p1", "nodeId": "eq" }, { "id": "p2", "pluginId": "p2", "nodeId": "comp" }] }
        }));
        let page = sample_page();
        let mut status = Status { live: true, duration_ms: 60_000, qualities: vec![80, 64], ..Status::default() };
        let downloads = json!({ "downloadCandidates": [{ "key": "BV1TEST0001::101", "videoId": "BV1TEST0001", "partId": "101", "status": "none", "options": { "video": { "status": "none", "enabled": true }, "audio": { "status": "none", "enabled": true } } }] });
        let scenes = json!({ "items": [{ "id": "sc1", "name": "Warm", "nodes": [{ "pluginId": "p1", "nodeId": "eq" }] }] });
        let call = |op: DrawerActionOp, st: &Status| resolve_drawer_action(&op, &route, &page, st, &tracks, &queue, &downloads, &[], &scenes);

        assert_eq!(call(DrawerActionOp::SelectSection { section: "download".into() }, &status), DrawerHostCommand::None);
        assert_eq!(call(DrawerActionOp::SelectSection { section: "line".into() }, &status), DrawerHostCommand::SelectSection("line".into()));
        status.live = false;
        assert_eq!(call(DrawerActionOp::SetAspect { ratio: "21:9" }, &status), DrawerHostCommand::None);
        assert_eq!(call(DrawerActionOp::SetAspect { ratio: "16:9" }, &status), DrawerHostCommand::SetAspect("16:9"));
        assert_eq!(call(DrawerActionOp::SetSleepMinutes { minutes: 241 }, &status), DrawerHostCommand::None);
        assert_eq!(call(DrawerActionOp::SetSleepMinutes { minutes: 45 }, &status), DrawerHostCommand::Action(Action::Run("player.timer", json!(45))));
        assert_eq!(call(DrawerActionOp::TracksStyleNumber { key: "opacity", value: 9.0 }, &status), DrawerHostCommand::Action(Action::Run("tracks.style", json!({ "key": "opacity", "value": 1.0 }))));
        assert_eq!(call(DrawerActionOp::TracksStyleNumber { key: "fontSize", value: 10.0 }, &status), DrawerHostCommand::Action(Action::Run("tracks.style", json!({ "key": "fontSize", "value": 14.0 }))));
        assert_eq!(call(DrawerActionOp::TracksPrimary { track: Some("remote:0".into()) }, &status), DrawerHostCommand::None);
        assert_eq!(call(DrawerActionOp::TracksSecondary { track: None }, &status), DrawerHostCommand::Action(Action::Run("tracks.secondary", json!({ "track": Value::Null }))));
        assert_eq!(call(DrawerActionOp::DownloadStartBatch { quality: 120, audio_only: false, part_ids: vec!["101".into()] }, &status), DrawerHostCommand::None);
        assert_eq!(call(DrawerActionOp::DownloadStartBatch { quality: 80, audio_only: false, part_ids: vec!["999".into()] }, &status), DrawerHostCommand::None);
        assert!(matches!(call(DrawerActionOp::DownloadStartBatch { quality: 80, audio_only: false, part_ids: vec!["101".into()] }, &status), DrawerHostCommand::Action(Action::Run("player.downloadBatch", _))));
        assert_eq!(call(DrawerActionOp::SendDanmaku { text: "hi".into(), mode: 1, color: "red".into() }, &status), DrawerHostCommand::None);
        assert!(matches!(call(DrawerActionOp::SendDanmaku { text: "hello".into(), mode: 1, color: "#00ffaa".into() }, &status), DrawerHostCommand::Action(Action::Run("danmaku.send", _))));
        assert_eq!(call(DrawerActionOp::PluginMove { id: "p1".into(), delta: 1 }, &status), DrawerHostCommand::Action(Action::Run("player.pluginMove", json!({ "from": 0, "to": 1 }))));
        assert_eq!(call(DrawerActionOp::PluginMove { id: "p1".into(), delta: -1 }, &status), DrawerHostCommand::None);
        assert_eq!(call(DrawerActionOp::SceneRestore { id: "missing".into() }, &status), DrawerHostCommand::None);
        assert_eq!(call(DrawerActionOp::SceneRestore { id: "sc1".into() }, &status), DrawerHostCommand::Action(Action::Run("audioScenes.restore", json!({ "id": "sc1" }))));
        assert_eq!(call(DrawerActionOp::OpenExtension { id: "ext.eq".into() }, &status), DrawerHostCommand::OpenExtension("ext.eq".into()));
        assert_eq!(call(DrawerActionOp::OpenExtension { id: "../bad".into() }, &status), DrawerHostCommand::None);
        assert_eq!(call(DrawerActionOp::QueuePlay { index: 0, video_id: "WRONG".into(), part_id: "101".into() }, &status), DrawerHostCommand::None);
        assert_eq!(call(DrawerActionOp::SelectPart { part_id: "102".into() }, &status), DrawerHostCommand::SelectPart("102".into()));
        assert_eq!(call(DrawerActionOp::SelectPart { part_id: "999".into() }, &status), DrawerHostCommand::None);
        assert_eq!(call(DrawerActionOp::SelectEpisode { episode_id: "ep5001".into() }, &status), DrawerHostCommand::SelectEpisode("ep5001".into()));
        assert_eq!(call(DrawerActionOp::SelectSeason { season_id: "s1".into() }, &status), DrawerHostCommand::SelectSeason("s1".into()));
        assert_eq!(call(DrawerActionOp::SelectSectionIndex { section_index: 0 }, &status), DrawerHostCommand::SelectSectionIndex(0));
        assert_eq!(call(DrawerActionOp::SelectSectionIndex { section_index: 2 }, &status), DrawerHostCommand::None);
    }
}
