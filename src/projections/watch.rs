//! Pure non-drawing data projections and host-authoritative action resolvers
//! for `VideoDetail` and `Player` routes.
//!
//! Architecture invariants:
//! - Zero Skia/UiEngine drawing, zero Chinese UI copy, zero raw URLs/paths/tokens.
//! - Every mutating/playback intent validates against the current authoritative page/session state.

#![forbid(unsafe_code)]

use std::{
    collections::HashSet,
    time::{SystemTime, UNIX_EPOCH},
};

use serde_json::{Value, json};

use crate::{
    bindings::{
        media_image::MediaImageStore,
        ui_intents::{CardMenuOp, WatchActionOp},
    },
    model::{Action, Card, Page, Route},
    queue::{Queue, ReadingQueue},
};

use super::{cover, decimal_id, first, list, normalize_timestamp_ms, num, s};

const MAX_TAG_COUNT: usize = 12;
const MAX_SEEK_FALLBACK_MS: u64 = 86_400_000;
const RESUME_MIN_POS_MS: u64 = 5_000;
const RESUME_TAIL_GUARD_MS: u64 = 10_000;
const RESUME_FRESH_WINDOW_MS: u64 = 60_000;

/// Resolves a canonical episode identifier across PGC/UGC payloads.
pub(crate) fn episode_id(ep: &Value) -> String {
    if ep["isPgc"] == true {
        let ep_num = num(&ep["epId"]).max(num(&ep["episodeId"]));
        if ep_num > 0 {
            return format!("ep{ep_num}");
        }
        return first(ep, &["videoId", "bvid", "id"]).to_owned();
    }
    let direct = first(ep, &["videoId", "bvid"]);
    if !direct.is_empty() {
        return direct.to_owned();
    }
    for key in ["episodeId", "epId", "id"] {
        let raw = decimal_id(&ep[key]);
        if !raw.is_empty() && raw != "0" {
            return raw;
        }
    }
    String::new()
}

/// Host command emitted by `resolve_watch_action`.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum WatchHostCommand {
    Action(Action),
    OpenDrawer(String),
    CopyText(String),
    QueryCardFacts(String),
    SelectWatchTab(&'static str),
    SelectEpisodeListTab(&'static str),
    SelectSectionIndex(usize),
    DismissResume,
    DismissFocus,
    RetryFocus,
    RetryRelated,
    FetchAiSummary,
    StartInlineDownload { quality: u32, audio_only: bool },
    None,
}

fn is_authenticated(auth: &Value) -> bool {
    s(&auth["status"]) == "authenticated"
}

fn current_user_id(auth: &Value) -> u64 {
    if is_authenticated(auth) { num(&auth["user"]["id"]) } else { 0 }
}

fn is_decimal_id(raw: &str) -> bool {
    !raw.is_empty()
        && raw.bytes().all(|b| b.is_ascii_digit())
        && raw.parse::<u64>().is_ok_and(|v| v > 0)
}

fn now_epoch_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64
}

fn same_part(a: &Value, b: &Value) -> bool {
    let (sa, sb) = (s(a), s(b));
    (!sa.is_empty() && !sb.is_empty() && sa == sb) || (num(a) > 0 && num(a) == num(b))
}

fn current_part_index(parts: &[Value], extra: &Value) -> usize {
    parts.iter().position(|p| same_part(&p["id"], &extra["partId"])).unwrap_or(0)
}

fn part_duration_ms(parts: &[Value], index: usize, detail: &Value) -> u64 {
    parts
        .get(index)
        .map(|p| num(&p["durationMs"]))
        .filter(|&d| d > 0)
        .unwrap_or_else(|| num(&detail["durationMs"]))
}

fn is_current_episode(ep: &Value, detail: &Value, extra: &Value) -> bool {
    let active_ep = num(&detail["pgc"]["epId"]);
    let item_ep = num(&ep["epId"]).max(num(&ep["episodeId"]));
    if active_ep > 0 && item_ep > 0 {
        return active_ep == item_ep;
    }
    let ep_key = episode_id(ep);
    [first(extra, &["videoId"]), first(detail, &["bvid", "videoId"])]
        .into_iter()
        .any(|vid| !vid.is_empty() && (ep_key == vid || s(&ep["videoId"]) == vid))
}

fn classify_error_state(failure: Option<&str>) -> Option<(&'static str, bool)> {
    let raw = failure?.trim();
    if raw.is_empty() {
        return None;
    }
    let upper = raw.to_ascii_uppercase();
    if upper.contains("PLAYBACK_CHEESE_UNSUPPORTED") || upper.contains("CHEESE") || upper.contains("CLASSROOM") {
        return Some(("classroom", false));
    }
    if upper.contains("PLAYBACK_REGION_RESTRICTED")
        || upper.contains("GEO_BLOCKED")
        || upper.contains("REGION")
        || upper.contains("-10403")
        || upper.contains("AREA_LIMIT")
    {
        return Some(("region", false));
    }
    if upper.contains("PLAYBACK_VIP_OR_CHARGING_REQUIRED") || upper.contains("CHARGING_REQUIRED") || upper.contains("VIP") {
        return Some(("vip", false));
    }
    Some(("network", true))
}

fn page_load_failure(page: &Page, loading: bool) -> Value {
    if loading {
        return Value::Null;
    }
    let Some(msg) = page.failure.as_deref().map(str::trim).filter(|m| !m.is_empty()) else {
        return Value::Null;
    };
    let retryable = classify_error_state(Some(msg)).is_none_or(|(_, r)| r);
    json!({ "phase": "initial", "message": msg, "retryable": retryable })
}

fn lookup_card_fact<'a>(card_facts: Option<&'a Value>, video_id: &str) -> Option<&'a Value> {
    let facts = card_facts.filter(|v| v.is_object())?;
    if video_id.is_empty() {
        return None;
    }
    if s(&facts["videoId"]) == video_id {
        return Some(facts);
    }
    facts.get(video_id).filter(|v| v.is_object())
}

fn fact_watch_later(fact: Option<&Value>) -> Option<bool> {
    fact.and_then(|f| f["inWatchLater"].as_bool().or_else(|| f["cachedPresent"].as_bool()))
}

fn fact_author_blocked(fact: Option<&Value>) -> Option<bool> {
    fact.and_then(|f| f["isAuthorBlocked"].as_bool().or_else(|| f["cachedBlocked"].as_bool()))
}

fn resume_valid(pos_ms: u64, dur_ms: u64) -> bool {
    pos_ms >= RESUME_MIN_POS_MS && (dur_ms == 0 || pos_ms.saturating_add(RESUME_TAIL_GUARD_MS) < dur_ms)
}

