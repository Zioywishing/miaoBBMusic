//! Search field geometry, glass, measured rails and windowed result cards. Dimensions follow SearchPageView, EditorialTabs and the
//! three result cards, in logical pixels (1rem = 16). PageFrame owns the insets.
use crate::bindings::{Program, view::Destination};
use crate::model::{Action, Block, Card, Page, Route};
use crate::ui::Ui;
use lim_ui_core::{BoundsPolicy, DrawOp, HitMode, NodeShape, Reactive, Slot, VisualSpec};
use miaobb_native_core::infrastructure::bilibili::{
    classify_bilibili_url, validate_short_link_entry,
};
use regex::Regex;
use reqwest::Url;
use serde::{Deserialize, Deserializer};
use serde_json::{Value, json};
use skia_safe::{Color, Paint, PaintCap, PaintJoin, PaintStyle, Path, Rect, TileMode};
#[cfg(test)]
use std::rc::Rc;
use std::sync::LazyLock;

const GAP: f32 = 13.6;

#[derive(Deserialize, Debug)]
pub(crate) struct Controls {
    pub(crate) active: String,
    card: ResultCard,
    tabs: [Choice; 5],
    rows: Vec<Filter>,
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
struct Filter {
    rail: RailKey,
    label: String,
    options: Vec<Choice>,
}

// LIM retains lane keys across page replacements. Only bind known static
// keys. Do not intern strings supplied by a script for the lifetime of the app.
#[derive(Debug)]
struct RailKey(&'static str);
impl<'de> Deserialize<'de> for RailKey {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let key = String::deserialize(deserializer)?;
        crate::bindings::routes::SEARCH_RAILS
            .iter()
            .copied()
            .find(|&id| id == key)
            .map(Self)
            .ok_or_else(|| serde::de::Error::custom("未知筛选栏"))
    }
}

#[derive(Deserialize, Debug)]
struct Choice {
    label: String,
    active: bool,
    params: Value,
    visible: Option<bool>,
}

pub(crate) fn bind_query(params: &Value, query: &str) -> Action {
    let mut params = params.clone();
    params["query"] = json!(query.trim());
    Action::Replace(Route::new("search", params))
}

impl Controls {
    fn keyword(&self, route: &Route, term: &str) -> Action {
        match term_state(route, term) {
            Term::Empty => Action::None,
            Term::Same => bind_query(&self.repeat, term),
            Term::New => bind_query(&self.keyword, term),
        }
    }

