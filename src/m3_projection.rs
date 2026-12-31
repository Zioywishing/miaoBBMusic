//! Pure non-drawing data projections, URL/jump classification, and
//! host-authoritative intent resolution for the 3 M3 pure TS Signals pages:
//! `Home`, `Ranking`, and `Search`.
//!
//! Zero Skia/UiEngine drawing occurs here. No filesystem paths, raw media proxy
//! URLs, cookies, tokens, or credentials ever cross into QuickJS.

#![forbid(unsafe_code)]

use std::{borrow::Cow, sync::LazyLock};

use chrono::Datelike;
use miaobb_native_core::infrastructure::bilibili::{
    classify_bilibili_url, validate_short_link_entry,
};
use regex::Regex;
use reqwest::Url;
use serde::Deserialize;
use serde_json::{Value, json};
use skia_safe::Rect;

use crate::{
    bindings::{
        Program,
        media_image::MediaImageStore,
        ui_intents::{FeedActionOp, SearchActionOp},
    },
    catalog::{self, FeedPlan},
    model::{Action, Card, Page, Route},
};

fn s(value: &Value) -> &str {
    value.as_str().unwrap_or_default().trim()
}

fn num(value: &Value) -> u64 {
    value
        .as_u64()
        .or_else(|| value.as_i64().and_then(|v| u64::try_from(v).ok()))
        .or_else(|| s(value).parse().ok())
        .unwrap_or(0)
}

fn items(value: &Value) -> &[Value] {
    value.as_array().map_or(&[], Vec::as_slice)
}

fn decimal_id(value: &Value) -> String {
    if let Some(text) = value.as_str() {
        text.trim().to_owned()
    } else if let Some(n) = value.as_u64() {
        n.to_string()
    } else if let Some(n) = value.as_i64() {
        n.to_string()
    } else {
        String::new()
    }
}

fn count_label(n: u64) -> String {
    let (divisor, unit) = match n {
        100_000_000.. => (100_000_000.0, "亿"),
        10_000.. => (10_000.0, "万"),
        _ => return n.to_string(),
    };
    let value = n as f64 / divisor;
    let tenths = (value * 10.0).floor();
    let rounded = tenths as u64 + u64::from(value.mul_add(10.0, -tenths) >= 0.5);
    format!("{}.{}{unit}", rounded / 10, rounded % 10)
}

fn duration_ms_from_badge(badge: &str) -> u64 {
    let mut seconds = 0_u64;
    let mut count = 0;
    for part in badge.trim().split(':') {
        let Ok(n) = part.parse::<u64>() else {
            return 0;
        };
        seconds = seconds.saturating_mul(60).saturating_add(n);
        count += 1;
    }
    if matches!(count, 2 | 3) {
        seconds.saturating_mul(1000)
    } else {
        0
    }
}

fn card_duration<'a>(card: &'a Card, item: &Value, search: bool) -> Cow<'a, str> {
    if let Some(ms) = item["durationMs"].as_u64() {
        if search && ms >= 3_600_000 {
            return format!("{:02}:{:02}", ms / 60_000, ms / 1000 % 60).into();
        }
        if ms == 0 {
            return "00:00".into();
        }
    }
    Cow::Borrowed(&card.badge)
}

fn publication_ts(item: &Value) -> Option<i64> {
    ["pubdate", "pubTs"].iter().find_map(|key| {
        let v = &item[*key];
        v.as_i64()
            .or_else(|| s(v).parse().ok())
            .filter(|&n| n > 0)
    })
}

fn weekly_span(name: &str) -> String {
    static DATES: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"([0-9]{2}\.[0-9]{2})\s*-\s*([0-9]{2}\.[0-9]{2})").unwrap());
    DATES
        .captures(name)
        .map(|c| format!("{} - {}", &c[1], &c[2]))
        .unwrap_or_default()
}

fn summary_text(label: &str, count: usize) -> String {
    match (label.is_empty(), count) {
        (_, 0) => label.to_owned(),
        (true, _) => format!("共 {count} 个视频"),
        _ => format!("{label} · 共 {count} 个视频"),
    }
}

fn project_issues(page: &Page) -> Vec<Value> {
    page.issues
        .iter()
        .map(|issue| json!({ "label": issue.label, "detail": issue.detail }))
        .collect()
}

fn project_feed_card(
    index: usize,
    card: &Card,
    ranked: bool,
    search: bool,
    media_images: &mut MediaImageStore,
) -> Value {
    let params = match &card.action {
        Action::Go(route) | Action::Replace(route) if route.name == "detail" => &route.params,
        _ => &Value::Null,
    };
    let item = &params["tile"];
    let media_key = s(&params["videoId"]).to_owned();
    let cover_asset = media_images.register_asset(&card.cover);
    let author = if !item.is_object() {
        card.meta.as_str()
    } else {
        s(&item["creator"])
    };
    let author_id = item["authorId"]
        .as_u64()
        .or_else(|| s(&item["authorId"]).parse().ok())
        .filter(|&n| n != 0)
        .map(|n| n.to_string())
        .unwrap_or_default();
    let play_count = item["playCount"].as_u64();
    let duration_text = card_duration(card, item, search).into_owned();
    let duration_ms = item["durationMs"]
        .as_u64()
        .unwrap_or_else(|| duration_ms_from_badge(&card.badge));
    let publish_ts = publication_ts(item);
    let progress = item["progressPercent"]
        .as_f64()
        .map(|v| (v.clamp(0.0, 100.0) / 100.0) as f32)
        .filter(|&p| p > 0.0);
    let editorial_note = if ranked {
        s(&item["editorialNote"]).to_owned()
    } else {
        String::new()
    };
    let can_open_menu = !matches!(card.action, Action::None) && !media_key.is_empty();
    json!({
        "index": index,
        "mediaKey": media_key,
        "coverAsset": cover_asset,
        "title": card.title,
        "author": author,
        "authorId": author_id,
        "playCount": play_count,
        "durationText": duration_text,
        "durationMs": duration_ms,
        "publishTs": publish_ts,
        "progress": progress,
        "editorialNote": editorial_note,
        "rank": if ranked { Some(index + 1) } else { None },
        "canOpenMenu": can_open_menu,
    })
}

fn tile_menu_action(card: &Card, params: &Value, anchor: [f32; 4]) -> Action {
    let item = &params["tile"];
    let video_id = s(&params["videoId"]);
    let bvid = s(&item["bvid"]);
    let author_id = if item["authorId"].is_null() {
        &params["authorId"]
    } else {
        &item["authorId"]
    };
    let part_id = if item["partId"].is_null() {
        &params["partId"]
    } else {
        &item["partId"]
    };
    let [x, y, w, h] = anchor;
    Action::Run(
        "ui.tile",
        json!({
            "videoId": video_id,
            "bvid": if bvid.is_empty() { video_id } else { bvid },
            "aid": item["aid"],
            "partId": part_id,
            "title": card.title,
            "authorName": item["creator"],
            "authorId": author_id,
            "coverUrl": card.cover,
            "durationMs": item["durationMs"]
                .as_u64()
                .unwrap_or_else(|| duration_ms_from_badge(&card.badge)),
            "anchorRect": {
                "left": x,
                "top": y,
                "right": x + w,
                "bottom": y + h,
                "width": w,
                "height": h,
            }
        }),
    )
}