#[allow(clippy::too_many_arguments)]
fn project_resume_prompt(
    route: &Route,
    page: &Page,
    detail: &Value,
    parts: &[Value],
    settings: &Value,
    authenticated: bool,
    attached: bool,
    now_ms: u64,
) -> Value {
    let p = &route.params;
    if parts.is_empty()
        || p["resumeDismissed"] == true
        || !p["startMs"].is_null()
        || num(&p["partId"]) > 0
        || num(&p["partNumber"]) > 0
        || (settings["resumePlayback"] != false && settings["showResumePrompt"] == false)
    {
        return Value::Null;
    }
    let resume = &page.extra["resume"];
    let local_idx = parts.iter().position(|part| same_part(&part["id"], &resume["partId"])).unwrap_or(0);
    let local_ms = num(&resume["positionMs"]);
    let local_dur = part_duration_ms(parts, local_idx, detail);
    let mut chosen: Option<(usize, u64)> = None;

    if authenticated && settings["syncCloudHistory"] != false {
        let pgc = &detail["pgc"];
        let (remote_idx, remote_ms, remote_dur, remote_finished) = if pgc.is_object() {
            let same_ep = num(&pgc["lastEpId"]) != 0 && pgc["lastEpId"] == pgc["epId"];
            (Some(0), num(&pgc["lastTimeMs"]), part_duration_ms(parts, 0, detail), pgc["lastFinished"] == true || !same_ep)
        } else {
            let cloud = &page.extra["cloudProgress"];
            let idx = parts.iter().position(|part| same_part(&part["id"], &cloud["cid"]));
            (idx, num(&cloud["positionMs"]), part_duration_ms(parts, idx.unwrap_or(0), detail), cloud["finished"] == true)
        };
        let watched_ms = normalize_timestamp_ms(&resume["watchedAt"]);
        let fresh = watched_ms > 0 && now_ms < watched_ms.saturating_add(RESUME_FRESH_WINDOW_MS);
        let ahead = remote_idx.is_some_and(|ri| ri != local_idx)
            || remote_ms > local_ms.saturating_add(RESUME_TAIL_GUARD_MS);
        if !remote_finished && resume_valid(remote_ms, remote_dur) && (local_ms <= RESUME_MIN_POS_MS || (!fresh && ahead)) {
            chosen = Some((remote_idx.unwrap_or(0), remote_ms));
        }
    }
    if chosen.is_none() && resume_valid(local_ms, local_dur) {
        chosen = Some((local_idx, local_ms));
    }
    let Some((part_index, pos_ms)) = chosen else { return Value::Null };
    json!({
        "partIndex": part_index,
        "partNumber": part_index + 1,
        "partCount": parts.len(),
        "positionMs": pos_ms,
        "samePart": part_index == current_part_index(parts, &page.extra),
        "playing": attached,
    })
}

fn project_ai_summary(route: &Route, page: &Page, detail: &Value, authenticated: bool, loading: bool) -> Value {
    let bvid = first(detail, &["bvid", "videoId"]);
    let part_id = decimal_id(&page.extra["partId"]);
    let available = detail.is_object()
        && authenticated
        && !detail["pgc"].is_object()
        && detail["offline"] != true
        && !bvid.is_empty()
        && !part_id.is_empty();
    let summary_obj = &page.extra["summary"];
    let outlines: Vec<Value> = list(&summary_obj["outline"])
        .iter()
        .map(|entry| {
            let points: Vec<Value> = list(&entry["partOutline"])
                .iter()
                .map(|pt| json!({ "timestampSec": num(&pt["timestamp"]), "content": s(&pt["content"]) }))
                .collect();
            json!({ "title": s(&entry["title"]), "timestampSec": num(&entry["timestamp"]), "points": points })
        })
        .collect();
    json!({
        "available": available,
        "loading": page.extra["_summaryRequested"] == true
            || (loading && !summary_obj.is_object() && s(&route.params["tab"]) == "summary"),
        "failed": !s(&page.extra["summaryError"]).is_empty(),
        "unsupported": s(&summary_obj["status"]) == "unsupported",
        "summary": s(&summary_obj["summary"]),
        "outlines": outlines,
    })
}

fn project_detail(
    page: &Page,
    detail: &Value,
    auth: &Value,
    card_facts: Option<&Value>,
    media_images: &mut MediaImageStore,
) -> Value {
    if !detail.is_object() {
        return Value::Null;
    }
    let (pgc, rel, stats) = (&detail["pgc"], &detail["relation"], &detail["stats"]);
    let (is_pgc, is_offline) = (pgc.is_object(), detail["offline"] == true);
    let bvid = first(detail, &["bvid", "videoId", "id"]);
    let video_id = match first(&page.extra, &["videoId"]) { "" => bvid, v => v };
    let parts = list(&detail["parts"]);
    let part_id = match decimal_id(&page.extra["partId"]) {
        raw if !raw.is_empty() => raw,
        _ => parts.first().map(|p| decimal_id(&p["id"])).unwrap_or_default(),
    };
    let title = match s(&detail["title"]) {
        "" => page.poster.as_ref().map_or("", |c| c.title.trim()),
        t => t,
    };
    let cover_url = cover(detail);
    let author_mid_raw = decimal_id(&detail["authorId"]);
    let author_mid_num = num(&detail["authorId"]);
    let user_id = current_user_id(auth);
    let author_name = match first(detail, &["creator", "authorName"]) {
        "" => s(&pgc["seasonTitle"]),
        c => c,
    };
    let raw_avatar = first(detail, &["authorAvatar", "authorAvatarUrl", "authorAvatarResourceId"]);
    let avatar_url = if raw_avatar.is_empty() && is_pgc { cover_url } else { raw_avatar };
    let staff: Vec<Value> = list(&detail["staff"])
        .iter()
        .map(|m| {
            let av = first(m, &["avatarUrl", "avatarResourceId"]);
            json!({
                "mid": decimal_id(&m["mid"]),
                "name": s(&m["name"]),
                "role": first(m, &["title", "role"]),
                "avatarAsset": media_images.register_asset(av),
            })
        })
        .collect();
    let author_fans = num(&detail["authorFans"]).max(
        list(&detail["staff"])
            .iter()
            .find(|m| author_mid_num > 0 && num(&m["mid"]) == author_mid_num)
            .map_or(0, |m| num(&m["follower"])),
    );
    let mut seen_tags = HashSet::new();
    let tags: Vec<Value> = list(&page.extra["tags"])
        .iter()
        .filter_map(|tag| {
            let name = first(tag, &["tagName", "name"]);
            (!name.is_empty() && seen_tags.insert(name.to_lowercase()))
                .then(|| json!({ "id": decimal_id(&tag["tagId"]), "name": name }))
        })
        .take(MAX_TAG_COUNT)
        .collect();
    let non_zero_id = |v: &Value| {
        let raw = decimal_id(v);
        if raw == "0" { String::new() } else { raw }
    };
    let season_id = match non_zero_id(&pgc["seasonId"]) {
        sid if !sid.is_empty() => sid,
        _ => non_zero_id(&detail["season"]["seasonId"]),
    };
    json!({
        "videoId": video_id,
        "bvid": bvid,
        "aid": num(&detail["aid"]),
        "partId": part_id,
        "title": title,
        "description": detail["description"].as_str().unwrap_or_default(),
        "coverAsset": media_images.register_asset(cover_url),
        "authorMid": if author_mid_raw == "0" { String::new() } else { author_mid_raw },
        "authorName": author_name,
        "authorAvatarAsset": media_images.register_asset(avatar_url),
        "authorFans": author_fans,
        "isOwnVideo": user_id > 0 && user_id == author_mid_num,
        "isFollowingAuthor": rel["following"] == true,
        "isPgc": is_pgc,
        "seasonId": season_id,
        "episodeId": non_zero_id(&pgc["epId"]),
        "seasonType": num(&pgc["seasonType"]),
        "pgcOptedIn": pgc["following"] == true,
        "pgcFollowStatus": num(&pgc["followStatus"]),
        "viewCount": stats["view"].as_u64().unwrap_or_else(|| num(&detail["playCount"])),
        "danmakuCount": stats["danmaku"].as_u64().unwrap_or_else(|| num(&detail["danmakuCount"])),
        "likeCount": num(&stats["like"]),
        "coinCount": num(&stats["coin"]),
        "favoriteCount": num(&stats["favorite"]),
        "shareCount": num(&stats["share"]),
        "pubdateMs": normalize_timestamp_ms(&detail["pubdate"]),
        "liked": rel["liked"] == true,
        "coined": num(&rel["coined"]),
        "saved": rel["favorited"] == true || page.extra["favorite"] == true,
        "inWatchLater": page.extra["watchLater"].as_bool().or_else(|| fact_watch_later(lookup_card_fact(card_facts, bvid))),
        "isOffline": is_offline,
        "isPreview": pgc["isPreview"] == true,
        "canInteract": !is_offline && (!is_pgc || pgc["canInteract"] != false),
        "staff": staff,
        "tags": tags,
        "tagsFailed": !s(&page.extra["tagsError"]).is_empty(),
    })
}

