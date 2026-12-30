//! Measured video anchor, collapsing rail and virtual comment widgets. The media anchor stays outside the information lane.
//! Only its tab strip counter-scrolls when the information has folded away.
mod comments;
mod download;
mod editor;
mod rail;
use crate::catalog::{social_id, token};
use crate::model::{Action, Block, Button, Card, Page, Route};
use crate::ui::Ui;
use chrono::{DateTime, Local};
pub(crate) use comments::{
    render_discussion_composer, render_discussion_inline, render_discussion_rail,
    render_discussion_thread,
};
pub(crate) use editor::{comment_editor, inline_send_editor};
pub(crate) use rail::Rail;
use regex::Regex;
use serde::Deserialize;
use serde_json::{Value, json};
use skia_safe::textlayout::{
    Paragraph, ParagraphBuilder, ParagraphStyle, PlaceholderAlignment, PlaceholderStyle,
    RectHeightStyle, RectWidthStyle, TextBaseline, TextStyle,
};
use skia_safe::{
    AutoCanvasRestore, Color, FontStyle, Paint, PaintCap, PaintJoin, PaintStyle, Path, Rect,
    font_style,
};
use std::cell::RefCell;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::rc::Rc;
use std::sync::LazyLock;
use std::time::{SystemTime, UNIX_EPOCH};

const DESKTOP: f32 = crate::chrome::NARROW;

// Keep the same 1/64px precision as PageFrame for repeated CSS lengths.
fn layout_px(dp: f32) -> f32 {
    (dp * 64.).floor() / 64.
}

fn s(v: &Value) -> &str {
    v.as_str().unwrap_or_default().trim()
}

fn n(v: &Value) -> u64 {
    v.as_u64().or_else(|| s(v).parse().ok()).unwrap_or_default()
}

fn rows(v: &Value) -> &[Value] {
    v.as_array().map(Vec::as_slice).unwrap_or_default()
}

fn coarse_pointer(settings: &Value) -> bool {
    settings["coarsePointer"]
        .as_bool()
        .unwrap_or(cfg!(target_os = "android"))
}

// Matches @media (max-width: 600px), (pointer: coarse). Viewport-only
// rules such as the title font size and mobile tab height stay independent.
fn touch(ui: &Ui<'_>) -> bool {
    ui.w <= 600. || coarse_pointer(ui.settings)
}

fn local(changes: Value) -> Action {
    Action::Run("ui.control", changes)
}

fn detail_change(route: &Route, patch: Value) -> Action {
    let mut params = route.params.clone();
    if let Value::Object(map) = patch {
        for (key, value) in map {
            params[key] = value;
        }
    }
    Action::Replace(Route::new("detail", params))
}

fn space(mid: &Value) -> Action {
    match n(mid) {
        0 => Action::None,
        mid => Action::Go(Route::new("space", json!({"mid":mid}))),
    }
}

fn copy(value: &str) -> Action {
    Action::Run("ui.copy", json!({"text": value}))
}

fn count(value: u64, tab: bool) -> String {
    let (scale, unit) = match value {
        100_000_000.. if !tab => (100_000_000, "亿"),
        10_000.. => (10_000, "万"),
        1_000.. if tab => (1_000, "k"),
        _ => return value.to_string(),
    };
    let scaled = format!("{:.1}", value as f64 / scale as f64);
    format!("{}{unit}", scaled.trim_end_matches(".0"))
}

fn timestamp(ms: u64) -> String {
    let sec = ms / 1000;
    if sec >= 3600 {
        format!("{}:{:02}:{:02}", sec / 3600, sec / 60 % 60, sec % 60)
    } else {
        format!("{:02}:{:02}", sec / 60, sec % 60)
    }
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64
}

fn epoch_ms(value: u64) -> u64 {
    if value > 1_000_000_000_000 {
        value
    } else {
        value * 1000
    }
}

fn date(value: u64, relative: bool) -> String {
    if value == 0 {
        return String::new();
    }
    let ms = epoch_ms(value);
    if relative {
        let age = now_ms().saturating_sub(ms) / 1000;
        match age {
            0..60 => return "刚刚".into(),
            60..3600 => return format!("{}分钟前", age / 60),
            3600..86400 => return format!("{}小时前", age / 3600),
            86400..604800 => return format!("{}天前", age / 86400),
            _ => {}
        }
    }
    let Ok(ms) = i64::try_from(ms) else {
        return String::new();
    };
    DateTime::from_timestamp_millis(ms)
        .map(|t| t.with_timezone(&Local).format("%Y-%m-%d").to_string())
        .unwrap_or_default()
}

#[cfg(test)]
struct Layout {
    left: f32,
    top: f32,
    rail: f32,
    height: f32,
    stage: [f32; 4],
}
#[cfg(test)]
impl Layout {
    fn new(w: f32, h: f32) -> Self {
        Self::with_safe_top(w, h, 0.)
    }
    fn with_safe_top(w: f32, h: f32, top: f32) -> Self {
        use crate::bindings::view::{Composition, Row};
        let vm = crate::script::Script::new().unwrap().program();
        let plan: Composition = vm
            .composition(&json!({"route":"detail","w":w,"h":h,"snapshot":{"frame":{"top":top}}}))
            .unwrap();
        let [
            Row::VideoAnchor { rect: stage, .. },
            Row::Reading(Reading {
                rect: [left, top, width, height],
                side,
                ..
            }),
        ] = plan.rows.as_slice()
        else {
            panic!("stage not mounted")
        };
        Self {
            stage: *stage,
            left: *left,
            top: *top,
            height: *height,
            rail: if *side { *width } else { 0. },
        }
    }
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Plan {
    loading: bool,
    stage: bool,
    seek: bool,
    error: Option<ErrorPanel>,
    tabs: Vec<Choice>,
    active: String,
    queue: QueuePlan,
    controls: Controls,
    discussion: DiscussionPlan,
    related: String,
    resume: Option<Resume>,
    expires: Option<String>,
    expanded: bool,
    expand: Option<Value>,
    staff: bool,
    preview: bool,
    description: bool,
    toggle_description: Value,
    tags_failed: bool,
    tag_limit: usize,
    download: Option<download::InlineDownload>,
    summary: Summary,
}
#[derive(Deserialize)]
struct ErrorPanel {
    title: String,
    hint: String,
    retry: bool,
}
#[derive(Deserialize, Clone)]
struct Choice {
    id: String,
    title: String,
    #[serde(default)]
    count: String,
}
#[derive(Deserialize, Default)]
struct DiscussionPlan {
    signed: bool,
    disabled: bool,

    target: Value,
    focus: String,
    switching: bool,
    state: String,
    more: String,
}
#[derive(Deserialize, Default)]
struct Summary {
    show: bool,
    open: bool,
    pending: bool,
    retry: bool,
    empty: String,
    toggle: Click,
}
#[derive(Deserialize)]
struct Resume {
    index: usize,
    ms: String,
    seek: bool,
    prefix: String,
    label: String,
    dismiss: Value,
}
#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase")]
struct QueuePlan {
    tabs: Vec<Choice>,
    active: String,
    count: String,
    progress: String,
    section: usize,
    sections: bool,
    seasons: bool,
    enqueue: bool,
    row: RowAction,
    part_patch: Value,
    filter_min: Option<usize>,
    reveal: bool,
    editing: bool,
    reorder: bool,
    clear: bool,
    up_from: usize,
    down_until: usize,
    mode: String,
    label: String,
    auto: bool,
    toggle: Option<Toggle>,
    #[serde(rename = "loop")]
    looping: bool,
    min_loop: u64,
    tolerance: u64,
}
#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase")]
enum RowAction {
    Play,
    Time,
    Episode,
    #[default]
    Part,
}
#[derive(Deserialize)]
struct Toggle {
    queue: bool,
    patch: Value,
}
#[derive(Deserialize, Default)]
struct Controls {
    actions: [Control; 3],
    follow: Option<Control>,
    more: Vec<Control>,
    author: bool,
    enabled: bool,
}
#[derive(Deserialize, Default)]
struct Control {
    label: String,
    click: Click,
    active: bool,
    icon: Option<Glyph>,
}
#[derive(Deserialize, Default)]
#[serde(tag = "kind", rename_all = "camelCase")]
enum Click {
    #[default]
    None,
    Login,
    Favorite,
    Later,
    Enqueue,
    Restart,
    Download,
    Patch {
        patch: Value,
    },
    Detail {
        patch: Value,
    },
    Share {
        url: String,
    },
    Progress {
        url: String,
    },
    Interact {
        action: String,
        multiply: u8,
        #[serde(rename = "selectLike")]
        select_like: bool,
    },
    Follow {
        follow: bool,
    },
    Series {
        follow: bool,
    },
    Status {
        status: u8,
    },
    Confirm {
        text: String,
        click: Box<Click>,
    },
    Menu {
        buttons: Vec<Control>,
    },
}

// Exact, bounded memoization of pure projections. The cache holds no VM, page,
// command, media resource or playback clock. A local-history freshness boundary
// is the only scheduled invalidation; progress links bind at mount time.
thread_local! {
    static PLANS: RefCell<Vec<(Value, Rc<Plan>, Option<u64>)>> = const { RefCell::new(Vec::new()) };
}
fn project(ui: &mut Ui<'_>, mut input: Value) -> Rc<Plan> {
    if let Some(hit) = PLANS.with_borrow(|cache| {
        cache
            .iter()
            .find(|(key, _, until)| key == &input && until.is_none_or(|t| now_ms() < t))
            .map(|(_, plan, _)| plan.clone())
    }) {
        return hit;
    }
    input["now"] = json!(now_ms().to_string());
    let plan = match ui.scene.script.program().watch::<Plan>(&input) {
        Ok(plan) => Rc::new(plan),
        Err(error) => {
            ui.scene.error = Some(error);
            return Rc::default();
        }
    };
    input.as_object_mut().unwrap().remove("now");
    let until = plan.expires.as_deref().and_then(|t| t.parse().ok());
    PLANS.with_borrow_mut(|cache| {
        cache.retain(|(key, _, _)| key != &input);
        cache.truncate(3);
        cache.insert(0, (input, plan.clone(), until));
    });
    plan
}

pub(crate) struct Watch<'a> {
    blocks: &'a [Block],
    tracks: TrackPanel<'a>,
    queue: crate::queue::ReadingQueue<'a>,
    detail: &'a Value,
    extra: &'a Value,
    hero: Option<&'a Card>,
    loading: bool,
    chapters: &'a [Value],
    parts: &'a [Value],
    sections: &'a [Value],
    plan: Rc<Plan>,
}

impl<'a> Watch<'a> {
    #[cfg(test)]
    pub(crate) fn new(ui: &mut Ui<'_>, page: &'a Page, playing: bool) -> Self {
        Self::build(ui, page, playing, false)
    }
    fn new_discussion(ui: &mut Ui<'_>, page: &'a Page) -> Self {
        Self::build(ui, page, false, true)
    }
    fn build(ui: &mut Ui<'_>, page: &'a Page, playing: bool, discussion: bool) -> Self {
        let mut watch = Self::from_page(page, None, Default::default(), Rc::default());
        watch.plan = project(ui, watch.snapshot(ui, playing, discussion));
        watch.loading = watch.plan.loading;
        watch
    }
    pub(crate) fn from_page(
        page: &'a Page,
        controls: Option<&'a crate::tracks::TrackView>,
        queue: crate::queue::ReadingQueue<'a>,
        plan: Rc<Plan>,
    ) -> Self {
        let extra = &page.extra;
        let detail = &extra["detail"];
        let blocks = page.blocks.as_slice();
        let tracks = controls.map(TrackPanel::read).unwrap_or_default();
        let hero = blocks.iter().find_map(|b| {
            if let Block::Hero(c) = b {
                Some(c)
            } else {
                None
            }
        });
        Self {
            blocks,
            tracks,
            queue,
            detail,
            extra,
            hero,
            loading: plan.loading,
            chapters: rows(&extra["chapters"]),
            parts: rows(&detail["parts"]),
            sections: rows(&detail["season"]["sections"]),
            plan,
        }
    }

    fn snapshot(&self, ui: &Ui<'_>, playing: bool, discussion: bool) -> Value {
        let extra = self.extra;
        let d = self.detail;
        let pgc = &d["pgc"];
        let rel = &d["relation"];
        let p = &ui.route.params;
        let settings = if ui.settings.is_object() {
            ui.settings
        } else {
            &extra["settings"]
        };
        let auth = if ui.auth.is_object() {
            ui.auth
        } else {
            &extra["auth"]
        };
        let c = &extra["comments"];
        let error = s(&extra["commentsError"]);
        let mut query = crate::catalog::discussion_input(ui.route, extra);
        query.as_object_mut().unwrap().extend(json!({
            "type":"query","standalone":ui.route.name=="comments","thread":social_id(&p["root"]),
            "first":p["next"].is_null()&&p["offset"].is_null()&&n(&p["page"])<=1,
            "sort":token(&p["commentSort"]),"routeSort":token(&p["sort"]),
            "previous":token(&extra["commentSort"]),"loaded":c.is_object(),
            "cursor":n(&p["commentNext"])>0||!s(&p["commentOffset"]).is_empty(),
            "show":settings["showComments"]!=false,"interact":pgc["canInteract"]!=false
        }).as_object().unwrap().clone());
        let queue = self.queue;
        let section = self
            .sections
            .iter()
            .position(|v| !p["watchSection"].is_null() && v["sectionId"] == p["watchSection"]);
        let current = self.sections.iter().position(|v| {
            rows(&v["episodes"])
                .iter()
                .any(|ep| self.current_episode(ep))
        });
        let part = self
            .parts
            .iter()
            .position(|part| same_part(&part["id"], &extra["partId"]));
        let queue_input = json!({
            "parts":self.parts.len(),"chapters":self.chapters.len(),"showChapters":settings["showVideoChapters"]==true,
            "episodes":self.sections.iter().map(|v|rows(&v["episodes"]).len()).sum::<usize>(),
            "declared":n(&d["season"]["epCount"]).to_string(),"seasons":rows(&pgc["seasons"]).len(),
            "sections":self.sections.len(),"preferred":section,"current":current,
            "items":queue.items.len(),"index":queue.selected.map_or(-1,|i| i as i64).to_string(),
            "selected":token(&p["watchQueue"]),"mode":queue.mode,
            "enabled":ui.settings["enablePlayQueue"]==true,"editing":p["watchReorder"]==true,
            "auto":queue.auto,"setting":ui.settings["autoNext"].as_bool(),
            "legacyAuto":ui.settings["autoPlayNext"]==true
        });
        let summary = &extra["summary"];
        let summary_failed = extra["summaryError"].is_string();
        let download_quality = if p["tab"] == "download" {
            p["quality"]
                .as_u64()
                .or_else(|| s(&p["quality"]).parse::<u64>().ok())
                .filter(|n| *n > 0)
                .map(|n| n.to_string())
        } else {
            None
        };
        let desc = if self.hero.is_none() {
            error_description(self.blocks)
        } else {
            ""
        };
        let mut event = json!({
            "discussion":discussion,"query":query,"signed":auth["status"]=="authenticated","offline":d["offline"]==true,
            "hero":match self.hero.map(|c|&c.action){None=>"none",Some(Action::Play{..})=>"play",Some(Action::Live{..})=>"live",_=>"card"},
            "loading":ui.loading,"blocks":self.blocks.len(),"playing":playing,"positioned":ui.position_ms>=1000,
            "started":n(&extra["startMs"])>0,"pending":ui.pending,
            "selected":token(&p[if ui.w>DESKTOP{"watchSide"}else{"watchMobile"}]),"tab":token(&p["tab"]),
            "expanded":p["expandedInfo"]==true,"description":p["descriptionOpen"]==true,
            "downloadQuality":download_quality,"summaryClosed":p["summaryClosed"]==true,"summary":summary.is_object(),"summaryFailed":summary_failed,
            "unsupported":summary["status"]=="unsupported","tagsFailed":!s(&extra["tagsError"]).is_empty(),
            "staff":rows(&d["staff"]).len(),"preview":pgc["isPreview"]==true,
            "author":n(&d["authorId"])>0,"creator":!s(&d["creator"]).is_empty(),
            "own":n(&auth["user"]["id"])==n(&d["authorId"]),
            "pgc":pgc.is_object(),"season":n(&pgc["seasonId"])>0,
            "seasonType":u32::try_from(n(&pgc["seasonType"])).unwrap_or_default(),
            "followStatus":u32::try_from(n(&pgc["followStatus"])).unwrap_or_default(),
            "following":rel["following"]==true,"optedIn":pgc["following"]==true
        });
        let rest = json!({
            "liked":rel["liked"]==true,"coined":n(&rel["coined"]).to_string(),
            "saved":rel["favorited"]==true||extra["favorite"]==true,
            "episode":social_id(&pgc["epId"]),"part":part,"hasPart":!s(&extra["partId"]).is_empty()||n(&extra["partId"])>0,
            "resume":self.resume_input(ui),"queue":queue_input,"related":settings["showRelated"]!=false,
            "subtitles":settings["showSubtitles"]==true,"supplemented":extra["supplemented"]==true,
            "relatedEmpty":rows(&extra["related"]).is_empty(),"relatedFailed":extra["relatedError"].is_string(),
            "closed":error.contains("关闭评论区")||error.contains("评论区已不存在"),
            "commentFailed":!error.is_empty(),"moreFailed":extra["commentsMoreError"].is_string(),
            "cursor":n(&c["next"])>0||!s(&c["nextOffset"]).is_empty(),"end":c["isEnd"]!=false,
            "dismissed":p["watchFocusDismissed"]==true,"thread":ui.discussion.is_some_and(|v|v.thread.is_some()),
            "error":{"classroom":desc.contains("课堂")||desc.contains("CHEESE"),
                "region":(["地区","REGION","GEO_BLOCKED","-10403"].iter().any(|t|desc.contains(*t))),
                "vip":desc.contains("大会员")||desc.contains("VIP")}
        });
        if let Value::Object(fields) = rest {
            event.as_object_mut().unwrap().extend(fields);
        }
        event
    }
    fn total(&self) -> u64 {
        self.extra["comments"]["total"].as_u64().unwrap_or_else(|| {
            let total = n(&self.detail["stats"]["reply"]);
            if total > 0 {
                total
            } else {
                n(&self.extra["article"]["commentCount"])
            }
        })
    }
    fn disabled(&self) -> bool {
        self.plan.discussion.disabled
    }
    fn login_or(&self, ui: &Ui<'_>, action: Action) -> Action {
        if self.authenticated(ui) {
            action
        } else {
            self.bind(ui, &Click::Login)
        }
    }
    fn authenticated(&self, _ui: &Ui<'_>) -> bool {
        self.plan.discussion.signed
    }

    fn play_at(&self, ms: u64) -> Action {
        self.play_target(self.plan.seek, ms, None)
    }
    fn play_target(&self, seek: bool, ms: u64, part: Option<&Value>) -> Action {
        if seek {
            return Action::Run("ui.seek", json!({"positionMs":ms}));
        }
        let Some(Card {
            action:
                Action::Play {
                    video_id,
                    part_id,
                    title,
                    cover,
                    ..
                },
            ..
        }) = self.hero
        else {
            return Action::None;
        };
        let id = part
            .map(|id| {
                id.as_str()
                    .map(str::to_owned)
                    .unwrap_or_else(|| social_id(id))
            })
            .filter(|s| !s.is_empty());
        Action::Play {
            video_id: video_id.clone(),
            part_id: id.unwrap_or_else(|| part_id.clone()),
            title: title.clone(),
            cover: cover.clone(),
            start_ms: ms,
        }
    }
}
fn same_part(a: &Value, b: &Value) -> bool {
    (!s(b).is_empty() && a == b) || (n(b) > 0 && n(a) == n(b))
}

pub(crate) fn video_input(
    ui: &Ui<'_>,
    page: &Page,
    playing: bool,
    queue: crate::queue::ReadingQueue<'_>,
) -> Value {
    Watch::from_page(page, None, queue, Rc::default()).snapshot(ui, playing, false)
}
pub(crate) fn refresh_deadline(plan: &Plan) -> bool {
    plan.expires
        .as_deref()
        .and_then(|t| t.parse::<u64>().ok())
        .is_some_and(|t| now_ms() >= t)
}
pub(crate) fn present(
    script: &crate::script::Script,
    engine: &mut lim_ui_core::UiEngine,
    input: &Value,
) -> anyhow::Result<crate::bindings::view::Mounted> {
    if !input["video"].is_object() {
        return script.present(engine, input);
    }
    let mut props = input.clone();
    props["video"]["now"] = json!(now_ms().to_string());
    script.present(engine, &props)
}

pub(crate) fn stage_facts(ui: &Ui<'_>, page: &Page) -> Value {
    if !matches!(ui.route.name, "player" | "detail") {
        return Value::Null;
    }
    let blocks = &page.blocks;
    json!({"bottom":ui.settings["safeAreaInsetBottom"].as_f64().unwrap_or_default(),"blocks":blocks.len(),"hero":blocks.iter().any(|b|matches!(b,Block::Hero(_))),"detail":page.extra["detail"].is_object()})
}