// ---------------------------------------------------------------------------
// 1. Home & Ranking projections + intent resolution
// ---------------------------------------------------------------------------

#[allow(clippy::too_many_arguments)]
pub(crate) fn home_projection(
    program: &Program,
    route: &Route,
    page: &Page,
    settings: &Value,
    loading: bool,
    coarse: bool,
    initial_scroll_y: f32,
    scroll_reset_token: u64,
    media_images: &mut MediaImageStore,
) -> Value {
    let plan: Option<FeedPlan> = program.feed(&catalog::feed_input(route, settings)).ok();
    let show_categories = plan
        .as_ref()
        .map_or(settings["showHomeCategories"] == true, |p| p.show);
    let empty_message = plan
        .as_ref()
        .map_or("当前暂无内容，下拉可刷新", |p| p.empty.as_str());
    let mut active_category = String::from("rcmd");
    let categories: Vec<Value> = plan
        .as_ref()
        .map(|p| {
            p.buttons("home")
                .into_iter()
                .map(|b| {
                    let id = match &b.action {
                        Action::Replace(r) => s(&r.params["category"]).to_owned(),
                        _ => String::new(),
                    };
                    if b.active && !id.is_empty() {
                        active_category = id.clone();
                    }
                    json!({
                        "id": id,
                        "label": b.label,
                        "active": b.active,
                    })
                })
                .collect()
        })
        .unwrap_or_default();
    let cards: Vec<Value> = page
        .cards()
        .iter()
        .enumerate()
        .map(|(i, card)| project_feed_card(i, card, false, false, media_images))
        .collect();
    let has_cards = !cards.is_empty();
    let is_empty = !has_cards && !loading && page.has_projection() && page.next.is_none();
    json!({
        "showCategories": show_categories,
        "activeCategory": active_category,
        "categories": categories,
        "cards": cards,
        "loading": loading || (!has_cards && !page.has_projection() && page.failure.is_none()),
        "empty": is_empty,
        "hasMore": page.next.is_some(),
        "emptyMessage": empty_message,
        "issues": project_issues(page),
        "coarse": coarse,
        "initialScrollY": initial_scroll_y.max(0.0),
        "scrollResetToken": scroll_reset_token,
    })
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn ranking_projection(
    program: &Program,
    route: &Route,
    page: &Page,
    settings: &Value,
    loading: bool,
    queue_visible: bool,
    coarse: bool,
    initial_scroll_y: f32,
    scroll_reset_token: u64,
    media_images: &mut MediaImageStore,
) -> Value {
    let plan: Option<FeedPlan> = program.feed(&catalog::feed_input(route, settings)).ok();
    let empty_message = plan
        .as_ref()
        .map_or("该榜单暂无数据", |p| p.empty.as_str());
    let mut active_board = String::from("popular");
    let mut active_board_label = String::from("全站热门");
    let boards: Vec<Value> = plan
        .as_ref()
        .map(|p| {
            p.buttons("ranking")
                .into_iter()
                .map(|b| {
                    let id = match &b.action {
                        Action::Replace(r) => s(&r.params["board"]).to_owned(),
                        _ => String::new(),
                    };
                    if b.active {
                        if !id.is_empty() {
                            active_board = id.clone();
                        }
                        active_board_label = b.label.clone();
                    }
                    json!({
                        "id": id,
                        "label": b.label,
                        "active": b.active,
                    })
                })
                .collect()
        })
        .unwrap_or_default();

    let cards: Vec<Value> = page
        .cards()
        .iter()
        .enumerate()
        .map(|(i, card)| project_feed_card(i, card, true, false, media_images))
        .collect();
    let count = cards.len();
    let has_cards = count > 0;
    let initial_loading = loading || (!has_cards && !page.has_projection() && page.failure.is_none());
    let is_empty = !has_cards && !initial_loading && page.next.is_none();

    let is_weekly = plan.as_ref().is_some_and(|p| p.picker.is_some())
        || active_board == "weekly";
    let mut weekly_issues = Vec::new();
    let mut weekly_selected_label = String::new();
    let mut weekly_summary_meta = String::new();
    let mut weekly_loading = false;
    let summary = if let Some(picker) = plan.as_ref().and_then(|p| p.picker.as_ref()) {
        if let Some(list) = page.extra["weeklyIssues"]
            .as_array()
            .filter(|list| !list.is_empty())
        {
            let (choices, name) = picker.choices(list);
            let span = weekly_span(&name);
            weekly_summary_meta = summary_text(&span, count);
            for (choice, item) in choices.into_iter().zip(list.iter()) {
                let number = num(&item["number"]);
                let item_name = s(&item["name"]).to_owned();
                if choice.active {
                    weekly_selected_label = choice.label.clone();
                }
                weekly_issues.push(json!({
                    "number": number,
                    "label": choice.label,
                    "name": item_name,
                    "active": choice.active,
                }));
            }
            if weekly_selected_label.is_empty()
                && let Some(first) = weekly_issues.first()
            {
                weekly_selected_label = s(&first["label"]).to_owned();
            }
            weekly_summary_meta.clone()
        } else if loading || !page.has_projection() {
            weekly_loading = true;
            String::new()
        } else {
            summary_text(&picker.title, count)
        }
    } else {
        let mut label = s(&page.extra["chartLabel"]);
        if label.is_empty() {
            label = active_board_label.as_str();
        }
        summary_text(label, count)
    };

    let play_label = if queue_visible && (has_cards || initial_loading) {
        Some("播放榜单")
    } else {
        None
    };

    json!({
        "activeBoard": active_board,
        "boards": boards,
        "playLabel": play_label,
        "canPlayChart": has_cards,
        "isWeekly": is_weekly,
        "weeklyLoading": weekly_loading,
        "weeklySelectedLabel": weekly_selected_label,
        "weeklySummaryMeta": weekly_summary_meta,
        "weeklyIssues": weekly_issues,
        "summaryText": summary,
        "cards": cards,
        "loading": initial_loading,
        "empty": is_empty,
        "hasMore": page.next.is_some(),
        "emptyMessage": empty_message,
        "issues": project_issues(page),
        "coarse": coarse,
        "initialScrollY": initial_scroll_y.max(0.0),
        "scrollResetToken": scroll_reset_token,
    })
}

pub(crate) fn resolve_feed_action(
    op: &FeedActionOp,
    program: &Program,
    route: &Route,
    page: &Page,
    settings: &Value,
) -> Action {
    match op {
        FeedActionOp::OpenVideo { index } => page
            .cards()
            .get(*index)
            .map_or(Action::None, |card| card.action.clone()),
        FeedActionOp::OpenAuthor { mid } => {
            if let Ok(parsed) = mid.trim().parse::<u64>()
                && parsed > 0
            {
                Action::Go(Route::new("space", json!({ "mid": parsed })))
            } else {
                Action::None
            }
        }
        FeedActionOp::OpenTileMenu { index, anchor } => {
            let Some(card) = page.cards().get(*index) else {
                return Action::None;
            };
            let params = match &card.action {
                Action::Go(r) | Action::Replace(r) if r.name == "detail" => &r.params,
                _ => return Action::None,
            };
            if s(&params["videoId"]).is_empty() {
                return Action::None;
            }
            tile_menu_action(card, params, *anchor)
        }
        FeedActionOp::SelectCategory { category } => {
            Action::Replace(Route::new("home", json!({ "category": category })))
        }
        FeedActionOp::SelectBoard { board } => {
            Action::Replace(Route::new("ranking", json!({ "board": board })))
        }
        FeedActionOp::OpenWeeklyMenu { .. } => {
            let Ok(plan) = program.feed::<FeedPlan>(&catalog::feed_input(route, settings)) else {
                return Action::None;
            };
            let Some(picker) = plan.picker.as_ref() else {
                return Action::None;
            };
            let Some(list) = page.extra["weeklyIssues"]
                .as_array()
                .filter(|list| !list.is_empty())
            else {
                return Action::None;
            };
            let (choices, _) = picker.choices(list);
            Action::Menu(choices)
        }
        FeedActionOp::SelectWeeklyIssue {
            weekly_number,
            weekly_name,
        } => Action::Replace(Route::new(
            "ranking",
            json!({
                "board": "weekly",
                "weeklyNumber": weekly_number,
                "weeklyName": weekly_name,
            }),
        )),
        FeedActionOp::PlayChart => Action::Run("ui.playChart", json!({})),
        FeedActionOp::LoadMore => Action::Run("ui.append", json!({})),
        FeedActionOp::Refresh => Action::Refresh,
    }
}

// ---------------------------------------------------------------------------
// 2. Search pure helpers (migrated from src/search_ui.rs, zero UI drawing)
// ---------------------------------------------------------------------------

#[derive(Deserialize, Debug)]
struct SearchControls {
    active: String,
    card: SearchResultCard,
    tabs: [SearchChoice; 5],
    rows: Vec<SearchFilter>,
    reset: Option<Value>,
    #[serde(rename = "resetLabel")]
    reset_label: String,
    #[serde(rename = "resetEmptyLabel")]
    reset_empty_label: String,
    open: bool,
    keyword: Value,
    repeat: Value,
    unit: String,
    busy: String,
    empty: String,
}

#[derive(Deserialize, Debug)]
struct SearchFilter {
    rail: String,
    label: String,
    options: Vec<SearchChoice>,
}

#[derive(Deserialize, Debug)]
struct SearchChoice {
    label: String,
    active: bool,
    params: Value,
    visible: Option<bool>,
}

#[derive(Deserialize, Debug)]
struct Toggle {
    label: String,
}

#[derive(Deserialize, Debug)]
#[serde(tag = "kind", rename_all = "camelCase")]
enum SearchResultCard {
    Clips,
    Creator {
        #[allow(dead_code)]
        dest: crate::bindings::view::Destination,
        follow: Toggle,
        unfollow: Toggle,
    },
    Room {
        #[allow(dead_code)]
        dest: crate::bindings::view::Destination,
    },
    Season {
        #[allow(dead_code)]
        dest: crate::bindings::view::Destination,
    },
}

impl SearchControls {
    fn keyword_action(&self, route: &Route, term: &str) -> Action {
        match term_state(route, term) {
            Term::Empty => Action::None,
            Term::Same => bind_query(&self.repeat, term),
            Term::New => bind_query(&self.keyword, term),
        }
    }

    fn reset_action(&self, query: &str) -> Action {
        self.reset
            .as_ref()
            .map_or(Action::None, |p| bind_query(p, query))
    }

    fn status(&self, total: u64, loading: bool) -> String {
        if loading {
            self.busy.clone()
        } else if total > 0 {
            format!("{total} {}", self.unit)
        } else {
            String::new()
        }
    }
}

pub(crate) fn bind_query(params: &Value, query: &str) -> Action {
    let mut params = params.clone();
    params["query"] = json!(query.trim());
    Action::Replace(Route::new("search", params))
}

pub(crate) fn search_projection(p: &Value) -> Value {
    let mut params = json!({});
    for key in ["tab", "_videoOrder", "_userOrder"] {
        let token = catalog::token(&p[key]);
        if !token.is_empty() {
            params[key] = json!(token);
        }
    }
    for &(key, alias, numeric, choices) in crate::bindings::routes::SEARCH_FIELDS {
        let Some(raw) = p.get(key).or_else(|| p.get(alias)) else {
            continue;
        };
        if numeric {
            if let Some(value) = raw
                .as_u64()
                .or_else(|| raw.as_str()?.trim().parse::<u64>().ok())
                && let Ok(value) = u32::try_from(value)
            {
                params[key] = json!(value);
            }
        } else {
            let value = catalog::token(raw);
            if choices.contains(&value) {
                params[key] = json!(value);
            }
        }
    }
    if p["filterOpen"] == true {
        params["filterOpen"] = json!(true);
    }
    params
}

#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
enum Term {
    Empty,
    Same,
    New,
}

fn term_state(route: &Route, term: &str) -> Term {
    let term = term.trim();
    if term.is_empty() {
        Term::Empty
    } else if term == s(&route.params["query"]) {
        Term::Same
    } else {
        Term::New
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum JumpKind {
    Video,
    Live,
    Short,
}

struct Jump {
    kind: JumpKind,
    label: String,
    action: Action,
    direct: bool,
}

fn timestamp(raw: &str) -> Option<u64> {
    static HMS: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"(?i)^(?:([0-9]+)h)?(?:([0-9]+)m)?(?:([0-9]+)(?:\.[0-9]+)?s?)?$").unwrap()
    });
    if raw.contains(':') {
        let mut seconds = 0u64;
        let mut count = 0;
        for part in raw.split(':') {
            if (count > 0 && part.len() > 2) || !part.bytes().all(|c| c.is_ascii_digit()) {
                return None;
            }
            seconds = seconds.checked_mul(60)?.checked_add(part.parse().ok()?)?;
            count += 1;
        }
        return (count <= 3).then_some(seconds);
    }
    let fields = HMS.captures(raw)?;
    let mut seconds = 0u64;
    for index in 1..=3 {
        let part = fields.get(index).map_or("0", |m| m.as_str());
        seconds = seconds.checked_mul(60)?.checked_add(part.parse().ok()?)?;
    }
    Some(seconds)
}