    fn reset(&self, query: &str) -> Action {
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

pub(crate) fn search_projection(p: &Value) -> Value {
    let mut params = json!({});
    for key in ["tab", "_videoOrder", "_userOrder"] {
        let token = crate::catalog::token(&p[key]);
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
            let value = crate::catalog::token(raw);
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

#[cfg(test)]
pub(crate) type ControlCache = crate::catalog::DiscoveryCache<Controls>;

#[cfg(test)]
fn control_input(params: &Value) -> Value {
    json!({"type":"controls","params":search_projection(params)})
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

fn s(value: &Value) -> &str {
    value.as_str().unwrap_or_default().trim()
}

fn number(value: &Value) -> u64 {
    value
        .as_u64()
        .or_else(|| s(value).parse().ok())
        .unwrap_or(0)
}

fn items(value: &Value) -> &[Value] {
    value.as_array().map(Vec::as_slice).unwrap_or_default()
}

// Direct links and bare IDs share the preview. Only URLs intercept Enter. The
// NativeHost is the sole resolver of short links, including redirect validation.
#[derive(Clone, Copy, PartialEq)]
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
            action: Action::Replace(Route::new("search", json!({"query":url.as_str()}))),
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
            action: Action::Go(Route::new("live", json!({"roomId":id}))),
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
                "videoId":id, "partNumber":dest.page,
                "startMs":start.map(|s| s.saturating_mul(1000))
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
    let action = selection(
        program,
        &Route::root("search"),
        input,
        Some(candidate),
        true,
    )?;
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
        "type":"submit", "palette":palette, "params":search_projection(p), "draft":term_state(route,draft),
        "suggestion":suggestion.map(|term|term_state(route,term)),
        "jump":candidate.as_ref().map(|c|if c.direct{"direct"}else{"bare"}),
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

pub(crate) use crate::motion::transform;

// Follow the field's lower edge without scaling the list or its hit targets.
// Let the gap open slightly in flight and close as the field comes to rest,
// supporting both upward (dock/idle -> results) and downward (results -> idle) flights.
pub(crate) fn body_transform(from: Rect, current: Rect, to: Rect, t: f32) -> skia_safe::Matrix {
    let distance = (from.bottom - to.bottom).abs();
    let trailing = (distance * 0.25).min(48.) * t;
    skia_safe::Matrix::translate((0., (current.bottom - to.bottom) + trailing * (1. - t)))
}

// Retain a softened backdrop. The quality preset keeps the original device pixels.
// This avoids filtering a live video grid on every keystroke or animation frame.
fn offscreen_surface(
    direct_context: &mut Option<&mut skia_safe::gpu::DirectContext>,
    dim: (i32, i32),
) -> Option<skia_safe::Surface> {
    use skia_safe as sk;
    let info = sk::ImageInfo::new_n32_premul(dim, None);
    if let Some(ctx) = direct_context.as_deref_mut()
        && let Some(surface) = sk::gpu::surfaces::render_target(
            ctx,
            sk::gpu::Budgeted::Yes,
            &info,
            None,
            None,
            None,
            None,
            None,
        )
    {
        return Some(surface);
    }
    sk::surfaces::raster_n32_premul(dim)
}

pub(crate) fn soften_with_context(
    mut direct_context: Option<&mut skia_safe::gpu::DirectContext>,
    source: &skia_safe::Picture,
    w: f32,
    h: f32,
    bg: Color,
    flat: bool,
    scale: f32,
) -> Option<skia_safe::Picture> {
    use skia_safe as sk;
    let mut recorder = sk::PictureRecorder::new();
    let dest = recorder.begin_recording(Rect::from_wh(w, h), false);
    if flat {
        let mut base = Paint::default();
        base.set_color(bg);
        dest.draw_rect(Rect::from_wh(w, h), &base);
        let mut paint = Paint::default();
        paint.set_alpha(50);
        dest.draw_picture(source, None, Some(&paint));
    } else {
        let dim = (
            (w * scale).ceil().max(1.) as i32,
            (h * scale).ceil().max(1.) as i32,
        );
        let mut small = offscreen_surface(&mut direct_context, dim)?;
        let c = small.canvas();
        c.clear(Color::TRANSPARENT);
        c.scale((scale, scale));
        c.draw_picture(source, None, None);
        return soften_image_with_context(direct_context, small.image_snapshot(), bg, scale);
    }
    recorder.finish_recording_as_picture(None)
}

pub(crate) fn soften_image_with_context(
    mut direct_context: Option<&mut skia_safe::gpu::DirectContext>,
    source: skia_safe::Image,
    bg: Color,
    scale: f32,
) -> Option<skia_safe::Picture> {
    use skia_safe as sk;
    let dim = (source.width(), source.height());
    let mut filtered = offscreen_surface(&mut direct_context, dim)?;
    let f = filtered.canvas();
    f.clear(Color::TRANSPARENT);
    let mut paint = Paint::default();
    paint.set_image_filter(sk::image_filters::blur(
        (4. * scale, 4. * scale),
        TileMode::Clamp,
        None,
        None,
    )?);
    f.draw_image(source, (0., 0.), Some(&paint));
    let bounds = Rect::from_wh(dim.0 as f32 / scale, dim.1 as f32 / scale);
    let mut recorder = sk::PictureRecorder::new();
    let dest = recorder.begin_recording(bounds, false);
    // Bake the opaque theme veil inside the backdrop picture so crossfading
    // `search_bg_alpha` 0 <-> 1 blends cleanly against sharp live/outgoing
    // pages on both open and close without flashing empty bg or punching through.
    let mut base = Paint::default();
    base.set_color(bg);
    dest.draw_rect(bounds, &base);
    dest.scale((1. / scale, 1. / scale));
    let mut overlay = Paint::default();
    overlay.set_alpha_f(0.70);
    dest.draw_image_with_sampling_options(
        filtered.image_snapshot(),
        (0., 0.),
        sk::SamplingOptions::new(sk::FilterMode::Linear, sk::MipmapMode::None),
        Some(&overlay),
    );
    recorder.finish_recording_as_picture(None)
}

pub(crate) fn trailing(clear: bool, editing: bool) -> f32 {
    if clear && editing {
        88.
    } else if clear {
        44.
    } else {
        16.
    }
}

fn idle_padding(height: f32, top: f32) -> f32 {
    (height * 0.24 - top).clamp(0., (height - top - 344.).max(0.))
}

pub(crate) fn facts(ui: &Ui<'_>, page: &Page) -> Value {
    if ui.route.name != "search" {
        return Value::Null;
    }
    let params = &ui.route.params;
    let query = s(&params["query"]);
    let draft = ui.draft.trim();
    let preview = jump(draft);
    json!({"filters":search_projection(&ui.route.params),"results":!query.is_empty(),"literal":params["literal"]==true,"link":page.extra["link"]==true,
       "preview":preview.is_some(),"short":preview.is_some_and(|p|p.kind==JumpKind::Short),
       "editing":ui.editing,"draft":!draft.is_empty(),"matches":draft==query,
       "history":!items(&page.extra["history"]).is_empty(),"hot":!items(&page.extra["hot"]).is_empty(),
       "suggest":!items(&params["_suggestions"]).is_empty(),"pending":ui.loading,
       "historyEnabled":ui.settings["showSearchHistory"]!=false})
}
#[derive(Deserialize, Clone, Debug)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub(crate) enum Widget {
    SearchBar {
        idle: bool,
        height: f32,
        max_width: f32,
        leading: f32,
        trailing: f32,
        spacing: f32,
        icon: String,
    },
    SearchHistory {
        heading: String,
        clear: String,
        spacing: f32,
        limit: usize,
        clear_action: Clear,
        remove_action: Remove,
    },
    Trending {
        heading: String,
        spacing: f32,
        columns: usize,
    },
    Direct {
        link: bool,
        spacing: f32,
    },
    LinkRows,
    SearchFailures,
    SearchTabs {
        before: f32,
        after: f32,
    },
    SearchFilters,
    SearchResults,
    SearchSuggestions {
        offset: f32,
        minimum: f32,
        maximum: f32,
        margin: f32,
    },
}
#[derive(Deserialize, Debug, Clone)]
pub(crate) enum Clear {
    #[serde(rename = "search.history.clear")]
    History,
}
#[derive(Deserialize, Debug, Clone)]
pub(crate) enum Remove {
    #[serde(rename = "search.history.remove")]
    History,
}
#[derive(Default)]
pub(crate) struct Field {
    left: f32,
    width: f32,
    end: f32,
}
impl Field {
    pub(crate) fn draw(
        &mut self,
        ui: &mut Ui<'_>,
        page: &Page,
        plan: &crate::bindings::view::Mounted,
        widget: &Widget,
        x: f32,
        y: f32,
        w: f32,
    ) -> f32 {
        if let Widget::SearchBar {
            idle,
            height,
            max_width,
            leading,
            trailing,
            spacing,
            icon,
        } = widget
        {
            let Some(&cancel_node) = plan.outlets.get("cancelSearch") else {
                return 0.;
            };
            let field_parent = ui.parent;
            ui.parent = ui.scene.layer(ui.engine, cancel_node, ui.w, ui.h);
            let field_w = w.min(*max_width);
            let field_x = x + (w - field_w) * 0.5;
            let field_h = *height;
            let field_y = y + if *idle { idle_padding(ui.h, y) } else { 0. };
            let [leading, rect, _, trailing] = crate::components::row(
                Rect::from_xywh(field_x, field_y, field_w, field_h),
                [Some(*leading), None, Some(*spacing), Some(*trailing)],
            );
            let input_x = rect.left;
            let input_w = rect.width().max(1.);
            ui.scene.search_rect = Some(rect);
            let cancel = Action::Run("ui.cancelSearch", Value::Null);
            if *idle {
                // Keep the glass plate out of any enclosing SaveLayer so its GPU
                // Backdrop samples the real blurred background instead of an empty
                // offscreen layer, while still fading and scaling in lockstep.
                crate::controls::layer(ui, Some(ui.scene.search_chrome_shift), None, true, |ui| {
                    crate::components::glass_icon_button(
                        ui,
                        trailing,
                        icon,
                        !ui.p.dark,
                        Some(ui.scene.search_chrome_alpha),
                        cancel,
                    );
                });
            } else {
                crate::controls::layer(
                    ui,
                    Some(ui.scene.search_chrome_shift),
                    Some(ui.scene.search_chrome_alpha),
                    true,
                    |ui| {
                        crate::components::icon_button(
                            ui,
                            leading.with_offset((-6., 0.)),
                            icon,
                            20.,
                            ui.p.ink,
                            cancel,
                        );
                    },
                );
            }
            ui.parent = field_parent;
            ui.search_input(input_x, field_y, input_w, field_h);

            self.left = field_x;
            self.width = field_w;
            self.end = field_y + field_h;
            return self.end - y;
        }
        let Some(view) = plan.search_controls.as_ref() else {
            return 0.;
        };
        let query = s(&ui.route.params["query"]);
        let mut bottom = y;
        let (left, width) = (self.left, self.width);
        match widget {
            Widget::SearchBar { .. } => unreachable!(),
            Widget::Direct { link, spacing } => {
                if let Some(preview) = jump(ui.draft) {
                    bottom += *spacing;
                    bottom += quick_jump(ui, &preview, link.then_some(page), left, bottom, width);
                }
            }
            Widget::LinkRows => {
                for block in &page.blocks {
                    if matches!(block, Block::Row { .. } | Block::Buttons(_)) {
                        bottom += ui.block(block, left, bottom, width);
                    }
                }
            }
            Widget::SearchFailures => bottom += failures(ui, page, left, y, width),
            Widget::SearchTabs { before, after } => {
                bottom += before + tabs(ui, query, view, x, y + before, w) + after
            }
            Widget::SearchFilters => crate::tabs::route_body(ui, "search", |ui| {
                crate::components::disclosure(ui, "search.filters", view.open, |ui| {
                    bottom += filter_panel(ui, query, view, view.reset.is_some(), x, y, w)
                        + layout_px(GAP);
                });
            }),
            Widget::SearchResults => crate::tabs::route_body(ui, "search", |ui| {
                bottom += results(ui, page, query, view, x, y, w);
            }),
            Widget::SearchSuggestions {
                offset,
                minimum,
                maximum,
                margin,
            } => {
                let top = self.end + offset;
                let maximum = (ui.h - top - margin).clamp(*minimum, *maximum);
                bottom = bottom.max(suggestions(ui, view, left, top, width, maximum));
            }
            Widget::SearchHistory { .. } | Widget::Trending { .. } => {
                bottom += discovery_item(ui, page, left, y, width, Some(view), widget)
            }
        }
        bottom - y
    }
}

// Match the fractional layout units of the source, particularly the cumulative
// row spacing above the first VideoTile on mobile.
fn layout_px(value: f32) -> f32 {
    (value * 64.).floor() / 64.
}

fn line_height(size: f32, leading: f32) -> f32 {
    (size * leading * 64.).round() / 64.
}

fn touch(ui: &Ui<'_>) -> bool {
    ui.w <= 600.
        || ui.settings["coarsePointer"]
            .as_bool()
            .unwrap_or(cfg!(target_os = "android"))
}

fn live_color(ui: &Ui<'_>) -> Color {
    if ui.p.dark {
        Color::from_rgb(251, 90, 122)
    } else {
        Color::from_rgb(220, 53, 69)
    }
}

fn panel(ui: &mut Ui<'_>, x: f32, y: f32, w: f32, h: f32, r: f32) {
    crate::components::panel_shadow(ui, x, y, w, h, r, false);
    ui.rect(x, y, w, h, r, ui.p.surface);
    ui.border(x, y, w, h, r, ui.p.line);
}

fn result_panel(ui: &mut Ui<'_>, bounds: Rect) {
    let (x, y, w, h) = (bounds.left, bounds.top, bounds.width(), bounds.height());
    if ui.hovered(x, y, w, h) {
        crate::components::panel_shadow(ui, x, y, w, h, 12., false);
        ui.rect(x, y, w, h, 12., ui.p.hover);
        ui.border(x, y, w, h, 12., ui.p.strong);
    } else {
        panel(ui, x, y, w, h, 12.);
    }
}

// Left-aligned, vertically centered single line, with CSS text-overflow.
fn line(ui: &mut Ui<'_>, label: &str, bounds: Rect, font: (f32, f32, i32), color: Color) -> f32 {
    if label.is_empty() || bounds.width() <= 0. {
        return 0.;
    }
    let run = Caption::new(ui, label, bounds.width(), font, 1, color);
    run.align(ui, bounds, false);
    run.width
}

struct Pill<'a> {
    label: &'a str,
    selected: bool,
    font: (f32, f32, i32),
    caption: Caption,
}

impl<'a> Pill<'a> {
    fn new(ui: &Ui<'_>, label: &'a str, selected: bool, size: f32, leading: f32) -> Self {
        let font = (size, leading, if selected { 600 } else { 500 });
        let color = if selected { ui.p.ink } else { ui.p.muted };
        Self {
            label,
            selected,
            font,
            caption: Caption::inline(ui, label, font, color),
        }
    }

    fn draw_label(&self, ui: &mut Ui<'_>, bounds: Rect) {
        let (x, y, w, h) = (bounds.left, bounds.top, bounds.width(), bounds.height());
        let p = ui.p;
        if !self.selected && ui.hovered(x, y, w, h) {
            crate::components::pill(ui, bounds, p.hover, None);
            Caption::inline(ui, self.label, self.font, p.ink).align(ui, bounds, true);
            return;
        }
        self.caption.align(ui, bounds, true);
    }
}

fn tabs(ui: &mut Ui<'_>, query: &str, view: &Controls, x: f32, y: f32, w: f32) -> f32 {
    let filter = !view.rows.is_empty();
    let bw = if filter {
        if w < 320. { 48. } else { 62. }
    } else {
        0.
    };
    const N: usize = 5;
    let span = (w - bw).clamp(0., N as f32 * 80.);
    let slots = crate::components::row(Rect::from_xywh(x, y, span, 44.), [None; N]);
    for (choice, r) in view.tabs.iter().zip(slots) {
        let selected = choice.active;
        let label = &choice.label;
        let item = crate::tabs::TabItem::new(r, selected);
        item.label(ui, label, if w < 320. { 13. } else { 15. }, 10., 0.);
        if selected {
            crate::tabs::route_line(ui, "search", x, y + 36., w, [r.left - x + 4., 22.]);
        } else {
            let action = bind_query(&choice.params, query);
            item.hit(ui, || action);
        }
    }
    if filter {
        let open = view.open;
        let xx = x + w - bw;
        if w >= 320. {
            ui.icon("sliders", xx, y + 13., 16., ui.p.ink);
        }
        ui.center(
            if open { "收起" } else { "筛选" },
            xx + bw - 40.,
            y,
            40.,
            42.,
            14.,
            open,
            ui.p.ink,
        );
        ui.hit(
            xx,
            y,
            bw,
            44.,
            Action::Run("ui.control", json!({"kind":"searchFilters","value":!open})),
        );
    }
    44.
}

fn scroll_target(left: f32, width: f32, total: f32, view: f32) -> f32 {
    if left <= 0. || total <= view {
        return 0.;
    }
    let centered = left - (view - width) / 2.;
    let guard = left + width + 24. - view;
    centered
        .max(guard)
        .min(left)
        .clamp(0., total - view)
        .round()
}

fn rail_capsule(
    ui: &mut Ui<'_>,
    x: f32,
    y: f32,
    track_w: f32,
    h: f32,
    at: [f32; 2],
    bg: Color,
    border: Option<Color>,
    slot: Option<Slot<[f32; 2]>>,
) {
    let Some(slot) = slot else {
        crate::components::pill(ui, Rect::from_xywh(x + at[0], y, at[1], h), bg, border);
        return;
    };
    let shape = Reactive::dynamic([slot.into()], move |ctx| {
        let [left, width] = *ctx.read(slot)?;
        let r = h.min(width) * 0.5;
        Ok(NodeShape::RRect(skia_safe::RRect::new_rect_xy(
            Rect::from_xywh(left, 0., width.max(1.), h),
            r,
            r,
        )))
    });
    let mut content = vec![DrawOp::Shape {
        geometry: None,
        paint: Reactive::Static(crate::scene::fill(bg)),
        bounds: BoundsPolicy::Auto,
    }];
    if let Some(color) = border {
        let mut stroke = crate::scene::fill(color);
        stroke.set_stroke(true).set_stroke_width(1.);
        content.push(DrawOp::Shape {
            geometry: None,
            paint: Reactive::Static(stroke),
            bounds: BoundsPolicy::Auto,
        });
    }
    ui.scene.add(
        ui.engine,
        ui.parent,
        Rect::from_xywh(x, y, track_w, h),
        VisualSpec {
            hit: HitMode::IgnoreSubtree,
            shape,
            content,
            ..Default::default()
        },
    );
}

fn rail(ui: &mut Ui<'_>, filter: &Filter, query: &str, bounds: Rect) {
    let w = bounds.width();
    let h = bounds.height();
    if w <= 0. {
        return;
    }
    let mut entries = Vec::with_capacity(filter.options.len());
    let (mut total, mut active_left, mut active_width) = (0., 0., 0.);
    let min_w = if touch(ui) { 44. } else { 0. };
    for option in filter.options.iter().filter(|o| o.visible != Some(false)) {
        let pill = Pill::new(ui, &option.label, option.active, 12.8, 1.5);
        let width = (pill.caption.width + 24.).max(min_w);
        if pill.selected {
            active_left = total;
            active_width = width;
        }
        entries.push((option, pill, total, width));
        total += width + 4.;
    }
    total = (total - 4.).max(0.);
    let p = ui.p;
    let bg = if p.dark { p.surface_elevated } else { p.soft };
    let border = p.dark.then_some(p.line);
    let draw = |ui: &mut Ui<'_>, x: f32, y: f32| {
        if active_width > 0. {
            let slot = ui.scene.tab_line.select(
                ui.engine,
                filter.rail.0,
                total,
                [active_left, active_width],
                ui.scene.reduced,
            );
            rail_capsule(
                ui,
                x,
                y,
                total,
                h,
                [active_left, active_width],
                bg,
                border,
                slot,
            );
        }
        for (option, pill, offset, width) in entries {
            let left = x + offset;
            let rect = Rect::from_xywh(left, y, width, h);
            pill.draw_label(ui, rect);
            let item = crate::tabs::TabItem::new(rect, pill.selected);
            let action = bind_query(&option.params, query);
            item.hit(ui, || action);
        }
        total
    };
    if total <= w {
        draw(ui, bounds.left, bounds.top);
        return;
    }
    let desired = scroll_target(active_left, active_width, total, w);
    let offset = ui.rail_offset(filter.rail.0, desired, total, w);
    ui.hscroll(filter.rail.0, bounds.left, bounds.top, w, h, |ui| {
        draw(ui, 0., 0.)
    });
    let left = offset > 1.;
    let right = offset + w < total - 1.;
    let fade_w = w.min(if left && right { 20. } else { 24. });
    if left {
        crate::components::fade_edge(ui, bounds.left, bounds.top, fade_w, h, p.surface, true);
    }
    if right {
        crate::components::fade_edge(
            ui,
            bounds.right - fade_w,
            bounds.top,
            fade_w,
            h,
            p.surface,
            false,
        );
    }
}

fn filter_panel(
    ui: &mut Ui<'_>,
    query: &str,
    view: &Controls,
    reset: bool,
    x: f32,
    y: f32,
    w: f32,
) -> f32 {
    let rows = &view.rows;
    let user = view.active == "user";
    let mobile = ui.w <= 600.;
    let px = layout_px(if mobile { 11.2 } else { 13.6 }) + 1.;
    let py = layout_px(if mobile { 9.6 } else { 10.4 }) + 1.;
    let row_h = if touch(ui) { 44. } else { 32. };
    let gap = layout_px(7.2);
    let label_gap = layout_px(10.4);
    let wrap = reset && ui.w <= if user { 420. } else { 480. };
    let reset_h = if touch(ui) { 44. } else { 32. };
    let reset_pad = layout_px(9.6);
    let reset_icon = layout_px(13.12);
    let reset_text =
        reset.then(|| Caption::inline(ui, &view.reset_label, (12.16, 1.25, 500), ui.p.muted));
    let reset_w = reset_text
        .as_ref()
        .map_or(0., |text| 2. * reset_pad + reset_icon + gap + text.width);
    let h = 2. * py + rows.len() as f32 * (row_h + gap) - gap
        + if wrap { label_gap + reset_h } else { 0. };
    panel(ui, x, y, w, h, 12.);
    let rail_x = x + px + 36. + label_gap;
    for (i, filter) in rows.iter().enumerate() {
        let top = y + py + (row_h + gap) * i as f32;
        let last = i + 1 == rows.len() && reset;
        let end = x + w
            - px
            - if last && !wrap {
                reset_w + label_gap
            } else {
                0.
            };
        let p = ui.p;
        Caption::inline(ui, &filter.label, (12.16, 1.5, 500), p.muted).align(
            ui,
            Rect::from_xywh(x + px, top, 36., row_h),
            false,
        );
        rail(
            ui,
            filter,
            query,
            Rect::from_xywh(rail_x, top, end - rail_x, row_h),
        );
        if last && let Some(text) = &reset_text {
            let (lx, ty) = if wrap {
                (rail_x, top + row_h + label_gap)
            } else {
                (end + label_gap, top + (row_h - reset_h) / 2.)
            };
            if ui.hovered(lx, ty, reset_w, reset_h) {
                ui.rect(lx, ty, reset_w, reset_h, reset_h / 2., p.soft);
            }
            ui.icon(
                "retry",
                lx + reset_pad,
                ty + (reset_h - reset_icon) / 2.,
                reset_icon,
                p.muted,
            );
            text.align(
                ui,
                Rect::from_xywh(lx + reset_pad + reset_icon + gap, ty, text.width, reset_h),
                false,
            );
            ui.hit(lx, ty, reset_w, reset_h, view.reset(query));
        }
    }
    h
}

// Direct arrow glyph specific to quick-jump preview. Other icons live in icons.rs.
fn direct_mark(ui: &mut Ui<'_>, x: f32, y: f32, size: f32, color: Color) {
    ui.paint(x, y, size, size, |canvas| {
        canvas.save();
        canvas.scale((size / 24., size / 24.));
        let mut paint = Paint::default();
        paint
            .set_anti_alias(true)
            .set_color(color)
            .set_style(PaintStyle::Stroke)
            .set_stroke_width(1.5)
            .set_stroke_cap(PaintCap::Round)
            .set_stroke_join(PaintJoin::Round);
        canvas.draw_path(
            &Path::from_svg("M7 7h10v10 M7 17 17 7").expect("static search icon"),
            &paint,
        );
        canvas.restore();
    });
}

fn quick_jump(
    ui: &mut Ui<'_>,
    jump: &Jump,
    resolved: Option<&Page>,
    x: f32,
    y: f32,
    w: f32,
) -> f32 {
    let p = ui.p;
    let busy = jump.kind == JumpKind::Short && resolved.is_some() && ui.loading;
    let mut error = None;
    let mut action = &jump.action;
    if let Some(page) = resolved {
        for block in &page.blocks {
            if let Block::Row {
                meta,
                action: target,
                ..
            } = block
            {
                if matches!(target, Action::Refresh) {
                    error = Some(meta.as_str());
                    action = target;
                } else if jump.kind == JumpKind::Short {
                    action = target;
                }
            }
        }
    }
    let label = if busy {
        "正在解析 B 站短链…"
    } else {
        &jump.label
    };
    let hint = if busy {
        "解析中"
    } else if jump.direct {
        "Enter 直达"
    } else {
        "点击直达"
    };
    let hint_w = ui.measure(hint, 11.52, false) + 17.6;
    let hint_x = x + w - 15.4 - hint_w;
    panel(ui, x, y, w, 44., 12.);
    match jump.kind {
        JumpKind::Video => direct_mark(ui, x + 15.4, y + 14.4, 15.2, p.accent),
        JumpKind::Live => ui.icon("live", x + 15.4, y + 14.4, 15.2, p.secondary),
        JumpKind::Short if busy => spinner(ui, x + 15.4, y + 15., 14., p.muted),
        JumpKind::Short => ui.icon("link", x + 15.4, y + 14.4, 15.2, p.secondary),
    }
    line(
        ui,
        label,
        Rect::from_xywh(x + 40.2, y, hint_x - x - 49.8, 44.),
        (13.44, 1.5, 550),
        p.ink,
    );
    ui.rect(hint_x, y + 10.96, hint_w, 22.08, 11.04, p.soft);
    ui.center(hint, hint_x, y, hint_w, 44., 11.52, false, p.muted);
    if !busy {
        ui.hit(x, y, w, 44., action.clone());
    }
    let Some(message) = error else { return 44. };
    let top = y + 44. + 7.2;
    let button_w = ui.measure("重试", 12., false) + 22.8;
    let message_w = (w - button_w - 39.6).max(1.);
    let lines = (ui.measure(message, 13., false) / message_w).ceil().max(1.);
    let height = 19.6 + (lines * 18.85).max(32.);
    let button = Rect::from_xywh(
        x + w - 14.6 - button_w,
        top + (height - 32.) / 2.,
        button_w,
        32.,
    );
    ui.rect(
        x,
        top,
        w,
        height,
        10.,
        p.danger.with_a(if p.dark { 33 } else { 23 }),
    );
    ui.border(x, top, w, height, 10., p.danger.with_a(61));
    ui.text(
        message,
        x + 14.6,
        top + (height - lines * 18.85) / 2.,
        message_w,
        13.,
        false,
        p.danger,
        lines as usize,
    );
    ui.border(
        button.left,
        button.top,
        button_w,
        32.,
        16.,
        p.danger.with_a(71),
    );
    ui.center(
        "重试",
        button.left,
        button.top,
        button_w,
        32.,
        12.,
        false,
        p.danger,
    );
    ui.hit(button.left, button.top, button_w, 32., Action::Refresh);
    top + height - y
}

fn suggestions(ui: &mut Ui<'_>, view: &Controls, x: f32, y: f32, w: f32, max_h: f32) -> f32 {
    let route = ui.route;
    let values = items(&route.params["_suggestions"]);
    if values.is_empty() {
        return 0.;
    }
    let active = route.params["_activeSuggestion"]
        .as_u64()
        .map(|i| i as usize);

    let pitch = 40. + layout_px(2.4);
    let count = (((max_h - 14. + layout_px(2.4)) / pitch).floor() as usize)
        .max(1)
        .min(values.len());
    let first = active
        .unwrap_or(0)
        .saturating_add(1)
        .saturating_sub(count)
        .min(values.len() - count);
    let height = (14. + pitch * values.len() as f32 - layout_px(2.4)).min(max_h);
    let p = ui.p;
    crate::components::panel_shadow(ui, x, y, w, height, 20., true);
    ui.rect(x, y, w, height, 20., p.surface);
    ui.hit(
        x,
        y,
        w,
        height,
        Action::Run("ui.dismissSuggestions", Value::Null),
    );
    for (index, entry) in values.iter().enumerate().skip(first).take(count) {
        let item = s(entry);
        let top = y + 7. + pitch * (index - first) as f32;
        if Some(index) == active {
            ui.rect(x + 7., top, w - 14., 40., 10., p.hover);
        }
        ui.icon("search", x + 19., top + 12.8, 14.4, p.muted);
        line(
            ui,
            item,
            Rect::from_xywh(x + 43.8, top, w - 62.8, 40.),
            (13.76, 1.5, 400),
            p.ink,
        );
        ui.hit(x + 7., top, w - 14., 40., view.keyword(route, item));
    }
    y + height
}

fn hot_heading(ui: &mut Ui<'_>, x: f32, y: f32, w: f32, label: &str) -> f32 {
    let h = line_height(13.12, 1.5);
    ui.icon("ranking", x + 2.4, y + (h - 14.4) / 2., 14.4, ui.p.muted);
    line(
        ui,
        label,
        Rect::from_xywh(x + 23.2, y, w - 23.2, h),
        (13.12, 1.5, 600),
        ui.p.muted,
    );
    h + 12.
}

/// Non-interactive symmetric exit pass for the idle search close plate (`×`)
/// and discovery/history card while returning to a primary tab. Driven by the
/// shared `search_chrome_*` and `search_body_*` slots without creating hit nodes.
pub(crate) fn render_leaving_idle(ui: &mut Ui<'_>, page: &Page, rect: Rect, parts: &[Widget]) {
    let field_h = rect.height();
    let trailing = Rect::from_xywh(rect.right + 12., rect.top, field_h, field_h);
    let field_w = rect.width() + 12. + field_h;
    crate::controls::layer(ui, Some(ui.scene.search_chrome_shift), None, false, |ui| {
        crate::components::glass_icon_button(
            ui,
            trailing,
            "close",
            !ui.p.dark,
            Some(ui.scene.search_chrome_alpha),
            Action::None,
        );
    });
    crate::controls::layer(
        ui,
        Some(ui.scene.search_body_shift),
        Some(ui.scene.search_body_alpha),
        false,
        |ui| {
            let mut y = rect.bottom;
            for part in parts {
                y += discovery_item(ui, page, rect.left, y, field_w, None, part);
            }
        },
    );
}

fn discovery_item(
    ui: &mut Ui<'_>,
    page: &Page,
    x: f32,
    y: f32,
    w: f32,
    view: Option<&Controls>,
    part: &Widget,
) -> f32 {
    let interactive = view.is_some();
    let p = ui.p;
    let mobile = ui.w <= 600.;
    let mut bottom = y;
    let history = items(&page.extra["history"]);
    if let Widget::SearchHistory {
        heading,
        clear,
        spacing,
        limit,
        clear_action: Clear::History,
        remove_action: Remove::History,
    } = part
    {
        bottom += *spacing;
        let count = history.len().min(*limit);
        let h = 46. + count as f32 * 48.;
        crate::components::panel_shadow(ui, x, bottom, w, h, 20., true);
        ui.rect(x, bottom, w, h, 20., p.surface);
        ui.text(
            heading,
            x + 18.,
            bottom + 12.,
            w - 100.,
            14.,
            true,
            p.ink,
            1,
        );
        ui.center(clear, x + w - 62., bottom, 56., 44., 13., false, p.muted);
        if interactive && !ui.pending {
            ui.hit(
                x + w - 64.,
                bottom,
                60.,
                44.,
                Action::Run("search.history.clear", json!({})),
            );
        }
        if let Some(view) = view {
            ui.scroll("search-history", x, bottom + 40., w, h - 46., |ui| {
                for (index, value) in history.iter().enumerate() {
                    let term = s(value);
                    let y = index as f32 * 48.;
                    ui.icon("history", 18., y + 16., 16., p.muted);
                    ui.text(term, 48., y + 11., w - 100., 15., false, p.ink, 1);
                    ui.hit(4., y, w - 52., 48., view.keyword(ui.route, term));
                    ui.icon("close", w - 32., y + 17., 14., p.muted);
                    if !ui.pending {
                        ui.hit(
                            w - 48.,
                            y,
                            48.,
                            48.,
                            Action::Run("search.history.remove", json!({"keyword":term})),
                        );
                    }
                }
                history.len() as f32 * 48.
            });
        } else {
            for (index, value) in history.iter().take(count).enumerate() {
                let term = s(value);
                let ry = bottom + 40. + index as f32 * 48.;
                ui.icon("history", x + 18., ry + 16., 16., p.muted);
                ui.text(term, x + 48., ry + 11., w - 100., 15., false, p.ink, 1);
                ui.icon("close", x + w - 32., ry + 17., 14., p.muted);
            }
        }
        bottom += h;
    }
    let hot = items(&page.extra["hot"]);
    if let Widget::Trending {
        heading,
        spacing,
        columns,
    } = part
    {
        bottom += *spacing;
        bottom += hot_heading(ui, x, bottom, w, heading);
        let columns = (*columns).max(1);
        let rows = hot.len().div_ceil(columns);
        let pad = if mobile { layout_px(5.6) + 1. } else { 9. };
        let gap = layout_px(2.4);
        let col_w = (w - 2. * pad - (columns - 1) as f32 * 8.) / columns as f32;
        let panel_h = 2. * pad + rows as f32 * (42. + gap) - gap;
        panel(ui, x, bottom, w, panel_h, 16.);
        for (index, item) in hot.iter().enumerate() {
            let left = x + pad + (index % columns) as f32 * (col_w + 8.);
            let top = bottom + pad + (index / columns) as f32 * (42. + gap);
            let position = number(&item["position"]);
            let rank = if position == 0 {
                index + 1
            } else {
                position as usize
            };
            let term = s(&item["keyword"]);
            let name = s(&item["showName"]);
            ui.center(
                &rank.to_string(),
                left + 10.4,
                top,
                20.,
                42.,
                12.48,
                index < 3,
                if index < 3 { p.accent } else { p.muted },
            );
            line(
                ui,
                if name.is_empty() { term } else { name },
                Rect::from_xywh(left + 40.8, top, col_w - 51.2, 42.),
                (13.44, 1.5, 400),
                p.ink,
            );
            if let Some(view) = view {
                ui.hit(left, top, col_w, 42., view.keyword(ui.route, term));
            }
        }
        bottom += panel_h;
    }
    bottom - y
}

fn spinner(ui: &mut Ui<'_>, x: f32, y: f32, size: f32, color: Color) {
    static START: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();
    let reduced = ui.settings["reducedMotion"] == true;
    let draw = move |canvas: &skia_safe::Canvas| {
        let rotation = if reduced {
            0.
        } else {
            let time = crate::motion::elapsed(START.get_or_init(crate::motion::now)).as_secs_f64();
            (time % 0.96 / 0.96 * 360.) as f32
        };
        let mut paint = Paint::default();
        paint
            .set_anti_alias(true)
            .set_style(PaintStyle::Stroke)
            .set_color(color)
            .set_stroke_width(1.5);
        canvas.draw_arc(
            Rect::from_xywh(0.75, 0.75, size - 1.5, size - 1.5),
            45. + rotation,
            270.,
            false,
            &paint,
        );
    };
    if reduced {
        ui.paint(x, y, size, size, draw);
    } else {
        crate::controls::indicator(ui, [x, y, size, size], draw);
    }
}

fn empty(
    ui: &mut Ui<'_>,
    view: &Controls,
    query: &str,
    reset: bool,
    x: f32,
    y: f32,
    w: f32,
) -> f32 {
    let title = &view.empty;
    let button_h = if touch(ui) { 44. } else { 36. };
    let message = Caption::new(ui, title, w - 32., (13.76, 1.5, 400), 1, ui.p.muted);
    let h = message.height + if reset { layout_px(GAP) + button_h } else { 0. };
    let top = y + layout_px((224. - h) / 2.);
    message.align(ui, Rect::from_xywh(x, top, w, message.height), true);
    if reset {
        let label = Caption::inline(ui, &view.reset_empty_label, (14., 1.25, 500), ui.p.ink);
        let width = label.width + 34.;
        let left = x + layout_px((w - width) / 2.);
        let top = top + message.height + layout_px(GAP);
        let p = ui.p;
        let hover = ui.hovered(left, top, width, button_h);
        ui.rect(
            left,
            top,
            width,
            button_h,
            button_h / 2.,
            if hover { p.hover } else { p.soft },
        );
        ui.border(
            left,
            top,
            width,
            button_h,
            button_h / 2.,
            if hover { p.strong } else { p.line },
        );
        label.align(ui, Rect::from_xywh(left, top, width, button_h), true);
        ui.hit(left, top, width, button_h, view.reset(query));
    }
    224.
}

fn failures(ui: &mut Ui<'_>, page: &Page, x: f32, y: f32, w: f32) -> f32 {
    let mut height = 0.;
    for block in &page.blocks {
        if matches!(
            block,
            Block::Row {
                action: Action::Refresh,
                ..
            }
        ) {
            height += ui.block(block, x, y + height, w);
        }
    }
    height
}

fn results(
    ui: &mut Ui<'_>,
    page: &Page,
    query: &str,
    view: &Controls,
    x: f32,
    y: f32,
    w: f32,
) -> f32 {
    let active = view.active.as_str();
    let gap = layout_px(GAP);
    let reset = view.reset.is_some();
    let mut top = y;
    top += failures(ui, page, x, top, w);
    let p = ui.p;
    // A retained response must match its template during a tab transition.
    let entries = if page.extra["tab"] == active {
        items(&page.extra["items"])
    } else {
        &[]
    };
    let clips = matches!(&view.card, ResultCard::Clips);
    let has_loaded = if clips {
        page.blocks
            .iter()
            .any(|block| matches!(block, Block::Grid(cards) if !cards.is_empty()))
    } else {
        !entries.is_empty()
    };
    // Render the status row consistently during loading and when results are
    // present so the result grid never jumps upward by 37.6 dp on load.
    if ui.loading || has_loaded {
        let label = view.status(number(&page.extra["total"]), ui.loading);
        if !label.is_empty() {
            let inset = layout_px(3.2);
            line(
                ui,
                &label,
                Rect::from_xywh(x + inset, top, w - 2. * inset, line_height(12.48, 1.5)),
                (12.48, 1.5, 400),
                p.muted,
            );
        }
        top += 24. + gap;
    }
    let has_results = if clips {
        let row_gap = if ui.w <= crate::chrome::NARROW {
            20.
        } else {
            24.
        };
        let mut grids = page
            .blocks
            .iter()
            .filter(|block| matches!(block, Block::Grid(cards) if !cards.is_empty()))
            .peekable();
        let first = grids.next();
        if let Some(block) = first {
            // If an append produced a second Grid, occupy the unused columns
            // in the last row of the first page before starting a new row.
            let combined;
            let block = if grids.peek().is_some() {
                let mut cards = Vec::new();
                for grid in std::iter::once(block).chain(grids) {
                    if let Block::Grid(batch) = grid {
                        cards.extend_from_slice(batch);
                    }
                }
                combined = Block::Grid(cards);
                &combined
            } else {
                block
            };
            top += (ui.block(block, x, top, w) - row_gap).max(0.);
        }
        if ui.loading {
            if first.is_some() {
                top += row_gap;
            }
            top += crate::tiles::skeleton(ui, x, top, w) - row_gap;
        }
        first.is_some()
    } else {
        top += card_grid(ui, entries, view, x, top, w);
        !entries.is_empty()
    };
    // A fully blocked response can still have another page. Leave the sentinel
    // visible so it loads before we conclude that the search has no matches.
    if !has_results && !ui.loading && page.next.is_none() {
        top += empty(ui, view, query, reset, x, top, w);
    } else if page.next.is_some() {
        if ui.loading && has_results {
            top += gap;
            spinner(ui, x + (w - 14.) / 2., top + 9., 14., p.muted.with_a(191));
            top += 32.;
        }
        top += gap + 1.;
    } else if has_results && !ui.loading {
        top += gap + 24.;
        if ui.visible_band(top, 18.) {
            Caption::inline(ui, "已浏览全部内容", (12., 1.5, 400), p.muted).align(
                ui,
                Rect::from_xywh(x, top, w, 18.),
                true,
            );
        }
        top += 18. + 8.;
    }
    top - y
}

#[derive(Deserialize, Debug)]
#[serde(rename_all = "camelCase")]
enum FollowIntent {
    Follow,
    Unfollow,
}
#[derive(Deserialize, Debug)]
struct Toggle {
    label: String,
    intent: FollowIntent,
}
#[derive(Deserialize, Debug)]
#[serde(tag = "kind", rename_all = "camelCase")]
enum ResultCard {
    Clips,
    Creator {
        dest: Destination,
        follow: Toggle,
        unfollow: Toggle,
    },
    Room {
        dest: Destination,
    },
    Season {
        dest: Destination,
    },
}
struct Item<'a> {
    dto: &'a Value,
    action: Action,
    follow: Option<&'a Toggle>,
}
impl ResultCard {
    fn bind<'a>(&'a self, dto: &'a Value) -> Item<'a> {
        let mut follow = None;
        let action = match self {
            Self::Creator {
                dest,
                follow: off,
                unfollow: on,
            } if number(&dto["mid"]) != 0 => {
                follow = Some(if dto["isFollowing"] == true || dto["following"] == true {
                    on
                } else {
                    off
                });
                Action::Go(Route::new(dest.0, json!({"mid":number(&dto["mid"])})))
            }
            Self::Room { dest } if number(&dto["roomId"]) != 0 => {
                Action::Go(Route::new(dest.0, json!({"roomId":dto["roomId"]})))
            }
            Self::Season { dest } if number(&dto["seasonId"]) != 0 => Action::Go(Route::new(
                dest.0,
                json!({"videoId":format!("ss{}",number(&dto["seasonId"]))}),
            )),
            _ => Action::None,
        };
        Item {
            dto,
            action,
            follow,
        }
    }
}

#[derive(Clone, Copy)]
struct Grid {
    columns: usize,
    width: f32,
    col_gap: f32,
    row_gap: f32,
}

impl Grid {
    fn new(kind: &str, viewport: f32, w: f32) -> Self {
        let fill = |min: f32, gap: f32| (((w + gap) / (min + gap)).floor() as usize).max(1);
        let (columns, col_gap, row_gap) = match kind {
            "user" if viewport <= 719. => (1, 12., 12.),
            "user" => (2, 12., 12.),
            "live" if viewport <= 600. => (1, 16., 16.),
            "live" => (fill(248., 18.), 18., 24.),
            _ if viewport <= 680. => (1, 12., 12.),
            _ if viewport <= 1023. => (fill(336., layout_px(GAP)), layout_px(GAP), layout_px(GAP)),
            _ => (2, layout_px(15.2), layout_px(15.2)),
        };
        let width = (w - (columns - 1) as f32 * col_gap) / columns as f32;
        Self {
            columns,
            width,
            col_gap,
            row_gap,
        }
    }
}

fn card_grid(ui: &mut Ui<'_>, entries: &[Value], view: &Controls, x: f32, y: f32, w: f32) -> f32 {
    let kind = view.active.as_str();
    let grid = Grid::new(kind, ui.w, w);
    let placeholders = if !ui.loading {
        0
    } else {
        match kind {
            "live" => 8,
            "user" => 6,
            _ => 4,
        }
    };
    let count = entries.len() + placeholders;
    let mut bottom = y;
    for first in (0..count).step_by(grid.columns) {
        let top = if first == 0 { y } else { bottom + grid.row_gap };
        let end = count.min(first + grid.columns);
        let mut pgc_row = Vec::new();
        if matches!(kind, "bangumi" | "ft") {
            for i in first..end.min(entries.len()) {
                pgc_row.push(Pgc::new(ui, &entries[i], grid.width));
            }
        }
        let pgc_h = pgc_row.iter().map(|card| card.height).fold(0.0, f32::max);
        for i in first..end {
            let left = x + (i - first) as f32 * (grid.width + grid.col_gap);
            let h = match entries.get(i).map(|dto| view.card.bind(dto)).as_ref() {
                None => placeholder(ui, kind, left, top, grid.width),
                Some(item) if kind == "user" => user_card(ui, item, left, top, grid.width),
                Some(item) if kind == "live" => live_card(ui, item, left, top, grid.width),
                Some(item) => {
                    pgc_row[i - first].draw(
                        ui,
                        item,
                        Rect::from_xywh(left, top, grid.width, pgc_h),
                    );
                    pgc_h
                }
            };
            bottom = bottom.max(top + h);
        }
    }
    bottom - y
}

fn placeholder(ui: &mut Ui<'_>, kind: &str, x: f32, y: f32, w: f32) -> f32 {
    let p = ui.p;
    match kind {
        "user" => {
            let small = ui.w <= 420.;
            let (avatar, gap, px, py, btn_w) = if small {
                (
                    layout_px(42.4),
                    layout_px(11.2),
                    layout_px(14.6),
                    layout_px(14.6),
                    layout_px(69.6),
                )
            } else {
                (48., layout_px(14.4), layout_px(17.8), layout_px(16.2), 76.)
            };
            let name_h = line_height(14.72, 1.5);
            let bio_h = line_height(12.48, 1.45);
            let stats_h = line_height(11.84, 1.5);
            let bio_y = y + py + name_h + layout_px(3.2);
            let stats_y = bio_y + bio_h + layout_px(3.2);
            let h = stats_y + stats_h + py - y;
            if !ui.visible_band(y, h) {
                return h;
            }
            panel(ui, x, y, w, h, 12.);
            let avatar_y = y + layout_px((h - avatar) / 2.);
            ui.rect(x + px, avatar_y, avatar, avatar, avatar * 0.5, p.soft);
            let btn_h = if ui.w <= 600. { 40. } else { 36. };
            let btn_x = x + w - px - btn_w;
            let btn_y = y + layout_px((h - btn_h) / 2.);
            ui.rect(btn_x, btn_y, btn_w, btn_h, btn_h * 0.5, p.soft);
            let left = x + px + avatar + gap;
            let width = (btn_x - gap - left).max(0.);
            ui.rect(left, y + py + 4., width * 0.55, 13.5, 6., p.soft);
            ui.rect(left, bio_y + 3., width * 0.9, 12., 6., p.soft);
            ui.rect(left, stats_y + 3., width * 0.48, 11., 5.5, p.soft);
            h
        }
        "live" => {
            let mobile = ui.w <= 600.;
            let (cover_w, gap, radius) = if ui.w <= 360. {
                (104., 10., 10.)
            } else if mobile {
                (120., 12., 10.)
            } else {
                (w, 10., 12.)
            };
            let cover_h = layout_px(cover_w * 9. / 16.);
            let title_h = line_height(14., 1.45) * 2.;
            let anchor_h = line_height(13., 1.5);
            let status_h = line_height(12., 1.4);
            let text_h = title_h + 4. + anchor_h + 4. + status_h;
            let h = if mobile {
                cover_h.max(text_h)
            } else {
                cover_h + gap + text_h
            };
            if !ui.visible_band(y, h) {
                return h;
            }
            ui.rect(x, y, cover_w, cover_h, radius, p.soft);
            let left = if mobile { x + cover_w + gap } else { x };
            let width = (x + w - left).max(0.);
            let top = if mobile { y } else { y + cover_h + gap };
            ui.rect(left, top + 3., width, 13., 6., p.soft);
            ui.rect(
                left,
                top + line_height(14., 1.45) + 3.,
                width * 0.72,
                13.,
                6.,
                p.soft,
            );
            let anchor_y = top + title_h + 4.;
            ui.rect(
                left,
                anchor_y + layout_px((anchor_h - 18.) / 2.),
                18.,
                18.,
                9.,
                p.soft,
            );
            ui.rect(
                left + 24.,
                anchor_y + 3.5,
                (width - 24.).max(0.) * 0.55,
                12.,
                6.,
                p.soft,
            );
            let status_y = anchor_y + anchor_h + 4.;
            ui.rect(left, status_y + 2.5, width * 0.45, 11.5, 5.5, p.soft);
            h
        }
        _ => {
            let (pad, poster, gap) = poster_dims(ui.w);
            let h = pad * 2. + poster * 4. / 3.;
            if !ui.visible_band(y, h) {
                return h;
            }
            panel(ui, x, y, w, h, 12.);
            ui.rect(x + pad, y + pad, poster, poster * 4. / 3., 10., p.soft);
            let left = x + pad + poster + gap;
            let top = y + pad + 2.4;
            let width = (w - 2. * pad - poster - gap).max(0.);
            for i in 0..3 {
                let length = if i == 2 { width * 0.65 } else { width };
                ui.rect(left, top + i as f32 * 23.2, length, 12.8, 6., p.soft);
            }
            h
        }
    }
}

fn count(value: &Value) -> String {
    let n = number(value);
    let (unit, base) = match n {
        100_000_000.. => ("亿", 100_000_000.),
        10_000.. => ("万", 10_000.),
        _ => return n.to_string(),
    };
    let v = n as f64 / base;
    let tenths = (v * 10.).floor();
    let digits = tenths as u64 + u64::from(v.mul_add(10., -tenths) >= 0.5);
    format!("{}.{}{unit}", digits / 10, digits % 10)
}

fn user_card(ui: &mut Ui<'_>, item: &Item<'_>, x: f32, y: f32, w: f32) -> f32 {
    let p = ui.p;
    let dto = item.dto;
    let small = ui.w <= 420.;
    let (avatar, gap, px, py) = if small {
        (
            layout_px(42.4),
            layout_px(11.2),
            layout_px(14.6),
            layout_px(14.6),
        )
    } else {
        (48., layout_px(14.4), layout_px(17.8), layout_px(16.2))
    };
    let name_h = line_height(14.72, 1.5);
    let bio_h = line_height(12.48, 1.45);
    let stats_h = line_height(11.84, 1.5);
    let bio_y = y + py + name_h + layout_px(3.2);
    let stats_y = bio_y + bio_h + layout_px(3.2);
    let h = stats_y + stats_h + py - y;
    if !ui.visible_band(y, h) {
        return h;
    }
    let (font, button_pad, button_min): (f32, f32, f32) = if small {
        (12.16, 10.4, 69.6)
    } else {
        (12.48, 13.6, 76.)
    };
    let mid = number(&dto["mid"]);
    let pending = ui.pending && number(&ui.route.params["_followPendingMid"]) == mid;
    let Some(toggle) = item.follow else { return h };
    let following = matches!(toggle.intent, FollowIntent::Unfollow);
    let color = if following { p.ink } else { p.on_cta };
    let label = Caption::inline(
        ui,
        &toggle.label,
        (font, 1.25, if following { 500 } else { 550 }),
        color,
    );
    let icon = if pending { 16. } else { layout_px(14.08) };
    let button_h = if ui.w <= 600. { 40. } else { 36. };
    let button_gap = layout_px(7.2);
    let button_w = layout_px(button_min)
        .max(label.width + 2. * layout_px(button_pad) + icon + button_gap + 2.);
    let button_x = x + w - px - button_w;
    result_panel(ui, Rect::from_xywh(x, y, w, h));
    ui.hit(x, y, w, h, item.action.clone());
    let avatar_y = y + layout_px((h - avatar) / 2.);
    let name = s(&dto["name"]);
    let url = s(&dto["avatarResourceId"]);
    crate::components::avatar(
        ui,
        x + px,
        avatar_y,
        avatar,
        if ui.image_failed(url) { "" } else { url },
        crate::components::Avatar::Creator(name, 15.2),
    );
    let left = x + px + avatar + gap;
    let width = (button_x - gap - left).max(0.);
    let live =
        (dto["isLive"] == true).then(|| Caption::inline(ui, "直播中", (11.2, 1.5, 500), p.ink));
    let live_pad = layout_px(7.2);
    let live_gap = layout_px(4.8);
    let live_w = live
        .as_ref()
        .map_or(0., |text| 2. * live_pad + 6. + live_gap + text.width);
    let name_w = (width
        - if live.is_some() {
            live_w + live_pad
        } else {
            0.
        })
    .max(0.);
    let name_used = line(
        ui,
        name,
        Rect::from_xywh(left, y + py, name_w, name_h),
        (14.72, 1.5, 600),
        p.ink,
    );
    if let Some(live) = live {
        let live_h = live.height + 2. * layout_px(1.6);
        let lx = left + name_used + live_pad;
        let ty = y + py + layout_px((name_h - live_h) / 2.);
        ui.rect(lx, ty, live_w, live_h, live_h / 2., p.soft);
        ui.rect(
            lx + live_pad,
            ty + layout_px((live_h - 6.) / 2.),
            6.,
            6.,
            3.,
            live_color(ui),
        );
        live.draw(ui, lx + live_pad + 6. + live_gap, ty + layout_px(1.6));
    }
    let bio = [s(&dto["officialDesc"]), s(&dto["sign"]), "暂无简介"]
        .into_iter()
        .find(|t| !t.is_empty())
        .unwrap();
    line(
        ui,
        bio,
        Rect::from_xywh(left, bio_y, width, bio_h),
        (12.48, 1.45, 400),
        p.muted,
    );
    let stats = format!(
        "{}粉丝 · {} 视频",
        count(&dto["fans"]),
        count(&dto["videos"])
    );
    line(
        ui,
        &stats,
        Rect::from_xywh(left, stats_y, width, stats_h),
        (11.84, 1.5, 400),
        p.muted,
    );
    let button_y = y + layout_px((h - button_h) / 2.);
    let hover = !ui.pending && ui.hovered(button_x, button_y, button_w, button_h);
    let background = match (following, hover) {
        (true, true) => p.hover,
        (true, false) => p.soft,
        (false, false) => p.cta,
        (false, true) if p.dark => Color::from_rgb(220, 223, 228),
        (false, true) => Color::from_rgb(42, 45, 53),
    };
    ui.rect(
        button_x,
        button_y,
        button_w,
        button_h,
        button_h / 2.,
        background,
    );
    if following {
        ui.border(
            button_x,
            button_y,
            button_w,
            button_h,
            button_h / 2.,
            if hover { p.strong } else { p.line },
        );
    }
    let icon_x = button_x + layout_px((button_w - label.width - icon - button_gap) / 2.);
    let icon_y = button_y + layout_px((button_h - icon) / 2.);
    if pending {
        spinner(ui, icon_x, icon_y, icon, color);
    } else {
        ui.icon(
            if following { "user-check" } else { "user-plus" },
            icon_x,
            icon_y,
            icon,
            color,
        );
    }
    label.align(
        ui,
        Rect::from_xywh(icon_x + icon + button_gap, button_y, label.width, button_h),
        false,
    );
    // SearchUserCard toggles immediately and stops propagation to the space link.
    let action = if ui.pending {
        Action::None
    } else {
        let intent = match toggle.intent {
            FollowIntent::Follow => "follow",
            FollowIntent::Unfollow => "unfollow",
        };
        Action::Run(
            "video.interact",
            json!({"targetMid":dto["mid"],"action":intent}),
        )
    };
    ui.hit(button_x, button_y, button_w, button_h, action);
    h
}

// Shape a label once for both layout and paint. Whole-pixel rounding per
// label adds up across the five tabs and the fourteen category pills.
struct Caption {
    paragraph: skia_safe::textlayout::Paragraph,
    width: f32,
    height: f32,
    line_h: f32,
}

impl Caption {
    fn inline(ui: &Ui<'_>, text: &str, font: (f32, f32, i32), color: Color) -> Self {
        Self::new(ui, text, 1e6, font, 1, color)
    }