impl Watch<'_> {
    pub(crate) fn error_panel(&self, ui: &mut Ui<'_>, rect: [f32; 4]) {
        let Some(error) = &self.plan.error else {
            return;
        };
        let safe = crate::components::window(ui, false);
        let row = crate::components::video_row(ui, rect);
        let top = row.bottom + 4.;
        ui.scroll(
            "watch-error",
            safe.left,
            top,
            safe.width(),
            (safe.bottom - top).max(1.),
            |ui| detail_error(ui, error, safe.width()),
        );
        crate::components::TopBar::layout(row, 0., 0.).back(ui, ui.p.ink);
    }
    pub(crate) fn anchor(&self, ui: &mut Ui<'_>, stage: [f32; 4], safe: bool, back: bool) {
        let p = ui.p;
        let [sx, sy, sw, sh] = stage;
        if safe && sy > 0. {
            ui.rect(0., 0., ui.w, sy, 0., Color::BLACK);
        }
        let radius = 0.;
        if let Some(hero) = self.hero {
            // Keep the transition anchor even if the network artwork is missing.
            ui.cover(hero, sx, sy, sw, sh, radius);
            if self.plan.stage {
                ui.hit(sx, sy, sw, sh, hero.action.clone());
            }
        } else {
            ui.rect(sx, sy, sw, sh, radius, p.soft);
        }
        if back {
            let row = crate::components::video_row(ui, stage);
            crate::components::TopBar::layout(row, 0., 0.).back(ui, Color::WHITE);
        }
    }
}

fn error_description(blocks: &[Block]) -> &str {
    blocks
        .iter()
        .find_map(|b| match b {
            Block::Text(t) | Block::Empty(t) => Some(t.as_str()),
            Block::Row { meta, .. } => Some(meta.as_str()),
            _ => None,
        })
        .unwrap_or_default()
}
fn detail_error(ui: &mut Ui<'_>, error: &ErrorPanel, w: f32) -> f32 {
    let (title, hint, retry) = (&error.title, &error.hint, error.retry);
    let p = ui.p;
    let width = w.min(448.);
    let x = (w - width) * 0.5;
    let title = paragraph(ui, title, width - 50., 15., 1.45, true, p.ink);
    let hint = paragraph(ui, hint, width - 50., 13., 1.55, false, p.muted);
    let bh = if touch(ui) { 44. } else { 36. };
    let height = 66. + 32. + 12. + title.height() + 8. + hint.height() + 16. + bh;
    panel(ui, x, 40., width, height, 16., ui.p.line);
    ui.icon("info", w * 0.5 - 16., 73., 32., p.muted);
    let mut y = 117.;
    for para in [title, hint] {
        let pw = para.longest_line().min(width - 50.);
        y += paint_text(ui, &para, (w - pw) * 0.5, y, width - 50.) + 8.;
    }
    let label = if retry { "重试" } else { "返回上一页" };
    let bw = ui.measure(label, 14., false) + 34.;
    let left = (w - bw) * 0.5;
    pill(ui, left, y + 8., bw, bh, label, 14., false);
    ui.hit(
        left,
        y + 8.,
        bw,
        bh,
        if retry { Action::Refresh } else { Action::Back },
    );
    height + 80.
}

fn panel(ui: &mut Ui<'_>, x: f32, y: f32, w: f32, h: f32, radius: f32, border: Color) {
    let p = ui.p;
    crate::components::panel_shadow(ui, x, y, w, h, radius, false);
    ui.rect(x, y, w, h, radius, p.surface);
    ui.border(x, y, w, h, radius, border);
}

fn pill(ui: &mut Ui<'_>, x: f32, y: f32, w: f32, h: f32, label: &str, size: f32, bold: bool) {
    let p = ui.p;
    crate::components::pill(ui, Rect::from_xywh(x, y, w, h), p.soft, Some(p.line));
    ui.center(label, x, y, w, h, size, bold, p.ink);
}

fn skeleton(ui: &mut Ui<'_>, x: f32, mut y: f32, w: f32, lines: usize) -> f32 {
    for i in 0..lines {
        if i > 0 {
            y += 10.4;
        }
        let width = if lines > 1 && i == lines - 1 {
            w * 0.65
        } else {
            w
        };
        ui.rect(x, y, width, 12.8, 6., ui.p.soft);
        y += 12.8;
    }
    y
}

fn comment_skeleton_rows(ui: &mut Ui<'_>, x: f32, mut y: f32, w: f32, count: usize) -> f32 {
    let p = ui.p;
    let left = x + 44.;
    let body_w = (w - 44.).max(1.);
    for i in 0..count {
        ui.rect(x, y + 16., 32., 32., 16., p.soft);
        let name_w = (76. + (i % 3) as f32 * 18.).min(body_w * 0.55);
        ui.rect(left, y + 19., name_w, 12.5, 6., p.soft);
        ui.rect(left, y + 42., body_w, 12.8, 6., p.soft);
        ui.rect(left, y + 63., (body_w * 0.72).max(40.), 12.8, 6., p.soft);
        // Footer timestamp + action placeholders aligning with 44 dp comment_footer.
        ui.rect(left, y + 90., 68f32.min(body_w * 0.35), 11., 5.5, p.soft);
        let right = x + w;
        if body_w > 140. {
            ui.rect(right - 122., y + 89., 30., 13., 6.5, p.soft);
            ui.rect(right - 70., y + 89., 18., 13., 6.5, p.soft);
            ui.rect(right - 22., y + 89., 16., 13., 6.5, p.soft);
        }
        y += 112.;
        ui.rect(left, y, body_w, 0.7, 0., p.line);
        y += 1.;
    }
    y
}

fn label(
    ui: &mut Ui<'_>,
    text: &str,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    size: f32,
    bold: bool,
    color: Color,
) {
    if w > 0. && !text.is_empty() {
        ui.text(
            text,
            x,
            y + (h - size * 1.45) * 0.5,
            w,
            size,
            bold,
            color,
            1,
        );
    }
}

fn text_builder(
    ui: &Ui<'_>,
    size: f32,
    line: f32,
    bold: bool,
    color: Color,
    limit: Option<usize>,
) -> ParagraphBuilder {
    let mut style = TextStyle::new();
    style
        .set_font_families(crate::ui::FONT_FAMILIES)
        .set_locale("zh-CN")
        .set_font_size(size)
        .set_color(color)
        .set_height_override(true)
        .set_height(line)
        .set_half_leading(true);
    if bold {
        style.set_font_style(FontStyle::new(
            font_style::Weight::SEMI_BOLD,
            font_style::Width::NORMAL,
            font_style::Slant::Upright,
        ));
    }
    if line == 1.38 {
        style.set_letter_spacing(-0.015 * size);
    }
    let mut para = ParagraphStyle::new();
    para.set_text_style(&style)
        .set_letter_spacing_by_css_spec(true);
    if let Some(limit) = limit {
        para.set_max_lines(limit).set_ellipsis("…");
    }
    ParagraphBuilder::new(&para, ui.fonts.clone())
}

fn paragraph(
    ui: &Ui<'_>,
    text: &str,
    w: f32,
    size: f32,
    line: f32,
    bold: bool,
    color: Color,
) -> Paragraph {
    let _scope = lim_ui_core::profile::scope("DetailText");
    let mut para = text_builder(ui, size, line, bold, color, None)
        .add_text(text)
        .build();
    para.layout(w.max(1.));
    para
}

// Keep fractional advances when laying out adjacent flex items. Rounding
// each label up to a pixel shifts the entire row and can trigger early wraps.
fn advance(ui: &Ui<'_>, text: &str, size: f32, bold: bool) -> f32 {
    if text.is_empty() {
        return 0.;
    }
    let width = paragraph(ui, text, 1e6, size, 1.45, bold, ui.p.ink).longest_line();
    (width * 64.).round() / 64.
}

// Only cache numbers. Paragraphs, strings, actions and image bindings must
// always come from the current page. Keep at most 16 KiB of row measurements
// per UI thread, in traversal order, so appending a page preserves the prefix.
const MEASURE_LIMIT: usize = 1024;

#[derive(Default)]
struct Heights(Vec<(u64, f32)>);

impl Heights {
    fn in_band<T>(
        &mut self,
        index: usize,
        key: u64,
        visible: impl Fn(f32) -> bool,
        layout: impl FnOnce() -> (f32, T),
    ) -> (f32, Option<T>) {
        if let Some(&(saved, height)) = self.0.get(index)
            && saved == key
            && height.is_finite()
            && !visible(height)
        {
            return (height, None);
        }
        // A cold row uses its real shaping pass. Keep that same layout for
        // painting when visible, so a row is never shaped twice on a miss.
        let (height, run) = layout();
        if index < MEASURE_LIMIT {
            if index >= self.0.len() {
                self.0
                    .resize((index + 1).next_power_of_two(), (0, f32::NAN));
            }
            self.0[index] = (key, height);
        }
        (height, visible(height).then_some(run))
    }
}

thread_local! {
    static HEIGHTS: RefCell<Heights> = const { RefCell::new(Heights(Vec::new())) };
    // Lazily allocated by the UI thread only. Header badges, names, dates
    // and counts repeat across both replies and subsequent control frames.
    static ADVANCES: RefCell<Vec<(u64, f32)>> = const { RefCell::new(Vec::new()) };
    static LAST_SUBTITLE_CUE: RefCell<Option<(&'static str, usize)>> = const { RefCell::new(None) };
}

fn fingerprint(value: impl Hash) -> u64 {
    let mut hasher = DefaultHasher::new();
    value.hash(&mut hasher);
    hasher.finish()
}

fn list_advance(ui: &Ui<'_>, text: &str, size: f32, bold: bool) -> f32 {
    let key = fingerprint((text, size.to_bits(), bold));
    ADVANCES.with_borrow_mut(|slots| {
        const LIMIT: usize = 512;
        if slots.is_empty() {
            slots.resize(LIMIT, (0, f32::NAN));
        }
        // A short probe avoids shaping the same two colliding labels on
        // every frame. Eviction just falls back to the original measurement.
        let mut slot = key as usize % LIMIT;
        for i in 0..8 {
            let index = (slot + i) % LIMIT;
            let (saved, width) = slots[index];
            if width.is_nan() {
                slot = index;
                break;
            }
            if key == saved {
                return width;
            }
        }
        let width = advance(ui, text, size, bold);
        slots[slot] = (key, width);
        width
    })
}

// A lane can still have the old offset when a sort, filter or width
// change shortens its list. Ui::scroll clamps after measuring the content.
// In that case fill the missing part of the last window before presenting
// this frame. Never draw a straddling row or its hit targets twice.
struct RowBand {
    before: f32,
    index: usize,
}

impl RowBand {
    fn visible(&self, ui: &Ui<'_>, y: f32, height: f32) -> bool {
        y + height < self.before && ui.visible_band(y, height)
    }

    fn measure<T>(
        &self,
        ui: &Ui<'_>,
        index: usize,
        key: u64,
        y: f32,
        layout: impl FnOnce() -> (f32, T),
    ) -> (f32, Option<T>) {
        HEIGHTS.with_borrow_mut(|cache| {
            cache.in_band(index, key, |height| self.visible(ui, y, height), layout)
        })
    }
}

fn windowed_rows(ui: &mut Ui<'_>, mut draw: impl FnMut(&mut Ui<'_>, &mut RowBand) -> f32) -> f32 {
    let end = draw(
        ui,
        &mut RowBand {
            before: f32::INFINITY,
            index: 0,
        },
    );
    if let Some((id, top, height)) = ui.window
        && top > end
    {
        let original = ui.window;
        ui.window = Some((id, (end - height).max(0.), height));
        // visible_band includes one viewport above the requested offset.
        draw(
            ui,
            &mut RowBand {
                before: top - height,
                index: 0,
            },
        );
        ui.window = original;
    }
    end
}

fn paint_text(ui: &mut Ui<'_>, para: &Paragraph, x: f32, y: f32, w: f32) -> f32 {
    ui.paint(x, y, w, para.height(), |canvas| {
        para.paint(canvas, (0., 0.))
    });
    para.height()
}

// Blink uses integer font metrics and places the odd pixel of leading
// below the baseline. SkParagraph's default half-leading can put CJK text
// a pixel lower. Use the actual font run, preserving fractional CSS heights.
fn paint_lines(ui: &mut Ui<'_>, para: &Paragraph, x: f32, y: f32, w: f32, line_height: f32) -> f32 {
    if para.line_number() == 0 {
        return 0.;
    }
    let (_, metrics) = para.get_font_at(0).metrics();
    let ascent = -metrics.ascent.round();
    let descent = metrics.descent.round();
    let baseline = ascent + ((line_height - ascent - descent) * 0.5).floor();
    let dy = baseline - para.alphabetic_baseline().round();
    paint_text(ui, para, x, y + dy, w);
    layout_px(line_height) * para.line_number() as f32
}

fn line_label(
    ui: &mut Ui<'_>,
    text: &str,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    size: f32,
    line: f32,
    bold: bool,
    color: Color,
) {
    if w > 0. && !text.is_empty() {
        let mut para = text_builder(ui, size, line, bold, color, Some(1))
            .add_text(text)
            .build();
        para.layout(w.ceil());
        let height = size * line;
        paint_lines(ui, &para, x, y + (h - height) * 0.5, w, height);
    }
}

fn avatar(ui: &mut Ui<'_>, name: &str, url: &str, x: f32, y: f32, size: f32, font: f32) {
    crate::components::avatar(
        ui,
        x,
        y,
        size,
        url,
        crate::components::Avatar::Initial(name, font),
    );
}

// Additional Lucide paths not present in icons.rs (or filled variants for
// active Like/Star states), under the same @lucide/vue licenses as icons.rs.
#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "camelCase")]
enum Glyph {
    Like,
    Coins,
    Star,
    Erase,
    CornerDownRight,
    RepeatOne,
    Shuffle,
    Ordered,
    ArrowUp,
    ArrowDown,
}

fn glyph(ui: &mut Ui<'_>, kind: Glyph, x: f32, y: f32, size: f32, color: Color, filled: bool) {
    ui.paint(x,y,size,size,|canvas| {
        let c = AutoCanvasRestore::guard(canvas,true);
        c.scale((size/24.,size/24.));
        let mut pen = Paint::default();
        pen.set_anti_alias(true).set_color(color).set_stroke_width(1.5)
            .set_style(if filled { PaintStyle::StrokeAndFill } else { PaintStyle::Stroke })
            .set_stroke_cap(PaintCap::Round).set_stroke_join(PaintJoin::Round);
        macro_rules! draw {
            ($d:literal) => {{
                thread_local! { static SHAPE:Path = Path::from_svg($d).expect("valid interaction icon"); }
                SHAPE.with(|shape| { c.draw_path(shape,&pen); });
            }};
        }
        match kind {
            Glyph::Like => draw!(
                "M15 5.88 14 10h5.83a2 2 0 0 1 1.92 2.56l-2.33 8A2 2 0 0 1 17.5 22H4a2 2 0 0 1-2-2v-8a2 2 0 0 1 2-2h2.76a2 2 0 0 0 1.79-1.11L12 2a3.13 3.13 0 0 1 3 3.88Z M7 10v12"
            ),
            Glyph::Coins => {
                draw!("M13.744 17.736a6 6 0 1 1-7.48-7.48 M15 6h1v4 M6.134 14.768l.866-.5 2 3.464");
                c.draw_circle((16.,8.),6.,&pen);
            }
            Glyph::Star => draw!(
                "M11.525 2.295a.53.53 0 0 1 .95 0l2.31 4.679a2.123 2.123 0 0 0 1.595 1.16l5.166.756a.53.53 0 0 1 .294.904l-3.736 3.638a2.123 2.123 0 0 0-.611 1.878l.882 5.14a.53.53 0 0 1-.771.56l-4.618-2.428a2.122 2.122 0 0 0-1.973 0L6.396 21.01a.53.53 0 0 1-.77-.56l.881-5.139a2.122 2.122 0 0 0-.611-1.879L2.16 9.795a.53.53 0 0 1 .294-.906l5.165-.755a2.122 2.122 0 0 0 1.597-1.16z"
            ),
            Glyph::CornerDownRight => draw!("M15 10l5 5-5 5 M4 4v7a4 4 0 0 0 4 4h12"),
            Glyph::RepeatOne => {
                draw!("M17 2l4 4-4 4 M3 11v-1a4 4 0 0 1 4-4h14 M7 22l-4-4 4-4 M21 13v1a4 4 0 0 1-4 4H3 M11 10h1v4");
            }
            Glyph::Ordered => draw!("M11 5h10 M11 12h10 M11 19h10 M4 4h1v5 M4 9h2 M6.5 20H3.4c0-1 2.6-1.925 2.6-3.5a1.5 1.5 0 0 0-2.6-1.02"),
            Glyph::Shuffle => draw!("M18 14l4 4-4 4 M18 2l4 4-4 4 M2 18h1.973a4 4 0 0 0 3.3-1.7l5.454-8.6a4 4 0 0 1 3.3-1.7H22 M2 6h1.972a4 4 0 0 1 3.6 2.2 M22 18h-6.041a4 4 0 0 1-3.3-1.8l-.359-.45"),
            Glyph::ArrowUp => draw!("M5 12l7-7 7 7 M12 19V5"),
            Glyph::ArrowDown => draw!("M12 5v14 M19 12l-7 7-7-7"),
            Glyph::Erase => draw!("M8 5h12q2 0 2 2v10q0 2-2 2H8L2 12ZM12 9l6 6M18 9l-6 6"),
        }
    });
}

#[derive(Deserialize, Debug)]
pub(crate) struct Reading {
    #[serde(rename = "box")]
    rect: [f32; 4],
    viewport: [f32; 4],
    side: bool,
    pad: f32,
    inset: f32,
    parts: Vec<ReadingPart>,
    surface: bool,
}
#[derive(Deserialize, Debug)]
struct ReadingPart {
    name: String,
    gap: f32,
}

type Tab = Choice;

impl Watch<'_> {
    fn retry_supplement(&self, panel: &'static str) -> Action {
        let nonce = n(&self.extra["_retryHandled"]) + 1;
        local(json!({"kind":"retryPanel","panel":panel,"nonce":nonce}))
    }

    pub(crate) fn thread_widget(
        &self,
        ui: &mut Ui<'_>,
        [x, y, w, h]: [f32; 4],
        pad: f32,
        bottom: f32,
    ) {
        ui.scene.watch.remember(ui.offsets);
        self.thread_panel(ui, x, y, w, h, pad, bottom);
    }
    pub(crate) fn reply_widget(
        &self,
        ui: &mut Ui<'_>,
        [x, y, w, h]: [f32; 4],
        pad: f32,
        skeleton: bool,
    ) {
        ui.rect(x, y, w, h, 0., ui.p.surface);
        if skeleton {
            self.composer_placeholder(ui, x + pad, y + 8., w - 2. * pad, pad);
        } else {
            self.composer(ui, x + pad, y + 8., w - 2. * pad, pad);
        }
    }
    // Only measurement and native scroll bookkeeping cross sections. The TS
    // column mounts the sticky tab strip above the independently keyed list.
    pub(crate) fn measure_reading(
        &self,
        ui: &mut Ui<'_>,
        spec: &Reading,
        view: &crate::bindings::view::Mounted,
    ) {
        let [left, top, width, height] = spec.rect;
        let (wide, pad, safe_top) = (spec.side, spec.pad, spec.inset);
        let inner = (width - 2. * pad).max(1.);
        let scroll_h = spec.viewport[3];
        let active = self.plan.active.as_str();
        ui.scene.watch.remember(ui.offsets);
        let id = match (wide, active) {
            (true, "comments") => "watch-side-comments",
            (true, "queue") => "watch-side-queue",
            (true, "subtitles") => "watch-side-subtitles",
            (true, _) => "watch-side-browse",
            (false, "comments") => "watch-mobile-comments",
            (false, "queue") => "watch-mobile-queue",
            (false, "subtitles") => "watch-mobile-subtitles",
            _ => "watch-mobile-related",
        };

        ui.rect(
            left,
            top,
            width,
            height,
            0.,
            if spec.surface { ui.p.surface } else { ui.p.bg },
        );
        let mut subtitle_scroll = None;
        ui.reading_lane(id, view, spec.viewport, |ui| {
            let mut y = 0.;
            let mut end = 0.;
            let mut fold = 0.;
            for part in &spec.parts {
                let Some(&node) = view.outlets.get(&part.name) else {
                    ui.scene.error = Some(anyhow::anyhow!("detached reading widget"));
                    return 0.;
                };
                let parent = ui.scene.layer(ui.engine, node, width, scroll_h);
                ui.parent = parent;
                match part.name.as_str() {
                    "information" => {
                        let bg = ui.p.bg;
                        let header = ui.scene.watch.height;
                        ui.scene.add(
                            ui.engine,
                            parent,
                            Rect::from_wh(width, scroll_h),
                            lim_ui_core::VisualSpec {
                                hit: lim_ui_core::HitMode::IgnoreSubtree,
                                shape: lim_ui_core::Reactive::dynamic(
                                    [header.into()],
                                    move |ctx| {
                                        Ok(lim_ui_core::NodeShape::Rect(Rect::from_wh(
                                            width,
                                            *ctx.read(header)?,
                                        )))
                                    },
                                ),
                                content: vec![lim_ui_core::DrawOp::Shape {
                                    geometry: None,
                                    paint: lim_ui_core::Reactive::Static(crate::scene::fill(bg)),
                                    bounds: lim_ui_core::BoundsPolicy::Auto,
                                }],
                                ..Default::default()
                            },
                        );

                        ui.parent = ui.scene.add(
                            ui.engine,
                            parent,
                            Rect::from_xywh(pad, 0., inner, scroll_h),
                            lim_ui_core::VisualSpec {
                                hit: lim_ui_core::HitMode::PassThroughSelf,
                                ..Default::default()
                            },
                        );
                        y = self.info(ui, part.gap, inner, wide) + 10.;
                        if let Err(err) = ui.engine.set_slot(header, y) {
                            ui.scene.error = Some(err.into());
                        }
                        end = y;
                        if spec.surface {
                            fold = (y - safe_top).max(0.);
                            let pos = ui.scene.watch.mount(ui.offsets, id, active, fold);
                            if let Some((_, dy, _)) = ui.window.as_mut() {
                                *dy = pos;
                            }
                            end += 52.;
                        }
                    }
                    "tabs" => {
                        let mut tabs = self.plan.tabs.clone();
                        if let Some(tab) = tabs.iter_mut().find(|t| t.id == "comments") {
                            let total = self.total();
                            if total > 0 {
                                tab.count = count(total, true);
                            }
                        }
                        self.tabs_header(ui, &tabs, active, y, pad, inner);
                    }
                    kind => crate::tabs::body(ui, ui.discussion.map(|d| &d.tabs), |ui| {
                        let start = end + part.gap;
                        end = match kind {
                            "comments" => self.comment_list(ui, pad, start, inner),
                            "episodes" => self.queue_panel(ui, pad, start, inner),
                            "subtitles" => self.subtitle_panel(
                                ui,
                                pad,
                                start,
                                inner,
                                id,
                                fold,
                                &mut subtitle_scroll,
                            ),
                            "related" => self.related_list(ui, pad, start, inner),
                            _ => {
                                ui.scene.error = Some(anyhow::anyhow!("unknown reading widget"));
                                start
                            }
                        };
                    }),
                }
            }
            if spec.surface {
                (end + 24.).max(y + scroll_h - safe_top)
            } else {
                end + 24.
            }
        });
        let Some(&node) = view.outlets.get("topInset") else {
            return;
        };
        ui.parent = ui.scene.layer(ui.engine, node, ui.w, ui.h);
        if wide && safe_top > 0. {
            let fade = safe_top.min(6.);
            crate::chrome::fade_mask(
                ui,
                left,
                0.,
                width,
                (safe_top - fade).max(0.),
                fade,
                ui.p.bg,
            );
            ui.hit(left, 0., width, safe_top, Action::None);
        }
        if active == "queue" {
            ui.scene.reveal_episode(ui.engine, id, safe_top + 52.);
        } else {
            ui.scene.watch.inline_episode.reset();
        }
        if let Some(target_y) = subtitle_scroll {
            let reduced = ui.scene.reduced || ui.settings["reducedMotion"] == true;
            ui.scene.scroll(ui.engine, id, |state| {
                if state.is_dragging() {
                    return Ok(());
                }
                let clamped = target_y.clamp(0., state.max_offset()[1]);
                if (state.offset()[1] - clamped).abs() < 1. {
                    return Ok(());
                }
                if reduced {
                    state.jump_to([0., clamped])?;
                } else {
                    state.animate_to([0., clamped], 180., 27.)?;
                }
                Ok(())
            });
        }
    }
}