fn clock(seconds: u64) -> String {
    if seconds >= 3600 {
        format!(
            "{}:{:02}:{:02}",
            seconds / 3600,
            seconds / 60 % 60,
            seconds % 60
        )
    } else {
        format!("{:02}:{:02}", seconds / 60, seconds % 60)
    }
}

fn jump(raw: &str) -> Option<Jump> {
    let text = raw.trim();
    if text.is_empty() {
        return None;
    }
    static BARE: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"^(BV1[0-9A-Za-z]{9,11}|(?i:av|ep|ss)[1-9][0-9]*)$").unwrap());
    static WEB: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"(?i)https?://[^\s<>「」『』【】（）()]+").unwrap());
    let bare = BARE.is_match(text);
    let url = if bare {
        let path = if matches!(text[..2].to_ascii_lowercase().as_str(), "ep" | "ss") {
            "bangumi/play"
        } else {
            "video"
        };
        Url::parse(&format!("https://www.bilibili.com/{path}/{text}")).ok()?
    } else {
        if !text.contains('/') {
            return None;
        }
        let candidate = WEB.find_iter(text).map(|m| m.as_str()).find(|candidate| {
            Url::parse(candidate).is_ok_and(|url| {
                matches!(
                    url.host_str(),
                    Some(
                        "bilibili.com"
                            | "www.bilibili.com"
                            | "m.bilibili.com"
                            | "live.bilibili.com"
                            | "b23.tv"
                            | "www.b23.tv"
                            | "bili2233.cn"
                    )
                )
            })
        });
        if let Some(raw_url) = candidate {
            Url::parse(
                raw_url.trim_end_matches(|c: char| ".,!?;:'\"’”)]】）》，。！？；".contains(c)),
            )
            .ok()?
        } else {
            if text.contains(char::is_whitespace) || text.contains("://") {
                return None;
            }
            Url::parse(&format!("https://{text}")).ok()?
        }
    };
    if !url.username().is_empty()
        || url.password().is_some()
        || url.port().is_some_and(|p| p != 80 && p != 443)
    {
        return None;
    }
    let host = url.host_str()?;
    if validate_short_link_entry(&url).is_ok() {
        let path = url.path().trim_end_matches('/');
        if path.is_empty() {
            return None;
        }
        let display_host = host.strip_prefix("www.").unwrap_or(host);
        return Some(Jump {
            kind: JumpKind::Short,
            label: format!("解析并打开 B 站短链 {display_host}{path}"),
            action: Action::Replace(Route::new("search", json!({"query": url.as_str()}))),
            direct: true,
        });
    }
    if !matches!(
        host,
        "bilibili.com" | "www.bilibili.com" | "m.bilibili.com" | "live.bilibili.com"
    ) {
        return None;
    }
    let dest = classify_bilibili_url(&url);
    if let Some(id) = dest.room_id {
        return Some(Jump {
            kind: JumpKind::Live,
            label: format!("进入直播间 {id}"),
            action: Action::Go(Route::new("live", json!({"roomId": id}))),
            direct: true,
        });
    }
    let id = dest
        .video_id
        .or_else(|| dest.ep_id.map(|n| format!("ep{n}")))
        .or_else(|| dest.season_id.map(|n| format!("ss{n}")))?;
    let part = dest.page.unwrap_or(1);
    let start = url
        .query_pairs()
        .filter(|(key, _)| key == "t")
        .find_map(|(_, value)| {
            let raw = value.trim();
            raw.bytes()
                .any(|b| b.is_ascii_digit())
                .then(|| timestamp(raw))
                .flatten()
        });
    let seconds = start.unwrap_or_default();
    let verb = if dest.target_kind == "pgc" {
        "打开剧集"
    } else {
        "打开视频"
    };
    let mut label = format!("{verb} {id}");
    let mut details = Vec::new();
    if part > 1 {
        details.push(format!("P{part}"));
    }
    if seconds > 0 {
        details.push(format!("跳至 {}", clock(seconds)));
    }
    if !details.is_empty() {
        label.push_str(&format!("（{}）", details.join(" · ")));
    }
    Some(Jump {
        kind: JumpKind::Video,
        label,
        action: Action::Go(Route::new(
            "detail",
            json!({
                "videoId": id,
                "partNumber": dest.page,
                "startMs": start.map(|s| s.saturating_mul(1000)),
            }),
        )),
        direct: !bare,
    })
}