    fn new(
        ui: &Ui<'_>,
        text: &str,
        width: f32,
        font: (f32, f32, i32),
        lines: usize,
        color: Color,
    ) -> Self {
        use skia_safe::{
            FontStyle,
            font_style::{Slant, Width},
            textlayout::{ParagraphBuilder, ParagraphStyle, TextStyle},
        };
        let (size, leading, weight) = font;
        let mut style = TextStyle::new();
        style
            .set_font_families(crate::ui::FONT_FAMILIES)
            .set_locale("zh-CN")
            .set_font_style(FontStyle::new(weight.into(), Width::NORMAL, Slant::Upright))
            .set_font_size(size)
            .set_height(leading)
            .set_height_override(true)
            .set_half_leading(true)
            .set_color(color);
        let mut layout = ParagraphStyle::new();
        layout
            .set_text_style(&style)
            .set_max_lines(lines)
            .set_ellipsis("…")
            .set_apply_rounding_hack(false);
        let mut builder = ParagraphBuilder::new(&layout, ui.fonts.clone());
        let mut paragraph = builder.add_text(text).build();
        paragraph.layout(width.max(1.));
        let line_h = line_height(size, leading);
        let height = if text.is_empty() {
            0.
        } else {
            paragraph.line_number().min(lines) as f32 * line_h
        };
        let width = if paragraph.did_exceed_max_lines() {
            width
        } else {
            width
                .min((paragraph.longest_line() * 64.).ceil() / 64.)
                .max(0.)
        };
        Self {
            paragraph,
            width,
            height,
            line_h,
        }
    }