// VideoDetailView keeps all of this below the stage, also in playback mode.
impl Watch<'_> {
    fn info(&self, ui: &mut Ui<'_>, mut y: f32, w: f32, _desktop: bool) -> f32 {
        let p = ui.p;
        let title = self.hero.map_or("", |card| card.title.trim());
        let expanded = self.plan.expanded;
        if !title.is_empty() {
            let h = ui.text(
                title,
                0.,
                y,
                (w - 32.).max(1.),
                18.,
                true,
                p.ink,
                if expanded { 8 } else { 2 },
            );
            ui.icon(
                if expanded { "up" } else { "down" },
                w - 21.,
                y + 4.,
                18.,
                p.muted,
            );
            if let Some(patch) = &self.plan.expand {
                ui.hit(0., y - 6., w, (h + 10.).max(44.), local(patch.clone()));
            }
            y += h;
        } else {
            ui.rect(0., y + 3., w, 17., 7., p.soft);
            ui.rect(0., y + 28., w * 0.68, 17., 7., p.soft);
            y += 52.;
        }
        if self.loading {
            // 1:1 structural silhouette matching Watch::interactions height
            // (~126 dp touch / ~118 dp desktop below title) so loaded content
            // swaps in with zero vertical jump.
            y += 5.6;
            ui.rect(0., y + 3., (w * 0.56).min(196.), 13., 6., p.soft);
            y += 29. + 2.4;

            let row = 40.8;
            let cy = y + row * 0.5;
            ui.rect(0., cy - 18., 36., 36., 18., p.soft);
            let preview = &ui.route.params["tile"];
            let author = s(&preview["creator"]);
            let author = if author.is_empty() {
                self.hero
                    .and_then(|c| c.meta.split("  ·  ").next())
                    .unwrap_or("")
            } else {
                author
            };
            let follow_w = 76f32.min(w * 0.32);
            let name_w = (w - 46. - follow_w - 16.).max(48.);
            if !author.is_empty() {
                line_label(
                    ui,
                    author,
                    46.,
                    cy - 10.5,
                    name_w,
                    21.,
                    14.,
                    1.5,
                    true,
                    p.ink,
                );
            } else {
                ui.rect(46., cy - 7., name_w.min(112.), 14., 6., p.soft);
            }
            crate::components::pill(
                ui,
                Rect::from_xywh(w - follow_w, cy - 17., follow_w, 34.),
                p.soft,
                None,
            );

            let ay = y + row + 4.;
            let action_h = if touch(ui) { 44. } else { 36. };
            let more_w = if w <= 320. { 40. } else { action_h };
            let gap = if w <= 320. {
                4.
            } else if w <= 480. {
                5.6
            } else {
                8.
            };
            let slot_w = ((w - more_w - gap * 3.).max(60.) / 3.).min(108.);
            for i in 0..3 {
                let sx = i as f32 * (slot_w + gap);
                let pill_w = (slot_w * 0.72).clamp(44., 76.);
                ui.rect(
                    sx + (slot_w - pill_w) * 0.5,
                    ay + (action_h - 20.) * 0.5,
                    pill_w,
                    20.,
                    10.,
                    p.soft,
                );
            }
            ui.rect(
                w - more_w + (more_w - 20.) * 0.5,
                ay + (action_h - 20.) * 0.5,
                20.,
                20.,
                10.,
                p.soft,
            );
            y = (ay + action_h).max(y + row);
        } else if self.detail.is_object() {
            y = self.interactions(ui, y + 5.6, w);
            let staff = rows(&self.detail["staff"]);
            let show_staff = self.plan.staff;
            crate::components::disclosure(ui, "watch.staff", show_staff, |ui| {
                y = staff_strip(ui, staff, y + 10.4, w);
            });
            if self.plan.preview {
                y += 10.4;
                let h = 2. + 17.6 + 13. * 1.45;
                panel(ui, 0., y, w, h, 12., p.line);
                ui.icon("info", 15.4, y + (h - 15.2) * 0.5, 15.2, p.muted);
                label(
                    ui,
                    "大会员专享，当前试看前段",
                    38.6,
                    y,
                    w - 54.,
                    h,
                    13.,
                    false,
                    p.secondary,
                );
                y += h;
            }
            let resume = self.plan.resume.as_ref();
            crate::components::disclosure(ui, "watch.resume", resume.is_some(), |ui| {
                if let Some(prompt) = resume {
                    y = self.resume_bar(ui, y + 12., w, prompt);
                }
            });
            crate::components::disclosure(ui, "watch.description.card", expanded, |ui| {
                y = self.description(ui, y + 12., w);
            });
            let show_summary = self.plan.summary.show;
            crate::components::disclosure(ui, "watch.summary.card", show_summary, |ui| {
                y = self.summary(ui, y + 10.4, w);
            });
            if let Some(plan) = &self.plan.download {
                y = plan.paint(self, ui, y + 12., w);
            }
        } else {
            // Standalone host pages, e.g. a live stream without a video DTO.
            for block in self.blocks {
                if !matches!(block, Block::Hero(_)) {
                    y += ui.block(block, 0., y, w);
                }
            }
            return y;
        }
        y
    }

    fn part_duration(&self) -> u64 {
        self.parts
            .iter()
            .find(|p| p["id"] == self.extra["partId"])
            .map(|p| n(&p["durationMs"]))
            .filter(|d| *d > 0)
            .unwrap_or_else(|| n(&self.detail["durationMs"]))
    }

    fn button(&self, ui: &Ui<'_>, c: &Control) -> Button {
        let caption = c.label.replace("{time}", &timestamp(ui.position_ms / 1000));
        Button::new(caption, self.bind(ui, &c.click)).active(c.active)
    }

    fn bind(&self, ui: &Ui<'_>, click: &Click) -> Action {
        let d = self.detail;
        let video = &d["bvid"];
        let season = &d["pgc"]["seasonId"];
        match click {
            Click::None => Action::None,
            Click::Login => Action::Go(Route::root("login")),
            Click::Favorite => Action::Go(Route::new("favorites", json!({"pick":video}))),
            Click::Later => Action::Run("ui.detailLater", json!({"videoId":video,"aid":d["aid"]})),
            Click::Enqueue => Action::Run(
                "ui.enqueueAll",
                json!({"items":[{
                    "videoId":self.extra["videoId"],"partId":self.extra["partId"],
                    "title":d["title"],"authorName":d["creator"],"authorId":d["authorId"],
                    "coverId":d["coverResourceId"],"durationMs":self.part_duration()
                }]}),
            ),
            Click::Restart => self.play_at(0),
            Click::Download => Action::Run("player.more", json!("download")),
            Click::Patch { patch } => local(patch.clone()),
            Click::Detail { patch } => detail_change(ui.route, patch.clone()),
            Click::Share { url } => copy(url),
            Click::Progress { url } => copy(&format!("{url}{}", ui.position_ms / 1000)),
            Click::Interact {
                action,
                multiply,
                select_like,
            } => Action::Run(
                "video.interact",
                json!({
                    "videoId":video,"action":action,"multiply":multiply,"selectLike":select_like
                }),
            ),
            Click::Follow { follow } => Action::Run(
                "video.interact",
                json!({
                    "targetMid":d["authorId"],"action":if *follow {"follow"}else{"unfollow"}
                }),
            ),
            Click::Series { follow } => {
                Action::Run("pgc.follow", json!({"seasonId":season,"follow":follow}))
            }
            Click::Status { status } => Action::Run(
                "pgc.updateFollowStatus",
                json!({"seasonId":season,"status":status}),
            ),
            Click::Confirm { text, click } => {
                Action::Confirm(text.clone(), Box::new(self.bind(ui, click)))
            }
            Click::Menu { buttons } => {
                Action::Menu(buttons.iter().map(|c| self.button(ui, c)).collect())
            }
        }
    }

    fn interactions(&self, ui: &mut Ui<'_>, mut y: f32, w: f32) -> f32 {
        let p = ui.p;
        let d = self.detail;
        let pgc = &d["pgc"];
        let stats = &d["stats"];
        let controls = &self.plan.controls;
        let status = s(&pgc["publishStatus"])
            .split([',', '，', '·'])
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .collect::<Vec<_>>()
            .join(" · ");
        let rating = s(&pgc["ratingScore"]);
        let mut meta = vec![];
        let views = stats["view"].as_u64().unwrap_or_else(|| n(&d["playCount"]));
        if views > 0 {
            meta.push(format!("{}播放", count(views, false)));
        }
        if let Some(total) = stats["danmaku"]
            .as_u64()
            .or_else(|| d["danmakuCount"].as_u64())
        {
            meta.push(format!("{}弹幕", count(total, false)));
        }
        let published = n(&d["pubdate"]);
        if published > 0 {
            meta.push(date(published, false));
        } else if !status.is_empty() {
            meta.push(status.clone());
        }
        if !rating.is_empty() && !status.is_empty() {
            meta.push(format!("{rating}分"));
        }
        if !meta.is_empty() {
            line_label(
                ui,
                &meta.join(" · "),
                0.,
                y,
                w,
                19.,
                13.,
                1.45,
                false,
                p.muted,
            );
            y += 29.;
        }
        y += 2.4;

        let name = if s(&d["creator"]).is_empty() {
            s(&pgc["seasonTitle"])
        } else {
            s(&d["creator"])
        };
        let face = if s(&d["authorAvatar"]).is_empty() && pgc.is_object() {
            s(&d["coverResourceId"])
        } else {
            s(&d["authorAvatar"])
        };
        let kind = match n(&pgc["seasonType"]) {
            1 => "番剧",
            2 => "电影",
            3 => "纪录片",
            4 => "国创",
            5 => "电视剧",
            7 => "综艺",
            _ => "",
        };
        let subtitle = if status.is_empty() && !rating.is_empty() {
            format!("{rating}分")
        } else {
            status
        };
        let subtitle = [kind, subtitle.as_str()]
            .into_iter()
            .filter(|s| !s.is_empty())
            .collect::<Vec<_>>()
            .join(" · ");
        let follow = controls.follow.as_ref().map(|c| self.button(ui, c));
        let compact = w <= 480.;
        let small = w <= 320.;
        let stack = true;
        let large = touch(ui);
        let following = follow.as_ref().is_some_and(|btn| btn.active);
        let caret = pgc.is_object() && following;
        let follow_pad = if small {
            12.48
        } else if following {
            14.
        } else {
            16.
        };
        let follow_w = follow.as_ref().map_or(0., |btn| {
            advance(ui, &btn.label, 13., true)
                + 22.
                + 2. * follow_pad
                + if caret { 18.4 } else { 0. }
        });
        let follow_h: f32 = 34.;
        let text_w = advance(ui, name, 14., true)
            .max(advance(ui, &subtitle, 12., false))
            .min(224.);
        let reserve = if follow.is_some() { follow_w + 12. } else { 0. };
        let identity = (36. + 10. + text_w + 5.6).min((w - reserve).max(0.));

        let actions = controls.actions.each_ref().map(|c| {
            let glyph = c.icon.unwrap_or(Glyph::Star);
            let key = match glyph {
                Glyph::Like => "like",
                Glyph::Coins => "coin",
                _ => "favorite",
            };
            let total = n(&stats[key]);
            let title = if total > 0 {
                count(total, false)
            } else {
                c.label.clone()
            };
            (glyph, title, c.active, self.bind(ui, &c.click))
        });
        let h = if large { 44. } else { 36. };
        let more_w = if small { 40. } else { h };
        let (pad, icon_gap, size, gap) = if small {
            (8., 3.52, 12., 4.)
        } else if compact {
            (10., 4.48, 12.48, 5.6)
        } else {
            (14., 6.4, 13., 8.)
        };
        let outer_gap = if compact { 5.6 } else { 8. };
        let icon = if compact { 19. } else { 20. };
        let mut widths = actions
            .each_ref()
            .map(|(_, text, on, _)| advance(ui, text, size, *on) + icon + icon_gap + 2. * pad + 2.);
        let available = (w - more_w - outer_gap - gap * 2.).max(0.);
        let basis = widths.iter().sum::<f32>();
        if basis > available {
            for item in &mut widths {
                *item *= available / basis;
            }
        }
        let actions_w = widths.iter().sum::<f32>() + gap * 2. + outer_gap + more_w;
        let wrap = stack || identity + reserve + 16. + actions_w > w;
        let author_h = if follow.is_some() {
            follow_h.max(40.8)
        } else {
            40.8
        };
        let row = if wrap { author_h } else { author_h.max(h) };
        let cy = y + row * 0.5;
        avatar(ui, name, face, 0., cy - 18., 36., 13.44);
        let name_w = (identity - 51.6).max(0.);
        let ty = cy - if subtitle.is_empty() { 10.5 } else { 18.94 };
        line_label(ui, name, 46., ty, name_w, 21., 14., 1.5, true, p.ink);
        if !subtitle.is_empty() {
            line_label(
                ui,
                &subtitle,
                46.,
                ty + 22.28,
                name_w,
                15.6,
                12.,
                1.3,
                false,
                p.muted,
            );
        }
        if controls.author {
            if ui.hovered(0., cy - 20.4, identity, 40.8) {
                ui.rect(46., ty + 19., name_w, 1., 0., p.strong);
            }
            ui.hit(0., cy - 20.4, identity, 40.8, space(&d["authorId"]));
        }
        if let Some(btn) = follow {
            let x = if stack { w - follow_w } else { identity + 12. };
            let fy = cy - follow_h * 0.5;
            let hover = controls.enabled && ui.hovered(x, fy, follow_w, follow_h);
            let dim = |c: Color| {
                if !controls.enabled {
                    c.with_a((c.a() as f32 * 0.6).round() as u8)
                } else {
                    c
                }
            };
            let (background, color) = match (following, hover) {
                (true, true) => (p.hover, p.ink),
                (true, false) => (p.soft, p.secondary),
                (false, true) => (
                    Color::from(if p.dark { 0xffdcdfe4 } else { 0xff2a2d35 }),
                    p.on_cta,
                ),
                (false, false) => (p.cta, p.on_cta),
            };
            let background = dim(background);
            let color = dim(color);
            crate::components::pill(
                ui,
                Rect::from_xywh(x, fy, follow_w, follow_h),
                background,
                following.then(|| dim(if hover { p.strong } else { p.line })),
            );
            let start = x + follow_pad + 1.;
            let icon_name = if pgc.is_object() && following {
                "check"
            } else if pgc.is_object() {
                "heart"
            } else if following {
                "user-check"
            } else {
                "user-plus"
            };
            ui.icon(icon_name, start, cy - 7.2, 14.4, color);
            let tw = advance(ui, &btn.label, 13., true);
            line_label(
                ui,
                &btn.label,
                start + 20.,
                fy,
                tw,
                follow_h,
                13.,
                1.25,
                true,
                color,
            );
            if caret {
                ui.icon(
                    "down",
                    x + follow_w - follow_pad - 13.8,
                    cy - 6.4,
                    12.8,
                    color,
                );
            }
            if controls.enabled {
                ui.hit(x, cy - 22., follow_w, 44., btn.action);
            }
        }
        let ay = if wrap { y + row + 4. } else { cy - h * 0.5 };
        let mut x = if wrap { 0. } else { w - actions_w };
        for ((kind, text, on, action), width) in actions.into_iter().zip(widths) {
            let disabled = action == Action::None || self.disabled();
            let hover = !disabled && controls.enabled && ui.hovered(x, ay, width, h);
            let color = if on || hover { p.ink } else { p.secondary };
            let ink = if disabled {
                color.with_a(107)
            } else if !controls.enabled {
                color.with_a((color.a() as f32 * 0.6).round() as u8)
            } else {
                color
            };
            let icon_color = if on {
                if disabled {
                    p.accent.with_a(107)
                } else if !controls.enabled {
                    p.accent.with_a((p.accent.a() as f32 * 0.6).round() as u8)
                } else {
                    p.accent
                }
            } else {
                ink
            };
            let tw = advance(ui, &text, size, on).min((width - icon - icon_gap - 4.).max(0.));
            let left = x + (width - icon - icon_gap - tw) * 0.5;
            let iy = ay + (h - icon) * 0.5;
            match (kind, on) {
                (Glyph::Like, false) => ui.icon("thumb-up", left, iy, icon, icon_color),
                (Glyph::Star, false) => ui.icon("star", left, iy, icon, icon_color),
                _ => glyph(
                    ui,
                    kind,
                    left,
                    iy,
                    icon,
                    icon_color,
                    on && !matches!(kind, Glyph::Coins),
                ),
            }
            if tw > 0. {
                line_label(
                    ui,
                    &text,
                    left + icon + icon_gap,
                    ay,
                    tw,
                    h,
                    size,
                    1.25,
                    on,
                    ink,
                );
            }
            if !disabled && controls.enabled {
                ui.hit(x, ay, width, h, action);
            }
            x += width + gap;
        }
        let mx = if stack {
            w - more_w
        } else {
            x - gap + outer_gap
        };
        crate::components::icon_button(
            ui,
            Rect::from_xywh(mx, ay, more_w, h),
            "more",
            icon,
            p.secondary,
            Action::Menu(
                controls
                    .more
                    .iter()
                    .map(|item| self.button(ui, item))
                    .collect(),
            ),
        );
        (ay + h).max(y + row)
    }
}

fn staff_strip(ui: &mut Ui<'_>, staff: &[Value], y: f32, w: f32) -> f32 {
    let h = if touch(ui) { 44. } else { 40. };
    ui.hscroll("watch-staff", 0., y, w, h + 3.2, |ui| {
        let p = ui.p;
        let mut x = 0.;
        for member in staff {
            let name = s(&member["name"]);
            let role = s(&member["title"]);
            let text_w = ui
                .measure(name, 12.48, true)
                .max(ui.measure(role, 10.88, false))
                .min(104.);
            let width = 2. + 5.6 + 26. + 7.2 + text_w + 11.2;
            panel(ui, x, 1.6, width, h, h * 0.5, ui.p.line);
            let cy = 1.6 + h * 0.5;
            avatar(
                ui,
                name,
                s(&member["avatarUrl"]),
                x + 6.6,
                cy - 13.,
                26.,
                11.52,
            );
            let top = cy - if role.is_empty() { 7.8 } else { 14.648 };
            label(ui, name, x + 39.8, top, text_w, 15.6, 12.48, true, p.ink);
            label(
                ui,
                role,
                x + 39.8,
                top + 16.24,
                text_w,
                13.056,
                10.88,
                false,
                p.muted,
            );
            ui.hit(x, 1.6, width, h, space(&member["mid"]));
            x += width + 8.;
        }
        x + 16.
    });
    y + h + 3.2
}

// SkParagraph placeholders keep inline hit boxes on the same shaped lines as
// surrounding CJK text, including mixed-width punctuation and emoji.
// The cold measurement pass borrows the DTO. Construct action payloads
// only if this exact paragraph is going to be mounted in the viewport.
enum Jump {
    Time(u64),
    Video,
}

enum Inline<'a> {
    Chip(&'a str, f32, Jump),
    Mention(&'a str, f32, &'a Value),
    Emote {
        url: &'a str,
        side: f32,
        baseline: f32,
    },
}

struct Rich<'a> {
    text: Paragraph,
    spans: Vec<Inline<'a>>,
    links: Vec<(std::ops::Range<usize>, &'a str)>,
}