pub(crate) fn is_jump(draft: &str) -> bool {
    jump(draft).is_some()
}

#[derive(Deserialize)]
#[serde(tag = "source", rename_all = "camelCase")]
enum Submission {
    Jump,
    Push,
    Draft { params: Value },
    Suggestion { params: Value },
    None,
}

pub(crate) fn submit(program: &Program, route: &Route, draft: &str) -> anyhow::Result<Action> {
    selection(program, route, draft, jump(draft), false)
}

pub(crate) fn palette_jump(program: &Program, input: &str) -> anyhow::Result<Option<Action>> {
    let Some(candidate) = jump(input) else {
        return Ok(None);
    };
    let action = selection(program, &Route::root("search"), input, Some(candidate), true)?;
    Ok((action != Action::None).then_some(action))
}

fn selection(
    program: &Program,
    route: &Route,
    draft: &str,
    candidate: Option<Jump>,
    palette: bool,
) -> anyhow::Result<Action> {
    let p = &route.params;
    let suggestion = p["_activeSuggestion"]
        .as_u64()
        .and_then(|i| usize::try_from(i).ok())
        .and_then(|i| items(&p["_suggestions"]).get(i))
        .and_then(Value::as_str);
    let input = json!({
        "type": "submit",
        "palette": palette,
        "params": search_projection(p),
        "draft": term_state(route, draft),
        "suggestion": suggestion.map(|term| term_state(route, term)),
        "jump": candidate.as_ref().map(|c| if c.direct { "direct" } else { "bare" }),
    });
    let validated = || {
        candidate
            .ok_or_else(|| anyhow::anyhow!("无效的直达目标"))
            .map(|jump| jump.action)
    };
    Ok(match program.discovery::<Submission>(&input)? {
        Submission::None => Action::None,
        Submission::Jump => validated()?,
        Submission::Push => match validated()? {
            Action::Replace(route) => Action::Go(route),
            other => other,
        },
        Submission::Draft { params } => bind_query(&params, draft),
        Submission::Suggestion { params } => bind_query(
            &params,
            suggestion.ok_or_else(|| anyhow::anyhow!("搜索建议已失效"))?,
        ),
    })
}

fn idle_padding(height: f32, top: f32) -> f32 {
    (height * 0.24 - top).clamp(0., (height - top - 344.).max(0.))
}