    fn align(&self, ui: &mut Ui<'_>, bounds: Rect, center: bool) {
        let dx = if center {
            layout_px((bounds.width() - self.width) / 2.)
        } else {
            0.
        };
        let dy = layout_px((bounds.height() - self.height) / 2.);
        self.draw(ui, bounds.left + dx, bounds.top + dy);
    }

    // As in VideoTile, split the CSS leading after rounding the ascender
    // and descender of the actual resolved font.
    fn baseline(&self) -> f32 {
        let (_, metrics) = self.paragraph.get_font_at(0).metrics();
        let ascent = (-metrics.ascent).round();
        let leading = self.line_h - ascent - metrics.descent.round();
        ascent + (leading * 0.5).floor()
    }

    fn draw(&self, ui: &mut Ui<'_>, x: f32, y: f32) {
        if self.width > 0. && self.height > 0. {
            let dy = self.baseline() - self.paragraph.alphabetic_baseline().round();
            ui.paint(x, y, self.width, self.height, |canvas| {
                self.paragraph.paint(canvas, (0., dy));
            });
        }
    }
}

fn year(unix_seconds: u64) -> String {
    use chrono::Datelike;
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
    let year = year(number(&dto["pubtime"]));
    let styles = items(&dto["styles"])
        .iter()
        .map(s)
        .filter(|v| !v.is_empty())
        .take(2)
        .collect::<Vec<_>>()
        .join("/");
    [s(&dto["seasonTypeName"]), &year, s(&dto["areas"]), &styles]
        .into_iter()
        .filter(|v| !v.is_empty())
        .collect::<Vec<_>>()
        .join(" · ")
}

fn poster_dims(viewport: f32) -> (f32, f32, f32) {
    if viewport <= 420. {
        (layout_px(12.2), 72., 12.)
    } else {
        (layout_px(14.6), 88., layout_px(15.2))
    }
}

struct Pgc {
    title: Caption,
    desc: Caption,
    desc_y: f32,
    meta: String,
    meta_y: f32,
    index: Caption,
    index_y: f32,
    score: Option<(Caption, Caption)>,
    score_w: f32,
    badge: Option<(Rect, Caption)>,
    height: f32,
}

impl Pgc {
    const SCORE_H: f32 = 22.;
    const BADGE_H: f32 = 19.375;