static TOKENS: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
    r#"(?i:https?://)[^\s　-〿一-鿿！-￯<>"'“”‘’]+|BV1[a-zA-Z0-9]{9}|(?i:av)[1-9][0-9]{3,11}|[0-9]{1,2}[:：][0-9]{2}[:：][0-9]{2}|[0-9]{1,3}[:：][0-9]{2}|\[[^\[\]\r\n]+\]|@[^\s@:：,，.。!！?？;；()（）\[\]【】<>"']+"#
).unwrap()
});
static VIDEO_URL: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
    r"(?i)^https?://(?:(?:www|m)\.)?bilibili\.com/(?:video/(BV1[a-z0-9]{9}|av[1-9][0-9]{3,11})|bangumi/play/((?:ep|ss)[1-9][0-9]*))(?:[/?#]|$)"
).unwrap()
});

// Match the URLs accepted by the native navigation handler. Other HTTP(S)
// links can still be copied without exposing them to an external application.
static BILI_EXTERNAL: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)^https://(?:(?:[a-z0-9-]+\.)*bilibili\.com|(?:www\.)?b23\.tv)(?:[/?#]|$)")
        .unwrap()
});

fn trim_web_link(raw: &str) -> &str {
    let mut unpaired = raw
        .matches(')')
        .count()
        .saturating_sub(raw.matches('(').count());
    raw.trim_end_matches(|ch| match ch {
        ')' if unpaired > 0 => {
            unpaired -= 1;
            true
        }
        '.' | ',' | ';' | ':' | '!' | '?' | ']' | '】' | '》' | '」' | '』' | '，' | '。'
        | '；' | '：' | '！' | '？' => true,
        _ => false,
    })
}

fn time_token(raw: &str, before: &str, after: &str) -> Option<u64> {
    let invalid_edge = |chars: &mut dyn Iterator<Item = char>| {
        matches!(chars.next(), Some(':' | '：'))
            && chars.next().is_some_and(|ch| ch.is_ascii_digit())
    };
    let word = |ch: char| ch.is_ascii_alphanumeric() || matches!(ch, '_' | '.');
    if before.ends_with('/')
        || before.ends_with(word)
        || after.starts_with(word)
        || invalid_edge(&mut before.chars().rev())
        || invalid_edge(&mut after.chars())
    {
        return None;
    }
    let mut parts = raw.rsplit([':', '：']);
    let sec = parts.next()?.parse::<u64>().ok()?;
    let min = parts.next()?.parse::<u64>().ok()?;
    let hours = parts.next();
    if sec >= 60 || hours.is_some() && min >= 60 {
        return None;
    }
    let hours = hours.unwrap_or("0").parse::<u64>().ok()?;
    Some((hours * 3600 + min * 60 + sec) * 1000)
}

// Width, text shaping and the failed-image fallback determine the message
// height. Identity, playback and interaction state affect the live hit nodes
// only. Do not invalidate unrelated rows just because one image failed.
fn message_key(item: &Value, width: f32, sub: bool, failed: impl Fn(&str) -> bool) -> u64 {
    let mut key = DefaultHasher::new();
    (
        "comment",
        width.to_bits(),
        sub,
        &item["message"],
        &item["mentions"],
    )
        .hash(&mut key);
    for emote in rows(&item["emotes"]) {
        let url = s(&emote["url"]);
        (
            &emote["text"],
            emote["size"] == 2,
            url.is_empty() || failed(url),
        )
            .hash(&mut key);
    }
    key.finish()
}

impl<'a> Rich<'a> {
    fn new(ui: &Ui<'_>, raw: &'a str, w: f32, comment: Option<&'a Value>, _sub: bool) -> Self {
        let size = if comment.is_some() { 15. } else { 13.5 };
        let large = touch(ui);
        let body = comment.is_none();
        let line = if !body {
            22. / 15.
        } else if large {
            1.95
        } else {
            1.65
        };
        let color = if body { ui.p.secondary } else { ui.p.ink };
        let mut builder = text_builder(ui, size, line, false, color, None);
        let mut spans = Vec::new();
        let mut links = Vec::new();
        // get_rects_for_range addresses the laid-out paragraph in UTF-16,
        // with one U+FFFC for each placeholder, while regex offsets are bytes.
        let mut units = 0;
        let mut cursor = 0;
        let word = |ch: char| ch.is_ascii_alphanumeric() || ch == '_';
        for token in TOKENS.find_iter(raw) {
            let before = &raw[..token.start()];
            let after = &raw[token.end()..];
            let mut end = token.end();
            let mut text = token.as_str();
            let mut font = if body { size * 0.86 } else { size * 0.82 };
            let (width, height, inline) = if let Some(name) = text.strip_prefix('@') {
                let Some(c) = comment else {
                    continue;
                };
                let mid = &c["mentions"][name];
                if n(mid) == 0 || before.ends_with(word) {
                    continue;
                }
                // .mention-jump inherits App.vue's 2.5rem button min-height.
                (
                    list_advance(ui, text, size, true),
                    40.,
                    Inline::Mention(text, size, mid),
                )
            } else if text.starts_with('[') {
                let Some(c) = comment else {
                    continue;
                };
                let Some(emoji) = rows(&c["emotes"]).iter().find(|e| e["text"] == text) else {
                    continue;
                };
                let url = s(&emoji["url"]);
                if url.is_empty() || ui.image_failed(url) {
                    // Shape .seg-emote-fallback as text so the next word (or
                    // another inline target) wraps at the new advance.
                    let plain = &raw[cursor..token.start()];
                    builder.add_text(plain);
                    let mut style = builder.peek_style();
                    style.set_color(ui.p.muted).set_font_size(size * 0.92);
                    builder.push_style(&style).add_text(text).pop();
                    units += plain.encode_utf16().count() + text.encode_utf16().count();
                    cursor = end;
                    continue;
                }
                let (em, mx, my, descent) = if emoji["size"] == 2 {
                    (2.35, 0.14, 0.12, 0.45)
                } else {
                    (1.35, 0.08, 0., 0.25)
                };
                let side = size * em;
                let height = side + 2. * my * size;
                let baseline = height - size * descent;
                (
                    side + 2. * mx * size,
                    height,
                    Inline::Emote {
                        url,
                        side,
                        baseline,
                    },
                )
            } else {
                let jump = if text.as_bytes()[0].is_ascii_digit() {
                    let Some(ms) = time_token(text, before, after) else {
                        continue;
                    };
                    if body {
                        font = size * 0.88;
                    }
                    Jump::Time(ms)
                } else {
                    if before.ends_with(word) {
                        continue;
                    }
                    if text.contains("://") {
                        text = trim_web_link(text);
                        end = token.start() + text.len();
                        let Some(captures) = VIDEO_URL.captures(text) else {
                            if body
                                && text.split_once("://").is_some_and(|(_, rest)| {
                                    !rest.starts_with('/') && !rest.is_empty()
                                })
                            {
                                let plain = &raw[cursor..token.start()];
                                units += plain.encode_utf16().count();
                                builder.add_text(plain);
                                let mut style = builder.peek_style();
                                style.set_color(ui.p.ink);
                                builder.push_style(&style).add_text(text).pop();
                                style.set_font_size(size * 0.78).set_color(ui.p.muted);
                                builder.push_style(&style).add_text(" ↗").pop();
                                let start = units;
                                units += text.encode_utf16().count() + 2;
                                links.push((start..units, text));
                                cursor = end;
                            }
                            continue;
                        };
                        text = captures
                            .get(1)
                            .or_else(|| captures.get(2))
                            .unwrap()
                            .as_str();
                    } else if after.starts_with(word) {
                        continue;
                    }
                    Jump::Video
                };
                let height = if !body {
                    22.4
                } else {
                    font * 1.45 + if large { 5.76 } else { 1.6 }
                };
                let width =
                    list_advance(ui, text, font, false) + if large && body { 16. } else { 15.36 };
                (width, height, Inline::Chip(text, font, jump))
            };
            if cursor < token.start() {
                let plain = &raw[cursor..token.start()];
                units += plain.encode_utf16().count();
                builder.add_text(plain);
            }
            let (alignment, offset) = match &inline {
                Inline::Emote { baseline, .. } => (PlaceholderAlignment::Baseline, *baseline),
                _ => (PlaceholderAlignment::Middle, 0.),
            };
            builder.add_placeholder(&PlaceholderStyle::new(
                width.min(w),
                height,
                alignment,
                TextBaseline::Alphabetic,
                offset,
            ));
            spans.push(inline);
            units += 1;
            cursor = end;
        }
        if cursor < raw.len() {
            builder.add_text(&raw[cursor..]);
        }
        let mut text = builder.build();
        text.layout(w.max(1.));
        Self { text, spans, links }
    }

    fn draw(self, ui: &mut Ui<'_>, watch: &Watch<'_>, x: f32, y: f32, w: f32) -> f32 {
        let p = ui.p;
        let h = paint_text(ui, &self.text, x, y, w);
        for (range, link) in self.links {
            let action = if BILI_EXTERNAL.is_match(link) {
                Action::Run("ui.openUrl", json!({"url":link}))
            } else {
                Action::Menu(vec![Button::new("复制链接", copy(link))])
            };
            for slot in
                self.text
                    .get_rects_for_range(range, RectHeightStyle::Tight, RectWidthStyle::Tight)
            {
                let r = slot.rect;
                ui.rect(x + r.left, y + r.bottom - 1., r.width(), 1., 0., p.strong);
                ui.hit(x + r.left, y + r.top, r.width(), r.height(), action.clone());
            }
        }
        for (slot, span) in self
            .text
            .get_rects_for_placeholders()
            .into_iter()
            .zip(self.spans)
        {
            let r = slot.rect;
            let (left, top, width, height) = (x + r.left, y + r.top, r.width(), r.height());
            match span {
                Inline::Emote { url, side, .. } => {
                    ui.emote_image(
                        url,
                        left + (width - side) * 0.5,
                        top + (height - side) * 0.5,
                        side,
                        side,
                        0.,
                    );
                }
                Inline::Chip(text, size, jump) => {
                    let action = match jump {
                        Jump::Time(ms) => watch.play_at(ms),
                        Jump::Video => {
                            let id = if text[..2].eq_ignore_ascii_case("BV") {
                                format!("BV{}", &text[2..])
                            } else {
                                text.to_ascii_lowercase()
                            };
                            if [
                                s(&watch.detail["bvid"]),
                                s(&watch.extra["videoId"]),
                                s(&ui.route.params["videoId"]),
                            ]
                            .iter()
                            .any(|v| v.eq_ignore_ascii_case(&id))
                            {
                                Action::None
                            } else {
                                Action::Go(Route::new("detail", json!({"videoId":id})))
                            }
                        }
                    };
                    ui.rect(left + 1.6, top, width - 3.2, height, 6., p.soft);
                    ui.center(text, left, top, width, height, size, false, p.ink);
                    if action != Action::None {
                        ui.hit(left, top, width, height, action);
                    }
                }
                Inline::Mention(text, size, mid) => {
                    let color = if p.dark {
                        p.accent
                    } else {
                        Color::from_rgb(189, 51, 93)
                    };
                    ui.center(text, left, top, width, height, size, true, color);
                    ui.hit(left, top, width, height, space(mid));
                }
            }
        }
        h
    }
}

fn description_caption(body: &str, open: bool) -> String {
    if open {
        return "简介".into();
    }
    let raw = body.split_whitespace().collect::<Vec<_>>().join(" ");
    if raw.is_empty() {
        return "简介".into();
    }
    let mut text = String::new();
    let mut units = 0;
    for c in raw.chars() {
        units += c.len_utf16();
        if units > 56 {
            text.push('…');
            break;
        }
        text.push(c);
    }
    text
}

// Shared accordion box from VideoDetailView and VideoAiSummaryPanel. The
// measured body height is used for the outer background before it is drawn.
fn accordion(
    ui: &mut Ui<'_>,
    y: f32,
    w: f32,
    title: &str,
    open: bool,
    body: f32,
    action: Action,
) -> (f32, f32) {
    let p = ui.p;
    let text = if open { "收起" } else { "展开" };
    let tw = advance(ui, text, 13., false);
    let width = w - 34. - layout_px(13.6) - tw;
    let mut heading = paragraph(ui, title, width, 13.44, 1.5, false, p.secondary);
    let line_height = layout_px(13.44 * 1.5);
    let content = heading.line_number() as f32 * line_height;
    let header = (content + layout_px(8.8) * 2.).max(44.);
    let inset = 1. + layout_px(3.2);
    let h = 2. * inset + header + if open { 8. + body + 12. } else { 0. };
    let hover = ui.hovered(0., y, w, h);
    panel(ui, 0., y, w, h, 12., if hover { p.strong } else { p.line });
    let top = y + inset;
    if ui.hovered(17., top, w - 34., header) {
        heading = paragraph(ui, title, width, 13.44, 1.5, false, p.ink);
    }
    paint_lines(
        ui,
        &heading,
        17.,
        top + (header - content) * 0.5,
        width,
        line_height,
    );
    line_label(
        ui,
        text,
        w - 17. - tw,
        top,
        tw,
        header,
        13.,
        1.5,
        false,
        p.muted,
    );
    ui.hit(17., top, w - 34., header, action);
    (top + header + 8., y + h)
}

impl Watch<'_> {
    fn description(&self, ui: &mut Ui<'_>, y: f32, w: f32) -> f32 {
        let p = ui.p;
        let open = self.plan.description;
        let raw = self.detail["description"].as_str().unwrap_or_default();
        let caption = description_caption(raw, open);
        let width = (w - 34.).max(1.);
        let body = (open && !raw.is_empty()).then(|| Rich::new(ui, raw, width, None, false));
        let mut height = body.as_ref().map_or(0., |b| b.text.height() + 3.2);
        let mut tags = vec![];
        let large = touch(ui);
        let tag_h = if large { 36. } else { 30. };
        let pad = if large { 13.8 } else { 12.52 };
        let mut x = 0.;
        let mut tag_y = 0.;
        let mut seen = std::collections::HashSet::new();
        if open {
            for tag in rows(&self.extra["tags"]) {
                let name = s(&tag["tagName"]);
                if name.is_empty() || !seen.insert(name.to_lowercase()) {
                    continue;
                }
                let tw =
                    (2. * pad + ui.measure("#", 12., false) + 2.4 + ui.measure(name, 12., false))
                        .min(width);
                if x > 0. && x + tw > width {
                    x = 0.;
                    tag_y += tag_h + 7.2;
                }
                tags.push((x, tag_y, tw, name));
                x += tw + 7.2;
                if tags.len() == self.plan.tag_limit {
                    break;
                }
            }
        }
        let tags_error = self.plan.tags_failed;
        let gap = if body.is_none() { 4. } else { 25. };
        if !tags.is_empty() {
            height += gap + tag_y + tag_h;
        } else if tags_error {
            height += gap + tag_h;
        }
        let (mut top, end) = accordion(
            ui,
            y,
            w,
            &caption,
            open,
            height + 12.,
            local(self.plan.toggle_description.clone()),
        );
        crate::components::disclosure(ui, "watch.description.body", open, |ui| {
            if let Some(rich) = body {
                top += 3.2;
                top += rich.draw(ui, self, 17., top, width);
                if !tags.is_empty() || tags_error {
                    ui.rect(17., top + 12., width, 1., 0., p.line);
                }
            }
            if tags_error && tags.is_empty() {
                ui.center(
                    "标签加载失败，点击重试",
                    17.,
                    top + gap,
                    width,
                    tag_h,
                    12.,
                    false,
                    p.muted,
                );
                ui.hit(17., top + gap, width, tag_h, self.retry_supplement("tags"));
            }
            for (left, dy, tw, name) in tags {
                let tx = 17. + left;
                let ty = top + gap + dy;
                crate::components::pill(
                    ui,
                    Rect::from_xywh(tx, ty, tw, tag_h),
                    p.soft,
                    Some(p.line),
                );
                let hash = ui.measure("#", 12., false);
                ui.center("#", tx + pad, ty, hash, tag_h, 12., false, p.muted);
                label(
                    ui,
                    name,
                    tx + pad + hash + 2.4,
                    ty,
                    tw - 2. * pad - hash - 2.4,
                    tag_h,
                    12.,
                    false,
                    p.secondary,
                );
                ui.hit(
                    tx,
                    ty,
                    tw,
                    tag_h,
                    Action::Go(Route::new("search", json!({"query":name}))),
                );
            }
        });
        end
    }

    fn summary(&self, ui: &mut Ui<'_>, y: f32, w: f32) -> f32 {
        let p = ui.p;
        let plan = &self.plan.summary;
        let open = plan.open;
        let toggle = self.bind(ui, &plan.toggle);
        let summary = &self.extra["summary"];
        let width = (w - 34.).max(1.);
        let mut lines = vec![];
        let mut dividers = vec![];
        let mut height = 0.;
        let mut retry = false;
        let pending = plan.pending;
        if open && !pending {
            let lead = s(&summary["summary"]);
            if !lead.is_empty() {
                let para = paragraph(ui, lead, width, 14., 1.65, false, p.secondary);
                lines.push((0., 2.4, None, para));
                height = lines[0].3.height() + 2.4;
            }
            for (i, entry) in rows(&summary["outline"]).iter().enumerate() {
                if i > 0 || height > 0. {
                    height += if i > 0 { 10.4 } else { 13.6 };
                    dividers.push(height);
                    height += if i > 0 { 11.4 } else { 13. };
                }
                for (idx, line) in std::iter::once(entry)
                    .chain(rows(&entry["partOutline"]))
                    .enumerate()
                {
                    let ms = n(&line["timestamp"]).saturating_mul(1000);
                    let clock = timestamp(ms);
                    let sub = idx > 0;
                    let tw = ui.measure(&clock, 12., true) + 16.4;
                    let x = tw + if sub { 8. } else { 8.8 };
                    let title = s(&line[if sub { "content" } else { "title" }]);
                    let para = if sub {
                        paragraph(ui, title, width - x, 13., 1.55, false, p.secondary)
                    } else {
                        paragraph(ui, title, width - x, 13.6, 1.45, true, p.ink)
                    };
                    height += if idx == 1 {
                        7.2
                    } else if sub {
                        6.4
                    } else {
                        0.
                    };
                    let h = para.height().max(26.);
                    lines.push((x, height, Some((clock, tw, ms, sub)), para));
                    height += h;
                }
            }
            if lines.is_empty() {
                retry = plan.retry;
                let msg = &plan.empty;
                let para = paragraph(
                    ui,
                    msg,
                    width - if retry { 78. } else { 0. },
                    13.,
                    1.55,
                    false,
                    p.muted,
                );
                height = 2.4 + para.height().max(if retry { 44. } else { 0. });
                lines.push((0., 2.4, None, para));
            }
        } else if pending {
            height = 3.2 + 59.2;
        }
        let (top, end) = accordion(ui, y, w, "AI 视频总结", open, height + 13.6, toggle);
        crate::components::disclosure(ui, "watch.summary.body", open, |ui| {
            if pending {
                skeleton(ui, 17., top + 3.2, width, 3);
            }
            for dy in dividers {
                ui.rect(17., top + dy, width, 1., 0., p.line);
            }
            for (left, dy, chip, para) in lines {
                if let Some((clock, tw, ms, sub)) = chip {
                    let ink = if p.dark {
                        p.accent
                    } else {
                        Color::from_rgb(189, 51, 93)
                    };
                    ui.rect(17., top + dy, tw, 26., 6., p.soft);
                    if !sub {
                        ui.border(17., top + dy, tw, 26., 6., p.line);
                    }
                    ui.center(&clock, 17., top + dy, tw, 26., 12., true, ink);
                    let extra = if touch(ui) { 8.8 } else { 0. };
                    ui.hit(
                        17.,
                        top + dy - extra,
                        tw,
                        26. + 2. * extra,
                        self.play_at(ms),
                    );
                }
                paint_text(ui, &para, 17. + left, top + dy, width - left);
            }
            if retry {
                let h = if touch(ui) { 44. } else { 32. };
                pill(ui, w - 83., top + 2.4, 66., h, "重试", 12.48, true);
                ui.hit(w - 83., top + 2.4, 66., h, self.retry_supplement("summary"));
            }
        });
        end
    }
}