#[allow(clippy::too_many_arguments)]
fn project_episodes(
    route: &Route,
    page: &Page,
    detail: &Value,
    settings: &Value,
    queue_enabled: bool,
    reading: ReadingQueue<'_>,
    show_chapters: bool,
    media_images: &mut MediaImageStore,
) -> (Value, bool) {
    let raw_parts = list(&detail["parts"]);
    let cur_part_idx = current_part_index(raw_parts, &page.extra);
    let parts: Vec<Value> = raw_parts
        .iter()
        .enumerate()
        .map(|(idx, p)| json!({
            "id": decimal_id(&p["id"]),
            "pageNumber": num(&p["page"]).max((idx + 1) as u64),
            "title": s(&p["title"]),
            "durationMs": num(&p["durationMs"]),
            "active": idx == cur_part_idx,
        }))
        .collect();
    let raw_sections = list(&detail["season"]["sections"]);
    let selected_section_index = route.params["watchSectionIndex"]
        .as_u64()
        .and_then(|i| usize::try_from(i).ok())
        .filter(|&i| i < raw_sections.len())
        .or_else(|| {
            let wanted = &route.params["watchSection"];
            (!wanted.is_null()).then(|| raw_sections.iter().position(|sec| &sec["sectionId"] == wanted)).flatten()
        })
        .or_else(|| raw_sections.iter().position(|sec| list(&sec["episodes"]).iter().any(|ep| is_current_episode(ep, detail, &page.extra))))
        .unwrap_or(0);
    let sections: Vec<Value> = raw_sections
        .iter()
        .enumerate()
        .map(|(idx, sec)| json!({
            "index": idx, "title": s(&sec["title"]), "count": list(&sec["episodes"]).len(), "active": idx == selected_section_index,
        }))
        .collect();
    let total_season_eps: usize = raw_sections.iter().map(|sec| list(&sec["episodes"]).len()).sum();
    let episodes: Vec<Value> = raw_sections
        .get(selected_section_index)
        .map(|sec| list(&sec["episodes"]))
        .unwrap_or(&[])
        .iter()
        .map(|ep| json!({
            "id": episode_id(ep),
            "bvid": first(ep, &["bvid", "videoId"]),
            "aid": num(&ep["aid"]),
            "cid": decimal_id(&ep["partId"]),
            "title": s(&ep["title"]),
            "longTitle": s(&ep["longTitle"]),
            "badge": s(&ep["badge"]),
            "durationMs": num(&ep["durationMs"]),
            "coverAsset": media_images.register_asset(cover(ep)),
            "active": is_current_episode(ep, detail, &page.extra),
            "disabled": ep["disabled"] == true,
        }))
        .collect();
    let cur_season_id = num(&detail["pgc"]["seasonId"]);
    let seasons: Vec<Value> = list(&detail["pgc"]["seasons"])
        .iter()
        .map(|season| json!({
            "seasonId": decimal_id(&season["seasonId"]),
            "title": first(season, &["seasonTitle", "title"]),
            "active": cur_season_id > 0 && num(&season["seasonId"]) == cur_season_id,
        }))
        .collect();
    let chapters: Vec<Value> = if show_chapters {
        list(&page.extra["chapters"])
            .iter()
            .enumerate()
            .map(|(idx, ch)| {
                let id = decimal_id(&ch["id"]);
                let ch_cover = first(ch, &["imgUrl", "coverResourceId", "coverUrl"]);
                json!({
                    "id": if id.is_empty() { format!("ch-{idx}") } else { id },
                    "title": s(&ch["title"]),
                    "fromMs": num(&ch["fromMs"]),
                    "toMs": num(&ch["toMs"]),
                    "coverAsset": media_images.register_asset(ch_cover),
                })
            })
            .collect()
    } else {
        Vec::new()
    };
    let queue_items: Vec<Value> = reading
        .items
        .iter()
        .enumerate()
        .map(|(idx, item)| json!({
            "index": idx,
            "videoId": item.video_id,
            "partId": item.part_id,
            "title": item.title,
            "authorName": item.author_name,
            "durationMs": item.duration_ms,
            "coverAsset": item.cover_id.as_deref().map_or_else(String::new, |u| media_images.register_asset(u)),
            "current": reading.selected == Some(idx),
        }))
        .collect();

    let mut available_lists: Vec<&'static str> = Vec::new();
    if !chapters.is_empty() { available_lists.push("chapters"); }
    if total_season_eps > 0 || seasons.len() > 1 { available_lists.push("season"); }
    if parts.len() > 1 { available_lists.push("parts"); }
    if queue_enabled && !queue_items.is_empty() { available_lists.push("queue"); }

    let wanted = s(&route.params["watchQueue"]);
    let active_list = available_lists
        .iter()
        .copied()
        .find(|&l| l == wanted)
        .or_else(|| available_lists.iter().copied().find(|&l| l == "season"))
        .or_else(|| available_lists.iter().copied().find(|&l| l == "parts"))
        .or_else(|| available_lists.first().copied())
        .unwrap_or("parts");
    let play_mode = match reading.mode { "single" => "single", "shuffle" => "shuffle", _ => "order" };
    let payload = json!({
        "activeList": active_list,
        "availableLists": available_lists,
        "queueEnabled": queue_enabled,
        "playMode": play_mode,
        "autoNext": reading.auto.unwrap_or_else(|| settings["autoPlayNext"] != false),
        "currentPartIndex": cur_part_idx,
        "currentQueueIndex": reading.selected.map_or(-1_i64, |i| i as i64),
        "parts": parts,
        "episodes": episodes,
        "seasons": seasons,
        "sections": sections,
        "selectedSectionIndex": selected_section_index,
        "chapters": chapters,
        "queueItems": queue_items,
    });
    (payload, !available_lists.is_empty())
}