/// Deterministic resting search bar input rect matching TS `Search/view.ts`
/// so IME anchor geometry and `RectFlight` animations stay 1:1 synchronized.
pub(crate) fn search_bar_rect(
    layout_x: f32,
    layout_y: f32,
    layout_w: f32,
    window_h: f32,
    ime_h: f32,
    safe_bottom: f32,
    idle: bool,
) -> Rect {
    let eff_h = if ime_h > 0. {
        (window_h - ime_h.max(safe_bottom)).max(1.)
    } else {
        window_h
    };
    let field_w = layout_w.min(672.);
    let field_x = layout_x + (layout_w - field_w) * 0.5;
    let field_h = if idle { 52. } else { 48. };
    let field_y = layout_y + if idle { idle_padding(eff_h, layout_y) } else { 0. };
    let (leading, trailing, spacing) = if idle {
        (0., 52., 12.)
    } else {
        (44., 0., 0.)
    };
    let input_x = field_x + leading;
    let input_w = (field_w - leading - trailing - spacing).max(1.);
    Rect::from_xywh(input_x, field_y, input_w, field_h)
}

fn year_label(unix_seconds: u64) -> String {
    i64::try_from(unix_seconds)
        .ok()
        .filter(|seconds| *seconds > 0)
        .and_then(|seconds| chrono::DateTime::from_timestamp(seconds, 0))
        .map(|date| date.year())
        .filter(|year| *year <= 2100)
        .map(|year| year.to_string())
        .unwrap_or_default()
}

fn pgc_meta(dto: &Value) -> String {
    let yr = year_label(num(&dto["pubtime"]));
    let styles = items(&dto["styles"])
        .iter()
        .map(s)
        .filter(|v| !v.is_empty())
        .take(2)
        .collect::<Vec<_>>()
        .join("/");
    [s(&dto["seasonTypeName"]), &yr, s(&dto["areas"]), &styles]
        .into_iter()
        .filter(|v| !v.is_empty())
        .collect::<Vec<_>>()
        .join(" · ")
}

fn filter_key_for_rail(rail: &str) -> &'static str {
    match rail {
        "search.sort" | "search.userOrder" => "order",
        "search.duration" => "duration",
        "search.pubtime" => "pubtimeRange",
        "search.tid" => "tid",
        "search.userType" => "userType",
        _ => "order",
    }
}