impl Watch<'_> {
    fn resume_input(&self, ui: &Ui<'_>) -> Option<Value> {
        let first = self.parts.first()?;
        let p = &ui.route.params;
        let duration = |part: &Value| {
            let ms = n(&part["durationMs"]);
            if ms > 0 {
                ms
            } else {
                n(&self.detail["durationMs"])
            }
        };
        let clock = |id: &Value, ms: &Value| {
            let index = self.parts.iter().position(|part| n(&part["id"]) == n(id));
            json!({"index":index,"ms":n(ms).to_string(),"duration":duration(&self.parts[index.unwrap_or(0)]).to_string()})
        };
        let previous = &self.extra["resume"];
        let cloud = &self.extra["cloudProgress"];
        let pgc = &self.detail["pgc"];
        let mut remote = clock(&cloud["cid"], &cloud["positionMs"]);
        if remote["index"].is_null() {
            remote["index"] = json!(-1)
        }
        remote["finished"] = json!(cloud["finished"] == true);
        let mut local = clock(&previous["partId"], &previous["positionMs"]);
        if local["index"].is_null() {
            local["index"] = json!(0)
        }
        let input = json!({
            "dismissed":p["resumeDismissed"]==true,"explicitTime":!p["startMs"].is_null(),
            "explicitPart":n(&p["partId"])>0||n(&p["partNumber"])>0,
            "automatic":ui.settings["resumePlayback"]==true,"show":ui.settings["showResumePrompt"]==true,
            "sync":ui.settings["syncCloudHistory"]!=false,
            "watched":n(&previous["watchedAt"]).to_string(),
            "local":local,"cloud":remote,
            "episode":pgc.is_object().then(||json!({"ms":n(&pgc["lastTimeMs"]).to_string(),"duration":duration(first).to_string(),
                "finished":pgc["lastFinished"]==true,"same":n(&pgc["lastEpId"])!=0&&pgc["lastEpId"]==pgc["epId"]}))
        });
        Some(input)
    }

    fn resume_bar(&self, ui: &mut Ui<'_>, y: f32, w: f32, prompt: &Resume) -> f32 {
        let Some(part) = self.parts.get(prompt.index) else {
            return y;
        };
        let Ok(ms) = prompt.ms.parse::<u64>() else {
            return y;
        };
        let p = ui.p;
        let large = touch(ui);
        let small = ui.w <= 360.;
        let text = format!("{}{}", prompt.prefix, timestamp(ms));
        let bh = if large { 40. } else { 32. };
        let dismiss = if small { 36. } else { bh };
        let height = bh + if small { 14.8 } else { 16.4 };
        let size = if small { 12.48 } else { 13. };
        let bw = ui.measure(&prompt.label, size, true) + if small { 21.2 } else { 26. };
        let bx = w - if small { 7.4 } else { 9. } - dismiss - 4. - bw;
        let left = if small { 9.8 } else { 14.6 };
        let start = left + 14.4 + if small { 4.8 } else { 6.4 };
        let top = y + (height - bh) * 0.5;
        panel(ui, 0., y, w, height, 12., ui.p.line);
        ui.icon("history", left, y + (height - 14.4) * 0.5, 14.4, p.muted);
        label(
            ui,
            &text,
            start,
            y,
            bx - start - 8.,
            height,
            13.,
            false,
            p.secondary,
        );
        crate::components::pill(ui, Rect::from_xywh(bx, top, bw, bh), p.soft, None);
        ui.center(&prompt.label, bx, top, bw, bh, size, true, p.ink);
        ui.hit(
            bx,
            top,
            bw,
            bh,
            self.play_target(prompt.seek, ms, Some(&part["id"])),
        );
        let dx = bx + bw + 4.;
        crate::components::icon_button(
            ui,
            Rect::from_xywh(dx, top, dismiss, bh),
            "close",
            16.,
            p.muted,
            local(prompt.dismiss.clone()),
        );
        y + height
    }

    fn auto_next(&self, ui: &mut Ui<'_>, right: f32, y: f32) {
        let p = ui.p;
        let auto = self.plan.queue.auto;
        let tx = right - 40.;
        let tw = advance(ui, "连播", 12., false);
        let label_color = if ui.pending {
            p.muted.with_a((p.muted.a() as f32 * 0.6).round() as u8)
        } else {
            p.muted
        };
        ui.center("连播", tx - 7.2 - tw, y, tw, 44., 12., false, label_color);
        crate::components::switch_keyed(
            ui,
            "watch.autoNext",
            tx,
            y + 22.,
            auto,
            if ui.pending { 0.6 } else { 1. },
            false,
        );
        if let Some(t) = &self.plan.queue.toggle {
            ui.hit(
                tx - 7.2 - tw,
                y,
                47.2 + tw,
                44.,
                Action::Run(
                    if t.queue {
                        "queue.autoNext"
                    } else {
                        "settings.update"
                    },
                    t.patch.clone(),
                ),
            );
        }
    }
    fn related_list(&self, ui: &mut Ui<'_>, x: f32, mut y: f32, w: f32) -> f32 {
        let p = ui.p;
        let related = rows(&self.extra["related"]);
        if self.plan.related == "loading" {
            let text_x = x + 130.4;
            let text_w = (w - 130.4).max(1.);
            for _ in 0..5 {
                let top = y + 8.;
                ui.rect(x, top, 120., 67.5, 12., p.soft);
                ui.rect(text_x, top + 2., text_w, 13., 6., p.soft);
                ui.rect(text_x, top + 21., text_w * 0.78, 13., 6., p.soft);
                ui.rect(
                    text_x,
                    top + 46.,
                    (text_w * 0.56).min(132.),
                    11.,
                    5.5,
                    p.soft,
                );
                y += 87.5;
            }
            return y - 4.;
        }
        if self.plan.related == "retry" {
            return retry_panel(
                ui,
                x,
                y,
                w,
                "相关推荐加载失败",
                false,
                self.retry_supplement("related"),
            );
        }
        if related.is_empty() {
            ui.center("暂无相关推荐", x, y, w, 59.5, 13., false, p.muted);
            return y + 59.5;
        }
        let large = touch(ui);
        let pad = 0.;
        let left = x;
        let text_x = left + 130.4;
        let text_w = (w - pad * 2. - 130.4).max(1.);
        let dot = list_advance(ui, "·", 12., false);
        windowed_rows(ui, |ui, band| {
            let mut y = y;
            for (index, item) in related.iter().enumerate() {
                let top = y + 8.;
                let author = s(&item["creator"]);
                let views = format!("{}播放", count(n(&item["playCount"]), false));
                let aw = list_advance(ui, author, 12., false).min(144.).min(text_w);
                let vw = list_advance(ui, &views, 12., false);
                let wrap = aw + dot + 11.2 + vw > text_w;
                let open_author = n(&item["authorId"]) > 0;
                let mh = if open_author {
                    if large { 23.2 } else { 22.4 }
                } else {
                    16.8
                };
                let next_line = if wrap { mh + 2.4 } else { 0. };
                // Metadata may wrap under a two-line title on a narrow rail.
                let bottom =
                    |title_h: f32| (top + 67.5).max(top + title_h + 4.48 + next_line + mh) + 12.;
                let title_text = s(&item["title"]);
                let key = fingerprint(("related", title_text, text_w.to_bits(), large));
                let (title_h, title) = HEIGHTS.with_borrow_mut(|cache| {
                    cache.in_band(
                        index,
                        key,
                        |h| band.visible(ui, y, bottom(h) - y),
                        || {
                            let mut title = text_builder(ui, 13., 1.42, false, p.ink, Some(2))
                                .add_text(title_text)
                                .build();
                            title.layout(text_w);
                            let height = layout_px(13. * 1.42) * title.line_number() as f32;
                            (height.max(if large { 36. } else { 35.2 }), title)
                        },
                    )
                });
                let Some(title) = title else {
                    y = bottom(title_h);
                    continue;
                };
                let id = ["bvid", "id", "videoId"]
                    .into_iter()
                    .map(|k| s(&item[k]))
                    .find(|s| !s.is_empty())
                    .unwrap_or("");
                let cover = if !s(&item["coverResourceId"]).is_empty() {
                    s(&item["coverResourceId"])
                } else {
                    s(&item["coverUrl"])
                };
                let mut params = json!({"videoId":id,"tile":item,"authorId":item["authorId"]});
                if n(&item["partId"]) > 0 {
                    params["partId"] = item["partId"].clone();
                }
                let card = Card {
                    title: title_text.to_owned(),
                    cover: cover.into(),
                    meta: String::new(),
                    action: Action::Go(Route::new("detail", params)),
                    badge: timestamp(n(&item["durationMs"])),
                };
                if ui.hovered(left - 8., y, w - pad * 2. + 16., 83.5) {
                    ui.rect(left - 8., y, w - pad * 2. + 16., 83.5, 10., p.soft);
                }
                let bw = advance(ui, &card.badge, 11., false) + 11.2;
                let bh = 11. * 1.3 + 2.56;
                let mut text =
                    crate::ui::paragraph(&ui.fonts, &card.badge, 11., false, Color::WHITE, 1, true);
                let right = crate::scene::CoverBadge::new(
                    (bw, bh),
                    (4.8, 4.8),
                    5.,
                    Color::from_argb(199, 14, 15, 18),
                    |canvas| {
                        if let Ok(pic) = text.layout_and_record(bw.ceil()) {
                            canvas.translate((0., (bh - text.paragraph().height()) * 0.5));
                            canvas.draw_picture(&pic, None, None);
                        }
                    },
                );
                ui.decorated_cover(
                    &card,
                    Rect::from_xywh(left, top, 120., 67.5),
                    12.,
                    crate::scene::CoverDecor {
                        right,
                        border: p.line.with_a(20),
                        ..Default::default()
                    },
                );
                paint_lines(ui, &title, text_x, top, text_w, 13. * 1.42);
                let inset = if large { 4. } else { 2.4 };
                let meta_y = top + title_h + 4.48;
                if !id.is_empty() {
                    ui.hit(left, top, 120., 67.5, card.action.clone());
                    ui.hit(
                        text_x,
                        top - inset,
                        text_w,
                        title_h + inset * 2.,
                        card.action,
                    );
                }
                let target = if large { 44. } else { 40. };
                let hover =
                    open_author && ui.hovered(text_x, meta_y + (mh - target) * 0.5, aw, target);
                line_label(
                    ui,
                    author,
                    text_x,
                    meta_y,
                    aw,
                    mh,
                    12.,
                    1.4,
                    false,
                    if hover { p.ink } else { p.muted },
                );
                if open_author {
                    ui.hit(
                        text_x,
                        meta_y + (mh - target) * 0.5,
                        aw,
                        target,
                        space(&item["authorId"]),
                    );
                }
                let dot_x = if wrap { text_x } else { text_x + aw + 5.6 };
                ui.center(
                    "·",
                    dot_x,
                    meta_y + next_line,
                    dot,
                    mh,
                    12.,
                    false,
                    p.tertiary,
                );
                line_label(
                    ui,
                    &views,
                    dot_x + dot + 5.6,
                    meta_y + next_line,
                    vw,
                    mh,
                    12.,
                    1.4,
                    false,
                    p.muted,
                );
                y = bottom(title_h);
            }
            y
        }) - 4.
    }

    fn subtitle_panel(
        &self,
        ui: &mut Ui<'_>,
        x: f32,
        mut y: f32,
        w: f32,
        lane_id: &'static str,
        header_y: f32,
        auto_scroll: &mut Option<f32>,
    ) -> f32 {
        let tracks = &self.tracks;
        let p = ui.p;
        let large = touch(ui);
        if !tracks.primary.is_empty() {
            let h = if large { 44. } else { 32. };
            let count = tracks.lines.len();
            let active = tracks.active(ui.position_ms);
            let progress = if count == 0 {
                String::new()
            } else if let Some(i) = active {
                format!("{} / {count}", i + 1)
            } else {
                format!("共 {count} 句")
            };
            let tw = ui.measure(&progress, 11.52, false);
            let available = if tw > 0. { w - tw - 8. } else { w };
            let entries: Vec<_> = tracks
                .toggle
                .into_iter()
                .chain(tracks.primary)
                .map(|button| {
                    let toggle = matches!(button.action, Action::Run("tracks.subtitles", _));
                    let text = if toggle {
                        "关闭"
                    } else {
                        button.label.as_str()
                    };
                    let active = if toggle {
                        !button.active
                    } else {
                        button.active
                    };
                    crate::tabs::Entry::new(text, active, button.action.clone())
                })
                .collect();
            crate::tabs::pill_strip(
                ui,
                "watch.subtitles.tracks",
                "watch-track-tabs",
                x,
                y,
                available,
                h,
                &entries,
                13.,
            );
            label(ui, &progress, x + w - tw, y, tw, h, 11.52, false, p.muted);
            ui.rect(x, y + h + 7.2, w, 1., 0., p.line);
            y += h + 18.2;
            y = tracks.tools(ui, x, y, w);
            y = tracks.files(ui, x, y, w);
        }
        let mut end = y;
        crate::tabs::route_body(ui, "watch.subtitles.tracks", |ui| {
            end = self.subtitle_body(ui, x, y, w, lane_id, header_y, auto_scroll);
        });
        end
    }

    fn subtitle_body(
        &self,
        ui: &mut Ui<'_>,
        x: f32,
        mut y: f32,
        w: f32,
        lane_id: &'static str,
        header_y: f32,
        auto_scroll: &mut Option<f32>,
    ) -> f32 {
        let tracks = &self.tracks;
        let p = ui.p;
        let large = touch(ui);
        if self.loading || tracks.loading && tracks.lines.is_empty() {
            let row_h = if large { 46. } else { 42. };
            let size = if large { 44. } else { 38. };
            let cue_w = (w - 76.4 - size).max(48.);
            for i in 0..6 {
                let ratio = [0.86, 0.68, 0.92, 0.74, 0.82, 0.62][i];
                ui.rect(x + 12.2, y + (row_h - 12.) * 0.5, 43.2, 12., 6., p.soft);
                ui.rect(
                    x + 63.4,
                    y + (row_h - 13.) * 0.5,
                    cue_w * ratio,
                    13.,
                    6.5,
                    p.soft,
                );
                y += row_h + 3.2;
            }
            return y - 3.2;
        }
        if !tracks.lines.is_empty() {
            let filter = if tracks.lines.len() >= 15 {
                let (top, q) = list_filter(ui, x, y, w, "subtitles");
                y = top;
                q
            } else {
                String::new()
            };
            let active = tracks.active(ui.position_ms);
            let duration = self.part_duration();
            let queue = self.queue;
            let mut active_band: Option<(f32, f32)> = None;
            let view_h = ui.window.map_or(0., |(_, _, vh)| vh);
            y = windowed_rows(ui, |ui, band| {
                let mut y = y;
                let mut shown = false;
                for (i, cue) in tracks.lines.iter().enumerate() {
                    let caption = cue.text;
                    let ms = cue.start;
                    if !filter.is_empty()
                        && !caption.to_lowercase().contains(&filter)
                        && !cue.translation.to_lowercase().contains(&filter)
                    {
                        continue;
                    }
                    if shown {
                        y += 3.2;
                    }
                    shown = true;
                    let on = active == Some(i);
                    let size = if large { 44. } else { 38. };
                    let width = w - 76.4 - size;
                    // Constant font weight (400) prevents active-cue wrap jumps.
                    let key =
                        fingerprint(("cue", caption, cue.translation, width.to_bits(), large));
                    let (h, runs) = band.measure(ui, i, key, y, || {
                        let para = paragraph(
                            ui,
                            caption,
                            width,
                            13.5,
                            1.55,
                            false,
                            if on { p.ink } else { p.muted },
                        );
                        let second = (!cue.translation.is_empty()).then(|| {
                            paragraph(ui, cue.translation, width, 12., 1.45, false, p.muted)
                        });
                        let text_h =
                            para.height() + second.as_ref().map_or(0., |p| p.height() + 2.24);
                        (
                            2. + (text_h + 15.36).max(if large { 44. } else { 40. }),
                            (para, second),
                        )
                    });
                    if on {
                        active_band = Some((y, h));
                    }
                    let Some((para, second)) = runs else {
                        y += h;
                        continue;
                    };
                    let range = cue.range(duration);
                    let looping = range.is_some_and(|(a, b)| {
                        queue.a.is_some_and(|v| v.abs_diff(a) <= 250)
                            && queue.b.is_some_and(|v| v.abs_diff(b) <= 250)
                    });
                    if on || looping {
                        ui.rect(
                            x,
                            y,
                            w,
                            h,
                            10.,
                            if looping { p.accent.with_a(26) } else { p.soft },
                        );
                        ui.border(
                            x,
                            y,
                            w,
                            h,
                            10.,
                            if looping { p.accent.with_a(61) } else { p.line },
                        );
                    }
                    label(
                        ui,
                        &timestamp(ms),
                        x + 12.2,
                        y + 10.92,
                        43.2,
                        17.86,
                        11.52,
                        false,
                        if on { p.accent } else { p.muted },
                    );
                    paint_text(ui, &para, x + 63.4, y + 8.68, width);
                    if let Some(translation) = second {
                        paint_text(
                            ui,
                            &translation,
                            x + 63.4,
                            y + 8.68 + para.height() + 2.24,
                            width,
                        );
                    }
                    ui.hit(x + 1., y, w - size - 7.6, h, self.play_at(ms));
                    if self.plan.seek
                        && let Some((start, end)) = range
                    {
                        let bx = x + w - size - 1.;
                        crate::components::icon_button(
                            ui,
                            Rect::from_xywh(bx, y + (h - size) * 0.5, size, size),
                            "repeat",
                            14.72,
                            if looping { p.accent } else { p.muted },
                            if looping {
                                Action::Run("queue.loopClear", Value::Null)
                            } else {
                                Action::Run("queue.loopRange", json!({"startMs":start,"endMs":end}))
                            },
                        );
                    }
                    y += h;
                }
                if !shown {
                    if band.visible(ui, y, 56.) {
                        ui.center(
                            &format!("未找到包含「{filter}」的字幕"),
                            x,
                            y,
                            w,
                            56.,
                            13.,
                            false,
                            p.muted,
                        );
                    }
                    y += 56.;
                }
                y
            });
            if filter.is_empty()
                && view_h > 52.
                && let (Some(idx), Some((cue_y, _))) = (active, active_band)
            {
                let changed = LAST_SUBTITLE_CUE.with_borrow_mut(|last| {
                    if *last != Some((lane_id, idx)) {
                        *last = Some((lane_id, idx));
                        true
                    } else {
                        false
                    }
                });
                if changed {
                    *auto_scroll = Some((cue_y - 52. - (view_h - 52.) * 0.35).max(header_y));
                }
            }
            return y + 44.;
        }
        if let Some(open) = tracks.open {
            return y + ui.buttons(std::slice::from_ref(open), x, y, w);
        }
        let disabled = tracks.toggle.filter(|b| !b.active);
        let login = tracks.login && !self.authenticated(ui);
        let (text, button, action) = if let Some(toggle) = disabled {
            ("字幕已关闭", "开启字幕", toggle.action.clone())
        } else if login {
            (
                "登录后加载官方 / AI 字幕",
                "去登录",
                Action::Go(Route::root("login")),
            )
        } else if let Some(retry) = tracks.retry {
            ("字幕加载失败，请稍后重试", "重试", retry.action.clone())
        } else if tracks.toggle.is_some() {
            ("当前视频暂无字幕", "", Action::None)
        } else {
            (
                "",
                "字幕与歌词",
                Action::Run("player.more", json!("tracks")),
            )
        };
        y += 32.;
        if !text.is_empty() {
            ui.center(text, x + 16., y, w - 32., 20.15, 13., false, p.muted);
            y += 20.15;
        }
        if !button.is_empty() {
            if !text.is_empty() {
                y += 12.;
            }
            let h = if large { 44. } else { 36. };
            let bw = (ui.measure(button, 14., true) + 34.).min(w);
            let left = x + (w - bw) * 0.5;
            if login {
                crate::components::pill(ui, Rect::from_xywh(left, y, bw, h), p.cta, None);
                ui.center(button, left, y, bw, h, 14., true, p.on_cta);
            } else {
                pill(ui, left, y, bw, h, button, 14., true);
            }
            ui.hit(left, y, bw, h, action);
            y += h;
        }
        if tracks.primary.is_empty()
            && let Some(action) = tracks.import_action()
        {
            let height = if large { 44. } else { 36. };
            let label = "导入本地字幕 (.srt / .lrc)";
            let width = (ui.measure(label, 13., false) + 30.).min(w);
            y += 8.8;
            let left = x + (w - width) * 0.5;
            pill(ui, left, y, width, height, label, 13., false);
            ui.hit(left, y, width, height, action);
            y += height;
        }
        y + 32.
    }
}

struct Cue<'a> {
    text: &'a str,
    translation: &'a str,
    start: u64,
    end: Option<u64>,
}

impl Cue<'_> {
    // SubtitleLyricsPanel pads by 200 ms and enforces a 600 ms minimum.
    // A seek-only row cannot safely supply a loop end in a silent gap.
    fn range(&self, duration: u64) -> Option<(u64, u64)> {
        let start = self.start.saturating_sub(200);
        let end = self.end?.saturating_add(200);
        let end = if duration > 0 { end.min(duration) } else { end };
        Some((start, end.max(start.saturating_add(600))))
    }
}

fn lyric_op(action: &Action) -> &str {
    match action {
        Action::Run("tracks.lyrics", v) => s(&v["op"]),
        Action::Confirm(_, a) | Action::Input { submit: a, .. } => lyric_op(a),
        _ => "",
    }
}

// No catalog or chapter rows are accepted in the subtitle lane.
#[derive(Default)]
struct TrackPanel<'a> {
    toggle: Option<&'a Button>,
    primary: &'a [Button],
    secondary: &'a [Button],
    offsets: &'a [Button],
    open: Option<&'a Button>,
    lines: Vec<Cue<'a>>,
    imports: Vec<&'a Button>,
    export: Option<&'a Button>,
    remove: Option<&'a Button>,
    loading: bool,
    login: bool,
    retry: Option<&'a Button>,
}

impl<'a> TrackPanel<'a> {
    fn read(view: &'a crate::tracks::TrackView) -> Self {
        let caption = &view.captions;
        let mut panel = Self {
            toggle: view.general.iter().find_map(|b| match b {
                Block::Buttons(items) => items
                    .iter()
                    .find(|b| matches!(b.action, Action::Run("tracks.subtitles", _))),
                _ => None,
            }),
            loading: caption.loading,
            login: caption.login,
            retry: caption.retry.as_ref(),
            primary: &caption.primary,
            secondary: &caption.secondary,
            offsets: &caption.offsets,
            open: caption
                .offsets
                .iter()
                .find(|b| matches!(&b.action,Action::Run("tracks.lines",v) if v["page"]==0)),
            ..Default::default()
        };
        for b in &caption.rows {
            match b {
                Block::Buttons(buttons) => {
                    for button in buttons {
                        match lyric_op(&button.action) {
                            "file" | "paste" => panel.imports.push(button),
                            "export" => panel.export = Some(button),
                            _ => {}
                        }
                    }
                }
                Block::Row {
                    title,
                    action,
                    buttons,
                    ..
                } => match action {
                    Action::Run("player.seek", v) => panel.lines.push(Cue {
                        text: title,
                        translation: v["secondaryText"].as_str().unwrap_or_default(),
                        start: n(&v["ms"]),
                        end: v["endMs"].as_u64(),
                    }),
                    Action::Run("tracks.lyrics", _) => {
                        panel.remove = buttons.iter().find(|b| lyric_op(&b.action) == "remove")
                    }
                    _ => {}
                },
                _ => {}
            }
        }
        panel
    }