#[allow(clippy::too_many_arguments)]
fn watch_projection_with_queue(
    route: &Route,
    page: &Page,
    auth: &Value,
    settings: &Value,
    stage_json: Value,
    discussion_json: Option<Value>,
    tracks_json: Option<Value>,
    queue_enabled: bool,
    reading: ReadingQueue<'_>,
    card_facts: Option<&Value>,
    attached: bool,
    fullscreen: bool,
    pip: bool,
    loading: bool,
    pending: bool,
    coarse: bool,
    position_ms: u64,
    initial_scroll_y: f32,
    scroll_reset_token: u64,
    media_images: &mut MediaImageStore,
) -> Value {
    let authenticated = is_authenticated(auth);
    let detail = &page.extra["detail"];
    let (has_detail, is_offline, supplemented) =
        (detail.is_object(), detail["offline"] == true, page.extra["supplemented"] == true);
    let effective_loading = loading || (!has_detail && page.failure.is_none() && !page.has_projection());
    let (show_comments, show_related, show_subtitles, show_chapters) = (
        settings["showComments"] != false,
        settings["showRelated"] != false,
        settings["showSubtitles"] != false,
        settings["showVideoChapters"] == true,
    );
    let error_state = if !has_detail && !effective_loading {
        classify_error_state(page.failure.as_deref())
            .map_or(Value::Null, |(kind, retryable)| json!({ "kind": kind, "retryable": retryable }))
    } else {
        Value::Null
    };
    let (episodes_json, has_episode_lists) = project_episodes(
        route, page, detail, settings, queue_enabled, reading, show_chapters, media_images,
    );
    let mut available_tabs: Vec<&'static str> = Vec::new();
    let has_focus = route.params["watchFocusDismissed"] != true
        && (num(&route.params["focusRpid"]) > 0 || num(&route.params["focusRootRpid"]) > 0);
    if !is_offline && (show_comments || has_focus) { available_tabs.push("comments"); }
    if has_episode_lists { available_tabs.push("queue"); }
    if !is_offline && show_related { available_tabs.push("related"); }
    if show_subtitles { available_tabs.push("subtitles"); }
    let raw_wanted_tab = first(&route.params, &["watchSide", "watchMobile", "watchTab"]);
    let wanted_tab = match raw_wanted_tab {
        "browse" => "related",
        other => other,
    };
    let active_tab = available_tabs
        .iter()
        .copied()
        .find(|&t| t == wanted_tab)
        .or_else(|| available_tabs.first().copied())
        .unwrap_or("comments");
    let raw_related = list(&page.extra["related"]);
    let related_failed = !s(&page.extra["relatedError"]).is_empty();
    let related_items: Vec<Value> = raw_related
        .iter()
        .enumerate()
        .map(|(idx, item)| {
            let vid = first(item, &["bvid", "videoId", "id"]);
            let fact = lookup_card_fact(card_facts, vid);
            let author_mid = decimal_id(&item["authorId"]);
            json!({
                "index": idx,
                "videoId": vid,
                "aid": num(&item["aid"]),
                "title": s(&item["title"]),
                "authorName": first(item, &["creator", "authorName"]),
                "authorMid": if author_mid == "0" { String::new() } else { author_mid },
                "coverAsset": media_images.register_asset(cover(item)),
                "durationMs": num(&item["durationMs"]),
                "viewCount": num(&item["playCount"]),
                "pubdateMs": normalize_timestamp_ms(&item["pubdate"]),
                "isFollowed": item["isFollowed"] == true || item["following"] == true,
                "inWatchLater": fact_watch_later(fact),
                "isAuthorBlocked": fact_author_blocked(fact),
            })
        })
        .collect();
    json!({
        "frame": { "x": 0.0, "y": 0.0, "width": 0.0, "height": 0.0, "top": 0.0, "bottom": 0.0 },
        "route": if route.name == "player" { "player" } else { "detail" },
        "authenticated": authenticated,
        "loading": effective_loading,
        "pending": pending,
        "supplemented": supplemented,
        "attached": attached,
        "fullscreen": fullscreen,
        "pip": pip,
        "coarse": coarse,
        "loadFailure": page_load_failure(page, effective_loading),
        "errorState": error_state,
        "stage": stage_json,
        "detail": project_detail(page, detail, auth, card_facts, media_images),
        "activeTab": active_tab,
        "selectedTab": wanted_tab,
        "availableTabs": available_tabs,
        "resumePrompt": if has_detail {
            project_resume_prompt(route, page, detail, list(&detail["parts"]), settings, authenticated, attached, now_epoch_ms())
        } else { Value::Null },
        "aiSummary": project_ai_summary(route, page, detail, authenticated, effective_loading),
        "discussion": discussion_json.unwrap_or(Value::Null),
        "tracks": tracks_json.unwrap_or(Value::Null),
        "episodes": episodes_json,
        "related": {
            "loading": effective_loading || (!supplemented && raw_related.is_empty() && !related_failed && !is_offline),
            "failed": related_failed,
            "items": related_items,
        },
        "showRelated": show_related,
        "showSubtitles": show_subtitles,
        "showComments": show_comments,
        "showChapters": show_chapters,
        "currentPositionMs": position_ms,
        "initialScrollY": initial_scroll_y.max(0.0),
        "scrollResetToken": scroll_reset_token,
    })
}

/// Projects authoritative host watch/detail/player state into `WatchProjection` JSON.
#[allow(clippy::too_many_arguments)]
pub(crate) fn watch_projection(
    route: &Route,
    page: &Page,
    auth: &Value,
    settings: &Value,
    stage_json: Value,
    discussion_json: Option<Value>,
    tracks_json: Option<Value>,
    queue: &Queue,
    card_facts: Option<&Value>,
    attached: bool,
    fullscreen: bool,
    pip: bool,
    loading: bool,
    pending: bool,
    coarse: bool,
    position_ms: u64,
    initial_scroll_y: f32,
    scroll_reset_token: u64,
    media_images: &mut MediaImageStore,
) -> Value {
    watch_projection_with_queue(
        route, page, auth, settings, stage_json, discussion_json, tracks_json, queue.enabled(),
        queue.reading(), card_facts, attached, fullscreen, pip, loading, pending, coarse,
        position_ms, initial_scroll_y, scroll_reset_token, media_images,
    )
}

fn detail_change(route: &Route, patch: Value) -> Action {
    let mut params = if route.params.is_object() { route.params.clone() } else { json!({}) };
    if let Value::Object(map) = patch {
        for (k, v) in map { params[k] = v; }
    }
    Action::Replace(Route::new("detail", params))
}

fn play_action_at(page: &Page, detail: &Value, part_override: Option<String>, start_ms: u64) -> Action {
    if let Some(Card { action: Action::Play { video_id, part_id, title, cover, .. }, .. }) = &page.poster {
        return Action::Play {
            video_id: video_id.clone(),
            part_id: part_override.unwrap_or_else(|| part_id.clone()),
            title: title.clone(),
            cover: cover.clone(),
            start_ms,
        };
    }
    if !detail.is_object() { return Action::None; }
    let video_id = match first(&page.extra, &["videoId"]) { "" => first(detail, &["bvid", "videoId"]), v => v };
    let part_id = part_override.unwrap_or_else(|| decimal_id(&page.extra["partId"]));
    if video_id.is_empty() || part_id.is_empty() { return Action::None; }
    Action::Play { video_id: video_id.to_owned(), part_id, title: s(&detail["title"]).to_owned(), cover: cover(detail).to_owned(), start_ms }
}