    fn new(ui: &Ui<'_>, dto: &Value, w: f32) -> Self {
        let compact = ui.w <= 420.;
        let (pad, poster, gap) = poster_dims(ui.w);
        let width = (w - pad * 2. - poster - gap).max(1.);
        let score = s(&dto["score"]);
        let score = (!score.is_empty()).then(|| {
            (
                Caption::inline(ui, score, (12., 1.35, 600), ui.p.ink),
                Caption::inline(ui, "分", (11., 1.35, 450), ui.p.muted),
            )
        });
        let score_w = score.as_ref().map_or(0., |(value, unit)| {
            value.width + unit.width + layout_px(1.92) + 2. * layout_px(8.2)
        });
        let title_w = if score_w > 0. {
            width - score_w - 8.
        } else {
            width
        };
        let title = Caption::new(
            ui,
            s(&dto["title"]),
            title_w,
            (if compact { 14. } else { 15. }, 1.4, 600),
            2,
            ui.p.ink,
        );
        let desc = Caption::new(
            ui,
            s(&dto["desc"]),
            width,
            (12.48, 1.5, 400),
            if compact { 1 } else { 2 },
            ui.p.muted,
        );
        let meta = pgc_meta(dto);
        let mut index = s(&dto["indexShow"]).to_owned();
        let episodes = number(&dto["epCount"]);
        if index.is_empty() && episodes > 0 {
            index = format!("共 {episodes} 集");
        }
        let index = Caption::new(ui, &index, width, (12., 1.5, 500), 1, ui.p.secondary);
        let badge = s(&dto["badge"]);
        let row_gap = layout_px(5.6);
        let status_gap = layout_px(6.4);
        let mut body = title
            .height
            .max(if score_w > 0. { Self::SCORE_H } else { 0. });
        let meta_y = body + row_gap;
        if !meta.is_empty() {
            body = meta_y + layout_px(17.4);
        }
        let status_y = body + row_gap;
        let mut index_y = status_y;
        if index.height > 0. {
            body = status_y + index.height;
        }
        let badge = (!badge.is_empty()).then(|| {
            let padding = 2. * layout_px(7.4);
            let text = Caption::new(ui, badge, width - padding, (11., 1.35, 500), 1, ui.p.muted);
            let badge_w = (text.width + padding).min(width);
            let mut bx = if index.height == 0. {
                0.
            } else {
                index.width + status_gap
            };
            let mut by = status_y;
            if bx + badge_w > width {
                bx = 0.;
                by = body + status_gap;
            } else {
                index_y += layout_px((Self::BADGE_H - index.height) / 2.);
            }
            let bounds = Rect::from_xywh(bx, by, badge_w, Self::BADGE_H);
            body = bounds.bottom;
            (bounds, text)
        });
        let desc_y = body + row_gap;
        if desc.height > 0. {
            body = desc_y + desc.height;
        }
        Self {
            title,
            desc,
            desc_y,
            meta,
            meta_y,
            index,
            index_y,
            score,
            score_w,
            badge,
            height: 2. * pad + layout_px(poster * 4. / 3.).max(body),
        }
    }