    fn active(&self, position: u64) -> Option<usize> {
        self.lines
            .iter()
            .rposition(|cue| cue.start <= position && cue.end.is_none_or(|end| position < end))
    }

    fn import_action(&self) -> Option<Action> {
        match self.imports.as_slice() {
            [] => None,
            [button] => Some(button.action.clone()),
            options => Some(Action::Menu(options.iter().copied().cloned().collect())),
        }
    }

    fn files(&self, ui: &mut Ui<'_>, x: f32, y: f32, w: f32) -> f32 {
        let p = ui.p;
        let h = if touch(ui) { 44. } else { 32. };
        let mut left = x;
        let mut any = false;
        for (text, action, danger) in [
            ("导入字幕", self.import_action(), false),
            ("导出字幕", self.export.map(|b| b.action.clone()), false),
            ("移除", self.remove.map(|b| b.action.clone()), true),
        ] {
            if let Some(action) = action {
                any = true;
                let width = ui.measure(text, 12., false) + 22.8;
                if danger {
                    left = x + w - width;
                }
                ui.rect(left, y, width, h, h * 0.5, p.soft);
                ui.border(left, y, width, h, h * 0.5, p.line);
                ui.center(
                    text,
                    left,
                    y,
                    width,
                    h,
                    12.,
                    false,
                    if danger { p.danger } else { p.secondary },
                );
                ui.hit(left, y, width, h, action);
                left += width + 6.4;
            }
        }
        if any {
            ui.rect(x, y + h + 5.6, w, 1., 0., p.line);
            y + h + 16.6
        } else {
            y
        }
    }

    fn tools(&self, ui: &mut Ui<'_>, x: f32, mut y: f32, w: f32) -> f32 {
        if self.secondary.is_empty() && self.offsets.len() < 3 {
            return y;
        }
        let p = ui.p;
        let large = touch(ui);
        let h = if large { 44. } else { 34. };
        let mut used = 0.;
        if !self.secondary.is_empty() {
            let label_text = self
                .secondary
                .iter()
                .find(|btn| btn.active)
                .filter(
                    |btn| !matches!(&btn.action,Action::Run("tracks.secondary",v) if v["track"].is_null()),
                )
                .map_or("关闭", |b| b.label.as_str());
            let bw = (ui.measure(label_text, 12., false) + 42.)
                .clamp(88., 168.)
                .min((w - 30.4).max(1.));
            label(ui, "双语", x, y, 24., h, 12., false, p.muted);
            let bx = x + 30.4;
            ui.rect(bx, y, bw, h, 10., p.soft);
            ui.border(bx, y, bw, h, 10., p.line);
            label(ui, label_text, bx + 11., y, bw - 39., h, 12., false, p.ink);
            ui.icon("down", bx + bw - 26., y + (h - 16.) * 0.5, 16., p.muted);
            ui.hit(bx, y, bw, h, Action::Menu(self.secondary.to_vec()));
            used = 30.4 + bw + 12.;
        }
        let mut bh = h;
        if let [earlier, reset, later, ..] = self.offsets {
            let ms = |b: &Button| match &b.action {
                Action::Run("tracks.offset", v) => v["ms"].as_i64().unwrap_or_default(),
                _ => 0,
            };
            let prev = ms(earlier);
            let next = ms(later);
            let offset = if next - prev < 1000 && prev < 0 {
                next - 500
            } else {
                prev + 500
            };
            let shifted = offset != 0;
            let seconds = if shifted {
                format!("{:+.1}s", offset as f32 / 1000.)
            } else {
                "0.0s".into()
            };
            let mw = (ui.measure(&seconds, 12., shifted) + 16.4).max(49.6);
            let width = 24. + 9.6 + 64. + mw;
            if used > 0. && used + width > w {
                y += h + 5.6;
                used = 0.;
            }
            bh = if large { 44. } else { 32. };
            let mut left = if used == 0. { x } else { x + w - width };
            label(ui, "偏移", left, y, 24., bh, 12., false, p.muted);
            left += 27.2;
            for (b, t, bw, enabled) in [
                (earlier, "−", 32., offset > prev),
                (reset, seconds.as_str(), mw, shifted),
                (later, "+", 32., offset < next),
            ] {
                let readout = bw == mw;
                let accent = readout && shifted;
                ui.rect(
                    left,
                    y,
                    bw,
                    bh,
                    bh * 0.5,
                    if accent { p.accent.with_a(26) } else { p.soft },
                );
                ui.border(
                    left,
                    y,
                    bw,
                    bh,
                    bh * 0.5,
                    if accent { p.accent.with_a(61) } else { p.line },
                );
                let color = if !enabled {
                    p.secondary.with_a(97)
                } else if accent {
                    p.accent
                } else {
                    p.secondary
                };
                ui.center(
                    t,
                    left,
                    y,
                    bw,
                    bh,
                    if readout { 12. } else { 14.4 },
                    accent,
                    color,
                );
                if enabled {
                    ui.hit(left, y, bw, bh, b.action.clone());
                }
                left += bw + 3.2;
            }
            if used > 0. {
                bh = bh.max(h);
            }
        }
        ui.rect(x, y + bh + 6.4, w, 1., 0., p.line);
        y + bh + 17.4
    }
}

fn retry_panel(
    ui: &mut Ui<'_>,
    x: f32,
    y: f32,
    w: f32,
    msg: &str,
    comments: bool,
    action: Action,
) -> f32 {
    let p = ui.p;
    let pad = if comments { 32. } else { 24. };
    let size = if comments { 14. } else { 13. };
    let h = if touch(ui) { 44. } else { 36. };
    let ty = y + pad;
    ui.center(msg, x, ty, w, size * 1.5, size, false, p.muted);
    let by = ty + size * 1.5 + if comments { 12. } else { 10.4 };
    let bw = 34. + 16. + 7.2 + ui.measure("重试", 14., false);
    let bx = x + (w - bw) * 0.5;
    crate::components::pill(ui, Rect::from_xywh(bx, by, bw, h), p.soft, Some(p.line));
    ui.icon("retry", bx + 17., by + (h - 16.) * 0.5, 16., p.ink);
    ui.center("重试", bx + 40.2, by, bw - 57.2, h, 14., false, p.ink);
    ui.hit(bx, by, bw, h, action);
    by + h + pad
}

// WatchQueuePanel lists flow in the owning scroll surface. Only the horizontal
// tab and season selectors have their own scroll offset.
fn episode_id(ep: &Value) -> String {
    if ep["isPgc"] == true && n(&ep["epId"]) > 0 {
        format!("ep{}", n(&ep["epId"]))
    } else {
        s(&ep["videoId"]).to_owned()
    }
}

impl Watch<'_> {
    fn current_episode(&self, ep: &Value) -> bool {
        let id = n(&self.detail["pgc"]["epId"]);
        if id > 0 && n(&ep["epId"]) > 0 {
            return id == n(&ep["epId"]);
        }
        let vid = s(&self.extra["videoId"]);
        !vid.is_empty() && (episode_id(ep) == vid || ep["videoId"] == vid)
    }

    fn queue_panel(&self, ui: &mut Ui<'_>, x: f32, mut y: f32, w: f32) -> f32 {
        let p = ui.p;
        let large = touch(ui);
        let plan = &self.plan.queue;
        let tabs = &plan.tabs;
        let season_count = plan.count.parse::<usize>().unwrap_or_default();
        let active = plan.active.as_str();
        let progress = plan.progress.clone();
        if tabs.len() > 1 {
            let h = if large { 44. } else { 32. };
            let compact = ui.w <= 380.;
            let labels: Vec<String> = tabs
                .iter()
                .map(|t| {
                    if compact || t.count.is_empty() {
                        t.title.to_owned()
                    } else {
                        format!("{} {}", t.title, t.count)
                    }
                })
                .collect();
            let entries: Vec<_> = tabs
                .iter()
                .zip(&labels)
                .map(|(t, text)| {
                    crate::tabs::Entry::new(
                        text,
                        active == t.id,
                        local(json!({"kind":"episodeTab","tab": t.id})),
                    )
                })
                .collect();
            crate::tabs::pill_strip(
                ui,
                "watch.queue.tabs",
                "watch-queue-tabs",
                x,
                y,
                w,
                h,
                &entries,
                if compact { 12.48 } else { 13. },
            );
            y += h + 5.6;
            ui.rect(x, y, w, 1., 0., p.line);
            y += 11.;
        } else if active != "season" {
            let (title, tail) = match active {
                "chapters" => ("视频章节", format!("共 {} 章", self.chapters.len())),
                "queue" => ("播放队列", progress.clone()),
                _ => ("分 P 列表", format!("共 {} P", self.parts.len())),
            };
            label(ui, title, x, y, w - 90., 27.4, 14., true, p.ink);
            let tw = ui.measure(&tail, 12., false);
            ui.center(&tail, x + w - tw, y, tw, 27.4, 12., false, p.muted);
            ui.rect(x, y + 33., w, 1., 0., p.line);
            y += 44.;
        }
        let mut end = y;
        crate::tabs::route_body(ui, "watch.queue.tabs", |ui| {
            end = self.queue_body(ui, x, y, w, active, season_count, tabs.len(), &progress);
        });
        end
    }

    fn queue_body(
        &self,
        ui: &mut Ui<'_>,
        x: f32,
        mut y: f32,
        w: f32,
        active: &str,
        season_count: usize,
        tab_count: usize,
        progress: &str,
    ) -> f32 {
        let p = ui.p;
        let large = touch(ui);
        let queue = self.queue;
        let list = match active {
            "season" => {
                let (top, section) = self.season_header(ui, x, y, w, season_count);
                y = top;
                section
            }
            "parts" => self.parts,
            "queue" => {
                y = self.queue_toolbar(ui, x, y, w, if tab_count > 1 { progress } else { "" });
                &[]
            }
            _ => self.chapters,
        };
        let count = if active == "queue" {
            queue.items.len()
        } else {
            list.len()
        };
        let mut end = y;
        let draw_list = |ui: &mut Ui<'_>, mut y: f32| {
            let query = if self.plan.queue.filter_min.is_some_and(|n| count >= n) {
                let (top, query) = list_filter(ui, x, y, w, active);
                y = top;
                query
            } else {
                String::new()
            };
            let mut shown = false;
            let chapter = self
                .chapters
                .iter()
                .rposition(|item| n(&item["fromMs"]) <= ui.position_ms);
            for i in 0..count {
                // The inline queue is already strongly typed. Only chapter and
                // episode payloads come from the native catalog.
                let entry = if active == "queue" {
                    queue.items.get(i)
                } else {
                    None
                };
                let item = list.get(i).unwrap_or(&Value::Null);
                let (title, duration) = match entry {
                    Some(row) => (row.title.as_str(), row.duration_ms),
                    None => (s(&item["title"]), n(&item["durationMs"])),
                };
                let time = if active == "chapters" {
                    timestamp(n(&item["fromMs"]))
                } else if duration > 0 || active == "parts" {
                    timestamp(duration)
                } else {
                    String::new()
                };
                let index = if active == "season" {
                    format!("{:02}", i + 1)
                } else {
                    (i + 1).to_string()
                };
                if !query.is_empty()
                    && !title.to_lowercase().contains(&query)
                    && !index.contains(&query)
                    && !time.contains(&query)
                    && !(active == "parts" && format!("p{index}").contains(&query))
                {
                    continue;
                }
                if shown {
                    y += 3.2;
                }
                shown = true;
                let (on, action) = match self.plan.queue.row {
                    RowAction::Time => (chapter == Some(i), self.play_at(n(&item["fromMs"]))),
                    RowAction::Episode => {
                        let params =
                            json!({"videoId":episode_id(item),"partId":item["partId"],"tile":item});
                        (
                            self.current_episode(item),
                            Action::Go(Route::new("detail", params)),
                        )
                    }
                    RowAction::Play => {
                        let Some(row) = entry else {
                            continue;
                        };
                        (
                            queue.selected == Some(i),
                            queue_action("queue.play", row, i),
                        )
                    }
                    RowAction::Part => {
                        let current = &self.extra["partId"];
                        let same = (!s(current).is_empty() && item["id"] == *current)
                            || (n(current) > 0 && n(&item["id"]) == n(current));
                        let mut params = self.plan.queue.part_patch.clone();
                        params["partId"] = item["id"].clone();
                        (same, detail_change(ui.route, params))
                    }
                };
                let h = match active {
                    "queue" => 53.2,
                    "chapters" => {
                        if large {
                            50.
                        } else {
                            46.
                        }
                    }
                    _ => {
                        if large {
                            48.
                        } else {
                            44.
                        }
                    }
                };
                if on && self.plan.queue.reveal && query.is_empty() {
                    ui.scene.watch.inline_episode.mark(
                        (
                            active,
                            s(&self.extra["videoId"]),
                            n(&self.extra["partId"]),
                            i,
                        ),
                        y,
                        h,
                    );
                }
                let hover = ui.hovered(x, y, w, h);
                if on || hover {
                    ui.rect(x, y, w, h, 10., p.soft);
                }
                if on {
                    ui.border(x, y, w, h, 10., p.line);
                }
                let text = if on || hover { p.ink } else { p.secondary };
                if let Some(row) = entry {
                    queue_row(ui, x, y, w, h, row, i, &self.plan.queue, on, &time, action);
                    y += h;
                    continue;
                }
                ui.hit(x, y, w, h, action);
                if active == "chapters" {
                    let tw = ui.measure(&time, 11.52, false);
                    let loop_w = if large { 44. } else { 36. };
                    label(ui, &time, x + 10.6, y, tw, h, 11.52, false, p.muted);
                    label(
                        ui,
                        title,
                        x + 19.4 + tw,
                        y,
                        w - tw - 34. - loop_w,
                        h,
                        13.,
                        on,
                        text,
                    );
                    let a = n(&item["fromMs"]);
                    let b = n(&item["toMs"]).max(a.saturating_add(self.plan.queue.min_loop));
                    let duration = self.part_duration();
                    let b = if duration > 0 { b.min(duration) } else { b };
                    let looping = queue
                        .a
                        .is_some_and(|ms| ms.abs_diff(a) <= self.plan.queue.tolerance)
                        && queue
                            .b
                            .is_some_and(|ms| ms.abs_diff(b) <= self.plan.queue.tolerance);
                    if self.plan.queue.looping {
                        let right = x + w - loop_w - 1.;
                        let loop_top = y + (h - loop_w) * 0.5;
                        let color = if looping {
                            p.accent
                        } else if ui.hovered(right, loop_top, loop_w, loop_w) {
                            ui.rect(right, loop_top, loop_w, loop_w, loop_w * 0.5, p.hover);
                            p.ink
                        } else if hover {
                            p.muted
                        } else {
                            p.muted
                                .with_a(if coarse_pointer(ui.settings) { 166 } else { 97 })
                        };
                        let action = if looping {
                            Action::Run("queue.loopClear", Value::Null)
                        } else {
                            Action::Run("queue.loopRange", json!({"startMs":a,"endMs":b}))
                        };
                        crate::components::icon_button(
                            ui,
                            Rect::from_xywh(right, loop_top, loop_w, loop_w),
                            "repeat",
                            14.72,
                            color,
                            action,
                        );
                    }
                } else {
                    label(
                        ui,
                        &index,
                        x + 11.4,
                        y,
                        26.4,
                        h,
                        12.,
                        on,
                        if on { p.accent } else { p.muted },
                    );
                    let tw = advance(ui, &time, 11.52, on);
                    let mut right = x + w - 11.4 - tw;
                    label(ui, &time, right, y, tw, h, 11.52, on, p.muted);
                    let badge = s(&item["badge"]).chars().take(4).collect::<String>();
                    if !badge.is_empty() {
                        let bw = ui.measure(&badge, 11., false) + 14.8;
                        right -= bw + if tw > 0. { 6.4 } else { 0. };
                        let top = y + (h - 19.41) * 0.5;
                        ui.rect(
                            right,
                            top,
                            bw,
                            19.41,
                            6.,
                            if on { p.surface } else { p.soft },
                        );
                        ui.border(right, top, bw, 19.41, 6., p.line);
                        ui.center(
                            &badge,
                            right,
                            top,
                            bw,
                            19.41,
                            11.,
                            false,
                            if on { p.secondary } else { p.muted },
                        );
                    }
                    label(ui, title, x + 45.8, y, right - x - 53.8, h, 13., on, text);
                }
                y += h;
            }
            if !shown && !query.is_empty() {
                let text = if active == "chapters" {
                    "未找到匹配的章节"
                } else {
                    "未找到匹配的分集"
                };
                ui.center(text, x, y, w, 52., 13., false, p.muted);
                y += 52.;
            }
            ui.rect(x, y + 12., w, 1., 0., p.line);
            y + 13.
        };
        if active == "season" {
            crate::tabs::route_body(ui, "watch.seasons", |ui| {
                end = draw_list(ui, y);
            });
        } else {
            end = draw_list(ui, y);
        }
        end
    }

    fn season_header(
        &self,
        ui: &mut Ui<'_>,
        x: f32,
        mut y: f32,
        w: f32,
        count: usize,
    ) -> (f32, &[Value]) {
        let p = ui.p;
        let pgc = &self.detail["pgc"];
        let seasons = rows(&pgc["seasons"]);
        let large = touch(ui);
        if self.plan.queue.seasons {
            let h = if large { 44. } else { 32. };
            let entries: Vec<_> = seasons
                .iter()
                .map(|season| {
                    let name = s(&season["seasonTitle"]);
                    let on = season["seasonId"] == pgc["seasonId"];
                    let id = format!("ss{}", n(&season["seasonId"]));
                    crate::tabs::Entry::new(
                        name,
                        on,
                        Action::Go(Route::new("detail", json!({"videoId": id}))),
                    )
                })
                .collect();
            crate::tabs::pill_strip(
                ui,
                "watch.seasons",
                "watch-seasons",
                x,
                y + 1.6,
                w,
                h,
                &entries,
                12.48,
            );
            ui.rect(x, y + h + 10.4, w, 1., 0., p.line);
            y += h + 18.6;
        }
        let Some(first) = self.sections.first() else {
            return (y, &[]);
        };
        let section = self.sections.get(self.plan.queue.section).unwrap_or(first);
        let episodes = || self.sections.iter().flat_map(|s| rows(&s["episodes"]));
        let pos = episodes().position(|ep| self.current_episode(ep));
        let tail = pos.map_or_else(
            || format!("共 {count} 集"),
            |i| format!("{} / {count}", i + 1),
        );
        let tw = advance(ui, &tail, 12., false);
        label(
            ui,
            s(&self.detail["season"]["title"]),
            x,
            y,
            w - tw - 12.,
            21.,
            14.,
            true,
            p.ink,
        );
        ui.center(&tail, x + w - tw, y, tw, 21., 12., false, p.muted);
        y += 26.6;
        let queue_enabled = self.plan.queue.enqueue;
        let show_controls = self.plan.queue.sections || queue_enabled;
        if !show_controls {
            ui.rect(x, y + 2., w, 1., 0., p.line);
            return (y + 10.2, rows(&section["episodes"]));
        }
        let h = if large { 44. } else { 36. };
        let ew = if queue_enabled {
            22.4 + 14.4 + 7.2 + advance(ui, "加入队列", 12., false)
        } else {
            0.
        };
        if self.plan.queue.sections {
            let label_for = |entry: &Value| {
                format!(
                    "{}（{}）",
                    s(&entry["title"]),
                    rows(&entry["episodes"]).len()
                )
            };
            let options = self
                .sections
                .iter()
                .map(|entry| {
                    Button::new(
                        label_for(entry),
                        local(json!({"kind":"section","id":entry["sectionId"]})),
                    )
                    .active(entry["sectionId"] == section["sectionId"])
                })
                .collect();
            // UiSelect's label, .65rem gap and .42rem chevron with .15rem
            // margins size the pill up to .season-section-select's 13rem cap.
            let label_text = label_for(section);
            let chrome = 2. * 14.6 + 10.4 + 6.72 + 2. * 2.4;
            let max_w = if queue_enabled { w - ew - 8. } else { w };
            let bw = (advance(ui, &label_text, 13., false) + chrome)
                .min(208.)
                .min(max_w);
            let hover = ui.hovered(x, y, bw, h);
            crate::components::pill(
                ui,
                Rect::from_xywh(x, y, bw, h),
                if hover { p.hover } else { p.soft },
                Some(if hover { p.strong } else { p.line }),
            );
            label(
                ui,
                &label_text,
                x + 14.6,
                y,
                bw - chrome,
                h,
                13.,
                false,
                p.ink,
            );
            ui.icon("down", x + bw - 29.96, y + (h - 19.2) * 0.5, 19.2, p.muted);
            ui.hit(x, y, bw, h, Action::Menu(options));
        }
        if queue_enabled {
            let left = x + w - ew;
            let hover = ui.hovered(left, y, ew, h);
            if hover {
                crate::components::pill(ui, Rect::from_xywh(left, y, ew, h), p.soft, None);
            }
            let color = if hover { p.ink } else { p.secondary };
            ui.icon("list-plus", left + 11.2, y + (h - 14.4) * 0.5, 14.4, color);
            label(
                ui,
                "加入队列",
                left + 32.8,
                y,
                ew - 44.,
                h,
                12.,
                false,
                color,
            );
            let items = episodes()
                .map(|ep| {
                    json!({
                        "videoId":episode_id(ep),"partId":ep["partId"],"title":ep["title"],
                        "authorName":self.detail["creator"],"authorId":self.detail["authorId"],
                        "coverId":ep["coverResourceId"],"durationMs":ep["durationMs"]
                    })
                })
                .collect::<Vec<_>>();
            if !items.is_empty() {
                ui.hit(
                    left,
                    y,
                    ew,
                    h,
                    Action::Run("ui.enqueueAll", json!({"items":items})),
                );
            }
        }
        ui.rect(x, y + h + 5.6, w, 1., 0., p.line);
        (y + h + 13.8, rows(&section["episodes"]))
    }

    fn queue_toolbar(&self, ui: &mut Ui<'_>, x: f32, y: f32, w: f32, progress: &str) -> f32 {
        let p = ui.p;
        let h = if touch(ui) { 44. } else { 36. };
        let queue = &self.plan.queue;
        let mode = (
            queue.label.as_str(),
            match queue.mode.as_str() {
                "loop" => None,
                "single" => Some(Glyph::RepeatOne),
                "shuffle" => Some(Glyph::Shuffle),
                _ => Some(Glyph::Ordered),
            },
        );
        let can_reorder = queue.reorder;
        let editing = queue.editing;
        let mut right = x + w;
        if queue.clear {
            let width = ui.measure("清空", 12., false) + 21.2;
            right -= width;
            ui.center("清空", right, y, width, h, 12., false, p.muted);
            ui.hit(right, y, width, h, Action::Run("queue.clear", Value::Null));
            right -= 4.;
        }
        if can_reorder {
            let text = if editing { "完成" } else { "排序" };
            let width = ui.measure(text, 12., editing) + 20.8;
            right -= width;
            if editing {
                crate::components::pill(ui, Rect::from_xywh(right, y, width, h), p.soft, None);
            }
            ui.center(
                text,
                right,
                y,
                width,
                h,
                12.,
                editing,
                if editing { p.ink } else { p.muted },
            );
            ui.hit(
                right,
                y,
                width,
                h,
                local(json!({"kind":"reorder","value":!editing})),
            );
            right -= 4.;
        }
        let mw = ui.measure(mode.0, 12., false) + 42.8;
        let left = right - mw;
        label(ui, progress, x, y, left - x - 8., h, 12., false, p.muted);
        if let Some(icon) = mode.1 {
            glyph(
                ui,
                icon,
                left + 10.6,
                y + (h - 14.4) * 0.5,
                14.4,
                p.muted,
                false,
            );
        } else {
            ui.icon("repeat", left + 10.6, y + (h - 14.4) * 0.5, 14.4, p.muted);
        }
        label(
            ui,
            mode.0,
            left + 32.2,
            y,
            mw - 42.8,
            h,
            12.,
            false,
            p.muted,
        );
        ui.hit(left, y, mw, h, Action::Run("queue.mode", Value::Null));
        ui.rect(x, y + h + 4.8, w, 1., 0., p.line);
        y + h + 13.
    }
}