fn share_video_url(detail: &Value, extra: &Value, parts: &[Value]) -> Option<String> {
    if !detail.is_object() { return None; }
    let ep_id = num(&detail["pgc"]["epId"]);
    if ep_id > 0 { return Some(format!("https://www.bilibili.com/bangumi/play/ep{ep_id}")); }
    let bvid = first(detail, &["bvid", "videoId"]);
    if bvid.is_empty() { return None; }
    let idx = current_part_index(parts, extra);
    Some(if idx > 0 {
        format!("https://www.bilibili.com/video/{bvid}?p={}", idx + 1)
    } else {
        format!("https://www.bilibili.com/video/{bvid}")
    })
}

fn into_cmd(action: Action) -> WatchHostCommand {
    if matches!(action, Action::None) { WatchHostCommand::None } else { WatchHostCommand::Action(action) }
}

#[allow(clippy::too_many_arguments)]
fn resolve_watch_action_with_queue(
    op: &WatchActionOp,
    route: &Route,
    page: &Page,
    auth: &Value,
    queue_enabled: bool,
    reading: ReadingQueue<'_>,
    position_ms: u64,
    playing: bool,
) -> WatchHostCommand {
    let detail = &page.extra["detail"];
    let (has_detail, is_pgc, is_offline) = (detail.is_object(), detail["pgc"].is_object(), detail["offline"] == true);
    let can_interact = has_detail && !is_offline && (!is_pgc || detail["pgc"]["canInteract"] != false);
    let (authenticated, user_id) = (is_authenticated(auth), current_user_id(auth));
    let bvid = first(detail, &["bvid", "videoId"]);
    let parts = list(&detail["parts"]);
    let cur_part_idx = current_part_index(parts, &page.extra);
    let cur_part_dur = part_duration_ms(parts, cur_part_idx, detail);

    match op {
        WatchActionOp::PlayCurrent => {
            if let Some(Card { action, .. }) = &page.poster && matches!(action, Action::Play { .. } | Action::Live { .. }) {
                return WatchHostCommand::Action(action.clone());
            }
            into_cmd(play_action_at(page, detail, None, num(&page.extra["startMs"])))
        }
        WatchActionOp::SelectPart { part_id } => {
            let Some(found) = parts.iter().find(|p| { let id = decimal_id(&p["id"]); !id.is_empty() && id == part_id.trim() }) else {
                return WatchHostCommand::None;
            };
            WatchHostCommand::Action(detail_change(route, json!({
                "partId": found["id"], "partNumber": Value::Null, "startMs": 0, "summaryClosed": false,
            })))
        }
        WatchActionOp::SelectEpisode { episode_id: target } => {
            let wanted = target.trim();
            let Some(ep) = list(&detail["season"]["sections"]).iter().flat_map(|sec| list(&sec["episodes"])).find(|ep| {
                !wanted.is_empty()
                    && ep["disabled"] != true
                    && (episode_id(ep) == wanted || decimal_id(&ep["epId"]) == wanted || first(ep, &["videoId", "bvid"]) == wanted)
            }) else { return WatchHostCommand::None; };
            let canonical = episode_id(ep);
            if canonical.is_empty() { return WatchHostCommand::None; }
            WatchHostCommand::Action(Action::Go(Route::new("detail", json!({ "videoId": canonical, "partId": ep["partId"], "tile": ep }))))
        }
        WatchActionOp::SelectSeason { season_id } => {
            let wanted = season_id.trim().trim_start_matches("ss");
            let Some(sid) = list(&detail["pgc"]["seasons"]).iter().find_map(|season| {
                let id = num(&season["seasonId"]);
                (id > 0 && id.to_string() == wanted).then_some(id)
            }) else { return WatchHostCommand::None; };
            WatchHostCommand::Action(Action::Go(Route::new("detail", json!({ "videoId": format!("ss{sid}") }))))
        }
        WatchActionOp::SelectSection { section_index } => {
            if *section_index < list(&detail["season"]["sections"]).len() {
                WatchHostCommand::SelectSectionIndex(*section_index)
            } else { WatchHostCommand::None }
        }
        WatchActionOp::SeekChapter { ms } => {
            let limit = if cur_part_dur > 0 { cur_part_dur.saturating_add(1_000) } else { MAX_SEEK_FALLBACK_MS };
            if (!has_detail && page.poster.is_none()) || *ms > limit { return WatchHostCommand::None; }
            if playing {
                WatchHostCommand::Action(Action::Run("ui.seek", json!({ "positionMs": *ms })))
            } else { into_cmd(play_action_at(page, detail, None, *ms)) }
        }
        WatchActionOp::Interact { action, multiply, select_like } => {
            if !can_interact || bvid.is_empty() { return WatchHostCommand::None; }
            if !authenticated { return WatchHostCommand::Action(Action::Go(Route::root("login"))); }
            let coined = num(&detail["relation"]["coined"]);
            match *action {
                "like" | "unlike" => WatchHostCommand::Action(Action::Run("video.interact", json!({
                    "videoId": bvid, "action": *action, "multiply": 1, "selectLike": false,
                }))),
                "coin" if matches!(*multiply, 1 | 2) && coined < 2 && coined.saturating_add(u64::from(*multiply)) <= 2 => {
                    WatchHostCommand::Action(Action::Run("video.interact", json!({
                        "videoId": bvid, "action": "coin", "multiply": *multiply, "selectLike": *select_like,
                    })))
                }
                "triple" if coined < 2 => WatchHostCommand::Action(Action::Run("video.interact", json!({
                    "videoId": bvid, "action": "triple", "multiply": 2, "selectLike": true,
                }))),
                _ => WatchHostCommand::None,
            }
        }
        WatchActionOp::OpenFavoritesPicker => {
            if !can_interact || bvid.is_empty() { return WatchHostCommand::None; }
            WatchHostCommand::Action(Action::Go(Route::new("favorites", json!({ "pick": bvid }))))
        }
        WatchActionOp::FollowAuthor { follow } => {
            let author_mid = num(&detail["authorId"]);
            if !has_detail || is_offline || is_pgc || author_mid == 0 || (user_id > 0 && user_id == author_mid) {
                return WatchHostCommand::None;
            }
            if !authenticated { return WatchHostCommand::Action(Action::Go(Route::root("login"))); }
            WatchHostCommand::Action(Action::Run("video.interact", json!({
                "targetMid": decimal_id(&detail["authorId"]),
                "action": if *follow { "follow" } else { "unfollow" },
            })))
        }
        WatchActionOp::SetPgcFollowStatus { status } => {
            let sid = num(&detail["pgc"]["seasonId"]);
            if !has_detail || is_offline || !is_pgc || sid == 0 || !(1..=3).contains(status) { return WatchHostCommand::None; }
            if !authenticated { return WatchHostCommand::Action(Action::Go(Route::root("login"))); }
            WatchHostCommand::Action(Action::Run("pgc.followStatusUpdate", json!({ "seasonId": sid, "status": *status })))
        }
        WatchActionOp::FollowSeries { follow } => {
            let sid = num(&detail["pgc"]["seasonId"]);
            if !has_detail || is_offline || !is_pgc || sid == 0 { return WatchHostCommand::None; }
            if !authenticated { return WatchHostCommand::Action(Action::Go(Route::root("login"))); }
            WatchHostCommand::Action(Action::Run("pgc.follow", json!({ "seasonId": sid, "follow": *follow })))
        }
        WatchActionOp::ToggleWatchLater => {
            if !can_interact || bvid.is_empty() { return WatchHostCommand::None; }
            if !authenticated { return WatchHostCommand::Action(Action::Go(Route::root("login"))); }
            if page.extra["watchLater"] == true {
                WatchHostCommand::Action(Action::Run("watchLater.remove", json!({ "videoId": bvid, "aid": detail["aid"] })))
            } else {
                WatchHostCommand::Action(Action::Run("watchLater.add", json!({ "videoId": bvid, "bvid": bvid, "aid": detail["aid"] })))
            }
        }
        WatchActionOp::EnqueueCurrent => {
            let vid = match first(&page.extra, &["videoId"]) { "" => bvid, v => v };
            if !queue_enabled || !has_detail || vid.is_empty() { return WatchHostCommand::None; }
            WatchHostCommand::Action(Action::Run("ui.enqueueAll", json!({ "items": [{
                "videoId": vid, "partId": decimal_id(&page.extra["partId"]), "title": s(&detail["title"]),
                "authorName": first(detail, &["creator", "authorName"]), "authorId": detail["authorId"],
                "coverId": cover(detail), "durationMs": cur_part_dur,
            }] })))
        }
        WatchActionOp::RestartFromZero => {
            if !has_detail && page.poster.is_none() { return WatchHostCommand::None; }
            if playing {
                WatchHostCommand::Action(Action::Run("ui.seek", json!({ "positionMs": 0 })))
            } else { into_cmd(play_action_at(page, detail, None, 0)) }
        }
        WatchActionOp::CopyVideoLink => share_video_url(detail, &page.extra, parts).map_or(WatchHostCommand::None, WatchHostCommand::CopyText),
        WatchActionOp::CopyProgressLink => {
            if !playing || position_ms < 1_000 { return WatchHostCommand::None; }
            share_video_url(detail, &page.extra, parts).map_or(WatchHostCommand::None, |url| {
                let sep = if url.contains('?') { '&' } else { '?' };
                WatchHostCommand::CopyText(format!("{url}{sep}t={}", position_ms / 1_000))
            })
        }
        WatchActionOp::StartInlineDownload { quality, audio_only } => {
            let valid_q = *audio_only || matches!(*quality, 16 | 32 | 64 | 80 | 112 | 116 | 120 | 125 | 126 | 127);
            if !has_detail || is_offline || bvid.is_empty() || decimal_id(&page.extra["partId"]).is_empty() || !valid_q {
                return WatchHostCommand::None;
            }
            WatchHostCommand::StartInlineDownload { quality: *quality, audio_only: *audio_only }
        }
        WatchActionOp::FetchAiSummary => {
            if !has_detail || !authenticated || is_pgc || is_offline || bvid.is_empty() || decimal_id(&page.extra["partId"]).is_empty() {
                WatchHostCommand::None
            } else { WatchHostCommand::FetchAiSummary }
        }
        WatchActionOp::ToggleAutoNext { enabled } => {
            if queue_enabled {
                WatchHostCommand::Action(Action::Run("queue.autoNext", json!({ "enabled": *enabled })))
            } else {
                WatchHostCommand::Action(Action::Run("settings.update", json!({ "autoNext": *enabled, "autoPlayNext": *enabled })))
            }
        }
        WatchActionOp::QueuePlay { index, video_id, part_id } | WatchActionOp::QueueRemove { index, video_id, part_id } => {
            let Some(item) = queue_enabled.then(|| reading.items.get(*index)).flatten() else { return WatchHostCommand::None; };
            if item.video_id != *video_id || item.part_id != *part_id { return WatchHostCommand::None; }
            let method = if matches!(op, WatchActionOp::QueuePlay { .. }) { "queue.play" } else { "queue.remove" };
            WatchHostCommand::Action(Action::Run(method, json!({ "index": *index, "videoId": item.video_id, "partId": item.part_id })))
        }
        WatchActionOp::QueueMove { index, to, video_id, part_id } => {
            if !queue_enabled || *index == *to || *index >= reading.items.len() || *to >= reading.items.len() {
                return WatchHostCommand::None;
            }
            let item = &reading.items[*index];
            if item.video_id != *video_id || item.part_id != *part_id { return WatchHostCommand::None; }
            WatchHostCommand::Action(Action::Run("queue.move", json!({
                "index": *index, "to": *to, "videoId": item.video_id, "partId": item.part_id,
            })))
        }
        WatchActionOp::QueueClear => {
            if queue_enabled && !reading.items.is_empty() { WatchHostCommand::Action(Action::Run("queue.clear", Value::Null)) } else { WatchHostCommand::None }
        }
        WatchActionOp::QueueCycleMode => {
            if queue_enabled { WatchHostCommand::Action(Action::Run("queue.mode", Value::Null)) } else { WatchHostCommand::None }
        }
        WatchActionOp::EnqueueAllEpisodes => {
            if !queue_enabled || !has_detail { return WatchHostCommand::None; }
            let items: Vec<Value> = list(&detail["season"]["sections"]).iter().flat_map(|sec| list(&sec["episodes"]))
                .filter(|ep| ep["disabled"] != true)
                .filter_map(|ep| {
                    let vid = episode_id(ep);
                    (!vid.is_empty()).then(|| json!({
                        "videoId": vid, "partId": decimal_id(&ep["partId"]), "title": s(&ep["title"]),
                        "authorName": first(detail, &["creator", "authorName"]), "authorId": detail["authorId"],
                        "coverId": cover(ep), "durationMs": num(&ep["durationMs"]),
                    }))
                })
                .collect();
            if items.is_empty() { WatchHostCommand::None } else { WatchHostCommand::Action(Action::Run("ui.enqueueAll", json!({ "items": items }))) }
        }
        WatchActionOp::OpenRelated { index } => {
            let Some(item) = list(&page.extra["related"]).get(*index) else { return WatchHostCommand::None; };
            let vid = first(item, &["bvid", "videoId", "id"]);
            if vid.is_empty() { return WatchHostCommand::None; }
            let mut params = json!({ "videoId": vid, "tile": item, "authorId": item["authorId"] });
            if num(&item["partId"]) > 0 { params["partId"] = item["partId"].clone(); }
            WatchHostCommand::Action(Action::Go(Route::new("detail", params)))
        }
        WatchActionOp::OpenRelatedAuthor { mid } => {
            let m = mid.trim();
            if is_decimal_id(m) && list(&page.extra["related"]).iter().any(|item| decimal_id(&item["authorId"]) == m) {
                WatchHostCommand::Action(Action::Go(Route::new("space", json!({ "mid": m }))))
            } else { WatchHostCommand::None }
        }
        WatchActionOp::CardMenu(card_op) => {
            let target_id = match card_op {
                CardMenuOp::QueryFacts { video_id } | CardMenuOp::QueueNext { video_id } | CardMenuOp::Enqueue { video_id }
                | CardMenuOp::AddWatchLater { video_id, .. } | CardMenuOp::RemoveWatchLater { video_id, .. }
                | CardMenuOp::BlockAuthor { video_id } | CardMenuOp::UnblockAuthor { video_id } => video_id.trim(),
            };
            let Some(item) = list(&page.extra["related"]).iter().find(|r| first(r, &["bvid", "videoId", "id"]) == target_id) else {
                return WatchHostCommand::None;
            };
            let vid = first(item, &["bvid", "videoId", "id"]);
            if matches!(card_op, CardMenuOp::QueryFacts { .. }) {
                return WatchHostCommand::QueryCardFacts(vid.to_owned());
            }
            let norm = json!({
                "videoId": vid, "bvid": vid, "aid": item["aid"], "partId": decimal_id(&item["partId"]),
                "title": s(&item["title"]), "authorName": first(item, &["creator", "authorName"]),
                "authorId": item["authorId"], "coverUrl": cover(item), "durationMs": num(&item["durationMs"]),
            });
            into_cmd(super::feed::resolve_card_menu_op_from_item(card_op, &norm))
        }
        WatchActionOp::OpenAuthor { mid } => {
            let m = mid.trim();
            let allowed = has_detail && is_decimal_id(m)
                && (decimal_id(&detail["authorId"]) == m || list(&detail["staff"]).iter().any(|st| decimal_id(&st["mid"]) == m));
            if allowed { WatchHostCommand::Action(Action::Go(Route::new("space", json!({ "mid": m })))) } else { WatchHostCommand::None }
        }
        WatchActionOp::ResumePlay { part_index, position_ms: target_ms } => {
            let Some(part) = parts.get(*part_index) else { return WatchHostCommand::None; };
            let dur = part_duration_ms(parts, *part_index, detail);
            if *target_ms == 0 || (dur > 0 && *target_ms >= dur) { return WatchHostCommand::None; }
            if playing && *part_index == cur_part_idx {
                WatchHostCommand::Action(Action::Run("ui.seek", json!({ "positionMs": *target_ms })))
            } else { into_cmd(play_action_at(page, detail, Some(decimal_id(&part["id"])), *target_ms)) }
        }
        WatchActionOp::DismissResume => WatchHostCommand::DismissResume,
        WatchActionOp::DismissFocus => WatchHostCommand::DismissFocus,
        WatchActionOp::RetryFocus => WatchHostCommand::RetryFocus,
        WatchActionOp::RetryRelated => WatchHostCommand::RetryRelated,
        WatchActionOp::RetryDetail => WatchHostCommand::Action(Action::Refresh),
        WatchActionOp::OpenDrawer { section } => match section.trim() {
            s @ ("hub" | "quality" | "line" | "audio" | "speed" | "sleep" | "plugins" | "display"
                | "info" | "queue" | "loop" | "subtitles" | "danmaku" | "download" | "extension") => {
                WatchHostCommand::OpenDrawer(s.to_owned())
            }
            _ => WatchHostCommand::None,
        },
        WatchActionOp::SelectTab { tab } => match *tab {
            "comments" | "queue" | "related" | "subtitles" => WatchHostCommand::SelectWatchTab(*tab),
            _ => WatchHostCommand::None,
        },
        WatchActionOp::SelectEpisodeListTab { tab } => match *tab {
            "queue" | "parts" | "season" | "chapters" => WatchHostCommand::SelectEpisodeListTab(*tab),
            _ => WatchHostCommand::None,
        },
    }
}

