//! Pure non-drawing data projections, URL/jump classification, and
//! host-authoritative intent resolution for the 3 M3 pure TS Signals pages:
//! `Home`, `Ranking`, and `Search`.
//!
//! Zero Skia/UiEngine drawing occurs here. No filesystem paths, raw media proxy
//! URLs, cookies, tokens, or credentials ever cross into QuickJS.

#![forbid(unsafe_code)]

use std::sync::LazyLock;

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

fn publication_ts(item: &Value) -> Option<i64> {
    ["pubdate", "pubTs"].iter().find_map(|key| {
        let v = &item[*key];
        v.as_i64()
            .or_else(|| s(v).parse().ok())
            .filter(|&n| n > 0)
    })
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
    let empty_message = plan.as_ref().map_or("", |p| p.empty.as_str());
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
        .map(|(i, card)| project_feed_card(i, card, false, media_images))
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
    coarse: bool,
    initial_scroll_y: f32,
    scroll_reset_token: u64,
    media_images: &mut MediaImageStore,
) -> Value {
    let plan: Option<FeedPlan> = program.feed(&catalog::feed_input(route, settings)).ok();
    let empty_message = plan.as_ref().map_or("", |p| p.empty.as_str());
    let mut active_board = String::from("popular");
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
                    if b.active && !id.is_empty() {
                        active_board = id.clone();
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
        .map(|(i, card)| project_feed_card(i, card, true, media_images))
        .collect();
    let has_cards = !cards.is_empty();
    let initial_loading = loading || (!has_cards && !page.has_projection() && page.failure.is_none());
    let is_empty = !has_cards && !initial_loading && page.next.is_none();

    let is_weekly =
        plan.as_ref().is_some_and(|p| p.picker.is_some()) || active_board == "weekly";
    let mut weekly_issues = Vec::new();
    let mut weekly_loading = false;
    if let Some(picker) = plan.as_ref().and_then(|p| p.picker.as_ref()) {
        if let Some(list) = page.extra["weeklyIssues"]
            .as_array()
            .filter(|list| !list.is_empty())
        {
            let (choices, _) = picker.choices(list);
            for (choice, item) in choices.into_iter().zip(list.iter()) {
                weekly_issues.push(json!({
                    "number": num(&item["number"]),
                    "name": s(&item["name"]),
                    "active": choice.active,
                }));
            }
        } else if loading || !page.has_projection() {
            weekly_loading = true;
        }
    }

    json!({
        "activeBoard": active_board,
        "boards": boards,
        "chartLabel": s(&page.extra["chartLabel"]),
        "isWeekly": is_weekly,
        "weeklyLoading": weekly_loading,
        "weeklyIssues": weekly_issues,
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

pub(crate) fn resolve_feed_action(op: &FeedActionOp, page: &Page) -> Action {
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
// 2. Search pure helpers (zero UI drawing)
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

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum JumpKind {
    Video,
    Pgc,
    Live,
    Short,
}

impl JumpKind {
    fn as_str(self) -> &'static str {
        match self {
            Self::Video => "video",
            Self::Pgc => "pgc",
            Self::Live => "live",
            Self::Short => "short",
        }
    }
}

struct JumpTarget {
    kind: JumpKind,
    target_id: String,
    display_host: String,
    display_path: String,
    part: Option<u32>,
    start_secs: Option<u64>,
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

fn jump(raw: &str) -> Option<JumpTarget> {
    let text = raw.trim();
    if text.is_empty() {
        return None;
    }
    static BARE: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"^(BV1[0-9A-Za-z]{9,11}|(?i:av|ep|ss)[1-9][0-9]*)$").unwrap());
    static WEB: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(
            "(?i)https?://[^\\s<>\u{300c}\u{300d}\u{300e}\u{300f}\u{3010}\u{3011}\u{ff08}\u{ff09}()]+",
        )
        .unwrap()
    });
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
            Url::parse(raw_url.trim_end_matches(|c: char| {
                ".,!?;:'\"\u{2019}\u{201d})]\u{3011}\u{ff09}\u{300b}\u{ff0c}\u{3002}\u{ff01}\u{ff1f}\u{ff1b}"
                    .contains(c)
            }))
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
        let display_host = host.strip_prefix("www.").unwrap_or(host).to_owned();
        return Some(JumpTarget {
            kind: JumpKind::Short,
            target_id: String::new(),
            display_host,
            display_path: path.to_owned(),
            part: None,
            start_secs: None,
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
        return Some(JumpTarget {
            kind: JumpKind::Live,
            target_id: id.to_string(),
            display_host: String::new(),
            display_path: String::new(),
            part: None,
            start_secs: None,
            action: Action::Go(Route::new("live", json!({"roomId": id}))),
            direct: true,
        });
    }
    let id = dest
        .video_id
        .or_else(|| dest.ep_id.map(|n| format!("ep{n}")))
        .or_else(|| dest.season_id.map(|n| format!("ss{n}")))?;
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
    let kind = if dest.target_kind == "pgc" {
        JumpKind::Pgc
    } else {
        JumpKind::Video
    };
    Some(JumpTarget {
        kind,
        target_id: id.clone(),
        display_host: String::new(),
        display_path: String::new(),
        part: dest.page.filter(|&p| p > 1),
        start_secs: start.filter(|&s| s > 0),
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
    candidate: Option<JumpTarget>,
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
            .ok_or_else(|| anyhow::anyhow!("invalid jump target"))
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
            suggestion.ok_or_else(|| anyhow::anyhow!("stale search suggestion"))?,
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

fn filter_key_for_rail(rail: &str) -> &str {
    match rail {
        "search.sort" | "search.userOrder" => "order",
        "search.duration" => "duration",
        "search.pubtime" => "pubtimeRange",
        "search.tid" => "tid",
        "search.userType" => "userType",
        other => other.strip_prefix("search.").unwrap_or(other),
    }
}

fn default_filter_value(key: &str, active_tab: &str) -> Value {
    if key == "order" {
        return json!(if active_tab == "user" {
            "default"
        } else {
            "totalrank"
        });
    }
    if let Some(&(_, _, numeric, choices)) = crate::bindings::routes::SEARCH_FIELDS
        .iter()
        .find(|&&(k, _, _, _)| k == key)
    {
        if numeric {
            return json!(0);
        }
        return json!(choices.first().copied().unwrap_or("all"));
    }
    json!("all")
}

fn fetch_search_controls(program: &Program, route: &Route) -> Option<SearchControls> {
    let params = search_projection(&route.params);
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

    let controls = fetch_search_controls(program, route);
    let active_tab = controls.as_ref().map_or("video", |c| c.active.as_str());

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
            tab_ids
                .into_iter()
                .map(|id| json!({ "id": id, "label": "", "active": id == active_tab }))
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
                            let val = opt
                                .params
                                .get(key)
                                .cloned()
                                .unwrap_or_else(|| default_filter_value(key, active_tab));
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

    let route_filter_open = params["filterOpen"] == true;
    let has_active_filters = controls.as_ref().is_some_and(|c| c.reset.is_some());
    let reset_label = controls.as_ref().map_or("", |c| c.reset_label.as_str());
    let reset_empty_label = controls
        .as_ref()
        .map_or("", |c| c.reset_empty_label.as_str());
    let unit = controls.as_ref().map_or("", |c| c.unit.as_str());
    let busy_text = controls.as_ref().map_or("", |c| c.busy.as_str());
    let empty_text = controls.as_ref().map_or("", |c| c.empty.as_str());
    let (follow_off_label, follow_on_label) = match controls.as_ref().map(|c| &c.card) {
        Some(SearchResultCard::Creator {
            follow, unfollow, ..
        }) => (follow.label.as_str(), unfollow.label.as_str()),
        _ => ("", ""),
    };

    let direct_jump = preview.as_ref().map(|j| {
        let busy = j.kind == JumpKind::Short && link_page && loading;
        let error = if link_page {
            page.issues.first().map(|i| i.detail.clone())
        } else {
            None
        };
        json!({
            "kind": j.kind.as_str(),
            "targetId": j.target_id,
            "displayHost": j.display_host,
            "displayPath": j.display_path,
            "part": j.part,
            "startSecs": j.start_secs,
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
                    .map(|(i, card)| project_feed_card(i, card, false, media_images))
                    .collect();
            }
            "user" => {
                let follow_pending_mid = num(&params["_followPendingMid"]);
                for (index, dto) in raw_entries.iter().enumerate() {
                    let mid = num(&dto["mid"]);
                    let following = dto["isFollowing"] == true || dto["following"] == true;
                    let bio = [s(&dto["officialDesc"]), s(&dto["sign"])]
                        .into_iter()
                        .find(|t| !t.is_empty())
                        .unwrap_or("");
                    users.push(json!({
                        "index": index,
                        "mid": decimal_id(&dto["mid"]),
                        "name": s(&dto["name"]),
                        "avatarAsset": media_images.register_asset(s(&dto["avatarResourceId"])),
                        "bio": bio,
                        "fans": num(&dto["fans"]),
                        "videos": num(&dto["videos"]),
                        "isLive": dto["isLive"] == true,
                        "following": following,
                        "followPending": pending && follow_pending_mid == mid && mid != 0,
                    }));
                }
            }
            "bangumi" | "ft" => {
                for (index, dto) in raw_entries.iter().enumerate() {
                    let season_id = num(&dto["seasonId"]);
                    let styles: Vec<&str> = items(&dto["styles"])
                        .iter()
                        .map(s)
                        .filter(|v| !v.is_empty())
                        .collect();
                    pgc.push(json!({
                        "index": index,
                        "seasonId": season_id.to_string(),
                        "mediaKey": if season_id > 0 { format!("ss{season_id}") } else { String::new() },
                        "title": s(&dto["title"]),
                        "coverAsset": media_images.register_asset(s(&dto["coverResourceId"])),
                        "score": s(&dto["score"]),
                        "seasonTypeName": s(&dto["seasonTypeName"]),
                        "pubtime": num(&dto["pubtime"]),
                        "areas": s(&dto["areas"]),
                        "styles": styles,
                        "indexShow": s(&dto["indexShow"]),
                        "epCount": num(&dto["epCount"]),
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
                        "online": num(&dto["online"]),
                        "cateName": s(&dto["cateName"]),
                    }));
                }
            }
            _ => {}
        }
    }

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
        "routeFilterOpen": route_filter_open,
        "hasActiveFilters": has_active_filters,
        "filterRows": filter_rows,
        "resetLabel": reset_label,
        "resetEmptyLabel": reset_empty_label,
        "total": num(&page.extra["total"]),
        "unit": unit,
        "busyText": busy_text,
        "emptyText": empty_text,
        "followOffLabel": follow_off_label,
        "followOnLabel": follow_on_label,
        "loading": loading,
        "pending": pending,
        "hasMore": page.next.is_some(),
        "historyEnabled": history_enabled,
        "showDiscovery": show_discovery,
        "history": history,
        "hot": hot,
        "suggestions": suggestions,
        "activeSuggestion": active_suggestion,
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
    SyncSuggest(String),
}

pub(crate) fn resolve_search_action(
    op: &SearchActionOp,
    program: &Program,
    route: &Route,
    page: &Page,
) -> SearchResolution {
    let query = s(&route.params["query"]);
    let controls = fetch_search_controls(program, route);
    match op {
        SearchActionOp::Cancel => {
            SearchResolution::Action(Action::Run("ui.cancelSearch", Value::Null))
        }
        SearchActionOp::SyncQueryForSuggest { query: draft } => {
            SearchResolution::SyncSuggest(draft.clone())
        }
        SearchActionOp::Submit { query: draft } => {
            let action = submit(program, route, draft).unwrap_or(Action::None);
            SearchResolution::Action(action)
        }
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
        SearchActionOp::ApplyFilter { key, value } => {
            let action = controls
                .as_ref()
                .and_then(|c| {
                    c.rows
                        .iter()
                        .find(|row| filter_key_for_rail(&row.rail) == *key)
                        .and_then(|row| {
                            row.options.iter().find(|opt| {
                                let opt_val = opt
                                    .params
                                    .get(*key)
                                    .cloned()
                                    .unwrap_or_else(|| default_filter_value(key, &c.active));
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
        SearchActionOp::OpenDirectJump { query: draft } => {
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
    let controls = fetch_search_controls(&script.program(), route).unwrap();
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

    fn resolve_replace(program: &Program, route: &Route, op: SearchActionOp) -> Route {
        match resolve_search_action(&op, program, route, &Page::default()) {
            SearchResolution::Action(act) => replace(act),
            SearchResolution::SyncSuggest(q) => panic!("unexpected SyncSuggest({q})"),
        }
    }

    #[test]
    fn search_projection_filters_unsafe_and_preserves_independent_tab_orders() {
        let params = json!({
            "tab": "users",
            "query": "secret-term",
            "cursor": "opaque",
            "_suggestions": ["term"],
            "_search": { "url": "https://example.invalid/media" },
            "tid": u64::MAX,
            "order": "/private/key",
            "mid": u64::MAX
        });
        assert_eq!(search_projection(&params), json!({ "tab": "users" }));

        let program = crate::script::Script::new().unwrap().program();
        let video = Route::new(
            "search",
            json!({
                "query": "concert",
                "order": "click",
                "tid": 3,
                "duration": 2,
                "pubtimeRange": "1d",
                "page": 2,
                "cursor": "page-2",
                "_suggestions": ["concert live"],
                "_activeSuggestion": 0
            }),
        );
        let user = resolve_replace(&program, &video, SearchActionOp::SelectTab { tab: "user" });
        for key in ["order", "page", "cursor", "_suggestions", "_activeSuggestion"] {
            assert!(user.params[key].is_null());
        }
        let user = resolve_replace(
            &program,
            &user,
            SearchActionOp::ApplyFilter {
                key: "order",
                value: json!("fans"),
            },
        );
        let user = resolve_replace(
            &program,
            &user,
            SearchActionOp::ApplyFilter {
                key: "userType",
                value: json!(3),
            },
        );
        assert_eq!(user.params["userType"], 3);
        let video = resolve_replace(&program, &user, SearchActionOp::SelectTab { tab: "video" });
        assert_eq!(video.params["order"], "click");
        assert_eq!(video.params["tid"], 3);
        let reset = resolve_replace(&program, &video, SearchActionOp::ResetFilters);
        for key in ["order", "tid", "duration", "pubtimeRange"] {
            assert!(reset.params[key].is_null());
        }
    }

    #[test]
    fn jump_classification_and_submission_rules_stay_exact() {
        for term in [
            "plain keyword",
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
            "share https://bili2233.cn/234\u{3002}",
        ] {
            assert!(is_jump(term), "{term}");
        }

        let route = Route::new(
            "search",
            json!({ "_suggestions": ["vocaloid", "vocaloid live"], "_activeSuggestion": 1 }),
        );
        let search = replace(test_submit(&route, "vocaloid"));
        assert_eq!(search.params["query"], "vocaloid live");

        let url = "share https://www.bilibili.com/video/BV1xx411c7mD?p=2&t=1m23s";
        let target_jump = jump(url).unwrap();
        assert_eq!(target_jump.kind, JumpKind::Video);
        assert_eq!(target_jump.target_id, "BV1xx411c7mD");
        assert_eq!(target_jump.part, Some(2));
        assert_eq!(target_jump.start_secs, Some(83));
        assert!(target_jump.direct);

        let pgc_jump = jump("ss1234").unwrap();
        assert_eq!(pgc_jump.kind, JumpKind::Pgc);
        assert_eq!(pgc_jump.target_id, "ss1234");
        assert!(!pgc_jump.direct);

        let short_jump = jump("https://www.b23.tv/abc123/").unwrap();
        assert_eq!(short_jump.kind, JumpKind::Short);
        assert_eq!(short_jump.display_host, "b23.tv");
        assert_eq!(short_jump.display_path, "/abc123");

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
                "creator": "Music Live",
                "authorId": "10001",
                "playCount": 1_257_000,
                "durationMs": 3_901_000,
                "editorialNote": "Editor pick"
            }
        });
        let card = Card {
            title: "Sunny Day Live".into(),
            meta: "display fallback".into(),
            cover: "http://127.0.0.1:18080/media/secret".into(),
            badge: "1:05:01".into(),
            action: Action::Go(Route::new("detail", params.clone())),
        };
        let mut page = Page::default();
        page.clips = Some(vec![card]);
        page.extra = json!({ "chartLabel": "Hot Chart" });
        let script = crate::script::Script::new().unwrap();
        let proj = ranking_projection(
            &script.program(),
            &Route::root("ranking"),
            &page,
            &json!({ "enablePlayQueue": true }),
            false,
            false,
            0.0,
            0,
            &mut store,
        );
        assert_eq!(proj["chartLabel"], "Hot Chart");
        assert!(proj.get("playLabel").is_none());
        assert!(proj.get("summaryText").is_none());
        let projected_card = &proj["cards"][0];
        assert!(projected_card["coverAsset"].as_str().unwrap().starts_with("m:"));
        assert!(!projected_card.to_string().contains("127.0.0.1"));
        assert!(projected_card.get("durationText").is_none());
        assert_eq!(projected_card["durationMs"], 3_901_000);
        assert_eq!(projected_card["rank"], 1);
        assert_eq!(projected_card["editorialNote"], "Editor pick");
        assert_eq!(projected_card["mediaKey"], "BV123");

        let Action::Run("ui.tile", menu) = resolve_feed_action(
            &FeedActionOp::OpenTileMenu {
                index: 0,
                anchor: [10.0, 20.0, 200.0, 180.0],
            },
            &page,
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
    fn search_page_projection_emits_raw_entities_and_sync_suggest_resolution() {
        let script = crate::script::Script::new().unwrap();
        let program = script.program();
        let mut store = MediaImageStore::new();
        let mut page = Page::default();
        page.extra = json!({
            "tab": "bangumi",
            "total": 12,
            "items": [{
                "seasonId": 4567,
                "title": "Sample Series",
                "coverResourceId": "http://127.0.0.1:18080/media/pgc1",
                "score": "9.6",
                "seasonTypeName": "Anime",
                "pubtime": 1_700_000_000,
                "areas": "JP",
                "styles": ["Fantasy", "", "Adventure"],
                "indexShow": "Ep 12",
                "epCount": 12,
                "badge": "VIP",
                "desc": "Synopsis"
            }]
        });
        let route = Route::new(
            "search",
            json!({ "query": "sample", "tab": "bangumi", "filterOpen": true }),
        );
        let proj = search_page_projection(
            &program,
            &route,
            &page,
            "sample",
            false,
            false,
            false,
            false,
            true,
            true,
            0.0,
            false,
            0.0,
            &mut store,
        );
        assert_eq!(proj["routeFilterOpen"], true);
        assert_eq!(proj["total"], 12);
        assert!(proj.get("filtersOpen").is_none());
        assert!(proj.get("showSuggestions").is_none());
        assert!(proj.get("statusText").is_none());
        assert_eq!(proj["pgc"][0]["seasonId"], "4567");
        assert_eq!(proj["pgc"][0]["pubtime"], 1_700_000_000);
        assert_eq!(proj["pgc"][0]["styles"], json!(["Fantasy", "Adventure"]));
        assert_eq!(proj["pgc"][0]["epCount"], 12);
        assert!(proj["pgc"][0].get("meta").is_none());

        assert!(matches!(
            resolve_search_action(
                &SearchActionOp::SyncQueryForSuggest {
                    query: "abc".into(),
                },
                &program,
                &route,
                &page,
            ),
            SearchResolution::SyncSuggest(q) if q == "abc"
        ));
    }
}