fn queue_action(method: &'static str, item: &crate::queue::Item, index: usize) -> Action {
    Action::Run(
        method,
        json!({"index":index,"videoId":item.video_id,"partId":item.part_id}),
    )
}

fn queue_row(
    ui: &mut Ui<'_>,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    item: &crate::queue::Item,
    i: usize,
    plan: &QueuePlan,
    on: bool,
    time: &str,
    select: Action,
) {
    let p = ui.p;
    let size = if touch(ui) { 44. } else { 36. };
    let editing = plan.editing;
    let controls = if editing { size * 2. + 1.6 } else { size };
    let left = x + w - 1. - controls;
    // The desktop grip still reserves space before it becomes visible on hover.
    let start = if plan.reorder && !editing && !coarse_pointer(ui.settings) {
        x + 20.
    } else {
        x
    };
    let tw = ui.measure(time, 11.52, false);
    let text_w = left - start - 57. - tw;
    let title = &item.title;
    let author = &item.author_name;
    label(
        ui,
        &(i + 1).to_string(),
        start + 9.8,
        y,
        22.4,
        h,
        12.,
        on,
        if on { p.accent } else { p.muted },
    );
    label(
        ui,
        title,
        start + 40.2,
        y,
        text_w,
        if author.is_empty() { h } else { h - 18.8 },
        13.,
        on,
        p.ink,
    );
    label(
        ui,
        author,
        start + 40.2,
        y + 19.5,
        text_w,
        h - 19.5,
        11.52,
        false,
        p.muted,
    );
    label(ui, time, left - 8.8 - tw, y, tw, h, 11.52, false, p.muted);
    ui.hit(x, y, (left - x).max(0.), h, select);
    let iy = y + (h - 14.4) * 0.5;
    let inset = (size - 14.4) * 0.5;
    if editing {
        for (x, icon, enabled, method) in [
            (left, Glyph::ArrowUp, i >= plan.up_from, "queue.up"),
            (
                left + size + 1.6,
                Glyph::ArrowDown,
                i < plan.down_until,
                "queue.down",
            ),
        ] {
            glyph(
                ui,
                icon,
                x + inset,
                iy,
                14.4,
                if enabled { p.ink } else { p.ink.with_a(71) },
                false,
            );
            if enabled {
                ui.hit(
                    x,
                    y + (h - size) * 0.5,
                    size,
                    size,
                    queue_action(method, item, i),
                );
            }
        }
    } else {
        crate::components::icon_button(
            ui,
            Rect::from_xywh(left, y + (h - size) * 0.5, size, size),
            "close",
            14.4,
            p.muted,
            queue_action("queue.remove", item, i),
        );
    }
}

fn list_filter(ui: &mut Ui<'_>, x: f32, y: f32, w: f32, active: &str) -> (f32, String) {
    let (key, title) = match active {
        "subtitles" => ("subtitleFilter", "搜索字幕…"),
        "chapters" => ("chaptersFilter", "筛章节…"),
        "parts" => ("partsFilter", "筛分 P…"),
        _ => ("seasonFilter", "筛合集…"),
    };
    let p = ui.p;
    let query = s(&ui.route.params[key]).to_string();
    let h = if touch(ui) { 44. } else { 36. };
    crate::components::pill(ui, Rect::from_xywh(x, y, w, h), p.soft, Some(p.line));
    ui.icon("search", x + 13., y + (h - 14.08) * 0.5, 14.08, p.muted);
    let (caption, color) = if query.is_empty() {
        (title, p.muted)
    } else {
        (query.as_str(), p.ink)
    };
    label(ui, caption, x + 33.48, y, w - 82., h, 13., false, color);
    ui.hit(
        x,
        y,
        w,
        h,
        Action::Input {
            label: title.trim_end_matches('…').into(),
            initial: query.clone(),
            submit: Box::new(local(
                json!({"kind":"detailFilter","target":key,"value":"$input"}),
            )),
        },
    );
    if !query.is_empty() {
        ui.icon("close", x + w - 30., y + (h - 14.) * 0.5, 14., p.muted);
        ui.hit(
            x + w - h,
            y,
            h,
            h,
            local(json!({"kind":"detailFilter","target":key,"value":""})),
        );
    }
    (
        y + h + if active == "subtitles" { 8. } else { 7.2 },
        query.to_lowercase(),
    )
}

impl Watch<'_> {
    fn comment_target(&self) -> Value {
        let page = &self.extra["comments"];
        if !s(&page["oidStr"]).is_empty() {
            json!({"oidStr":page["oidStr"],"replyType":n(&page["replyType"]).max(1)})
        } else if self.detail.is_object() {
            json!({"videoId":self.detail["bvid"],"aid":self.detail["aid"]})
        } else {
            self.plan.discussion.target.clone()
        }
    }

    fn comment_list(&self, ui: &mut Ui<'_>, x: f32, mut y: f32, w: f32) -> f32 {
        let p = ui.p;
        let data = &self.extra["comments"];
        let discussion = &self.plan.discussion;
        let switching_sort = discussion.switching;
        let error = s(&self.extra["commentsError"]);
        let terminal = discussion.state == "closed";
        let large = touch(ui);
        if self.disabled() {
            ui.center("该剧集暂未开放评论", x, y, w, 160., 14., false, p.muted);
            return y + 160.;
        }
        if terminal {
            ui.rect(x, y, w, 115.8, 12., p.soft);
            ui.border(x, y, w, 115.8, 12., p.line);
            ui.icon(
                "message-circle",
                x + (w - 22.) * 0.5,
                y + 32.,
                22.,
                p.tertiary,
            );
            ui.center(error, x + 20., y + 62.8, w - 40., 21., 14., false, p.muted);
            return y + 115.8;
        }
        if discussion.state == "loading" {
            return comment_skeleton_rows(ui, x, y, w, 4);
        }
        if discussion.state == "retry" {
            return retry_panel(
                ui,
                x,
                y,
                w,
                "评论加载失败，请稍后重试。",
                true,
                self.retry_supplement("comments"),
            );
        }

        let mut seen = std::collections::HashSet::new();
        let items = || std::iter::once(&data["pinned"]).chain(rows(&data["items"]));
        let focus = discussion.focus.parse::<u64>().unwrap_or_default();
        let parent = ui.parent;
        let order = ui.scene.order.len();
        if switching_sort {
            ui.parent = ui.scene.add(
                ui.engine,
                parent,
                Rect::from_wh(ui.w, ui.h),
                lim_ui_core::VisualSpec {
                    hit: lim_ui_core::HitMode::IgnoreSubtree,
                    layer: Some(lim_ui_core::SaveLayerSpec {
                        opacity: lim_ui_core::Prop::Static(0.55),
                        ..Default::default()
                    }),
                    ..Default::default()
                },
            );
        }
        y = windowed_rows(ui, |ui, band| {
            seen.clear();
            let mut y = y;
            if focus > 0 {
                let focused_state = ui.discussion.and_then(|d| d.focused.as_ref());
                let located = focused_state
                    .and_then(|f| f.root.as_ref())
                    .filter(|item| n(&item["rpid"]) == focus || n(&item["rpid"]) > 0)
                    .or_else(|| items().find(|item| n(&item["rpid"]) == focus));
                let focus_loading = focused_state.is_some_and(|f| f.loading) && located.is_none();
                let focus_error = focused_state.and_then(|f| f.error.as_deref());
                let top = y;
                // Only pointer type affects .located-close-btn. Its width
                // remains 1.75rem on a narrow desktop window.
                let close = if coarse_pointer(ui.settings) {
                    36.
                } else {
                    28.
                };
                let height = close + 16.4;
                if band.visible(ui, top, height) {
                    let cx = x + w - 11.4 - close;
                    let cy = top + 8.2;
                    let hover = ui.hovered(cx, cy, close, close);
                    ui.rect(x, top, w, height, 12., p.soft);
                    ui.rect(x, top + height - 12., w, 12., 0., p.soft);
                    ui.rect(x, top + height - 1., w, 1., 0., p.line);
                    let color = if p.dark {
                        p.accent
                    } else {
                        Color::from_rgb(189, 51, 93)
                    };
                    glyph(
                        ui,
                        Glyph::CornerDownRight,
                        x + 13.,
                        cy + (close - 14.) * 0.5,
                        14.,
                        color,
                        false,
                    );
                    label(ui, "定位评论", x + 32.6, cy, 48., close, 12., true, p.ink);
                    label(
                        ui,
                        "· 来自消息通知",
                        x + 86.2,
                        cy,
                        cx - x - 94.2,
                        close,
                        11.52,
                        false,
                        p.muted,
                    );
                    let inset = (close - 15.) * 0.5;
                    ui.icon(
                        "close",
                        cx + inset,
                        cy + inset,
                        15.,
                        if hover { p.ink } else { p.muted },
                    );
                    ui.hit(
                        cx,
                        cy,
                        close,
                        close,
                        Action::Run("watch.dismissFocus", Value::Null),
                    );
                }
                y += height + 4.;
                if let Some(item) = located {
                    y = self.comment(ui, x + 14.6, y, w - 29.2, item, 0, band);
                    seen.insert(n(&item["rpid"]));
                    seen.insert(focus);
                } else if focus_loading {
                    y = comment_skeleton_rows(ui, x + 14.6, y, (w - 29.2).max(1.), 1);
                } else if let Some(err) = focus_error {
                    let missing = err.contains("删除") || err.contains("不可见");
                    if band.visible(ui, y, 44.) {
                        ui.center(
                            err,
                            x + 14.,
                            y,
                            w - if missing { 28. } else { 92. },
                            44.,
                            13.,
                            false,
                            p.muted,
                        );
                        if !missing {
                            let bw = 64.;
                            let bx = x + w - bw - 12.;
                            pill(ui, bx, y + 6., bw, 32., "重试", 12.5, true);
                            ui.hit(bx, y, bw, 44., Action::Run("watch.retryFocus", Value::Null));
                        }
                    }
                    y += 44.;
                } else {
                    if band.visible(ui, y, 40.) {
                        let mut target = self.comment_target();
                        target["root"] = json!(focus);
                        ui.center(
                            "查看全部回复",
                            x + 12.,
                            y,
                            w - 24.,
                            40.,
                            13.,
                            false,
                            p.secondary,
                        );
                        ui.hit(
                            x + 12.,
                            y,
                            w - 24.,
                            40.,
                            Action::Run("watch.thread", json!({"payload":target})),
                        );
                    }
                    y += 40.;
                }
                y += 9.;
                if band.visible(ui, top, y - top) {
                    ui.border(x, top, w, y - top, 12., p.strong);
                }
                y += 17.6;
            }
            for item in items() {
                let rpid = n(&item["rpid"]);
                if rpid > 0 && seen.insert(rpid) {
                    y = self.comment(ui, x, y, w, item, 0, band);
                    if band.visible(ui, y, 1.) {
                        ui.rect(x + 44., y, w - 44., 0.7, 0., p.line);
                    }
                    y += 1.;
                }
            }
            y
        });
        if switching_sort {
            ui.parent = parent;
            ui.scene.order.truncate(order);
            return y;
        }
        if discussion.more != "end" {
            let change = Action::Run(
                "ui.comments",
                json!({"commentNext":data["next"],"commentOffset":data["nextOffset"]}),
            );
            if discussion.more == "retry" {
                // An append failure belongs under the previous rows. Retry
                // the same opaque cursor instead of refreshing the video.
                y += 16.;
                let bw = advance(ui, "重试加载", 13., true) + 30.;
                let bh: f32 = if large { 44. } else { 36. };
                let msg = paragraph(
                    ui,
                    "评论加载失败，请稍后重试。",
                    w - bw - 8.,
                    13.,
                    1.45,
                    false,
                    p.danger,
                );
                let height = bh.max(msg.height());
                paint_text(ui, &msg, x, y + (height - msg.height()) * 0.5, w - bw - 8.);
                let by = y + (height - bh) * 0.5;
                pill(ui, x + w - bw, by, bw, bh, "重试加载", 13., true);
                ui.hit(x + w - bw, by, bw, bh, change);
                y += height;
            } else {
                y = comment_skeleton_rows(ui, x, y, w, 1);
            }
        } else if seen.is_empty() {
            ui.center("暂无评论，来抢个沙发吧", x, y, w, 160., 14., false, p.muted);
            y += 160.;
        } else {
            let end = paragraph(ui, "没有更多评论了", w, 12., 1.5, false, p.tertiary);
            paint_lines(
                ui,
                &end,
                x + (w - end.longest_line()) * 0.5,
                y + 13.6,
                w,
                18.,
            );
            y += 31.6;
        }
        y
    }

    fn comment(
        &self,
        ui: &mut Ui<'_>,
        x: f32,
        mut y: f32,
        w: f32,
        item: &Value,
        root: u64,
        band: &mut RowBand,
    ) -> f32 {
        let p = ui.p;
        let sub = root > 0;
        let name = s(&item["memberName"]);
        let badges = ui.settings["showCommentBadges"] == true;
        let (pad, inset, diameter, gap) = (16., 0., 32., 12.);
        let left = x + inset + diameter + gap;
        let width = (x + w - inset - left).max(1.);
        y += pad;
        let show_author = band.visible(ui, y, diameter);
        let level = if badges { n(&item["memberLevel"]) } else { 0 };
        let has_tags = level > 0 || item["isUp"] == true || item["isPinned"] == true;
        let mut dx = if show_author || has_tags {
            list_advance(ui, name, 13., true).min(width)
        } else {
            0.
        };
        if show_author {
            avatar(
                ui,
                name,
                s(&item["memberAvatar"]),
                x + inset,
                y,
                diameter,
                11.84,
            );
            label(ui, name, left, y, dx, 21.6, 13., true, p.muted);
            let author = space(&item["memberMid"]);
            if author != Action::None {
                ui.hit(x + inset, y, diameter, diameter, author.clone());
                ui.hit(left, y, dx, 21.6, author);
            }
        }
        let level_text = if level > 0 {
            format!("LV{level}")
        } else {
            String::new()
        };
        for (tag, show) in [
            ("UP", item["isUp"] == true),
            ("置顶", item["isPinned"] == true),
            (level_text.as_str(), level > 0),
        ] {
            if !show {
                continue;
            }
            let lv = tag.starts_with("LV");
            let pin = tag == "置顶";
            let bw = list_advance(ui, tag, 11., !lv)
                + if lv {
                    10.24
                } else if pin {
                    14.16
                } else {
                    12.16
                };
            let bh = if lv {
                16.45
            } else if pin {
                18.77
            } else {
                16.77
            };
            if dx + 5.6 + bw > width {
                dx = 0.;
                y += 27.2;
            } else {
                dx += 5.6;
            }
            let by = y + (21.6 - bh) * 0.5;
            if band.visible(ui, by, bh) {
                ui.rect(left + dx, by, bw, bh, 6., p.soft);
                if pin {
                    ui.border(left + dx, by, bw, bh, 6., p.line);
                }
                ui.center(
                    tag,
                    left + dx,
                    by,
                    bw,
                    bh,
                    11.,
                    !lv,
                    if lv { p.muted } else { p.secondary },
                );
            }
            dx += bw;
        }
        y += 24.;
        let key = message_key(item, width, sub, |url| ui.image_failed(url));
        let line_height = 22.;
        let (height, rich) = band.measure(ui, band.index, key, y, || {
            let raw = item["message"].as_str().unwrap_or_default();
            let rich = Rich::new(ui, raw, width, Some(item), sub);
            let height = if rich.spans.is_empty() {
                layout_px(line_height) * rich.text.line_number() as f32
            } else {
                rich.text.height()
            };
            (height, rich)
        });
        band.index += 1;
        if let Some(rich) = rich {
            if rich.spans.is_empty() {
                paint_lines(ui, &rich.text, left, y, width, line_height);
            } else {
                rich.draw(ui, self, left, y, width);
            }
        }
        y += height;
        y += crate::social_ui::comment_pictures(ui, item, left, y, width, band.before);
        if item["upLiked"] == true {
            y += 5.6;
            if band.visible(ui, y, 19.392) {
                let note = "UP 觉得很赞";
                let tw = list_advance(ui, note, 11.52, false);
                crate::components::pill(
                    ui,
                    Rect::from_xywh(left, y, tw + 32., 19.392),
                    p.soft,
                    None,
                );
                ui.icon("heart", left + 8., y + 3.936, 11.52, p.accent);
                ui.center(note, left + 24., y, tw, 19.392, 11.52, false, p.muted);
            }
            y += 19.392;
        }
        y = self.comment_footer(ui, left, y, width, item, root, band);
        if !sub && !ui.discussion.is_some_and(|d| d.thread.is_some()) {
            y = self.previews(ui, left, y, width, item, band);
        }
        y + 4.
    }
}

/// Drive the production widgets and inspect their actual hit bindings. No
/// second button list is synthesized in the fixture loader.
#[cfg(test)]
pub(crate) fn widget_targets(page: &Page, route: &Route) -> Vec<Action> {
    widget_targets_after(page, route, &[])
}