fn fetch_search_controls(program: &Program, route: &Route, filter_open: Option<bool>) -> Option<SearchControls> {
    let mut params = search_projection(&route.params);
    if let Some(open) = filter_open {
        if open {
            params["filterOpen"] = json!(true);
        } else if let Some(obj) = params.as_object_mut() {
            obj.remove("filterOpen");
        }
    }
    program
        .discovery::<SearchControls>(&json!({ "type": "controls", "params": params }))
        .ok()
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn search_page_projection(
    program: &Program,
    route: &Route,
    page: &Page,
    draft: &str,
    editing: bool,
    composing: bool,
    loading: bool,
    pending: bool,
    history_enabled: bool,
    show_discovery: bool,
    filter_open_override: Option<bool>,
    ime_height: f32,
    coarse: bool,
    initial_scroll_y: f32,
    media_images: &mut MediaImageStore,
) -> Value {
    let params = &route.params;
    let query = s(&params["query"]);
    let trimmed_draft = draft.trim();
    let preview = jump(trimmed_draft);
    let results_flag = !query.is_empty();
    let literal = params["literal"] == true;
    let link_flag = page.extra["link"] == true;
    let matches = trimmed_draft == query;
    let short = preview.as_ref().is_some_and(|p| p.kind == JumpKind::Short);
    let link_page = !literal && results_flag && (link_flag || (loading && short && matches));
    let idle = !results_flag || link_page;
    let fallback = idle && link_page && preview.is_none() && matches;
    let discovery = idle && !fallback && trimmed_draft.is_empty() && preview.is_none();

    let controls = fetch_search_controls(program, route, filter_open_override);
    let active_tab = controls
        .as_ref()
        .map_or("video", |c| c.active.as_str());

    let tab_ids = ["video", "bangumi", "ft", "live", "user"];
    let tabs: Vec<Value> = controls
        .as_ref()
        .map(|c| {
            c.tabs
                .iter()
                .zip(tab_ids)
                .map(|(choice, id)| {
                    json!({
                        "id": id,
                        "label": choice.label,
                        "active": choice.active,
                    })
                })
                .collect()
        })
        .unwrap_or_else(|| {
            [
                ("video", "视频"),
                ("bangumi", "番剧"),
                ("ft", "影视"),
                ("live", "直播"),
                ("user", "UP 主"),
            ]
            .into_iter()
            .map(|(id, label)| json!({ "id": id, "label": label, "active": id == active_tab }))
            .collect()
        });

    let filter_rows: Vec<Value> = controls
        .as_ref()
        .map(|c| {
            c.rows
                .iter()
                .map(|row| {
                    let key = filter_key_for_rail(&row.rail);
                    let options: Vec<Value> = row
                        .options
                        .iter()
                        .map(|opt| {
                            let val = opt.params.get(key).cloned().unwrap_or_else(|| {
                                if matches!(key, "duration" | "tid" | "userType") {
                                    json!(0)
                                } else if key == "pubtimeRange" {
                                    json!("all")
                                } else if active_tab == "user" {
                                    json!("default")
                                } else {
                                    json!("totalrank")
                                }
                            });
                            json!({
                                "value": val,
                                "label": opt.label,
                                "active": opt.active,
                                "visible": opt.visible.unwrap_or(true),
                            })
                        })
                        .collect();
                    json!({
                        "rail": row.rail,
                        "key": key,
                        "label": row.label,
                        "options": options,
                    })
                })
                .collect()
        })
        .unwrap_or_default();

    let filters_open = controls.as_ref().is_some_and(|c| c.open);
    let has_active_filters = controls.as_ref().is_some_and(|c| c.reset.is_some());
    let reset_label = controls
        .as_ref()
        .map_or("重置筛选", |c| c.reset_label.as_str());
    let reset_empty_label = controls
        .as_ref()
        .map_or("重置筛选条件", |c| c.reset_empty_label.as_str());
    let empty_text = controls
        .as_ref()
        .map_or("没有找到相关视频", |c| c.empty.as_str());

    let direct_jump = preview.as_ref().map(|j| {
        let busy = j.kind == JumpKind::Short && link_page && loading;
        let error = if link_page {
            page.issues.first().map(|i| i.detail.clone())
        } else {
            None
        };
        let label = if busy {
            "正在解析 B 站短链…"
        } else {
            j.label.as_str()
        };
        let hint = if busy {
            "解析中"
        } else if j.direct {
            "Enter 直达"
        } else {
            "点击直达"
        };
        let kind = match j.kind {
            JumpKind::Video => "video",
            JumpKind::Live => "live",
            JumpKind::Short => "short",
        };
        json!({
            "kind": kind,
            "label": label,
            "hint": hint,
            "busy": busy,
            "error": error,
            "direct": j.direct,
        })
    });

    let link_fallback = if fallback && page.link.is_some() {
        let resolved_title = page
            .link
            .as_ref()
            .and_then(|v| v.target.as_ref())
            .map(|(title, _)| title.clone());
        Some(json!({
            "query": query,
            "resolvedTitle": resolved_title,
            "canOpenTarget": resolved_title.is_some(),
            "editLabel": "修改关键词",
            "keywordLabel": "按关键词搜索",
        }))
    } else {
        None
    };

    let history: Vec<String> = items(&page.extra["history"])
        .iter()
        .map(|v| s(v).to_owned())
        .filter(|t| !t.is_empty())
        .collect();
    let hot: Vec<Value> = items(&page.extra["hot"])
        .iter()
        .enumerate()
        .map(|(index, item)| {
            let pos = num(&item["position"]);
            let rank = if pos == 0 { index + 1 } else { pos as usize };
            let keyword = s(&item["keyword"]);
            let show_name = s(&item["showName"]);
            json!({
                "rank": rank,
                "keyword": keyword,
                "showName": if show_name.is_empty() { keyword } else { show_name },
            })
        })
        .collect();
    let suggestions: Vec<String> = items(&params["_suggestions"])
        .iter()
        .map(|v| s(v).to_owned())
        .filter(|t| !t.is_empty())
        .collect();
    let active_suggestion = params["_activeSuggestion"].as_u64();
    let show_suggestions =
        preview.is_none() && !trimmed_draft.is_empty() && editing && !suggestions.is_empty();

    let matching_tab = page.extra["tab"] == active_tab;
    let raw_entries = if matching_tab {
        items(&page.extra["items"])
    } else {
        &[]
    };
    let raw_cards = if matching_tab { page.cards() } else { &[] };

    let mut videos = Vec::new();
    let mut users = Vec::new();
    let mut pgc = Vec::new();
    let mut live = Vec::new();

    if !idle {
        match active_tab {
            "video" => {
                videos = raw_cards
                    .iter()
                    .enumerate()
                    .map(|(i, card)| project_feed_card(i, card, false, true, media_images))
                    .collect();
            }
            "user" => {
                let follow_pending_mid = num(&params["_followPendingMid"]);
                let (follow_off, follow_on) = match controls.as_ref().map(|c| &c.card) {
                    Some(SearchResultCard::Creator {
                        follow, unfollow, ..
                    }) => (follow.label.as_str(), unfollow.label.as_str()),
                    _ => ("关注", "已关注"),
                };
                for (index, dto) in raw_entries.iter().enumerate() {
                    let mid = num(&dto["mid"]);
                    let following = dto["isFollowing"] == true || dto["following"] == true;
                    let bio = [s(&dto["officialDesc"]), s(&dto["sign"]), "暂无简介"]
                        .into_iter()
                        .find(|t| !t.is_empty())
                        .unwrap_or("暂无简介");
                    users.push(json!({
                        "index": index,
                        "mid": decimal_id(&dto["mid"]),
                        "name": s(&dto["name"]),
                        "avatarAsset": media_images.register_asset(s(&dto["avatarResourceId"])),
                        "bio": bio,
                        "fansText": format!("{}粉丝", count_label(num(&dto["fans"]))),
                        "videosText": format!("{} 视频", count_label(num(&dto["videos"]))),
                        "isLive": dto["isLive"] == true,
                        "following": following,
                        "followPending": pending && follow_pending_mid == mid && mid != 0,
                        "followLabel": if following { follow_on } else { follow_off },
                    }));
                }
            }
            "bangumi" | "ft" => {
                for (index, dto) in raw_entries.iter().enumerate() {
                    let season_id = num(&dto["seasonId"]);
                    let mut index_show = s(&dto["indexShow"]).to_owned();
                    let ep_count = num(&dto["epCount"]);
                    if index_show.is_empty() && ep_count > 0 {
                        index_show = format!("共 {ep_count} 集");
                    }
                    pgc.push(json!({
                        "index": index,
                        "seasonId": season_id.to_string(),
                        "mediaKey": if season_id > 0 { format!("ss{season_id}") } else { String::new() },
                        "title": s(&dto["title"]),
                        "coverAsset": media_images.register_asset(s(&dto["coverResourceId"])),
                        "score": s(&dto["score"]),
                        "meta": pgc_meta(dto),
                        "indexShow": index_show,
                        "badge": s(&dto["badge"]),
                        "desc": s(&dto["desc"]),
                    }));
                }
            }
            "live" => {
                for (index, dto) in raw_entries.iter().enumerate() {
                    let is_live = num(&dto["liveStatus"]) == 1;
                    live.push(json!({
                        "index": index,
                        "roomId": decimal_id(&dto["roomId"]),
                        "uid": decimal_id(&dto["uid"]),
                        "title": s(&dto["title"]),
                        "coverAsset": media_images.register_asset(s(&dto["coverResourceId"])),
                        "avatarAsset": media_images.register_asset(s(&dto["avatarResourceId"])),
                        "uname": s(&dto["uname"]),
                        "isLive": is_live,
                        "onlineText": if is_live { format!("{}人气", count_label(num(&dto["online"]))) } else { String::new() },
                        "cateName": s(&dto["cateName"]),
                    }));
                }
            }
            _ => {}
        }
    }

    let status_text = controls
        .as_ref()
        .map(|c| c.status(num(&page.extra["total"]), loading))
        .unwrap_or_default();

    json!({
        "idle": idle,
        "linkPage": link_page,
        "fallback": fallback,
        "discovery": discovery,
        "query": query,
        "draft": draft,
        "editing": editing,
        "composing": composing,
        "activeTab": active_tab,
        "tabs": tabs,
        "filtersOpen": filters_open,
        "hasActiveFilters": has_active_filters,
        "filterRows": filter_rows,
        "resetLabel": reset_label,
        "resetEmptyLabel": reset_empty_label,
        "statusText": status_text,
        "emptyText": empty_text,
        "loading": loading,
        "pending": pending,
        "hasMore": page.next.is_some(),
        "historyEnabled": history_enabled,
        "showDiscovery": show_discovery,
        "history": history,
        "hot": hot,
        "suggestions": suggestions,
        "activeSuggestion": active_suggestion,
        "showSuggestions": show_suggestions,
        "directJump": direct_jump,
        "linkFallback": link_fallback,
        "issues": project_issues(page),
        "videos": videos,
        "users": users,
        "pgc": pgc,
        "live": live,
        "imeHeight": ime_height.max(0.0),
        "coarse": coarse,
        "initialScrollY": initial_scroll_y.max(0.0),
    })
}

pub(crate) enum SearchResolution {
    Action(Action),
    Focus,
    Blur,
    EditDraft(String),
    ClearInput,
    Submit,
}

pub(crate) fn resolve_search_action(
    op: &SearchActionOp,
    program: &Program,
    route: &Route,
    page: &Page,
    draft: &str,
    filter_open_override: Option<bool>,
) -> SearchResolution {
    let query = s(&route.params["query"]);
    let controls = fetch_search_controls(program, route, filter_open_override);
    match op {
        SearchActionOp::Focus => SearchResolution::Focus,
        SearchActionOp::Blur => SearchResolution::Blur,
        SearchActionOp::Cancel => {
            SearchResolution::Action(Action::Run("ui.cancelSearch", Value::Null))
        }
        SearchActionOp::Submit => SearchResolution::Submit,
        SearchActionOp::ClearInput => SearchResolution::ClearInput,
        SearchActionOp::EditDraft { text } => SearchResolution::EditDraft(text.clone()),
        SearchActionOp::SelectTab { tab } => {
            let tab_ids = ["video", "bangumi", "ft", "live", "user"];
            let action = controls
                .as_ref()
                .and_then(|c| {
                    tab_ids
                        .iter()
                        .zip(c.tabs.iter())
                        .find(|&(&id, _)| id == *tab)
                        .map(|(_, choice)| bind_query(&choice.params, query))
                })
                .unwrap_or(Action::None);
            SearchResolution::Action(action)
        }
        SearchActionOp::ToggleFilters { open } => SearchResolution::Action(Action::Run(
            "ui.control",
            json!({ "kind": "searchFilters", "value": open }),
        )),
        SearchActionOp::ApplyFilter { key, value } => {
            let action = controls
                .as_ref()
                .and_then(|c| {
                    c.rows
                        .iter()
                        .find(|row| filter_key_for_rail(&row.rail) == *key)
                        .and_then(|row| {
                            row.options.iter().find(|opt| {
                                let opt_val = opt.params.get(*key).cloned().unwrap_or_else(|| {
                                    if matches!(*key, "duration" | "tid" | "userType") {
                                        json!(0)
                                    } else if *key == "pubtimeRange" {
                                        json!("all")
                                    } else if c.active == "user" {
                                        json!("default")
                                    } else {
                                        json!("totalrank")
                                    }
                                });
                                opt_val == *value
                            })
                        })
                        .map(|opt| bind_query(&opt.params, query))
                })
                .unwrap_or(Action::None);
            SearchResolution::Action(action)
        }
        SearchActionOp::ResetFilters => SearchResolution::Action(
            controls
                .as_ref()
                .map_or(Action::None, |c| c.reset_action(query)),
        ),
        SearchActionOp::SelectKeyword { keyword } => SearchResolution::Action(
            controls
                .as_ref()
                .map_or(Action::None, |c| c.keyword_action(route, keyword)),
        ),
        SearchActionOp::RemoveHistory { keyword } => SearchResolution::Action(Action::Run(
            "search.history.remove",
            json!({ "keyword": keyword }),
        )),
        SearchActionOp::ClearHistory => {
            SearchResolution::Action(Action::Run("search.history.clear", json!({})))
        }
        SearchActionOp::DismissSuggestions => {
            SearchResolution::Action(Action::Run("ui.dismissSuggestions", Value::Null))
        }
        SearchActionOp::OpenDirectJump => {
            let action = if let Some(j) = jump(draft) {
                if page.extra["link"] == true {
                    if !page.issues.is_empty() {
                        Action::Refresh
                    } else if j.kind == JumpKind::Short
                        && let Some((_, target)) = page.link.as_ref().and_then(|v| v.target.as_ref())
                    {
                        target.clone()
                    } else {
                        j.action
                    }
                } else {
                    j.action
                }
            } else if let Some((_, target)) = page.link.as_ref().and_then(|v| v.target.as_ref()) {
                target.clone()
            } else {
                Action::None
            };
            SearchResolution::Action(action)
        }
        SearchActionOp::EditLinkQuery => SearchResolution::Action(Action::Input {
            label: "搜索视频、番剧、影视或粘贴链接".into(),
            initial: query.into(),
            submit: Box::new(Action::Go(Route::new("search", json!({ "query": "$input" })))),
        }),
        SearchActionOp::SearchAsKeyword => {
            let action = page
                .link
                .as_ref()
                .map_or(Action::None, |resolved| bind_query(&resolved.keyword, query));
            SearchResolution::Action(action)
        }
        SearchActionOp::OpenResult { index } => {
            let active = controls.as_ref().map_or("video", |c| c.active.as_str());
            let action = if active == "video" {
                page.cards()
                    .get(*index)
                    .map_or(Action::None, |card| card.action.clone())
            } else if let Some(dto) = items(&page.extra["items"]).get(*index) {
                match active {
                    "user" if num(&dto["mid"]) != 0 => {
                        Action::Go(Route::new("space", json!({ "mid": num(&dto["mid"]) })))
                    }
                    "live" if num(&dto["roomId"]) != 0 => {
                        Action::Go(Route::new("live", json!({ "roomId": dto["roomId"] })))
                    }
                    "bangumi" | "ft" if num(&dto["seasonId"]) != 0 => Action::Go(Route::new(
                        "detail",
                        json!({ "videoId": format!("ss{}", num(&dto["seasonId"])) }),
                    )),
                    _ => Action::None,
                }
            } else {
                Action::None
            };
            SearchResolution::Action(action)
        }
        SearchActionOp::OpenResultAuthor { mid } => {
            if let Ok(parsed) = mid.trim().parse::<u64>()
                && parsed > 0
            {
                SearchResolution::Action(Action::Go(Route::new("space", json!({ "mid": parsed }))))
            } else {
                SearchResolution::Action(Action::None)
            }
        }
        SearchActionOp::OpenResultMenu { index, anchor } => {
            let Some(card) = page.cards().get(*index) else {
                return SearchResolution::Action(Action::None);
            };
            let params = match &card.action {
                Action::Go(r) | Action::Replace(r) if r.name == "detail" => &r.params,
                _ => return SearchResolution::Action(Action::None),
            };
            if s(&params["videoId"]).is_empty() {
                return SearchResolution::Action(Action::None);
            }
            SearchResolution::Action(tile_menu_action(card, params, *anchor))
        }
        SearchActionOp::ToggleFollowUser { index, mid, follow } => {
            let target_mid = items(&page.extra["items"])
                .get(*index)
                .map(|dto| dto["mid"].clone())
                .filter(|v| !v.is_null())
                .or_else(|| mid.trim().parse::<u64>().ok().map(Value::from));
            let Some(target_mid) = target_mid else {
                return SearchResolution::Action(Action::None);
            };
            let intent = if *follow { "follow" } else { "unfollow" };
            SearchResolution::Action(Action::Run(
                "video.interact",
                json!({ "targetMid": target_mid, "action": intent }),
            ))
        }
        SearchActionOp::LoadMore => {
            SearchResolution::Action(Action::Run("ui.append", json!({})))
        }
    }
}

#[cfg(test)]
pub(crate) fn click_control_for_test(route: &Route, label: &str) -> Action {
    let script = crate::script::Script::new().unwrap();
    let controls = fetch_search_controls(&script.program(), route, None).unwrap();
    let query = s(&route.params["query"]);
    if label == controls.reset_label && controls.reset.is_some() {
        return controls.reset_action(query);
    }
    let choice = controls
        .tabs
        .iter()
        .chain(controls.rows.iter().flat_map(|row| row.options.iter()))
        .find(|choice| choice.label == label)
        .unwrap_or_else(|| panic!("missing {label}"));
    bind_query(&choice.params, query)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn test_submit(route: &Route, text: &str) -> Action {
        submit(&crate::script::Script::new().unwrap().program(), route, text).unwrap()
    }

    fn replace(action: Action) -> Route {
        let Action::Replace(route) = action else {
            panic!("expected Replace search route, got {action:?}");
        };
        assert_eq!(route.name, "search");
        route
    }

    #[test]
    fn search_projection_filters_unsafe_and_preserves_independent_tab_orders() {
        let params = json!({
            "tab": "users",
            "query": "秘密",
            "cursor": "opaque",
            "_suggestions": ["词"],
            "_search": { "url": "https://example.invalid/media" },
            "tid": u64::MAX,
            "order": "/private/key",
            "mid": u64::MAX
        });
        assert_eq!(search_projection(&params), json!({ "tab": "users" }));

        let video = Route::new(
            "search",
            json!({
                "query": "现场",
                "order": "click",
                "tid": 3,
                "duration": 2,
                "pubtimeRange": "1d",
                "page": 2,
                "cursor": "page-2",
                "_suggestions": ["现场版"],
                "_activeSuggestion": 0
            }),
        );
        let user = replace(click_control_for_test(&video, "UP 主"));
        for key in ["order", "page", "cursor", "_suggestions", "_activeSuggestion"] {
            assert!(user.params[key].is_null());
        }
        let user = replace(click_control_for_test(&user, "粉丝数最多"));
        let user = replace(click_control_for_test(&user, "认证用户"));
        assert_eq!(user.params["userType"], 3);
        let video = replace(click_control_for_test(&user, "视频"));
        assert_eq!(video.params["order"], "click");
        assert_eq!(video.params["tid"], 3);
        let reset = replace(click_control_for_test(&video, "重置筛选"));
        for key in ["order", "tid", "duration", "pubtimeRange"] {
            assert!(reset.params[key].is_null());
        }
    }

    #[test]
    fn jump_classification_and_submission_rules_stay_exact() {
        for term in [
            "普通关键词",
            "https://example.org/video/av123",
            "https://b23.tv.example.com/abc",
            "https://name@b23.tv/abc",
            "https://b23.tv:8080/abc",
            "b23.tv/",
            "ss0",
            "av01",
        ] {
            assert!(!is_jump(term), "{term}");
        }
        for term in [
            "av123",
            "ss1234",
            "BV1xx411c7mD",
            "b23.tv/fixture",
            "分享 https://bili2233.cn/234。",
        ] {
            assert!(is_jump(term), "{term}");
        }

        let route = Route::new(
            "search",
            json!({ "_suggestions": ["初音", "初音 现场"], "_activeSuggestion": 1 }),
        );
        let search = replace(test_submit(&route, "初音"));
        assert_eq!(search.params["query"], "初音 现场");

        let url = "分享 https://www.bilibili.com/video/BV1xx411c7mD?p=2&t=1m23s";
        assert_eq!(
            jump(url).unwrap().label,
            "打开视频 BV1xx411c7mD（P2 · 跳至 01:23）"
        );
        let Action::Go(target) = test_submit(&route, url) else {
            panic!("expected detail");
        };
        assert_eq!(target.name, "detail");
        assert_eq!(target.params["partNumber"], 2);
        assert_eq!(target.params["startMs"], 83_000);
        assert_eq!(timestamp("1:22:33"), Some(4953));
        assert_eq!(timestamp("2m12.7s"), Some(132));
        assert_eq!(timestamp("2m:s"), None);

        let bare = replace(test_submit(&route, "ep216794"));
        assert_eq!(bare.params["query"], "ep216794");
        assert_eq!(bare.params["literal"], true);
        assert!(matches!(
            test_submit(&route, "live.bilibili.com/7777"),
            Action::Go(r) if r.name == "live" && r.params["roomId"] == 7777
        ));
    }

    #[test]
    fn feed_projection_masks_urls_and_resolves_tile_menu() {
        let mut store = MediaImageStore::new();
        let params = json!({
            "videoId": "BV123",
            "partId": "42",
            "tile": {
                "aid": 200,
                "creator": "音乐现场",
                "authorId": "10001",
                "playCount": 1_257_000,
                "durationMs": 3_901_000,
                "editorialNote": "短评"
            }
        });
        let card = Card {
            title: "晴天 · 现场版".into(),
            meta: "display fallback".into(),
            cover: "http://127.0.0.1:18080/media/secret".into(),
            badge: "1:05:01".into(),
            action: Action::Go(Route::new("detail", params.clone())),
        };
        let mut page = Page::default();
        page.clips = Some(vec![card.clone()]);
        let script = crate::script::Script::new().unwrap();
        let proj = ranking_projection(
            &script.program(),
            &Route::root("ranking"),
            &page,
            &json!({ "enablePlayQueue": true }),
            false,
            true,
            false,
            0.0,
            0,
            &mut store,
        );
        let projected_card = &proj["cards"][0];
        assert!(projected_card["coverAsset"].as_str().unwrap().starts_with("m:"));
        assert!(!projected_card.to_string().contains("127.0.0.1"));
        assert_eq!(projected_card["rank"], 1);
        assert_eq!(projected_card["editorialNote"], "短评");
        assert_eq!(projected_card["mediaKey"], "BV123");

        let Action::Run("ui.tile", menu) = resolve_feed_action(
            &FeedActionOp::OpenTileMenu {
                index: 0,
                anchor: [10.0, 20.0, 200.0, 180.0],
            },
            &script.program(),
            &Route::root("ranking"),
            &page,
            &json!({}),
        ) else {
            panic!("expected ui.tile action");
        };
        assert_eq!(menu["bvid"], "BV123");
        assert_eq!(menu["authorId"], "10001");
        assert_eq!(menu["partId"], "42");
        assert_eq!(menu["durationMs"], 3_901_000);
        assert_eq!(menu["coverUrl"], "http://127.0.0.1:18080/media/secret");
    }

    #[test]
    fn weekly_summary_and_pgc_meta_helpers_match_expected_labels() {
        let span = weekly_span("每周必看第 371 期 05.01-05.07");
        assert_eq!(summary_text(&span, 12), "05.01 - 05.07 · 共 12 个视频");
        assert_eq!(summary_text("", 0), "");
        assert_eq!(summary_text("", 3), "共 3 个视频");
        assert_eq!(count_label(1_257_000), "125.7万");
        assert_eq!(count_label(10_000), "1.0万");
        assert_eq!(count_label(12_500), "1.3万");
        assert_eq!(count_label(100_000_000), "1.0亿");
        let pgc = json!({
            "seasonTypeName": "番剧",
            "pubtime": 1_700_000_000,
            "areas": "日本",
            "styles": ["奇幻", "", "冒险", "热血"]
        });
        assert_eq!(pgc_meta(&pgc), "番剧 · 2023 · 日本 · 奇幻/冒险");
    }
}