/// Validates a closed-enum `WatchActionOp` against authoritative host state.
pub(crate) fn resolve_watch_action(
    op: &WatchActionOp,
    route: &Route,
    page: &Page,
    auth: &Value,
    queue: &Queue,
    position_ms: u64,
    playing: bool,
) -> WatchHostCommand {
    resolve_watch_action_with_queue(op, route, page, auth, queue.enabled(), queue.reading(), position_ms, playing)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::queue::Item;

    fn auth_signed(uid: u64) -> Value { json!({ "status": "authenticated", "user": { "id": uid } }) }
    fn auth_guest() -> Value { json!({ "status": "guest" }) }

    fn sample_ugc_page() -> Page {
        let mut page = Page::default();
        page.extra = json!({
            "videoId": "BV1TEST00001", "partId": "1001", "supplemented": true, "favorite": false, "watchLater": false,
            "detail": {
                "bvid": "BV1TEST00001", "aid": 42, "title": "Sample Live Session", "description": "Studio take",
                "coverResourceId": "http://127.0.0.1:18080/media/cover-1", "authorId": "10001", "creator": "Acoustic Lab",
                "authorAvatar": "http://127.0.0.1:18080/media/avatar-1", "durationMs": 240_000, "pubdate": 1_700_000_000,
                "stats": { "view": 12000, "danmaku": 340, "like": 500, "coin": 120, "favorite": 80, "share": 15 },
                "relation": { "liked": false, "coined": 1, "favorited": false, "following": false },
                "parts": [
                    { "id": "1001", "title": "Part 1", "durationMs": 240_000 },
                    { "id": "1002", "title": "Part 2", "durationMs": 180_000 }
                ],
                "staff": [
                    { "mid": "10001", "name": "Acoustic Lab", "title": "Host", "avatarUrl": "http://127.0.0.1:18080/media/s1", "follower": 9000 },
                    { "mid": "20002", "name": "Guest Mix", "title": "Engineer", "avatarUrl": "http://127.0.0.1:18080/media/s2", "follower": 3000 }
                ]
            },
            "tags": [{ "tagId": 1, "tagName": "Audio" }, { "tagId": 2, "tagName": "audio" }, { "tagId": 3, "tagName": "Acoustic" }],
            "chapters": [{ "title": "Intro", "fromMs": 0, "toMs": 60_000, "imgUrl": "http://127.0.0.1:18080/media/ch1" }],
            "summary": { "status": "available", "summary": "Key notes", "outline": [{ "title": "Opening", "timestamp": 12, "partOutline": [{ "timestamp": 18, "content": "Mic" }] }] },
            "resume": { "partId": "1002", "positionMs": 45_000, "watchedAt": 1_700_000_000 },
            "related": [{ "bvid": "BV1REL000001", "aid": 99, "title": "Related Video", "creator": "Peer", "authorId": "30003", "coverResourceId": "http://127.0.0.1:18080/media/rel-1", "durationMs": 95_000, "playCount": 8800, "pubdate": 1_700_000_100 }]
        });
        page
    }

    fn sample_pgc_page() -> Page {
        let mut page = Page::default();
        page.extra = json!({
            "videoId": "ep2001", "partId": "5001", "supplemented": true,
            "detail": {
                "bvid": "BV1PGC000001", "aid": 88, "title": "Episode 1", "coverResourceId": "http://127.0.0.1:18080/media/pgc-cover",
                "durationMs": 1_440_000, "parts": [{ "id": "5001", "title": "EP1", "durationMs": 1_440_000 }],
                "pgc": { "seasonId": 900, "epId": 2001, "seasonType": 1, "seasonTitle": "Series A", "following": true, "followStatus": 2, "isPreview": true, "canInteract": true,
                    "seasons": [{ "seasonId": 900, "seasonTitle": "S1" }, { "seasonId": 901, "seasonTitle": "S2" }] },
                "season": { "seasonId": 900, "title": "Series A", "sections": [{ "sectionId": 1, "title": "Main", "episodes": [
                    { "epId": 2001, "aid": 88, "videoId": "BV1PGC000001", "partId": "5001", "title": "EP 1", "coverResourceId": "http://127.0.0.1:18080/media/ep1", "isPgc": true },
                    { "epId": 2002, "aid": 89, "videoId": "BV1PGC000002", "partId": "5002", "title": "EP 2", "coverResourceId": "http://127.0.0.1:18080/media/ep2", "isPgc": true, "disabled": true }
                ] }] }
            }
        });
        page
    }

    #[test]
    fn ugc_projection_registers_media_assets_and_merges_facts() {
        let mut media = MediaImageStore::new();
        let page = sample_ugc_page();
        let route = Route::new("detail", json!({ "videoId": "BV1TEST00001" }));
        let facts = json!({ "BV1REL000001": { "inWatchLater": true, "isAuthorBlocked": false } });
        let q_items = [Item { video_id: "BV1TEST00001".into(), part_id: "1001".into(), title: "S".into(), author_name: "A".into(), author_id: Some("10001".into()), cover_id: Some("http://127.0.0.1:18080/media/q1".into()), duration_ms: 240_000 }];
        let reading = ReadingQueue { items: &q_items, selected: Some(0), mode: "shuffle", auto: Some(true) };
        let proj = watch_projection_with_queue(
            &route, &page, &auth_signed(99999), &json!({ "showVideoChapters": true }), json!({ "active": true }),
            Some(json!({ "total": 5 })), Some(json!({ "hasVideo": true })), true, reading, Some(&facts),
            true, false, false, false, false, false, 12_000, 0.0, 1, &mut media,
        );
        assert!(!proj.to_string().contains("127.0.0.1"));
        assert!(proj["detail"]["coverAsset"].as_str().unwrap().starts_with("m:"));
        assert_eq!(proj["detail"]["tags"].as_array().unwrap().len(), 2);
        assert_eq!(proj["resumePrompt"]["partIndex"], 1);
        assert_eq!(proj["aiSummary"]["available"], true);
        assert_eq!(proj["episodes"]["playMode"], "shuffle");
        assert_eq!(proj["related"]["items"][0]["inWatchLater"], true);
        assert_eq!(proj["related"]["items"][0]["isAuthorBlocked"], false);
    }

    #[test]
    fn pgc_projection_and_error_classification_work() {
        let mut media = MediaImageStore::new();
        let route = Route::new("player", json!({ "videoId": "ep2001" }));
        let proj = watch_projection_with_queue(
            &route, &sample_pgc_page(), &auth_signed(100), &json!({ "showSubtitles": false }), json!({}),
            None, None, false, ReadingQueue::default(), None, false, false, false, false, false, true, 0, 0.0, 0, &mut media,
        );
        assert_eq!(proj["route"], "player");
        assert_eq!(proj["detail"]["isPgc"], true);
        assert_eq!(proj["episodes"]["activeList"], "season");
        assert_eq!(proj["episodes"]["episodes"][0]["id"], "ep2001");
        assert!(!proj["availableTabs"].as_array().unwrap().contains(&json!("subtitles")));
        for (msg, kind, retry) in [
            ("PLAYBACK_CHEESE_UNSUPPORTED", "classroom", false),
            ("PLAYBACK_REGION_RESTRICTED (-10403)", "region", false),
            ("PLAYBACK_VIP_OR_CHARGING_REQUIRED", "vip", false),
            ("connection reset", "network", true),
        ] {
            let mut failed = Page::default();
            failed.failure = Some(msg.into());
            let ep = watch_projection_with_queue(
                &route, &failed, &auth_guest(), &json!({}), json!({}), None, None, false, ReadingQueue::default(),
                None, false, false, false, false, false, false, 0, 0.0, 0, &mut media,
            );
            assert_eq!(ep["errorState"]["kind"], kind);
            assert_eq!(ep["errorState"]["retryable"], retry);
        }
    }

    #[test]
    fn resolve_watch_action_enforces_authoritative_checks() {
        let (page, pgc_page) = (sample_ugc_page(), sample_pgc_page());
        let route = Route::new("detail", json!({ "videoId": "BV1TEST00001" }));
        let (authed, guest) = (auth_signed(99999), auth_guest());
        let q = [
            Item { video_id: "BV1TEST00001".into(), part_id: "1001".into(), title: "A".into(), author_name: "U".into(), author_id: None, cover_id: None, duration_ms: 1000 },
            Item { video_id: "BV1OTHER0002".into(), part_id: "2002".into(), title: "B".into(), author_name: "U".into(), author_id: None, cover_id: None, duration_ms: 1000 },
        ];
        let r = ReadingQueue { items: &q, selected: Some(0), mode: "order", auto: Some(true) };

        assert_eq!(resolve_watch_action_with_queue(&WatchActionOp::Interact { action: "coin", multiply: 2, select_like: false }, &route, &page, &authed, true, r, 0, false), WatchHostCommand::None);
        assert!(matches!(resolve_watch_action_with_queue(&WatchActionOp::Interact { action: "coin", multiply: 1, select_like: true }, &route, &page, &authed, true, r, 0, false), WatchHostCommand::Action(Action::Run("video.interact", _))));
        assert_eq!(resolve_watch_action_with_queue(&WatchActionOp::Interact { action: "like", multiply: 1, select_like: false }, &route, &page, &guest, true, r, 0, false), WatchHostCommand::Action(Action::Go(Route::root("login"))));
        assert_eq!(resolve_watch_action_with_queue(&WatchActionOp::OpenAuthor { mid: "777777".into() }, &route, &page, &authed, true, r, 0, false), WatchHostCommand::None);
        assert!(matches!(resolve_watch_action_with_queue(&WatchActionOp::OpenAuthor { mid: "20002".into() }, &route, &page, &authed, true, r, 0, false), WatchHostCommand::Action(Action::Go(Route { name: "space", .. }))));
        assert_eq!(resolve_watch_action_with_queue(&WatchActionOp::SelectPart { part_id: "9999".into() }, &route, &page, &authed, true, r, 0, false), WatchHostCommand::None);
        assert_eq!(resolve_watch_action_with_queue(&WatchActionOp::OpenRelated { index: 99 }, &route, &page, &authed, true, r, 0, false), WatchHostCommand::None);
        assert_eq!(resolve_watch_action_with_queue(&WatchActionOp::SelectEpisode { episode_id: "ep2002".into() }, &route, &pgc_page, &authed, true, r, 0, false), WatchHostCommand::None);
        assert_eq!(resolve_watch_action_with_queue(&WatchActionOp::QueueMove { index: 0, to: 1, video_id: "FORGED".into(), part_id: "1001".into() }, &route, &page, &authed, true, r, 0, false), WatchHostCommand::None);
        assert!(matches!(resolve_watch_action_with_queue(&WatchActionOp::QueueMove { index: 0, to: 1, video_id: "BV1TEST00001".into(), part_id: "1001".into() }, &route, &page, &authed, true, r, 0, false), WatchHostCommand::Action(Action::Run("queue.move", _))));
        assert_eq!(resolve_watch_action_with_queue(&WatchActionOp::OpenDrawer { section: "evil".into() }, &route, &page, &authed, true, r, 0, false), WatchHostCommand::None);
        assert_eq!(resolve_watch_action_with_queue(&WatchActionOp::CardMenu(CardMenuOp::QueryFacts { video_id: "BV1REL000001".into() }), &route, &page, &authed, true, r, 0, false), WatchHostCommand::QueryCardFacts("BV1REL000001".into()));
        assert_eq!(resolve_watch_action_with_queue(&WatchActionOp::SelectTab { tab: "related" }, &route, &page, &authed, true, r, 0, false), WatchHostCommand::SelectWatchTab("related"));
    }
}