#[cfg(test)]
pub(crate) fn widget_targets_after(page: &Page, route: &Route, intents: &[&Action]) -> Vec<Action> {
    let images = crate::images::Images::new(tokio::runtime::Handle::current()).unwrap();
    let mut engine = lim_ui_core::UiEngine::new();
    let mut scene = crate::scene::Scene::new(&mut engine, lim_ui_core::ViewportId(0)).unwrap();

    let parent = scene.layer(&mut engine, scene.root, 390., 844.);
    let mut ui = Ui {
        window: None,
        parent,
        fonts: scene.fonts.clone(),
        engine: &mut engine,
        scene: &mut scene,
        images: &images,
        mouse: None,
        offsets: &mut Default::default(),
        p: crate::ui::Palette::new(false),
        w: 390.,
        h: 844.,
        route,
        settings: &page.extra["settings"],
        following: None,
        discussion: None,
        auth: &page.extra["auth"],
        loading: false,
        pending: false,
        appending: false,
        position_ms: 0,
        draft: "",
        editing: false,
        preedit: "",
        select_all: false,
        cursor: 0,
    };

    if route.name == "groups" {
        use crate::bindings::view::{Composition, Row};
        use crate::social_ui as social;
        let program = ui.scene.script.program();
        let input = json!({"route":"groups","w":390,"h":844,"params":{},"snapshot":{"community":social::facts(&ui,page),"pending":false}});
        let state:Value=program.navigation(&json!({"op":"lifecycle","step":"select","route":{"name":"groups","params":{"mid":route.params["mid"],"tagId":route.params["tagId"]}}})).unwrap();
        let mut plan: Composition = program.composition(&input).unwrap();
        for action in intents {
            let Action::Run("ui.control", intent) = action else {
                panic!("Expected local control")
            };
            let receipt: Value = program
                .navigation(
                    &json!({"op":"intent","generation":state["generation"],"intent":intent}),
                )
                .unwrap();
            assert_eq!(receipt, json!({"page":{}}));
            plan = program.composition(&input).unwrap();
        }
        for row in plan.rows {
            if let Row::GroupList {
                mode,
                width,
                editor,
            } = row
            {
                social::group_list(
                    &mut ui,
                    page,
                    social::Area {
                        x: 14.,
                        y: 0.,
                        w: 362.,
                    },
                    mode,
                    width,
                    &editor,
                );
            }
        }
    } else if route.name == "search" {
        crate::search_ui::measure_results(&mut ui, page);
    } else if route.name == "live" {
        let area = crate::social_ui::Area {
            x: 14.,
            y: 0.,
            w: 362.,
        };
        crate::social_ui::live_tabs(&mut ui, area);
        crate::social_ui::live_rooms(&mut ui, page, area);
    } else if route.name == "space" {
        use crate::bindings::view::{Composition, Row};
        use crate::social_ui as social;
        let plan: Composition = ui
            .scene
            .script
            .program()
            .composition(&json!({
                "route":"space","w":390,"h":844,"params":{"tab":route.params["tab"]},
                "snapshot":{"community":social::facts(&ui,page),"pending":false}
            }))
            .unwrap();
        for row in plan.rows {
            let area = social::Area {
                x: 14.,
                y: 0.,
                w: 362.,
            };
            match row {
                Row::ProfileHeader { moderation } => {
                    social::profile_header(&mut ui, page, area, moderation.as_ref());
                }
                Row::ProfileTabs => {
                    social::profile_tabs(&mut ui, area);
                }
                Row::ProfileFolders {
                    favorites,
                    empty,
                    pending,
                    footer,
                } => {
                    social::profile_folders(
                        &mut ui, page, area, favorites, &empty, pending, &footer,
                    );
                }
                _ => {}
            }
        }
    } else if route.name == "dynamic" {
        crate::social_ui::article_body(&mut ui, page, [0., 0., 390., 844.], 0., 14., 362., 0.);
    } else if route.name == "following" {
        crate::social_ui::following_content(&mut ui, page, 0., 0., 362.);
    } else if route.name == "comments" {
        let watch = Watch::new_discussion(&mut ui, page);
        let root = &page.extra["comments"]["root"];
        if root.is_object() {
            windowed_rows(&mut ui, |ui, band| {
                watch.comment(ui, 0., 0., 362., root, 0, band)
            });
        } else {
            watch.comment_list(&mut ui, 0., 0., 362.);
        }
    } else {
        let watch = Watch::new(&mut ui, page, false);
        watch.interactions(&mut ui, 0., 362.);
        watch.queue_panel(&mut ui, 0., 0., 362.);
        if let Some(panel) = &watch.plan.download {
            panel.paint(&watch, &mut ui, 0., 362.);
        }
    }
    assert!(ui.scene.error.is_none(), "{:?}", ui.scene.error);
    let actions: Vec<_> = ui.scene.actions.values().cloned().collect();
    scene.teardown(&mut engine).unwrap();
    actions
}

#[cfg(test)]
mod tests {
    use super::*;

    fn near(actual: f32, expected: f32) {
        assert!((actual - expected).abs() < 0.001, "{actual} != {expected}");
    }

    #[test]
    fn only_warm_offscreen_measurements_skip_shaping() {
        let mut heights = Heights::default();
        let intersects = |h| h >= 77.;
        let miss = heights.in_band(1, 12, intersects, || (76.96875, "cold"));
        assert_eq!(miss, (76.96875, None));
        let warm = heights.in_band(1, 12, intersects, || panic!("reshaped a hidden reply"));
        assert_eq!(warm, miss);
        // A changed paragraph can grow across the edge of the band.
        assert_eq!(
            heights.in_band(1, 13, intersects, || (77., "long")),
            (77., Some("long"))
        );
        // A visible row must always bind its current actions and images.
        assert_eq!(
            heights.in_band(1, 13, intersects, || (77., "new")),
            (77., Some("new"))
        );
        // A filter can jump directly to the last cue or beyond the cap.
        heights.in_band(MEASURE_LIMIT - 1, 1, |_| false, || (30., ()));
        for h in [44., 112.5] {
            assert_eq!(
                heights.in_band(MEASURE_LIMIT, 1, |_| false, || (h, ())),
                (h, None)
            );
        }
        assert!(heights.0.capacity() <= MEASURE_LIMIT);
    }

    #[test]
    fn message_measurement_tracks_inline_geometry_including_failed_emotes() {
        let mut item = json!({
            "message":"@朋友 1:23 [doge] [笑]",
            "mentions":{"朋友":12},
            "emotes":[{"text":"[doge]","url":"one","size":1},{"text":"[笑]","url":"two","size":2}]
        });
        let key = |item: &Value| message_key(item, 208.5, false, |_| false);
        let original = key(&item);
        assert_ne!(original, message_key(&item, 208.49, false, |_| false));
        assert_ne!(original, message_key(&item, 208.5, true, |_| false));
        let first_failed = message_key(&item, 208.5, false, |url| url == "one");
        assert_ne!(first_failed, original);
        assert_ne!(
            first_failed,
            message_key(&item, 208.5, false, |url| url == "two")
        );
        // Header and footer wrap independently of the paragraph.
        item["likeCount"] = json!(12345);
        item["location"] = json!("上海");
        assert_eq!(original, key(&item));
        for (field, change) in [
            ("mentions", Value::Null),
            ("message", json!("文字")),
            ("emotes", json!([])),
        ] {
            let mut edited = item.clone();
            edited[field] = change;
            assert_ne!(original, key(&edited));
        }
        item["emotes"][0]["size"] = json!(2);
        assert_ne!(original, key(&item));
    }

    #[test]
    fn comment_window_preserves_nested_hits_extent_and_paging_after_reflow() {
        let replies: Vec<_> = (1..=20)
            .map(|i| {
                json!({
                    "rpid":100+i, "memberMid":i, "memberName":"听众", "memberLevel":5,
                    "message":format!("回复 @朋友：1:23 {}", "循环播放".repeat(i%5)),
                    "mentions":{"朋友":200}, "liked":i%2==0, "likeCount":i*300
                })
            })
            .collect();
        let mut page = Page {
            extra: json!({"detail":{}, "comments":{
                "isEnd":false, "next":22, "nextOffset":"opaque",
                "items":[{"rpid":9, "memberName":"作者", "message":"评论", "isUp":true,
                    "replyCount":40, "repliesPreview":replies}]
            }}),
            ..Default::default()
        };
        let runtime = tokio::runtime::Builder::new_current_thread()
            .build()
            .unwrap();
        let images = crate::images::Images::new(runtime.handle().clone()).unwrap();
        let mut engine = lim_ui_core::UiEngine::new();
        let mut scene = crate::scene::Scene::new(&mut engine, lim_ui_core::ViewportId(0)).unwrap();
        let route = Route::root("detail");
        let settings = json!({"coarsePointer":true,"showCommentBadges":true});
        let auth = json!({"status":"authenticated","user":{"id":"3"}});
        let mut mount = |page: &Page, offset: Option<f32>, thread: bool| {
            scene.clear(&mut engine).unwrap();
            let parent = scene.layer(&mut engine, scene.root, 390., 160.);
            let mut ui = Ui {
                window: offset.map(|v| ("watch-mobile-comments", v, 160.)),
                parent,
                fonts: scene.fonts.clone(),
                engine: &mut engine,
                scene: &mut scene,
                images: &images,
                mouse: None,
                offsets: &mut Default::default(),
                p: crate::ui::Palette::new(false),
                w: 390.,
                h: 844.,
                route: &route,
                settings: &settings,
                following: None,
                discussion: None,
                auth: &auth,
                loading: false,
                pending: false,
                appending: false,
                position_ms: 0,
                draft: "",
                editing: false,
                preedit: "",
                select_all: false,
                cursor: 0,
            };
            let watch = Watch::new(&mut ui, page, true);
            let end = if thread {
                windowed_rows(&mut ui, |ui, band| {
                    rows(&page.extra["comments"]["items"][0]["repliesPreview"])
                        .iter()
                        .fold(4., |y, r| watch.comment(ui, 0., y, 314., r, 9, band))
                })
            } else {
                watch.comment_list(&mut ui, 0., 4., 314.)
            };
            let actions = scene.actions.values().cloned().collect::<Vec<_>>();
            (end, actions)
        };
        let (end, top) = mount(&page, Some(0.), true);
        let (full, all) = mount(&page, None, true);
        assert_eq!(end, full);
        assert!(top.len() < all.len() / 2);
        let (middle, hits) = mount(&page, Some(end * 0.5), true);
        assert_eq!(middle, full);
        assert!(hits.len() < all.len() / 2);
        assert!(
            hits.iter()
                .any(|a| matches!(a, Action::Run("ui.seek",v) if v["positionMs"]==83000))
        );
        assert!(
            hits.iter()
                .any(|a| matches!(a, Action::Go(r) if r.name=="space" && r.params["mid"]==200))
        );
        assert!(hits.iter().any(|a| matches!(a,Action::Run("watch.compose",v) if v["payload"]["root"]==9 && n(&v["payload"]["parent"])>100)));
        let compact = mount(&page, None, false).0;
        page.extra["comments"]["items"][0]["repliesPreview"][2]["message"] =
            json!("超过预览范围".repeat(20));
        assert_eq!(compact, mount(&page, None, false).0);
        let children = page.extra["comments"]["items"][0]["repliesPreview"]
            .as_array_mut()
            .unwrap();
        children[0]["message"] = json!("段落变化".repeat(60));
        children[1]["pictures"] = json!(["a", "b", "c", "d"]);
        let changed = mount(&page, Some(end * 0.5), true).0;
        assert!(changed > full);
        assert_eq!(changed, mount(&page, None, true).0);

        // The old offset is far beyond the shortened thread. The final
        // nested action must work without a manual "load more" target.
        page.extra["comments"]["items"][0]["repliesPreview"]
            .as_array_mut()
            .unwrap()
            .truncate(2);
        let (short, hits) = mount(&page, Some(end), false);
        assert_eq!(short, mount(&page, None, false).0);
        assert_eq!(
            hits.iter()
                .filter(|a| matches!(a,Action::Run("watch.thread",v) if v["payload"]["root"]==9))
                .count(),
            1
        );
        assert!(!hits.iter().any(
            |a| matches!(a,Action::Run("ui.comments",v) if v["commentNext"]==22 && v["commentOffset"]=="opaque")
        ));
    }

    #[test]
    fn pointer_override_is_independent_of_screen_width() {
        assert_eq!(coarse_pointer(&Value::Null), cfg!(target_os = "android"));
        for coarse in [true, false] {
            assert_eq!(coarse_pointer(&json!({"coarsePointer":coarse})), coarse);
        }
    }

    #[test]
    fn phone_stage_is_flush_and_content_begins_below_it() {
        for vw in [320., 480., 481., 750.] {
            let frame = Layout::new(vw, 844.);
            near(frame.left, 0.);
            assert_eq!(frame.stage, [0., 0., vw, vw * 9. / 16.]);
            near(frame.top, frame.stage[3]);
            near(frame.top + frame.height, 844.);
            near(frame.rail, 0.);
        }
    }
    #[test]
    fn wide_player_and_rail_share_the_full_height_without_overlap() {
        for (vw, rail) in [
            (751., 368.),
            (1138., 368.),
            (1279., 368.),
            (1280., 416.),
            (1920., 416.),
        ] {
            let frame = Layout::new(vw, 740.);
            near(frame.rail, rail);
            near(frame.left + rail, vw);
            near(frame.height, 740.);
            near(frame.top, 0.);
            assert_eq!(frame.stage, [0., 0., frame.left, 740.]);
        }
    }
    #[test]
    fn stage_clamps_only_on_short_narrow_windows() {
        near(Layout::new(600., 300.).stage[3], 156.);
        near(Layout::new(844., 390.).stage[3], 390.);
        let phone_safe = Layout::with_safe_top(390., 844., 44.);
        near(phone_safe.stage[1], 44.);
        near(phone_safe.stage[3], 390. * 9. / 16.);
        near(phone_safe.top, 44. + 390. * 9. / 16.);
        let wide_safe = Layout::with_safe_top(1138., 711., 32.);
        near(wide_safe.stage[1], 32.);
        near(wide_safe.stage[3], 679.);
        near(wide_safe.top, 32.);
        near(Layout::with_safe_top(390., 844., 0.).stage[1], 0.);
    }

    #[test]
    fn rich_text_recognizes_seek_targets_and_bilibili_urls() {
        assert_eq!(time_token("01:30", "从", "开始"), Some(90_000));
        assert_eq!(time_token("1：03：02", "", ""), Some(3_782_000));
        assert_eq!(time_token("00:60", "", ""), None);
        assert_eq!(time_token("00:30", "https://a/", ""), None);
        assert_eq!(time_token("00:30", "1:", ""), None);
        assert_eq!(time_token("00:30", "", "_foo"), None);
        let raw = "https://www.bilibili.com/video/BV1abc123xyz?p=2 01:30 [微笑] @小明";
        let hits: Vec<_> = TOKENS.find_iter(raw).map(|v| v.as_str()).collect();
        assert_eq!(&hits[1..], &["01:30", "[微笑]", "@小明"]);
        assert_eq!(&VIDEO_URL.captures(hits[0]).unwrap()[1], "BV1abc123xyz");
        assert!(
            VIDEO_URL
                .captures("https://example.org/video/BV1abc123xyz")
                .is_none()
        );
        assert!(BILI_EXTERNAL.is_match("https://space.bilibili.com/12345"));
        assert!(BILI_EXTERNAL.is_match("https://b23.tv/Ab1"));
        assert!(!BILI_EXTERNAL.is_match("http://www.bilibili.com/"));
        assert!(!BILI_EXTERNAL.is_match("https://bilibili.com.invalid/"));
        assert!(!BILI_EXTERNAL.is_match("https://bilibili.com@invalid.com/"));
        assert_eq!(
            trim_web_link("https://example.org/video/ab(c).),"),
            "https://example.org/video/ab(c)"
        );
        assert_eq!(
            trim_web_link("https://www.bilibili.com/video/BV1abc123xyz!"),
            "https://www.bilibili.com/video/BV1abc123xyz"
        );
    }

    #[test]
    fn subtitle_rows_preserve_timing_and_exclude_player_chapters() {
        let switch = Button::new(
            "字幕与歌词",
            Action::Run("tracks.subtitles", json!({"enabled":false})),
        )
        .active(true);
        let seek = |ms, end| Block::Row {
            title: "第一句".into(),
            meta: "00:01".into(),
            image: String::new(),
            action: Action::Run(
                "player.seek",
                json!({"ms":ms,"endMs":end,"secondaryText":"第一行译文"}),
            ),
            buttons: vec![],
        };
        let catalog = [Block::Text("详情".into())];
        let mut view = crate::tracks::TrackView::default();
        view.general.push(Block::Buttons(vec![switch]));
        view.captions.rows.extend([
            Block::Text("登录不是状态标志".into()),
            Block::Section("章节".into()),
            seek(1100, 2000),
        ]);
        view.chapters.push(seek(12000, 22000));
        let page = Page {
            blocks: catalog.to_vec(),
            ..Page::default()
        };
        let watch = Watch::from_page(&page, Some(&view), Default::default(), Rc::default());
        let catalog = watch.blocks;
        let track = watch.tracks;
        assert!(!track.login);
        assert!(track.toggle.is_some_and(|b| b.active));
        assert_eq!(catalog.len(), 1);
        assert_eq!(track.lines.len(), 1);
        assert_eq!(track.lines[0].translation, "第一行译文");
        assert_eq!(track.active(1099), None);
        assert_eq!(track.active(1100), Some(0));
        assert_eq!(track.active(2000), None);
        assert_eq!(track.lines[0].range(0), Some((900, 2200)));
        assert_eq!(track.lines[0].range(2100), Some((900, 2100)));
        let short = Cue {
            text: "",
            translation: "",
            start: 80,
            end: Some(200),
        };
        assert_eq!(short.range(2000), Some((0, 600)));
        let no_end = Cue { end: None, ..short };
        assert_eq!(no_end.range(2000), None);
    }

    #[test]
    fn description_and_progress_match_watch_rules() {
        assert_eq!(
            description_caption("  第一行 \n 第二行  ", false),
            "第一行 第二行"
        );
        assert_eq!(
            description_caption(&"字".repeat(57), false),
            format!("{}…", "字".repeat(56))
        );
        assert_eq!(description_caption("正文", true), "简介");
        assert_eq!(count(1234, true), "1.2k");
        assert_eq!(count(10000, true), "1万");
        assert_eq!(timestamp(3_600_000), "1:00:00");
        let program = crate::script::Script::new().unwrap().program();
        let valid_resume = |ms: u64, duration: u64| {
            program.resume::<Option<(usize,String)>>(&json!({
            "local":{"index":0,"ms":ms.to_string(),"duration":duration.to_string()},"signed":false
        })).unwrap().is_some()
        };
        assert!(!valid_resume(4999, 90_000));
        assert!(valid_resume(5000, 90_000));
        assert!(valid_resume(79_999, 90_000));
        assert!(!valid_resume(80_000, 90_000));
    }

    #[test]
    fn sticky_header_corner_radius_interpolates_smoothly_to_zero() {
        assert!((rail::sticky_corner_radius(0., 160.) - 20.).abs() < 1e-4);
        assert!((rail::sticky_corner_radius(100., 160.) - 20.).abs() < 1e-4);
        let mid = rail::sticky_corner_radius(150., 160.);
        assert!(
            mid > 0. && mid < 20.,
            "expected mid radius in (0,20), got {mid}"
        );
        assert!((mid - 10.).abs() < 0.01);
        assert_eq!(rail::sticky_corner_radius(160., 160.), 0.);
        assert_eq!(rail::sticky_corner_radius(240., 160.), 0.);
        assert_eq!(rail::sticky_corner_radius(0., 0.), 0.);
    }

    #[test]
    fn stage_one_loading_skeleton_matches_loaded_header_silhouette() {
        let runtime = tokio::runtime::Builder::new_current_thread()
            .build()
            .unwrap();
        let images = crate::images::Images::new(runtime.handle().clone()).unwrap();
        let mut engine = lim_ui_core::UiEngine::new();
        let mut scene = crate::scene::Scene::new(&mut engine, lim_ui_core::ViewportId(0)).unwrap();
        let route = Route::root("detail");
        let settings = json!({"coarsePointer": true});
        let auth = json!({"status": "authenticated", "user": {"id": "3"}});
        let hero = Block::Hero(crate::model::Card {
            title: "测试视频标题".into(),
            meta: "测试作者  ·  1.2万".into(),
            cover: String::new(),
            badge: String::new(),
            action: Action::None,
        });
        let empty = Page {
            blocks: vec![hero.clone()],
            ..Default::default()
        };
        let loaded = Page {
            blocks: vec![hero],
            extra: json!({
                "videoId": "BV1TEST",
                "detail": {
                    "title": "测试视频标题",
                    "creator": "测试作者",
                    "authorId": 42,
                    "stats": {
                        "view": 12000,
                        "danmaku": 300,
                        "like": 800,
                        "coin": 120,
                        "favorite": 340
                    },
                    "publishedAt": 1_700_000_000_u64
                },
                "comments": {"items": [], "isEnd": true, "total": 0}
            }),
            ..Default::default()
        };
        let mut measure_info = |page: &Page, loading: bool| {
            scene.clear(&mut engine).unwrap();
            let parent = scene.layer(&mut engine, scene.root, 390., 844.);
            let mut ui = Ui {
                window: None,
                parent,
                fonts: scene.fonts.clone(),
                engine: &mut engine,
                scene: &mut scene,
                images: &images,
                mouse: None,
                offsets: &mut Default::default(),
                p: crate::ui::Palette::new(false),
                w: 390.,
                h: 844.,
                route: &route,
                settings: &settings,
                following: None,
                discussion: None,
                auth: &auth,
                loading,
                pending: false,
                appending: false,
                position_ms: 0,
                draft: "",
                editing: false,
                preedit: "",
                select_all: false,
                cursor: 0,
            };
            let watch = Watch::new(&mut ui, page, true);
            watch.info(&mut ui, 0., 390., false)
        };
        let skel_h = measure_info(&empty, true);
        let real_h = measure_info(&loaded, false);
        assert!(
            (skel_h - real_h).abs() < 0.01,
            "skeleton info height ({skel_h}) diverged from loaded ({real_h})"
        );

        // Full Stage-1 render runs cleanly without panicking and mounts the aligned layout.
        scene.clear(&mut engine).unwrap();
        let parent = scene.layer(&mut engine, scene.root, 390., 844.);
        let mut ui = Ui {
            window: None,
            parent,
            fonts: scene.fonts.clone(),
            engine: &mut engine,
            scene: &mut scene,
            images: &images,
            mouse: None,
            offsets: &mut Default::default(),
            p: crate::ui::Palette::new(false),
            w: 390.,
            h: 844.,
            route: &route,
            settings: &settings,
            following: None,
            discussion: None,
            auth: &auth,
            loading: true,
            pending: false,
            appending: false,
            position_ms: 0,
            draft: "",
            editing: false,
            preedit: "",
            select_all: false,
            cursor: 0,
        };
        let watch = Watch::new(&mut ui, &empty, true);
        let l = Layout::new(390., 844.);
        watch.anchor(&mut ui, l.stage, true, false);
        let shell = json!({"route":"detail","top":0,"bottom":0,"w":390,"h":844,"dpr":1,"systemDark":false,
           "mini":0,"loading":true,"fullscreen":false,"reduced":true,"settings":{},"params":{}});
        ui.scene
            .script
            .update(ui.engine, ui.scene.viewport, ui.scene.root, &shell)
            .unwrap();
        let layout=present(&ui.scene.script,ui.engine,&json!({"route":"detail","w":390,"h":844,"loading":true,
           "viewportHeight":844,"video":watch.snapshot(&ui,true,false),"snapshot":{"stage":stage_facts(&ui,&empty)}})).unwrap();
        let crate::bindings::view::Row::Reading(spec) = &layout.rows[1] else {
            panic!("no loading column")
        };
        watch.measure_reading(&mut ui, spec, &layout);
        assert!(ui.scene.error.is_none());
        scene.teardown(&mut engine).unwrap();
    }
}