    fn draw(&self, ui: &mut Ui<'_>, item: &Item<'_>, bounds: Rect) {
        let p = ui.p;
        let dto = item.dto;
        let (pad, poster, gap) = poster_dims(ui.w);
        let x = bounds.left + pad;
        let y = bounds.top + pad;
        let poster_h = layout_px(poster * 4. / 3.);
        result_panel(ui, bounds);
        let url = s(&dto["coverResourceId"]);
        if ui.image_failed(url) {
            ui.rect(x, y, poster, poster_h, 10., p.soft);
            ui.icon(
                "film",
                x + (poster - 24.) / 2.,
                y + (poster_h - 24.) / 2.,
                24.,
                p.muted,
            );
        } else {
            let card = Card {
                cover: url.to_owned(),
                title: s(&dto["title"]).to_owned(),
                action: item.action.clone(),
                badge: String::new(),
                meta: String::new(),
            };
            ui.cover(&card, x, y, poster, poster_h, 10.);
        }
        ui.border(x, y, poster, poster_h, 10., p.line.with_a(20));
        let left = x + poster + gap;
        let width = bounds.right - pad - left;
        self.title.draw(ui, left, y);
        if let Some((score, unit)) = &self.score {
            let sx = left + width - self.score_w;
            ui.rect(sx, y, self.score_w, Self::SCORE_H, 6., p.soft);
            ui.border(sx, y, self.score_w, Self::SCORE_H, 6., p.line);
            let score_x = sx + layout_px(8.2);
            let score_y = y + layout_px(2.92);
            score.draw(ui, score_x, score_y);
            unit.draw(
                ui,
                score_x + score.width + layout_px(1.92),
                score_y + score.baseline() - unit.baseline(),
            );
        }
        line(
            ui,
            &self.meta,
            Rect::from_xywh(left, y + self.meta_y, width, layout_px(17.4)),
            (12., 1.45, 400),
            p.muted,
        );
        self.index.draw(ui, left, y + self.index_y);
        if let Some((bounds, text)) = &self.badge {
            let bx = left + bounds.left;
            let by = y + bounds.top;
            let bw = bounds.width();
            ui.rect(bx, by, bw, Self::BADGE_H, 6., p.soft);
            ui.border(bx, by, bw, Self::BADGE_H, 6., p.line);
            text.align(ui, Rect::from_xywh(bx, by, bw, Self::BADGE_H), true);
        }
        self.desc.draw(ui, left, y + self.desc_y);
        ui.hit(
            bounds.left,
            bounds.top,
            bounds.width(),
            bounds.height(),
            item.action.clone(),
        );
    }
}

fn live_card(ui: &mut Ui<'_>, item: &Item<'_>, x: f32, y: f32, w: f32) -> f32 {
    let dto = item.dto;
    let p = ui.p;
    let mobile = ui.w <= 600.;
    let (cover_w, gap, radius) = if ui.w <= 360. {
        (104., 10., 10.)
    } else if mobile {
        (120., 12., 10.)
    } else {
        (w, 10., 12.)
    };
    let cover_h = layout_px(cover_w * 9. / 16.);
    let left = if mobile { x + cover_w + gap } else { x };
    let width = x + w - left;
    let mut top = if mobile { y } else { y + cover_h + gap };
    ui.rect(x, y, cover_w, cover_h, radius, p.soft);
    let cover = s(&dto["coverResourceId"]);
    if !ui.image_failed(cover) {
        ui.image_layer(cover, x, y, cover_w, cover_h, radius);
    }
    ui.border(x, y, cover_w, cover_h, radius, p.line.with_a(20));
    let title = Caption::new(ui, s(&dto["title"]), width, (14., 1.45, 500), 2, p.ink);
    title.draw(ui, left, top);
    top += title.height + 4.;
    let anchor_y = top;
    let avatar = s(&dto["avatarResourceId"]);
    let uid = number(&dto["uid"]);
    let anchor_h = line_height(13., if uid > 0 { 1.5 } else { 1.4 });
    let mut anchor_x = left;
    // SearchLiveCard removes a broken avatar from flex layout entirely,
    // including the 6px gap and the corresponding offset of the space link.
    if !ui.image_failed(avatar) {
        let ty = top + layout_px((anchor_h - 18.) / 2.);
        ui.rect(left, ty, 18., 18., 9., p.soft);
        ui.avatar_image(avatar, left + 1., ty + 1., 16., 16., 8.);
        ui.border(left, ty, 18., 18., 9., p.line);
        anchor_x += 24.;
    }
    let name = s(&dto["uname"]);
    let anchor_w = line(
        ui,
        name,
        Rect::from_xywh(anchor_x, top, x + w - anchor_x, anchor_h),
        (13., if uid > 0 { 1.5 } else { 1.4 }, 400),
        p.secondary,
    );
    top += anchor_h + 4.;
    let live = number(&dto["liveStatus"]) == 1;
    let status = if live { "直播中" } else { "未开播" };
    let status_w = ui.measure(status, 12., false);
    let dot = if live {
        live_color(ui)
    } else {
        p.tertiary.with_a(140)
    };
    if live {
        ui.rect(
            left - 2.,
            top + 3.4,
            10.,
            10.,
            5.,
            dot.with_a(if p.dark { 36 } else { 26 }),
        );
    }
    ui.rect(left, top + 5.4, 6., 6., 3., dot);
    ui.center(
        status,
        left + 11.,
        top,
        status_w,
        16.8,
        12.,
        false,
        if live { p.secondary } else { p.muted },
    );
    let mut cursor = left + 11. + status_w;
    let sep_w = ui.measure("·", 12., false);
    let online = if live {
        format!("{}人气", count(&dto["online"]))
    } else {
        String::new()
    };
    for value in [online.as_str(), s(&dto["cateName"])] {
        if value.is_empty() {
            continue;
        }
        let space = x + w - cursor - 10. - sep_w;
        if space <= 0. && ui.w <= 420. {
            break;
        }
        if space <= 0. {
            cursor = left - 5.;
            top += 21.8;
        }
        ui.center(
            "·",
            cursor + 5.,
            top,
            sep_w,
            16.8,
            12.,
            false,
            p.muted.with_a(153),
        );
        cursor += 10. + sep_w;
        cursor += line(
            ui,
            value,
            Rect::from_xywh(cursor, top, x + w - cursor, 16.8),
            (12., 1.4, 400),
            p.muted,
        );
    }
    let h = cover_h.max(top + line_height(12., 1.4) - y);
    ui.hit(x, y, w, h, item.action.clone());
    if uid > 0 && anchor_w > 0. {
        ui.hit(
            anchor_x,
            anchor_y,
            anchor_w,
            anchor_h,
            Action::Go(Route::new("space", json!({"mid":uid}))),
        );
    }
    h
}

#[cfg(test)]
pub(crate) fn measure_results(ui: &mut Ui<'_>, page: &Page) {
    let controls = ControlCache::default()
        .get(
            &ui.scene.script.program(),
            control_input(&ui.route.params),
            false,
        )
        .unwrap();
    results(
        ui,
        page,
        s(&ui.route.params["query"]),
        &controls,
        0.,
        0.,
        362.,
    );
}

#[cfg(test)]
pub(crate) fn click(route: &Route, label: &str) -> Action {
    let controls = ControlCache::default()
        .get(
            &crate::script::Script::new().unwrap().program(),
            control_input(&route.params),
            false,
        )
        .unwrap();
    let query = s(&route.params["query"]);
    if label == controls.reset_label && controls.reset.is_some() {
        return controls.reset(query);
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

    fn controls(route: &Route) -> Rc<Controls> {
        ControlCache::default()
            .get(
                &crate::script::Script::new().unwrap().program(),
                control_input(&route.params),
                false,
            )
            .unwrap()
    }

    fn submit(route: &Route, text: &str) -> Action {
        super::submit(
            &crate::script::Script::new().unwrap().program(),
            route,
            text,
        )
        .unwrap()
    }

    #[test]
    fn projection_keeps_opaque_inputs_native_and_controls_stable() {
        let params = json!({"tab":"users","query":"秘密","cursor":"opaque","_suggestions":["词"],
            "_search":{"url":"https://example.invalid/media"},"tid":u64::MAX,"order":"/private/key","mid":u64::MAX});
        assert_eq!(search_projection(&params), json!({"tab":"users"}));
        let mut cache = ControlCache::default();
        let program = crate::script::Script::new().unwrap().program();
        let first = cache.get(&program, control_input(&params), false).unwrap();
        let second = cache
            .get(
                &program,
                control_input(&json!({"tab":"users","query":"另一个词","page":2})),
                true,
            )
            .unwrap();
        assert!(Rc::ptr_eq(&first, &second));
        assert_eq!(first.active, "user");
        let Action::Go(r) = super::submit(
            &program,
            &Route::root("search"),
            "https://live.bilibili.com/18446744073709551615?from=share",
        )
        .unwrap() else {
            panic!("missing live target")
        };
        assert_eq!(r.params, json!({"roomId":u64::MAX}));
    }

    fn replace(action: Action) -> Route {
        let Action::Replace(route) = action else {
            panic!("expected a search update")
        };
        assert_eq!(route.name, "search");
        route
    }

    #[test]
    fn tab_changes_keep_video_and_user_filters_independent() {
        let video = Route::new(
            "search",
            json!({
                "query":"现场", "order":"click", "tid":3, "duration":2, "pubtimeRange":"1d",
                "page":2, "cursor":"page-2", "_suggestions":["现场版"], "_activeSuggestion":0
            }),
        );
        let user = replace(click(&video, "UP 主"));
        for key in [
            "order",
            "page",
            "cursor",
            "_suggestions",
            "_activeSuggestion",
        ] {
            assert!(user.params[key].is_null());
        }
        let user = replace(click(&user, "粉丝数最多"));
        let user = replace(click(&user, "认证用户"));
        assert_eq!(user.params["userType"], 3);
        let video = replace(click(&user, "视频"));
        assert_eq!(video.params["order"], "click");
        assert_eq!(video.params["tid"], 3);
        let reset = replace(click(&video, "重置筛选"));
        for key in ["order", "tid", "duration", "pubtimeRange"] {
            assert!(reset.params[key].is_null());
        }
        let user = replace(click(&reset, "UP 主"));
        assert_eq!(user.params["order"], "fans");
        assert_eq!(user.params["userType"], 3);
        let reset = replace(click(&user, "重置筛选"));
        assert!(reset.params["order"].is_null() && reset.params["userType"].is_null());
    }

    #[test]
    fn arrow_selection_submits_the_suggestion_but_never_overrides_a_jump() {
        let route = Route::new(
            "search",
            json!({"_suggestions":["初音","初音 现场"],"_activeSuggestion":1}),
        );
        let search = replace(submit(&route, "初音"));
        assert_eq!(search.params["query"], "初音 现场");
        let url = "分享 https://www.bilibili.com/video/BV1xx411c7mD?p=2&t=1m23s";
        assert_eq!(
            jump(url).unwrap().label,
            "打开视频 BV1xx411c7mD（P2 · 跳至 01:23）"
        );
        let Action::Go(target) = submit(&route, url) else {
            panic!("expected detail")
        };
        assert_eq!(target.name, "detail");
        assert_eq!(target.params["partNumber"], 2);
        assert_eq!(target.params["startMs"], 83_000);
        assert_eq!(timestamp("1:22:33"), Some(4953));
        assert_eq!(timestamp("2m12.7s"), Some(132));
        assert_eq!(timestamp("2m:s"), None);
        let bare = replace(submit(&route, "ep216794"));
        assert_eq!(bare.params["query"], "ep216794");
        assert_eq!(bare.params["literal"], true);
        assert!(!jump("ep216794").unwrap().direct);
        assert!(
            matches!(submit(&route, "live.bilibili.com/7777"), Action::Go(r) if r.name == "live" && r.params["roomId"] == 7777)
        );
    }

    #[test]
    fn link_preserves_absence_of_time_and_part() {
        let link = |query: &str| {
            let url = format!("https://www.bilibili.com/video/BV1xx411c7mD{query}");
            let Action::Go(r) = submit(&Route::root("search"), &url) else {
                panic!("expected detail");
            };
            r.params
        };
        assert!(link("")["partNumber"].is_null());
        assert!(link("")["startMs"].is_null());
        assert!(link("?t=")["startMs"].is_null());
        assert_eq!(link("?p=1&t=0")["partNumber"], 1);
        assert_eq!(link("?t=0")["startMs"], 0);
        assert_eq!(link("?p=2&t=17")["startMs"], 17_000);
    }

    #[test]
    fn only_valid_bilibili_links_replace_suggestions() {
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
        let short = replace(submit(
            &Route::root("search"),
            "分享 https://b23.tv/fixture。",
        ));
        assert_eq!(short.params["query"], "https://b23.tv/fixture");
        assert!(short.params["literal"].is_null());
    }

    #[test]
    fn search_field_maps_both_corners_to_the_button_and_results() {
        let button = Rect::from_xywh(24., 442., 60., 60.);
        let input = Rect::from_xywh(249., 145., 576., 52.);
        let results = Rect::from_xywh(293., 24., 596., 48.);
        for (from, to) in [(button, input), (input, results), (results, button)] {
            let start = transform(from, to, 0.);
            let end = transform(from, to, 1.);
            for (p, q) in [
                ((to.left, to.top), (from.left, from.top)),
                ((to.right, to.bottom), (from.right, from.bottom)),
            ] {
                let point = start.map_point(p);
                assert!((point.x - q.0).abs() < 0.001 && (point.y - q.1).abs() < 0.001);
                assert_eq!(end.map_point(p), p.into());
            }
        }
    }

    #[test]
    fn history_and_categories_remain_below_the_moving_field() {
        for (w, h) in [(390., 844.), (1138., 711.), (1440., 900.)] {
            let button = crate::chrome::Dock::at(w, h, [0.; 4], true).search;
            let input = Rect::from_xywh(16., h * 0.24, w.min(672.) - 96., 52.);
            let result = Rect::from_xywh(60., 16., w.min(672.) - 76., 48.);
            for (from, to) in [(button, input), (input, result)] {
                for frame in 0..=10 {
                    let t = crate::chrome::ease(frame as f32 * 16.);
                    let bottom = transform(from, to, t).map_point((to.left, to.bottom)).y;
                    let body = body_transform(from, transform(from, to, t).map_rect(to).0, to, t);
                    let y = body.map_point((to.left, to.bottom + 8.)).y;
                    assert!(y >= bottom + 7.99);
                    if frame == 10 {
                        assert!((y - to.bottom - 8.).abs() < 0.01);
                    }
                }
            }
        }
    }

    #[test]
    fn layout_uses_viewport_for_breakpoints_and_content_width_for_columns() {
        assert_eq!(idle_padding(400., 56.), 0.);
        assert!((idle_padding(844., 16.) - 186.56).abs() < 0.01);

        assert_eq!(Grid::new("user", 719., 679.).columns, 1);
        assert_eq!(Grid::new("user", 720., 680.).columns, 2);
        assert_eq!(Grid::new("bangumi", 750., 710.).columns, 2);
        assert_eq!(Grid::new("ft", 751., 657.).columns, 1);
        assert_eq!(Grid::new("live", 1280., 1186.).width, 283.);
        assert_eq!(scroll_target(284., 75., 370., 400.), 0.);
        assert_eq!(scroll_target(456., 72., 900., 210.), 387.);
        assert_eq!(scroll_target(828., 72., 900., 210.), 690.);
        assert_eq!(scroll_target(0., 46., 900., 210.), 0.);
    }

    #[test]
    fn metadata_matches_web_card_labels() {
        assert_eq!(count(&json!(20_000)), "2.0万");
        assert_eq!(count(&json!(125_000_000)), "1.3亿");
        let status = |tab: &str, total, loading| {
            controls(&Route::new("search", json!({"tab":tab}))).status(total, loading)
        };
        assert_eq!(status("user", 12, false), "12 位 UP 主");
        assert_eq!(status("ft", 0, true), "搜索影视中…");
        assert_eq!(status("live", 0, false), "");
        let pgc = json!({"seasonTypeName":"番剧", "pubtime":1700000000, "areas":"日本",
            "styles":["奇幻","", "冒险","热血"]});
        assert_eq!(pgc_meta(&pgc), "番剧 · 2023 · 日本 · 奇幻/冒险");
        assert_eq!(year(0), "");
        assert_eq!(year(u64::MAX), "");
    }

    #[test]
    fn search_params_preserves_filter_open_and_marks_same_query_skip_history() {
        let route = Route::new(
            "search",
            json!({"query":"现场", "tab":"video", "filterOpen":true}),
        );
        let filtered = replace(click(&route, "最多播放"));
        assert_eq!(filtered.params["filterOpen"], true);
        assert_eq!(filtered.params["order"], "click");
        assert_eq!(filtered.params["_skipHistory"], true);
        let switched = replace(click(&filtered, "UP 主"));
        assert_eq!(switched.params["filterOpen"], true);
        assert_eq!(switched.params["_skipHistory"], true);
        let fresh = replace(submit(&filtered, "新关键词"));
        assert_eq!(fresh.params["filterOpen"], true);
        assert_eq!(fresh.params["_skipHistory"], false);
        let closed = Route::new("search", json!({"query":"现场", "tab":"video"}));
        let unchanged = replace(click(&closed, "10-30分钟"));
        assert!(unchanged.params["filterOpen"].is_null());
    }

    #[test]
    fn body_transform_animates_both_upward_and_downward_flights() {
        let top = Rect::from_xywh(60., 16., 596., 48.);
        let idle = Rect::from_xywh(16., 200., 596., 52.);
        // Downward flight (results -> idle): negative translation approaching 0.
        let mut prev_y = f32::NEG_INFINITY;
        for frame in 0..=10 {
            let t = crate::chrome::ease(frame as f32 * 16.);
            let current = transform(top, idle, t).map_rect(idle).0;
            let m = body_transform(top, current, idle, t);
            let ty = m.map_point((0., 0.)).y;
            let body_top = m.map_point((idle.left, idle.bottom + 8.)).y;
            assert!(body_top >= current.bottom + 7.99);
            if frame < 10 {
                assert!(
                    ty < 0.,
                    "downward flight must translate upward from dest at frame {frame}, got {ty}"
                );
            } else {
                assert!(ty.abs() < 0.01);
            }
            assert!(ty >= prev_y - 0.01);
            prev_y = ty;
        }
        // Upward flight (idle -> results): positive translation approaching 0.
        let mid = transform(idle, top, 0.5).map_rect(top).0;
        let ty = body_transform(idle, mid, top, 0.5).map_point((0., 0.)).y;
        assert!(ty > 0.);
    }

    #[test]
    fn softened_backdrop_is_fully_opaque_with_baked_theme_veil() {
        let mut rec = skia_safe::PictureRecorder::new();
        let c = rec.begin_recording(Rect::from_wh(64., 64.), false);
        let mut p = Paint::default();
        p.set_color(Color::from_rgb(0x22, 0x44, 0x88));
        c.draw_rect(Rect::from_wh(64., 64.), &p);
        let src = rec.finish_recording_as_picture(None).unwrap();
        let bg = Color::from_rgb(0xf0, 0xf0, 0xe7);
        for flat in [false, true] {
            let pic = soften_with_context(None, &src, 64., 64., bg, flat, 1.).unwrap();
            let mut surf = skia_safe::surfaces::raster_n32_premul((64, 64)).unwrap();
            surf.canvas().clear(Color::TRANSPARENT);
            surf.canvas().draw_picture(&pic, None, None);
            let mut px = [0u8; 4];
            let info = skia_safe::ImageInfo::new(
                (1, 1),
                skia_safe::ColorType::RGBA8888,
                skia_safe::AlphaType::Premul,
                None,
            );
            assert!(surf.read_pixels(&info, &mut px, 4, (32, 32)));
            if !flat {
                // Blend 70% of the source against an opaque themed base.
                for (actual, expected) in px[..3].iter().zip([96u8, 120, 165]) {
                    assert!(actual.abs_diff(expected) <= 1, "incorrect veil {px:?}");
                }
            }
            assert_eq!(
                px[3], 255,
                "softened backdrop (flat={flat}) must be fully opaque so live home never punches through"
            );
        }
    }
}
