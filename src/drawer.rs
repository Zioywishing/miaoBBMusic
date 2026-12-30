//! PlayerView's dark settings panel. All coordinates inside the scroll lane
//! are local to the panel. The stage owner handles motion and outside clicks.
use crate::tracks::TrackWidget;
use crate::{
    controls::live_line,
    model::{Action, Button, Route},
    playback::Status,
    ui::{Palette, Ui},
};
use serde::{Deserialize, de::DeserializeOwned};
use serde_json::{Value, json};
use skia_safe::{
    AutoCanvasRestore, BlurStyle, ClipOp, Color, FontStyle, MaskFilter, Paint, PaintCap, PaintJoin,
    PaintStyle, Path, Rect,
    font_style::{Slant, Width},
    textlayout::{Paragraph, ParagraphBuilder, ParagraphStyle, TextAlign, TextStyle},
};
use std::{
    any::Any,
    cell::{Cell, RefCell},
    rc::Rc,
};

type Box4 = [f32; 4];
const DRAWER_SECTION_KEYS: [&str; 15] = [
    "drawer.section.hub",
    "drawer.section.quality",
    "drawer.section.line",
    "drawer.section.audio",
    "drawer.section.speed",
    "drawer.section.sleep",
    "drawer.section.plugins",
    "drawer.section.display",
    "drawer.section.info",
    "drawer.section.queue",
    "drawer.section.loop",
    "drawer.section.subtitles",
    "drawer.section.danmaku",
    "drawer.section.download",
    "drawer.section.extension",
];

thread_local! {
    static LAST_DRAWER_CUE: Cell<Option<usize>> = const { Cell::new(None) };
}

// Pure projections only. One last input per fixed domain, independent of frame
// time, VM handles, media URLs, playlist contents and platform resources.
struct CachedPlan {
    key: &'static str,
    input: Value,
    output: Rc<dyn Any>,
}
thread_local! {
    static PLANS: RefCell<Vec<CachedPlan>> = const { RefCell::new(Vec::new()) };
}

fn cached<T: 'static>(
    key: &'static str,
    input: Value,
    build: impl FnOnce(&Value) -> Result<T, String>,
) -> Result<Rc<T>, String> {
    if let Some(plan) = PLANS.with(|cache| {
        cache
            .borrow()
            .iter()
            .find(|p| p.key == key && p.input == input)
            .and_then(|p| p.output.clone().downcast::<T>().ok())
    }) {
        return Ok(plan);
    }
    // Never hold a cache borrow while entering the shared script engine.
    let plan = Rc::new(build(&input)?);
    PLANS.with(|cache| {
        let mut cache = cache.borrow_mut();
        cache.retain(|p| p.key != key);
        cache.push(CachedPlan {
            key,
            input,
            output: plan.clone(),
        });
    });
    Ok(plan)
}

fn decide<T: DeserializeOwned + 'static>(
    vm: &Program,
    key: &'static str,
    mut input: Value,
) -> Result<Rc<T>, String> {
    input["type"] = json!(key);
    cached(key, input, |event| {
        vm.drawer(event)
            .map_err(|_| "播放器设置加载失败，请重新打开".into())
    })
}

#[derive(Deserialize)]
struct QueueChoice {
    key: String,
    label: String,
}
#[derive(Deserialize)]
struct ClearPrompt {
    label: String,
    prompt: String,
}
#[derive(Deserialize)]
struct NextHint {
    prefix: String,
    confirm: String,
    cancel: String,
}
#[derive(Deserialize)]
struct QueueItems {
    heading: String,
    toggle: Option<String>,
    reorder: bool,
    clear: Option<ClearPrompt>,
    blocked: Option<usize>,
    moves: bool,
    remove: bool,
    countdown: Option<NextHint>,
    reading: Option<String>,
    updating: Option<String>,
    retry: Option<String>,
    live: Option<String>,
    loading: bool,
    empty: Option<String>,
}
#[derive(Deserialize)]
struct EpisodeFilter {
    threshold: usize,
    chapters: String,
    parts: String,
    season: String,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct QueuePlan {
    mode: String,
    icon: String,
    mode_caption: String,
    auto_next: bool,
    next: bool,
    options: Vec<QueueChoice>,
    tab: String,
    chosen: usize,
    enqueue: bool,
    parts: bool,
    list: bool,
    chapter_title: String,
    part_title: String,
    filter: EpisodeFilter,
    panel: QueueItems,
}
#[derive(Deserialize)]
struct BookmarkRetry {
    prefix: String,
    label: String,
}
#[derive(Deserialize)]
#[serde(rename_all = "lowercase")]
enum Point {
    A,
    B,
}
#[derive(Deserialize)]
struct PointControl {
    point: Point,
    name: String,
    nudge: bool,
}
#[derive(Deserialize)]
struct Mark {
    delta: i64,
    label: String,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct PracticePlan {
    summary: String,
    clear: Option<String>,
    points: [PointControl; 2],
    marks: [Mark; 2],
    set: String,
    show_save: bool,
    save: Option<String>,
    heading: String,
    limit: usize,
    progress: Option<String>,
    retry: Option<BookmarkRetry>,
    visible: bool,
    remove: Option<String>,
    active: String,
    untitled: String,
}

fn bookmark_time(ms: u64) -> String {
    format!("{:02}:{:02}.{}", ms / 60_000, ms / 1000 % 60, ms / 100 % 10)
}

#[derive(Deserialize)]
struct Header {
    section: String,
    title: String,
    back: Option<String>,
    popup: bool,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
enum Pick {
    Quality,
    Line,
    Audio,
    Speed,
    Timer,
    TimerEnd,
    Aspect,
    Download,
    Mode,
    Area,
    None,
}

#[derive(Deserialize)]
struct Choice {
    label: String,
    active: bool,
    action: Pick,
    value: Value,
}
impl Choice {
    fn action(&self) -> Action {
        let value = self.value.clone();
        match self.action {
            Pick::Quality => Action::Run("player.quality", value),
            Pick::Line => Action::Run("player.line", value),
            Pick::Audio => Action::Run("player.audioQuality", value),
            Pick::Speed => Action::Run("player.speed", json!(value.as_f64())),
            Pick::Timer => Action::Run("player.timer", value),
            Pick::TimerEnd => Action::Run("player.timerEnd", value),
            Pick::Aspect => params(json!({"kind":"aspect","ratio":value})),
            Pick::Download => params(json!({"kind":"downloadQuality","value":value})),
            Pick::Mode => params(json!({"kind":"danmakuMode","value":value})),
            Pick::Area => Action::Run("tracks.style", json!({"key":"area","value":value})),
            Pick::None => Action::None,
        }
    }
    fn button(&self) -> Button {
        Button::new(&self.label, self.action()).active(self.active)
    }
}

pub(crate) fn episode_id(ep: &Value) -> String {
    if ep["isPgc"] == true && ms(&ep["epId"]) > 0 {
        format!("ep{}", ms(&ep["epId"]))
    } else {
        s(&ep["videoId"]).to_owned()
    }
}

fn s(v: &Value) -> &str {
    v.as_str().unwrap_or_default()
}
fn list(v: &Value) -> &[Value] {
    v.as_array().map_or(&[], Vec::as_slice)
}
fn ms(v: &Value) -> u64 {
    v.as_u64().unwrap_or_default()
}
fn time(at: u64) -> String {
    format!("{}:{:02}", at / 60_000, at / 1000 % 60)
}
fn more(section: &str) -> Action {
    Action::Run("player.more", json!(section))
}
fn params(value: Value) -> Action {
    Action::Run("ui.control", value)
}
fn run(command: &'static str) -> Action {
    Action::Run(command, Value::Null)
}
fn button<'a>(blocks: &'a [TrackWidget], method: &'a str) -> Option<&'a Button> {
    buttons(blocks, method).next()
}
fn buttons<'a>(blocks: &'a [TrackWidget], method: &'a str) -> impl Iterator<Item = &'a Button> {
    blocks
        .iter()
        .flat_map(|b| match b {
            TrackWidget::Buttons(items) => items.as_slice(),
            _ => &[],
        })
        .filter(move |b| matches!(&b.action,Action::Run(name,_) if *name==method))
}

fn paragraph(
    ui: &Ui<'_>,
    text: &str,
    w: f32,
    style: (f32, i32, Color),
    align: TextAlign,
    wrap: bool,
) -> Paragraph {
    let (size, weight, color) = style;
    let mut font = TextStyle::new();
    font.set_font_families(crate::ui::FONT_FAMILIES)
        .set_font_size(size)
        .set_color(color)
        .set_font_style(FontStyle::new(weight.into(), Width::NORMAL, Slant::Upright))
        .set_locale("zh-CN")
        .set_height(if wrap { 1.48 } else { 1.5 })
        .set_half_leading(true)
        .set_height_override(true);
    font.add_font_feature("tnum", 1);
    if size == 12. && weight == 500 && align == TextAlign::Left {
        font.set_letter_spacing(0.24);
    }
    let mut p = ParagraphStyle::new();
    p.set_text_style(&font).set_text_align(align);
    if !wrap {
        p.set_max_lines(1).set_ellipsis("…");
    }
    let mut b = ParagraphBuilder::new(&p, ui.fonts.clone());
    b.add_text(text);
    let mut out = b.build();
    out.layout(w.max(1.));
    out
}

fn text(
    ui: &mut Ui<'_>,
    [x, y, w, h]: Box4,
    value: &str,
    style: (f32, i32, Color),
    align: TextAlign,
) {
    if w <= 0. || h <= 0. || value.is_empty() {
        return;
    }
    let p = paragraph(ui, value, w, style, align, false);
    ui.paint(x, y, w, h, |canvas| {
        p.paint(canvas, (0., (h - p.height()) * 0.5))
    });
}
fn left(ui: &mut Ui<'_>, b: Box4, title: &str, style: (f32, i32, Color)) {
    text(ui, b, title, style, TextAlign::Left);
}
fn right(ui: &mut Ui<'_>, b: Box4, title: &str, style: (f32, i32, Color)) {
    text(ui, b, title, style, TextAlign::Right);
}
fn center(ui: &mut Ui<'_>, b: Box4, title: &str, style: (f32, i32, Color)) {
    text(ui, b, title, style, TextAlign::Center);
}
fn hit(ui: &mut Ui<'_>, [x, y, w, h]: Box4, action: Action) {
    if action != Action::None {
        ui.hit(x, y, w, h, action)
    }
}
fn panel(ui: &mut Ui<'_>, [x, y, w, h]: Box4, r: f32, fill: Color, stroke: Color) {
    ui.rect(x, y, w, h, r, fill);
    if stroke.a() != 0 && w > 1. && h > 1. {
        ui.border(x, y, w, h, r, stroke);
    }
}
fn card(ui: &mut Ui<'_>, b: Box4) {
    let theme = ui.p;
    panel(ui, b, 12., theme.soft, theme.line);
}
fn glyph(ui: &mut Ui<'_>, path: &str, x: f32, y: f32, d: f32, color: Color) {
    ui.paint(x, y, d, d, |c| {
        let c = AutoCanvasRestore::guard(c, true);
        c.scale((d / 24., d / 24.));
        let mut p = Paint::default();
        p.set_style(PaintStyle::Stroke)
            .set_stroke_cap(PaintCap::Round)
            .set_stroke_join(PaintJoin::Round)
            .set_anti_alias(true)
            .set_stroke_width(1.5)
            .set_color(color);
        if let Some(path) = Path::from_svg(path) {
            c.draw_path(&path, &p);
        }
    });
}
fn chevron(ui: &mut Ui<'_>, x: f32, cy: f32, color: Color) {
    ui.icon("chevron", x, cy - 7.6, 15.2, color);
}
fn switch(ui: &mut Ui<'_>, key: &str, right: f32, cy: f32, on: bool, action: Action) {
    let x = right - 40.;
    crate::components::switch_keyed(ui, key, x, cy, on, 1., true);
    hit(ui, [x, cy - 22., 40., 44.], action);
}
fn slider(
    ui: &mut Ui<'_>,
    x: f32,
    cy: f32,
    w: f32,
    fraction: f32,
    change: impl Fn(f32) -> Action + 'static,
) {
    crate::components::slider(ui, x, cy - 22., w, 44., fraction, true, change);
}

// A measuring pass on phones gives the sheet its intrinsic height, including
// wrapped choices and optional rows. Both passes share the same geometry.
struct Flow<'a, 'b> {
    ui: &'a mut Ui<'b>,
    draw: bool,
    x: f32,
    y: f32,
    w: f32,
}
impl Flow<'_, '_> {
    fn row(&mut self, h: f32, draw: impl FnOnce(&mut Ui<'_>, Box4)) {
        if self.draw {
            draw(self.ui, [self.x, self.y, self.w, h]);
        }
        self.y += h;
    }
    fn label(&mut self, title: &str) {
        let theme = self.ui.p;
        self.row(18., |ui, [x, y, w, h]| {
            left(ui, [x + 4., y, w - 8., h], title, (12., 500, theme.muted))
        });
    }
    fn notice(&mut self, value: &str) {
        self.row(67.5, |ui, b| center(ui, b, value, (13., 400, ui.p.muted)));
    }
    fn disclose(&mut self, key: &'static str, open: bool, draw: impl FnOnce(&mut Flow<'_, '_>)) {
        let mut y = self.y;
        let (x, w, active) = (self.x, self.w, self.draw);
        crate::components::disclosure(self.ui, key, open, |ui| {
            let mut inner = Flow {
                ui,
                draw: active,
                x,
                y,
                w,
            };
            draw(&mut inner);
            y = inner.y;
        });
        self.y = y;
    }
    fn route_body(&mut self, key: &'static str, draw: impl FnOnce(&mut Flow<'_, '_>)) {
        let mut y = self.y;
        let (x, w, active) = (self.x, self.w, self.draw);
        crate::tabs::route_body(self.ui, key, |ui| {
            let mut inner = Flow {
                ui,
                draw: active,
                x,
                y,
                w,
            };
            draw(&mut inner);
            y = inner.y;
        });
        self.y = y;
    }
}

struct Drawer<'a> {
    header: &'a Header,
    vm: Program,
    status: &'a Status,
    tracks: &'a crate::tracks::TrackView,
    queue: &'a crate::queue::QueuePanel,
    route: &'a Value,
    props: &'a Value,
    preferences: &'a crate::bindings::view::Presentation,
    touch: bool,
}

pub fn render(
    ui: &mut Ui<'_>,
    section: &str,
    status: &crate::playback::Status,
    tracks: &crate::tracks::TrackView,
    queue: &crate::queue::QueuePanel,
    stage: [f32; 4],
    popup: &mut crate::app::popup::Popup,
    extensions: &mut crate::extensions::Extensions,
    dpr: f32,
) {
    let [sx, sy, sw, sh] = stage;
    if sw <= 0. || sh <= 0. {
        return;
    }
    let route = &ui.route.params;
    let props = &route["playerUi"];
    let vm = ui.scene.script.program();
    let full = props["fullscreen"] == true;
    let header = match decide::<Header>(
        &vm,
        "route",
        json!({"section":section,"fromHub":props["sidebarFromHub"]!=false,"live":status.live,"full":full}),
    ) {
        Ok(plan) => plan,
        Err(message) => {
            ui.text(
                &message,
                sx + 16.,
                sy + 16.,
                sw - 32.,
                14.,
                false,
                ui.p.ink,
                1,
            );
            ui.hit(sx, sy, sw, sh, run("ui.dismiss"));
            return;
        }
    };
    let section = header.section.as_str();
    let preferences = ui.scene.preferences.clone();
    let d = Drawer {
        header: &header,
        vm,
        status,
        tracks,
        queue,
        route,
        props,
        preferences: &preferences,
        touch: ui.w <= 600.
            || props["coarsePointer"]
                .as_bool()
                .unwrap_or(cfg!(target_os = "android")),
    };

    let embedded = !full
        && matches!(ui.route.name, "detail" | "player" | "live")
        && (sw < ui.w - 1. || sh < ui.h - 1.);
    let docked = embedded && sw < ui.w - 1.;
    let split = full && ui.w >= 960.;
    let sheet = !full && !docked;
    let width = if docked {
        ui.w - sx - sw
    } else if sheet {
        if embedded { ui.w } else { ui.w.min(640.) }
    } else {
        (ui.w * 0.88).min(360.)
    };
    let downloads = (section == "download").then(|| download_candidates(&d.vm, props));
    let has_handle = sheet && !embedded;
    // Keep horizontal/vertical header chrome invariant between single and batch
    // download states so candidates finishing never shifts the drawer header.
    let pad = if sheet { 16. } else { 18. };
    let inset = pad + if sheet { 0. } else { 1. };
    let inner = width - inset - pad;
    if inner <= 0. {
        return;
    }
    let top = if has_handle { 25.8 } else { 16. };
    let bottom = if sheet {
        20_f32.max(props["safeBottom"].as_f64().unwrap_or(0.) as f32)
    } else {
        20.
    };
    let start = top + 52.;
    let old = ui.p;
    if full {
        ui.p = Palette::new(true);
    }
    if header.popup {
        d.live_options(ui, popup, stage);
        ui.p = old;
        return;
    }
    let height = if docked || full {
        ui.h
    } else if embedded {
        ui.h - sy - sh
    } else {
        (ui.h * 0.74).min(620.)
    };
    if height <= 0. {
        ui.p = old;
        return;
    }
    let (x, y) = if docked {
        (sx + sw, 0.)
    } else if sheet {
        ((ui.w - width) / 2., ui.h - height)
    } else {
        (ui.w - width, 0.)
    };
    if has_handle || (full && !split) {
        popup.scrim(ui, ui.p.scrim);
    }
    popup.drawer(ui, [x, y, width, height], sheet);
    if embedded {
        ui.rect(x, y, width, height, 0., ui.p.surface);
    } else {
        backdrop(ui, [x, y, width, height], sheet, split, full);
    }
    ui.hit(x, y, width, height, Action::None);

    let mut section_slots = None;
    for key in DRAWER_SECTION_KEYS {
        let slots = ui.scene.disclosures.bind(
            ui.engine,
            key,
            key.strip_prefix("drawer.section.") == Some(section),
            ui.scene.reduced,
        );
        if key.strip_prefix("drawer.section.") == Some(section) {
            section_slots = slots;
        }
    }
    if section != "subtitles" {
        LAST_DRAWER_CUE.with(|c| c.set(None));
    }
    let mut active_cue_scroll: Option<(usize, f32, f32)> = None;
    let mut drawer_extent = height;
    ui.scroll("drawer", x, y, width, height, |ui| {
        if has_handle {
            ui.rect((width - 36.) / 2., 11.4, 36., 4., 2., ui.p.strong);
        }
        d.header(ui, inset, top, inner);
        let mut end = start;
        let (shift, opacity) = section_slots
            .map(|(s, o)| (Some(s), Some(o)))
            .unwrap_or((None, None));
        crate::controls::layer(ui, shift, opacity, true, |ui| {
            let mut flow = Flow {
                ui,
                draw: true,
                x: inset,
                y: start,
                w: inner,
            };
            if section == "extension" {
                let id = extensions.drawer_id.clone();
                let playing = !status.paused && !status.ended;
                match decide::<Vec<crate::extensions::PackagePart>>(
                    &d.vm,
                    "packageDetail",
                    extensions.package_facts(&id, playing),
                ) {
                    Ok(parts) => {
                        for part in parts.iter() {
                            flow.y += extensions.package_part(
                                flow.ui,
                                &id,
                                part,
                                [inset, flow.y, inner],
                                dpr,
                                playing,
                            );
                        }
                    }
                    Err(message) => {
                        flow.y += flow.ui.text(
                            &message,
                            inset,
                            flow.y,
                            inner,
                            13.,
                            false,
                            flow.ui.p.danger,
                            2,
                        )
                    }
                }
                end = flow.y;
                return;
            } else if section == "plugins" {
                match decide::<Vec<crate::extensions::CatalogPart>>(
                    &d.vm,
                    "catalog",
                    extensions.catalog_facts(false),
                ) {
                    Ok(parts) => {
                        for part in parts.iter() {
                            flow.y += extensions
                                .package_widget(flow.ui, part, inset, flow.y, inner, true);
                        }
                        flow.y += 4.;
                    }
                    Err(message) => {
                        flow.y += flow.ui.text(
                            &message,
                            inset,
                            flow.y,
                            inner,
                            13.,
                            false,
                            flow.ui.p.danger,
                            2,
                        )
                    }
                }
                flow.y += 4.;
            }
            match downloads.as_ref() {
                Some(Ok(items)) if items.len() > 1 => {
                    d.batch_download(&mut flow, height - start - bottom, items)
                }
                Some(result) => d.download(&mut flow, result),
                None => active_cue_scroll = d.content(&mut flow),
            }
            end = flow.y;
        });
        drawer_extent = end + bottom;
        drawer_extent
    });
    if section == "queue" {
        ui.scene.reveal_episode(ui.engine, "drawer", 0.);
    }
    if let Some((cue_idx, cue_y, cue_h)) = active_cue_scroll {
        let changed = LAST_DRAWER_CUE.with(|c| {
            let prev = c.get();
            c.set(Some(cue_idx));
            prev != Some(cue_idx)
        });
        if changed && drawer_extent > height {
            let target =
                (cue_y - (height - cue_h) * 0.42).clamp(0., (drawer_extent - height).max(0.));
            let reduced = ui.scene.reduced;
            ui.scene.scroll(ui.engine, "drawer", |state| {
                if state.is_dragging() {
                    return Ok(());
                }
                if reduced {
                    state.jump_to([0., target])?;
                } else {
                    state.animate_to([0., target], 180., 27.)?;
                }
                Ok(())
            });
        }
    }
    ui.p = old;
}

fn backdrop(ui: &mut Ui<'_>, [x, y, w, h]: Box4, sheet: bool, split: bool, full: bool) {
    let theme = ui.p;
    let fill = if split || !full {
        theme.surface
    } else {
        Color::new(0xf5111318)
    };
    if sheet {
        ui.paint(x, y - 72., w, h + 72., |c| {
            let mut p = Paint::default();
            p.set_anti_alias(true)
                .set_color(Color::new(0x94000000))
                .set_mask_filter(MaskFilter::blur(BlurStyle::Normal, 24., true));
            c.draw_round_rect(Rect::from_xywh(0., 92., w, h + 16.), 16., 16., &p);
            p.set_mask_filter(None).set_color(fill);
            c.draw_round_rect(Rect::from_xywh(0., 72., w, h + 16.), 16., 16., &p);
            p.set_style(PaintStyle::Stroke)
                .set_stroke_width(1.)
                .set_color(Color::new(0x1fffffff));
            c.draw_round_rect(Rect::from_xywh(-0.5, 72.5, w + 1., h + 16.), 16., 16., &p);
        });
    } else {
        let radius = if full || ui.w <= 750. { 0. } else { 12. };
        ui.paint(x, y, w, h, |c| {
            let c = AutoCanvasRestore::guard(c, true);
            c.clip_rect(Rect::from_wh(w, h), ClipOp::Intersect, true);
            let mut p = Paint::default();
            p.set_anti_alias(true).set_color(fill);
            c.draw_round_rect(
                Rect::from_xywh(-radius, 0., w + radius, h),
                radius,
                radius,
                &p,
            );
        });
        ui.rect(x, y, 1., h, 0., Color::new(0x14ffffff));
    }
}

// The web quality menu describes the selected tier. Only the stream can
// describe the decoded format, particularly after a codec fallback.
#[derive(Clone, Copy)]
struct StreamInfo<'a> {
    supplied: &'a Value,
    observed: &'a Value,
}

impl<'a> StreamInfo<'a> {
    fn sources(self) -> [&'a Value; 2] {
        [self.supplied, self.observed]
    }

    fn number(self, key: &str) -> Option<f64> {
        self.sources()
            .into_iter()
            .find_map(|v| v[key].as_f64().filter(|n| n.is_finite() && *n > 0.))
    }

    fn integer(self, key: &str) -> Option<u32> {
        self.sources().into_iter().find_map(|v| {
            v[key]
                .as_f64()
                .filter(|n| *n > 0. && n.fract() == 0. && *n <= u32::MAX as f64)
                .map(|n| n as u32)
        })
    }

    fn flag(self, key: &str) -> bool {
        self.sources()
            .into_iter()
            .find_map(|v| v[key].as_bool())
            .unwrap_or(false)
    }

    fn codec(self, label: &str, raw: &str) -> &'a str {
        for source in self.sources() {
            for key in [label, raw] {
                let value = s(&source[key]).trim();
                if !value.is_empty() {
                    return value;
                }
            }
        }
        ""
    }

    fn bitrate(self, key: &str) -> String {
        match self.number(key) {
            Some(rate) if rate >= 1000. => format!("{:.1} Mbps", rate / 1000.),
            Some(rate) => format!("{rate:.0} kbps"),
            None => String::new(),
        }
    }

    fn audio_spec(self) -> String {
        let sample_rate = match self.integer("audioSampleRate") {
            Some(hz) if hz >= 1000 => format!("{} kHz", f64::from(hz) / 1000.),
            Some(hz) => format!("{hz} Hz"),
            None => String::new(),
        };
        let channels = match self.integer("audioChannels") {
            Some(1) => "单声道".into(),
            Some(2) => "立体声".into(),
            Some(n) => format!("{n} 声道"),
            None => String::new(),
        };
        spec(&[
            self.codec("audioCodecLabel", "audioCodec"),
            &self.bitrate("audioBitrateKbps"),
            &sample_rate,
            &channels,
        ])
    }

    fn aac_fallback(self) -> bool {
        self.sources()
            .into_iter()
            .find_map(|v| v["audioFallbackReason"].as_str())
            == Some("flac-to-aac")
    }

    fn hires_flac(self, quality: u32) -> bool {
        let codec = self.codec("audioCodecLabel", "audioCodec");
        !self.aac_fallback()
            && (codec.eq_ignore_ascii_case("Hi-Res FLAC")
                || quality == 30251 && (codec.is_empty() || codec.eq_ignore_ascii_case("flac")))
    }
}

fn spec(fields: &[&str]) -> String {
    let mut out = String::new();
    for &value in fields.iter().filter(|s| !s.is_empty()) {
        if !out.is_empty() {
            out.push_str(" · ");
        }
        out.push_str(value);
    }
    if out.is_empty() { "—".into() } else { out }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
enum NativeLabel {
    Quality,
    Codec,
    Line,
    Subtitle,
    Timer,
    Dimensions,
    VideoSpec,
    AudioSpec,
    Chain,
}
#[derive(Deserialize)]
#[serde(untagged)]
enum Label {
    Text(String),
    Ref { native: NativeLabel },
}
#[derive(Deserialize)]
struct Group {
    title: String,
    rows: Vec<HubRow>,
}
#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
enum HubRow {
    Link {
        label: String,
        meta: Label,
        target: Option<String>,
    },
    Focus {
        on: bool,
        next: bool,
    },
    Volume,
}
impl HubRow {
    fn height(&self) -> f32 {
        match self {
            Self::Link { .. } => 46.,
            Self::Focus { .. } => 58.4,
            Self::Volume => 71.9,
        }
    }
}

impl Drawer<'_> {
    fn detail(&self) -> &Value {
        self.props
            .get("detail")
            .or_else(|| self.queue.extra.get("detail"))
            .unwrap_or(&self.route["detail"])
    }
    fn parts(&self) -> &[Value] {
        list(self.props.get("parts").unwrap_or(&self.detail()["parts"]))
    }
    fn season(&self) -> &Value {
        self.props.get("season").unwrap_or(&self.detail()["season"])
    }
    fn episodes(&self) -> usize {
        let season = self.season();
        (ms(&season["epCount"]) as usize).max(
            list(&season["sections"])
                .iter()
                .map(|s| list(&s["episodes"]).len())
                .sum(),
        )
    }
    fn chapters(&self) -> &[Value] {
        if self.preferences.chapters {
            list(&self.props["chapters"])
        } else {
            &[]
        }
    }
    fn queue_enabled(&self) -> bool {
        self.preferences.queue || self.queue.extra["enabled"] == true || self.queue_count() > 0
    }
    fn queue_count(&self) -> usize {
        if !self.preferences.keep_queue {
            return 0;
        }
        list(&self.queue.extra["items"]).len()
    }
    fn queue_facts(&self) -> Value {
        let chapters = self.chapters().len();
        let track_chapters = if chapters == 0 && self.preferences.keep_chapters {
            self.tracks
                .chapters
                .as_slice()
                .iter()
                .filter(|b| {
                    matches!(
                        b,
                        TrackWidget::Row {
                            action: Action::Run("player.seek", _),
                            ..
                        }
                    )
                })
                .count()
        } else {
            0
        };
        let extra = &self.queue.extra;
        json!({"enabled":self.queue_enabled(),"count":self.queue_count(),
        "episodes":self.episodes().min(u32::MAX as usize),"parts":self.parts().len(),
        "chapters":chapters,"trackChapters":track_chapters,"playMode":s(&extra["playMode"]),
        "autoNext":extra["autoNext"].as_bool().unwrap_or(self.preferences.auto)})
    }
    fn audio_focus(&self) -> bool {
        self.props["audioFocusMode"]
            .as_bool()
            .unwrap_or(self.status.audio_only)
    }
    fn active_plugins(&self) -> usize {
        if let Some(nodes) = self.props["activeNodes"].as_array() {
            return nodes.len();
        }
        self.props["activePluginCount"]
            .as_u64()
            .map_or_else(|| self.plugin_names().len(), |v| v as usize)
    }
    fn plugin_names(&self) -> Vec<&str> {
        list(&self.props["activePluginNames"])
            .iter()
            .map(s)
            .collect()
    }
    fn stream(&self) -> StreamInfo<'_> {
        StreamInfo {
            supplied: &self.props["streamInfo"],
            observed: &self.status.stream_info,
        }
    }
    fn video_quality_id(&self) -> u32 {
        self.stream()
            .integer("videoQuality")
            .unwrap_or(self.status.quality)
    }
    fn audio_quality_id(&self) -> u32 {
        self.stream()
            .integer("audioQuality")
            .unwrap_or(self.status.audio_quality)
    }
    fn aspect(&self) -> &str {
        self.route
            .get("aspectRatio")
            .or_else(|| self.props.get("aspectRatio"))
            .map(s)
            .unwrap_or(&self.preferences.aspect)
    }
    fn label(&self, label: &Label) -> String {
        let info = self.stream();
        let Label::Ref { native } = label else {
            let Label::Text(text) = label else {
                unreachable!()
            };
            return text.clone();
        };
        match native {
            NativeLabel::Quality => s(&self.props["qualityLabel"]).trim().to_owned(),
            NativeLabel::Line => live_line(&self.status.lines, self.status.line).into_owned(),
            NativeLabel::Timer => s(&self.props["sleepLabel"]).into(),
            NativeLabel::Subtitle => self
                .tracks
                .captions
                .primary
                .iter()
                .find(|b| b.active)
                .map(|b| b.label.clone())
                .unwrap_or_default(),
            NativeLabel::Codec => info.codec("audioCodecLabel", "audioCodec").into(),
            NativeLabel::Dimensions => {
                let mut text = format!(
                    "{} × {}",
                    info.integer("videoWidth").unwrap_or_default(),
                    info.integer("videoHeight").unwrap_or_default()
                );
                if let Some(fps) = info.number("fps") {
                    text += &format!(" · {}fps", (fps * 100.).round() / 100.);
                }
                text
            }
            NativeLabel::VideoSpec => spec(&[
                info.codec("videoCodecLabel", "videoCodec"),
                &info.bitrate("videoBitrateKbps"),
            ]),
            NativeLabel::AudioSpec => info.audio_spec(),
            NativeLabel::Chain => {
                let chain = self.plugin_names();
                if chain.is_empty() {
                    "直通（未启用插件）".into()
                } else {
                    chain.join(" → ")
                }
            }
        }
    }
    fn mirror(&self) -> bool {
        self.route
            .get("mirrorHorizontal")
            .or_else(|| self.props.get("mirrorHorizontal"))
            .map(|v| v == true)
            .unwrap_or(self.preferences.mirror)
    }
    fn points(&self) -> [Option<u64>; 2] {
        ["loopA", "loopB"].map(|k| self.props.get(k).unwrap_or(&self.queue.extra[k]).as_u64())
    }
    fn header(&self, ui: &mut Ui<'_>, x: f32, y: f32, w: f32) {
        let theme = ui.p;
        let title = &self.header.title;
        let bar_area = Rect::from_xywh((x - 10.).max(0.), (y - 3.).max(0.), w + 20., 44.);
        let bar = crate::components::TopBar::layout(bar_area, 44., 0.);
        if let Some(parent) = &self.header.back {
            crate::components::icon_button(ui, bar.back, "back", 18., theme.ink, more(parent));
            left(
                ui,
                [
                    bar.title.left,
                    bar.title.top,
                    bar.title.width(),
                    bar.title.height(),
                ],
                title,
                (15., 600, theme.ink),
            );
        } else {
            left(
                ui,
                [x, bar_area.top, (bar.actions.left - x).max(0.), 44.],
                title,
                (15., 600, theme.ink),
            );
        }
        crate::components::icon_button(ui, bar.actions, "close", 18., theme.ink, run("ui.dismiss"));
    }

    fn content(&self, f: &mut Flow<'_, '_>) -> Option<(usize, f32, f32)> {
        match self.header.section.as_str() {
            "quality" | "audio" | "speed" | "line" => self.options(f),
            "sleep" => self.sleep(f),
            "plugins" => self.plugins(f),
            "display" => self.display(f),
            "info" => self.info(f),
            "queue" => self.queue(f),
            "loop" => self.practice(f),
            "subtitles" => return self.subtitles(f),
            "danmaku" => self.danmaku(f),
            "hub" => self.hub(f),
            _ => f.notice("无法打开播放器设置"),
        }
        None
    }

    fn hub(&self, f: &mut Flow<'_, '_>) {
        let st = self.status;
        let info = self.stream();
        let range = match self.points() {
            [Some(a), Some(b)] => format!("{}–{}", time(a), time(b)),
            _ => String::new(),
        };
        let inputs = json!({
            "live":st.live,"pending":self.props["qualityPending"]==true,
            "quality":self.video_quality_id(),"customQuality":!s(&self.props["qualityLabel"]).trim().is_empty(),
            "audio":self.audio_quality_id(),"codec":!info.codec("audioCodecLabel","audioCodec").is_empty(),
            "hires":info.hires_flac(self.audio_quality_id()),"offline":st.offline||info.flag("offline"),"audioOnly":info.flag("audioOnly"),
            "videoChoices":!st.qualities.is_empty(),"audioChoices":!st.audio_qualities.is_empty(),"lines":!st.lines.is_empty(),
            "speed":st.speed.clamp(0.,u32::MAX as f64),
            "showDanmaku":self.preferences.comments,
            "danmaku":self.props["danmakuEnabled"].as_bool().unwrap_or_else(||button(&self.tracks.general,"tracks.danmaku").is_some_and(|b|b.active)),
            "comments":self.danmaku_count().to_string(),"queue":self.queue_facts(),"aspect":self.aspect(),"mirror":self.mirror(),
            "downloading":self.props["downloadPending"]==true,"focus":self.audio_focus(),"subtitles":self.preferences.subtitles,
            "loading":self.props["subtitleStatus"]=="loading"||self.tracks.captions.fetching_catalog,
            "login":self.props["subtitleNeedLogin"]==true||self.tracks.captions.login,
            "primary":!self.tracks.captions.primary.is_empty(),
            "selected":self.props["subtitleActive"]!=false&&self.tracks.captions.primary.iter().any(|b|b.active),
            "range":range,"bookmarks":list(&self.queue.extra["bookmarks"]).len(),"timer":!s(&self.props["sleepLabel"]).is_empty(),
            "plugins":self.active_plugins().min(u32::MAX as usize),"external":self.props["externalEffect"]==true
        });
        match decide::<Vec<Group>>(&self.vm, "hub", inputs) {
            Ok(groups) => {
                for group in groups.iter() {
                    self.group(f, &group.title, &group.rows);
                    f.y += 14.;
                }
            }
            Err(e) => f.notice(&e),
        }
    }
    fn group(&self, f: &mut Flow<'_, '_>, title: &str, rows: &[HubRow]) {
        let theme = f.ui.p;
        f.label(title);
        f.y += 6.;
        let height = 2. + rows.iter().map(HubRow::height).sum::<f32>();
        f.row(height, |ui, b @ [x, top, w, _]| {
            card(ui, b);
            let mut y = top + 1.;
            for (i, row) in rows.iter().enumerate() {
                let h = row.height();
                if i > 0 {
                    ui.rect(x + 15., y, w - 16., 1., 0., theme.line);
                }
                match row {
                    HubRow::Link {
                        label,
                        meta,
                        target,
                    } => {
                        let value = self.label(meta);
                        let action = match target.as_deref() {
                            None => Action::None,
                            Some("screenshot") => run("player.screenshot"),
                            Some(section) => more(section),
                        };
                        let (ink, muted) = if action == Action::None {
                            (theme.ink.with_a(102), theme.muted.with_a(102))
                        } else {
                            (theme.ink, theme.muted)
                        };
                        let label_w = (ui.measure(label, 13., false) + 1.).min(w - 52.);
                        left(ui, [x + 15., y, label_w, h], label, (13., 400, ink));
                        if matches!(action, Action::Run("player.screenshot", _)) && !self.touch {
                            let hint = [x + w - 60.2, y + (h - 19.1) / 2., 23.2, 19.1];
                            panel(ui, hint, 6., theme.hover, theme.strong);
                            center(ui, hint, "S", (11.2, 400, theme.secondary));
                        } else {
                            right(
                                ui,
                                [x + 23.8 + label_w, y, w - 60.8 - label_w, h],
                                &value,
                                (12., 400, muted),
                            );
                        }
                        chevron(ui, x + w - 28.2, y + h / 2., muted);
                        hit(ui, [x + 1., y, w - 2., h], action);
                    }
                    HubRow::Focus { on, next } => {
                        let on = *on;
                        left(
                            ui,
                            [x + 15., y, w - 75., h],
                            "纯听省电模式",
                            (13., 400, theme.ink),
                        );
                        hit(
                            ui,
                            [x + 1., y, w - 2., h],
                            Action::Run("player.audioFocus", json!(next)),
                        );
                        switch(
                            ui,
                            "drawer.audioFocus",
                            x + w - 13.,
                            y + h / 2.,
                            on,
                            Action::None,
                        );
                    }
                    HubRow::Volume => {
                        let v = self.status.volume.clamp(0., 1.);
                        let r = [x + 15., y + 10., w - 30., 19.5];
                        left(ui, r, "音量", (13., 400, theme.ink));
                        right(
                            ui,
                            r,
                            &format!("{}%", (v * 100.).round() as u32),
                            (12., 400, theme.muted),
                        );
                        slider(ui, x + 15., y + 47.9, w - 30., v, |value| {
                            Action::Run("player.volume", json!((value * 20.).round() as f64 / 20.))
                        });
                    }
                }
                y += h;
            }
        });
    }
}

fn option(f: &mut Flow<'_, '_>, label: &str, active: bool, action: Action, h: f32) {
    let theme = f.ui.p;
    f.row(h, |ui, b @ [x, y, w, h]| {
        if active {
            panel(ui, b, 10., theme.soft, theme.strong);
            ui.icon("check", x + w - 31., y + h / 2. - 8., 16., theme.ink);
        }
        left(
            ui,
            [x + 15., y, w - if active { 54. } else { 30. }, h],
            label,
            if active {
                (14., 600, theme.ink)
            } else {
                (14., 400, theme.secondary)
            },
        );
        hit(ui, b, action);
    });
    f.y += 4.;
}

fn segments(ui: &mut Ui<'_>, key: &'static str, [x, y, w, h]: Box4, items: &[Button], size: f32) {
    let entries: Vec<_> = items
        .iter()
        .map(|t| crate::tabs::Entry::new(&t.label, t.active, t.action.clone()))
        .collect();
    crate::tabs::segmented(ui, key, x, y, w, h, &entries, size);
}

// Match the Vue scene store's persistent fields. The native player also
// accepts positional parameter slots, which the store saves as a sparse map.
fn scene_node(node: &Value) -> Option<Value> {
    let plugin = s(&node["pluginId"]).trim();
    let kind = s(&node["nodeId"]).trim();
    if plugin.is_empty() || kind.is_empty() || plugin.eq_ignore_ascii_case("$host") {
        return None;
    }
    let mut out = json!({"pluginId":plugin,"nodeId":kind});
    let mut parameters = serde_json::Map::new();
    let mut add = |key: String, value: &Value| {
        if let Some(n) = value.as_f64().filter(|n| n.is_finite()) {
            parameters.insert(key, json!(n));
        }
    };
    match &node["parameters"] {
        Value::Object(values) => {
            for (key, value) in values {
                add(key.clone(), value);
            }
        }
        Value::Array(values) => {
            for (i, value) in values.iter().enumerate() {
                add(i.to_string(), value);
            }
        }
        _ => {}
    }
    if !parameters.is_empty() {
        out["parameters"] = Value::Object(parameters);
    }
    if let Some(config) = node["configuration"].as_object().filter(|m| !m.is_empty()) {
        out["configuration"] = Value::Object(config.clone());
    }
    Some(out)
}

fn scene_matches(scene: &Value, active: &[Value]) -> bool {
    let nodes = list(&scene["nodes"]);
    !active.is_empty()
        && active.len() == nodes.len()
        && nodes
            .iter()
            .zip(active)
            .all(|(node, current)| scene_node(node).as_ref() == Some(current))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ScenePanel {
    scenes: bool,
    loading: bool,
    manage: bool,
    heading: String,
    edit: Option<String>,
    count_label: String,
    rename_title: String,
    copy_title: String,
    save_title: String,
    add: String,
    dry: String,
    rearrange: String,
    chain: Option<String>,
    menu: Vec<SceneEntry>,
    remove: String,
    overwrite: String,
    save: bool,
    bypass: bool,
    temporary: Option<Temporary>,
    sortable: bool,
    expanded: bool,
    moves: Vec<[Option<usize>; 2]>,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Temporary {
    enable_bypass: bool,
    label: String,
    description: String,
}
#[derive(Deserialize)]
struct SceneEntry {
    label: String,
    action: SceneAction,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
enum SceneAction {
    Restore,
    Rename,
    Copy,
    Overwrite,
}

fn scene_save(nodes: &[Value], label: &str) -> Action {
    Action::Input {
        label: label.into(),
        initial: String::new(),
        submit: Box::new(Action::Run(
            "audioScenes.save",
            json!({"name":"$input","nodes":nodes}),
        )),
    }
}

fn scene_restore(scene: &Value) -> Action {
    Action::Run("audioScenes.restore", json!({"id":scene["id"]}))
}

impl ScenePanel {
    fn remove_action(&self, scene: &Value) -> Action {
        Action::Confirm(
            self.remove.replace("$name", s(&scene["name"])),
            Box::new(Action::Run("audioScenes.remove", json!({"id":scene["id"]}))),
        )
    }
    fn menu_action(&self, scene: &Value, active: &[Value]) -> Action {
        let id = &scene["id"];
        let name = s(&scene["name"]);
        Action::Menu(
            self.menu
                .iter()
                .map(|entry| {
                    let action = match entry.action {
                        SceneAction::Restore => scene_restore(scene),
                        SceneAction::Rename => Action::Input {
                            label: self.rename_title.clone(),
                            initial: name.into(),
                            submit: Box::new(Action::Run(
                                "audioScenes.rename",
                                json!({"id":id,"name":"$input"}),
                            )),
                        },
                        SceneAction::Copy => scene_save(list(&scene["nodes"]), &self.copy_title),
                        SceneAction::Overwrite => Action::Confirm(
                            self.overwrite.replace("$name", name),
                            Box::new(Action::Run(
                                "audioScenes.save",
                                json!({"id":id,"name":name,"nodes":active}),
                            )),
                        ),
                    };
                    Button::new(&entry.label, action)
                })
                .collect(),
        )
    }
}

pub(crate) fn live_selector(live: bool, section: &str) -> bool {
    live && matches!(section, "quality" | "line")
}

impl Drawer<'_> {
    fn choices(&self) -> Result<Rc<Vec<Choice>>, String> {
        let st = self.status;
        let (key, input) = match self.header.section.as_str() {
            "quality" => (
                "quality",
                json!({"values":st.qualities,"current":self.video_quality_id(),"live":st.live}),
            ),
            "audio" => (
                "audio",
                json!({"values":st.audio_qualities,"current":self.audio_quality_id()}),
            ),
            "line" => (
                "line",
                json!({"count":st.lines.len(),"current":(st.line<st.lines.len()).then_some(st.line)}),
            ),
            "speed" => ("speed", json!({"speed":st.speed.clamp(0.,u32::MAX as f64)})),
            _ => return Err("选项不可用".into()),
        };
        decide(&self.vm, key, input)
    }
    fn choice_label(&self, choice: &Choice) -> String {
        if matches!(choice.action, Pick::Line) {
            live_line(&self.status.lines, ms(&choice.value) as usize).into_owned()
        } else {
            choice.label.clone()
        }
    }
    fn live_options(&self, ui: &mut Ui<'_>, popup: &mut crate::app::popup::Popup, stage: Box4) {
        let theme = ui.p;
        let quality = self.header.section == "quality";
        let choices = match self.choices() {
            Ok(v) => v,
            Err(e) => {
                ui.text(
                    &e,
                    stage[0] + 16.,
                    stage[1] + 16.,
                    stage[2] - 32.,
                    14.,
                    false,
                    theme.ink,
                    1,
                );
                ui.hit(stage[0], stage[1], stage[2], stage[3], run("ui.dismiss"));
                return;
            }
        };
        let count = choices.len();
        let [sx, sy, sw, sh] = stage;
        let [ax, ay, aw, _] = ui.scene.live_anchors[usize::from(quality)].unwrap_or([
            sx + sw - 16.,
            sy + sh - 60.,
            0.,
            0.,
        ]);
        let narrow = ui.w <= 600.;
        let row = if narrow || self.touch { 44. } else { 36. };
        // Reserve 3-row minimum height while live options are loading so the
        // menu does not snap vertically when qualities/lines arrive.
        let visible_rows = count.max(3);
        let extent = ((row + 2.) * visible_rows as f32 - 2.).max(row);
        let (x, y, width, height, header) = if narrow {
            let safe = self.props["safeBottom"].as_f64().unwrap_or_default() as f32;
            let w = (ui.w - 24.).clamp(1., 416.);
            let h = (extent + 66.).min(ui.h * 0.65).min(384.);
            let y = (ui.h - h - safe.max(12.)).max(0.);
            popup.scrim(ui, theme.scrim);
            popup.drawer(ui, [0., y, ui.w, ui.h - y], true);
            ((ui.w - w) / 2., y, w, h, 56.)
        } else {
            let w = 96_f32.max(aw + 12.);
            let h = (extent + 10.).min(224.).min(ui.h * 0.48);
            let x = (ax + aw - w).clamp(8., (ui.w - w - 8.).max(8.));
            let y = (ay - 8. - h).clamp(6., (ui.h - h - 6.).max(6.));
            popup.group(ui, false, (x + w, y + h));
            (x, y, w, h, 0.)
        };
        let r = if narrow { 16. } else { 12. };
        let bg = if narrow {
            theme.surface
        } else {
            theme.surface_elevated
        };
        crate::components::panel_shadow(ui, x, y, width, height, r, true);
        ui.rect(x, y, width, height, r, bg);
        ui.border(x, y, width, height, r, theme.strong);
        ui.hit(x, y, width, height, Action::None);
        if narrow {
            ui.text(
                &self.header.title,
                x + 16.,
                y + 16.,
                width - 80.,
                15.,
                true,
                theme.ink,
                1,
            );
            crate::components::icon_button(
                ui,
                Rect::from_xywh(x + width - 52., y + 6., 44., 44.),
                "close",
                20.,
                theme.ink,
                Action::Run("ui.dismiss", Value::Null),
            );
            ui.rect(x + 1., y + header - 1., width - 2., 1., 0., theme.line);
        }
        let inner = width - 10.;
        ui.scroll(
            "drawer",
            x + 5.,
            y + header + 5.,
            inner,
            (height - header - 10.).max(1.),
            |ui| {
                for (i, choice) in choices.iter().enumerate() {
                    let label = self.choice_label(choice);
                    let active = choice.active;
                    let action = choice.action();
                    let y = (row + 2.) * i as f32;
                    if active {
                        ui.rect(0., y, inner, row, 8., theme.soft);
                    }
                    ui.text(
                        &label,
                        10.4,
                        y + (row - 18.) / 2.,
                        inner - 16.,
                        13.,
                        active,
                        if active { theme.ink } else { theme.secondary },
                        1,
                    );
                    ui.hit(0., y, inner, row, action);
                }
                if count == 0 {
                    for i in 0..3 {
                        let y = (row + 2.) * i as f32;
                        let frac = [0.68, 0.54, 0.46][i];
                        ui.rect(
                            10.,
                            y + (row - 12.) * 0.5,
                            (inner - 20.) * frac,
                            12.,
                            6.,
                            theme.soft,
                        );
                    }
                }
                extent
            },
        );
    }
    fn options(&self, f: &mut Flow<'_, '_>) {
        match self.choices() {
            Ok(choices) => {
                for c in choices.iter() {
                    option(f, &self.choice_label(c), c.active, c.action(), 46.);
                }
                if !choices.is_empty() {
                    f.y -= 4.;
                }
            }
            Err(e) => f.notice(&e),
        }
    }

    fn sleep(&self, f: &mut Flow<'_, '_>) {
        #[derive(Deserialize)]
        struct Timer {
            summary: Option<String>,
            cancel: Choice,
            options: Vec<Choice>,
        }
        let theme = f.ui.p;
        let fading = self.props["sleepFading"] == true;
        let plan = match decide::<Timer>(
            &self.vm,
            "sleep",
            json!({"live":self.status.live,"mode":s(&self.props["sleepMode"]),
            "label":s(&self.props["sleepLabel"]),"fading":fading,"preset":self.props["sleepPreset"].as_u64().and_then(|n|u32::try_from(n).ok()),"queue":self.queue_count()}),
        ) {
            Ok(v) => v,
            Err(e) => return f.notice(&e),
        };
        if let Some(summary) = &plan.summary {
            f.row(
                if self.touch { 59.6 } else { 51.6 },
                |ui, b @ [x, y, w, h]| {
                    panel(ui, b, 12., theme.soft, theme.strong);
                    let bw = if fading { 74. } else { 50. };
                    let r = [x + w - bw - 13., y + 9.8, bw, h - 19.6];
                    panel(ui, r, 20., theme.surface, theme.line);
                    center(ui, r, &plan.cancel.label, (12., 500, theme.ink));
                    hit(ui, r, plan.cancel.action());
                    left(
                        ui,
                        [x + 15., y, w - bw - 40., h],
                        summary,
                        (13., 500, theme.ink),
                    );
                },
            );
            f.y += 12.;
        }
        let h = if self.touch { 48. } else { 46. };
        for c in &plan.options {
            option(f, &c.label, c.active, c.action(), h);
        }
        f.y -= 4.;
    }

    fn audio_scenes(
        &self,
        f: &mut Flow<'_, '_>,
        nodes: &[Value],
        items: &[Value],
        active: &[Value],
        plan: &ScenePanel,
    ) {
        let theme = f.ui.p;

        // PlayerPluginList.vue uses the viewport breakpoint, not the width
        // of the panel or the type of pointing device.
        let size = if f.ui.w <= 600. { 44. } else { 40. };
        let manage = plan.manage;
        f.row(
            if plan.edit.is_none() { 32. } else { size },
            |ui, [x, y, w, h]| {
                left(ui, [x, y, w, h], &plan.heading, (11.84, 400, theme.muted));
                if let Some(edit) = &plan.edit {
                    let end = x + w - size;
                    let color = if ui.hovered(end, y, size, h) {
                        theme.ink
                    } else {
                        theme.muted
                    };
                    right(ui, [end, y, size - 4., h], edit, (12.16, 400, color));
                    hit(
                        ui,
                        [end, y, size, h],
                        params(json!({"kind":"scenes","enabled":!manage})),
                    );
                    if manage {
                        ui.icon(
                            "refresh",
                            end - size / 2. - 7.6,
                            y + h / 2. - 7.6,
                            15.2,
                            theme.muted,
                        );
                        hit(
                            ui,
                            [end - size, y, size, h],
                            Action::Run("audioScenes.list", json!({})),
                        );
                    }
                }
            },
        );
        f.y += 4.;
        f.disclose("drawer.scenes.manage", manage, |f| {
            f.row(1., |ui, [x, y, w, h]| ui.rect(x, y, w, h, 0., theme.line));
            for item in items {
                f.row(48., |ui, [x, y, w, h]| {
                    if !ui.visible_band(y, h) {
                        return;
                    }
                    let name = s(&item["name"]);
                    let saved = list(&item["nodes"]);
                    let count = plan.count_label.replace("$count", &saved.len().to_string());
                    let space = w - 2. * size;
                    let count_w = ui.measure(&count, 11.84, false);
                    let available = (space - count_w - 20.).max(0.);
                    let label = paragraph(
                        ui,
                        name,
                        available,
                        (13.44, 500, theme.ink),
                        TextAlign::Left,
                        false,
                    );
                    let name_w = label.longest_line().min(available);
                    ui.paint(x, y, name_w, h, |canvas| {
                        label.paint(canvas, (0., (h - label.height()) / 2.))
                    });
                    left(
                        ui,
                        [
                            x + name_w + 8.,
                            y + 0.8,
                            count_w.min(space - name_w - 8.),
                            h,
                        ],
                        &count,
                        (11.84, 400, theme.muted),
                    );
                    let center = y + h / 2.;
                    ui.icon(
                        "more",
                        x + space + size / 2. - 8.,
                        center - 8.,
                        16.,
                        theme.muted,
                    );
                    hit(ui, [x, y, w - size, h], plan.menu_action(item, active));
                    let delete = [x + w - size, center - size / 2., size, size];
                    let color = if ui.hovered(delete[0], delete[1], size, size) {
                        ui.rect(delete[0], delete[1], size, size, 4., theme.soft);
                        ui.p.danger
                    } else {
                        theme.muted
                    };
                    ui.icon("trash", x + w - size / 2. - 7.6, center - 7.6, 15.2, color);
                    hit(ui, delete, plan.remove_action(item));
                    ui.rect(x, y + h - 1., w, 1., 0., theme.line);
                });
            }
        });
        if !manage {
            f.row(45., |ui, [x, y, w, _]| {
                let selected = items
                    .iter()
                    .position(|scene| nodes.len() == active.len() && scene_matches(scene, active));
                let bypass = if !plan.bypass {
                    Action::None
                } else {
                    Action::Run("player.pluginBypass", json!(true))
                };
                let mut entries = Vec::with_capacity(items.len() + 2);
                entries.push(crate::tabs::Entry::new(&plan.dry, !plan.bypass, bypass));
                for (i, item) in items.iter().enumerate() {
                    entries.push(crate::tabs::Entry::new(
                        s(&item["name"]),
                        selected == Some(i),
                        scene_restore(item),
                    ));
                }
                if plan.save {
                    entries.push(crate::tabs::Entry::new(
                        &plan.add,
                        false,
                        scene_save(active, &plan.save_title),
                    ));
                }
                let gap = if w < 360. { 14. } else { 22. };
                let natural: f32 = entries
                    .iter()
                    .map(|e| ui.measure(e.label, 13.12, true).max(44.))
                    .sum::<f32>()
                    + gap * (entries.len().saturating_sub(1)) as f32;
                if natural <= w {
                    crate::tabs::text_tabs(ui, "drawer.scenes", x, y, w, &entries, 13.12);
                } else {
                    let scroll = ui.rail_offset("drawer-scenes", 0., natural, w);
                    ui.hscroll("drawer-scenes", x, y, w, 44., |ui| {
                        crate::tabs::text_tabs(
                            ui,
                            "drawer.scenes",
                            0.,
                            0.,
                            natural,
                            &entries,
                            13.12,
                        );
                        natural
                    });
                    let fw = w.min(24.);
                    if scroll > 1. {
                        crate::components::fade_edge(ui, x, y, fw, 44., theme.surface, true);
                    }
                    if scroll + w < natural - 1. {
                        crate::components::fade_edge(
                            ui,
                            x + w - fw,
                            y,
                            fw,
                            44.,
                            theme.surface,
                            false,
                        );
                    }
                }
                ui.rect(x, y + 44., w, 1., 0., theme.line);
            });
        }
        f.y += 8.;
    }

    fn plugins(&self, f: &mut Flow<'_, '_>) {
        let theme = f.ui.p;
        let nodes = list(&self.props["activeNodes"]);
        let items = list(&self.props["audioScenes"]["items"]);
        let names = self.plugin_names();
        let active: Vec<_> = nodes.iter().filter_map(scene_node).collect();
        let plan = match decide::<ScenePanel>(
            &self.vm,
            "plugins",
            json!({
               "nodes":nodes.len(),"saved":items.len(),"count":self.active_plugins(),
               "active":!active.is_empty(),"loaded":self.props["audioScenes"].is_object(),
               "manage":self.route["drawerManageScenes"]==true,"order":self.route["drawerPluginOrder"]==true,
               "bypassed":self.props["pluginsBypassed"]==true,"names":names.len(),
               "capacity":miaobb_native_core::infrastructure::storage::sqlite::MAX_AUDIO_SCENES,
            }),
        ) {
            Ok(plan) => plan,
            Err(e) => return f.notice(&e),
        };
        if plan.loading {
            f.row(32., |ui, b| {
                left(ui, b, &plan.heading, (11.84, 400, theme.muted))
            });
            f.y += 4.;
            f.row(36., |ui, [x, y, w, _]| {
                ui.rect(x, y + 6., (w * 0.24).min(76.), 20., 10., theme.soft);
                ui.rect(
                    x + (w * 0.24).min(76.) + 14.,
                    y + 6.,
                    (w * 0.28).min(88.),
                    20.,
                    10.,
                    theme.soft,
                );
                ui.rect(x, y + 35., w, 1., 0., theme.line);
            });
            f.y += 8.;
        }
        f.disclose("drawer.audioScenes", plan.scenes, |f| {
            self.audio_scenes(f, nodes, items, &active, &plan);
        });
        if let Some(restore) = &plan.temporary {
            f.row(55.6, |ui, b @ [x, y, w, h]| {
                card(ui, b);
                left(
                    ui,
                    [x + 13., y, w - 118., h],
                    &restore.description,
                    (12., 500, theme.muted),
                );
                let btn = [x + w - 93., y + 9.8, 80., 36.];
                panel(ui, btn, 18., theme.surface, theme.line);
                center(ui, btn, &restore.label, (12., 500, theme.ink));
                hit(
                    ui,
                    btn,
                    Action::Run("player.pluginBypass", json!(restore.enable_bypass)),
                );
            });
            f.y += 10.4;
        }
        let expanded = plan.expanded;
        if plan.sortable {
            f.row(44., |ui, b @ [x, y, w, h]| {
                left(
                    ui,
                    [x + 14., y, w - 56., h],
                    &plan.rearrange,
                    (13., 500, theme.ink),
                );
                ui.icon(
                    if expanded { "up" } else { "down" },
                    x + w - 29.,
                    y + h / 2. - 7.6,
                    15.2,
                    theme.muted,
                );
                hit(
                    ui,
                    b,
                    params(json!({"kind":"pluginOrder","enabled":!expanded})),
                );
            });
        }
        f.disclose("drawer.plugins.order", expanded, |f| {
            for (i, (name, [prev, next])) in
                names.iter().zip(plan.moves.iter().copied()).enumerate()
            {
                f.row(44., |ui, [x, y, w, h]| {
                    left(ui, [x + 14., y, w - 108., h], name, (13., 400, theme.ink));
                    for (dx, to, path) in [
                        (88., prev, "M12 19V5 M5 12l7-7 7 7"),
                        (44., next, "M12 5v14 M5 12l7 7 7-7"),
                    ] {
                        glyph(
                            ui,
                            path,
                            x + w - dx + 14.,
                            y + 14.,
                            16.,
                            if to.is_some() {
                                theme.ink
                            } else {
                                theme.muted.with_a(100)
                            },
                        );
                        if let Some(to) = to {
                            ui.hit(
                                x + w - dx,
                                y,
                                44.,
                                44.,
                                Action::Run("player.pluginMove", json!({"from":i,"to":to})),
                            );
                        }
                    }
                });
            }
        });
        if let Some(chain) = &plan.chain {
            f.row(34., |ui, b| {
                left(
                    ui,
                    b,
                    &format!("{chain}{}", names.join(" → ")),
                    (12., 400, theme.muted),
                )
            });
        }
    }

    fn display(&self, f: &mut Flow<'_, '_>) {
        let theme = f.ui.p;
        f.label("画面比例");
        f.y += 8.;
        #[derive(Deserialize)]
        struct Display {
            options: Vec<Choice>,
            on: bool,
            next: bool,
        }
        let plan = match decide::<Display>(
            &self.vm,
            "display",
            json!({"aspect":self.aspect(),"mirror":self.mirror()}),
        ) {
            Ok(v) => v,
            Err(e) => return f.notice(&e),
        };
        let options: Vec<_> = plan.options.iter().map(Choice::button).collect();
        f.row(if self.touch { 52.4 } else { 44.4 }, |ui, b| {
            segments(ui, "drawer.aspect", b, &options, 12.)
        });
        f.y += 16.;
        f.row(68.4, |ui, b @ [x, y, w, h]| {
            card(ui, b);
            left(
                ui,
                [x + 15., y + 14.55, w - 82., 19.5],
                "水平镜像",
                (13., 400, theme.ink),
            );
            left(
                ui,
                [x + 15., y + 36.45, w - 82., 17.4],
                "仅翻转视频画面，不倒置弹幕与字幕",
                (12., 400, theme.muted),
            );
            let on = plan.on;
            hit(ui, b, params(json!({"kind":"mirror","enabled":plan.next})));
            switch(
                ui,
                "drawer.mirror",
                x + w - 15.,
                y + h / 2.,
                on,
                Action::None,
            );
        });
    }

    fn info(&self, f: &mut Flow<'_, '_>) {
        let theme = f.ui.p;
        let info = self.stream();
        let st = self.status;
        #[derive(Deserialize)]
        struct InfoRow {
            label: String,
            value: Label,
        }
        let rows = match decide::<Vec<InfoRow>>(
            &self.vm,
            "info",
            json!({
                "quality":self.video_quality_id(),"customQuality":!s(&self.props["qualityLabel"]).trim().is_empty(),
                "dimensions":info.integer("videoWidth").zip(info.integer("videoHeight")).is_some(),
                "live":st.live,"line":st.line<st.lines.len(),"offline":st.offline||info.flag("offline"),
                "audioOnly":info.flag("audioOnly"),"focus":self.audio_focus(),"fallback":info.aac_fallback()
            }),
        ) {
            Ok(v) => v,
            Err(e) => return f.notice(&e),
        };
        let width = f.w - 130.;
        let mut height = 2.;
        let mut lines = Vec::new();
        for row in rows.iter() {
            let title = row.label.as_str();
            let value = self.label(&row.value);
            let style = if title == "音轨状态" {
                (12., 400, theme.muted)
            } else {
                (13., 400, theme.ink)
            };
            let p = paragraph(f.ui, &value, width, style, TextAlign::Right, true);
            let h = (24. + p.height()).max(48.);
            height += h;
            lines.push((title, p, h));
        }
        f.row(height, |ui, b @ [x, top, w, _]| {
            card(ui, b);
            let mut y = top + 1.;
            for (title, value, h) in lines {
                if y > top + 1. {
                    ui.rect(x + 15., y, w - 16., 1., 0., theme.line);
                }
                left(
                    ui,
                    [x + 15., y + 12., 88., 19.5],
                    title,
                    (13., 400, theme.muted),
                );
                ui.paint(x + 115., y + 12., width, h - 24., |c| {
                    value.paint(c, (0., 0.))
                });
                y += h;
            }
        });
    }
}

fn clock_point(ms: u64) -> String {
    format!("{:02}:{:02}.{}", ms / 60_000, ms / 1000 % 60, ms / 100 % 10)
}
fn payload(action: &Action) -> &Value {
    match action {
        Action::Run(_, v) => v,
        Action::Confirm(_, a) | Action::Input { submit: a, .. } => payload(a),
        _ => &Value::Null,
    }
}

impl Drawer<'_> {
    fn practice(&self, f: &mut Flow<'_, '_>) {
        let theme = f.ui.p;
        let points = self.points();
        let active = matches!(points,[Some(a),Some(b)] if b>a);
        let count = ms(self
            .props
            .get("loopCount")
            .unwrap_or(&self.queue.extra["loopCount"]));
        let q = self.queue;
        let view = match decide::<PracticePlan>(
            &self.vm,
            "practice",
            json!({
                "playing":q.playing,"a":points[0].is_some(),"b":points[1].is_some(),"active":active,
                "count":count.to_string(),"saving":q.saving,"loading":q.loading,"failed":q.bookmark_error.is_some()
            }),
        ) {
            Ok(v) => v,
            Err(e) => return f.notice(&e),
        };
        let clear = &view.clear;
        f.row(32., |ui, [x, y, w, h]| {
            let summary = view.summary.as_str();
            left(
                ui,
                [x + 2.4, y, w - if clear.is_some() { 108. } else { 4.8 }, h],
                summary,
                (13., 400, theme.muted),
            );
            if let Some(b) = clear {
                let r = [x + w - 102.4, y, 100., h];
                panel(ui, r, h / 2., theme.soft, theme.line);
                center(ui, r, b, (12., 500, theme.ink));
                hit(ui, r, q.action("queue.loopClear"));
            }
        });
        f.y += 14.;
        let row_h = if self.touch { 60. } else { 56.6 };
        f.row(2. + row_h * 2., |ui, b @ [x, y, w, _]| {
            card(ui, b);
            ui.rect(x + 13., y + 1. + row_h, w - 14., 1., 0., theme.line);
            for (i, control) in view.points.iter().enumerate() {
                let (mark, nudge) = match control.point {
                    Point::A => ("queue.loopA", "queue.nudgeA"),
                    Point::B => ("queue.loopB", "queue.nudgeB"),
                };
                let name = &control.name;
                let cy = y + 1. + (i as f32 + 0.5) * row_h;
                let stamp = points[i].map_or_else(|| "--:--.-".into(), clock_point);
                left(
                    ui,
                    [x + 13., cy - 20.3, w - 192., 18.],
                    name,
                    (12., 400, theme.muted),
                );
                left(
                    ui,
                    [x + 13., cy - 0.7, w - 192., 21.],
                    &stamp,
                    (14., 600, theme.ink),
                );
                let h = if self.touch { 44. } else { 34. };
                let set = q.action(mark);
                for (step, (dx, width)) in view.marks.iter().zip([(171.2, 46.), (121.2, 48.6)]) {
                    let delta = step.delta;
                    let label = &step.label;
                    let r = [x + w - dx, cy - h / 2., width, h];
                    center(
                        ui,
                        r,
                        label,
                        (
                            12.,
                            400,
                            if control.nudge {
                                theme.muted
                            } else {
                                theme.muted.with_a(89)
                            },
                        ),
                    );
                    if control.nudge {
                        let mut args = payload(&set).clone();
                        args["deltaMs"] = json!(delta);
                        hit(ui, r, Action::Run(nudge, args));
                    }
                }
                let r = [x + w - 68.6, cy - h / 2., 55.6, h];
                panel(ui, r, 8., theme.hover, theme.line);
                center(ui, r, &view.set, (12., 550, theme.ink));
                hit(ui, r, set);
            }
        });
        f.y += 14.;
        self.practice_rates(f);
        f.y += 14.;
        let bookmarks = list(&self.queue.extra["bookmarks"]);
        f.row(19.5, |ui, b| {
            left(ui, b, &view.heading, (13., 500, theme.muted));
            right(
                ui,
                b,
                &format!("{}/{}", bookmarks.len(), view.limit),
                (12., 400, theme.muted),
            );
        });
        f.y += 10.;
        if view.show_save {
            let save = view.save.as_ref().and_then(|label| {
                let [Some(a), Some(b)] = points else {
                    return None;
                };
                Some(Action::Input {
                    label: label.clone(),
                    initial: format!("{} – {}", bookmark_time(a), bookmark_time(b)),
                    submit: Box::new(Action::Run(
                        "queue.bookmarkSave",
                        json!({"session":q.session,"label":"$input"}),
                    )),
                })
            });
            f.row(
                if self.touch { 52.4 } else { 42.4 },
                |ui, b @ [x, y, w, h]| {
                    panel(ui, b, h / 2., theme.soft, theme.line);
                    left(
                        ui,
                        [x + 15., y, w - 83., h],
                        "片段名称（选填，留空自动命名）",
                        (13., 400, ui.p.tertiary),
                    );
                    let r = [x + w - 57., y + 4.2, 52., h - 8.4];
                    ui.rect(
                        r[0],
                        r[1],
                        r[2],
                        r[3],
                        h / 2.,
                        if save.is_some() {
                            theme.cta
                        } else {
                            theme.cta.with_a(115)
                        },
                    );
                    center(
                        ui,
                        r,
                        if save.is_some() {
                            "保存"
                        } else {
                            "保存中"
                        },
                        (12., 550, theme.on_cta),
                    );
                    if let Some(action) = save {
                        hit(ui, b, action.clone());
                        if let Action::Input { submit, .. } = &action {
                            let mut data = payload(submit).clone();
                            data["label"] = json!("");
                            hit(ui, r, Action::Run("queue.bookmarkSave", data));
                        }
                    }
                },
            );
        } else {
            f.row(40.8, |ui, b @ [x, y, w, h]| {
                panel(ui, b, 10., theme.soft, theme.line);
                left(
                    ui,
                    [x + 14.6, y, w - 29.2, h],
                    "设定 A-B 区间后可保存常用片段",
                    (12., 400, theme.muted),
                );
            });
        }
        if let Some(text) = &view.progress {
            f.row(34., |ui, r| left(ui, r, text, (12., 400, theme.muted)))
        }
        if let (Some(retry), Some((failure, action))) = (&view.retry, &q.bookmark_error) {
            let text = format!("{}{failure}", retry.prefix);
            f.row(34., |ui, r| left(ui, r, &text, (12., 400, theme.muted)));
            chips(f, &[Button::new(&retry.label, action.clone())], 34., false);
        }
        if !view.visible {
            return;
        }
        let mut saved: Vec<_> = bookmarks.iter().collect();
        saved.sort_by_key(|item| {
            (
                ms(&item["startMs"]),
                ms(&item["endMs"]),
                ms(&item["createdAt"]),
            )
        });
        for (i, item) in saved.into_iter().enumerate() {
            let (a, b) = (ms(&item["startMs"]), ms(&item["endMs"]));
            let selected = active && points == [Some(a), Some(b)];
            let status = if selected { view.active.as_str() } else { "" };
            let title = item["label"].as_str().unwrap_or(&view.untitled);
            let meta = format!("{status}{} – {}", bookmark_time(a), bookmark_time(b));
            let args = json!({"session":q.session,"id":item["id"]});
            f.y += if i == 0 { 10. } else { 4. };
            f.row(
                if self.touch { 54. } else { 50. },
                |ui, b @ [x, y, w, h]| {
                    panel(
                        ui,
                        b,
                        10.,
                        if selected { theme.hover } else { theme.soft },
                        theme.line,
                    );
                    left(
                        ui,
                        [x + 13., y + h / 2. - 20., w - 70., 20.],
                        title,
                        (13., 500, theme.ink),
                    );
                    left(
                        ui,
                        [x + 13., y + h / 2. + 1., w - 70., 18.],
                        &meta,
                        (12., 400, theme.muted),
                    );
                    hit(ui, b, Action::Run("queue.bookmarkApply", args.clone()));
                    if let Some(prompt) = &view.remove {
                        ui.icon("trash", x + w - 34.6, y + h / 2. - 7.6, 15.2, theme.muted);
                        ui.hit(
                            x + w - 49.,
                            y,
                            44.,
                            h,
                            Action::Confirm(
                                prompt.clone(),
                                Box::new(Action::Run("queue.bookmarkRemove", args)),
                            ),
                        );
                    }
                },
            );
        }
    }

    fn practice_rates(&self, f: &mut Flow<'_, '_>) {
        let theme = f.ui.p;
        #[derive(Deserialize)]
        struct Rates {
            rate: f64,
            steps: [Option<f64>; 2],
            reset: Option<f64>,
            options: Vec<Choice>,
        }
        let plan = match decide::<Rates>(
            &self.vm,
            "loop",
            json!({"speed":self.status.speed.clamp(0.,u32::MAX as f64)}),
        ) {
            Ok(v) => v,
            Err(e) => return f.notice(&e),
        };
        let rate = plan.rate;
        let step = if self.touch { 44. } else { 32. };
        let cell = if self.touch { 44. } else { 34. };
        let stepper = step + 6.8;
        f.row(
            26. + stepper + 10. + cell * 2. + 5.6,
            |ui, b @ [x, y, w, _]| {
                card(ui, b);
                left(
                    ui,
                    [x + 13., y + 13., w - 190., stepper],
                    "播放倍速",
                    (13., 500, theme.muted),
                );
                let sx = x + w - 165.4;
                panel(
                    ui,
                    [sx, y + 13., 152.4, stepper],
                    stepper / 2.,
                    theme.surface,
                    theme.line,
                );
                for (dx, width, label, next) in [
                    (3.4, 41.9, "-0.05", plan.steps[0]),
                    (104., 45., "+0.05", plan.steps[1]),
                ] {
                    let r = [sx + dx, y + 16.4, width, step];
                    let enabled = next.is_some();
                    center(
                        ui,
                        r,
                        label,
                        (
                            12.,
                            400,
                            if enabled {
                                theme.muted
                            } else {
                                theme.muted.with_a(82)
                            },
                        ),
                    );
                    if let Some(speed) = next {
                        hit(ui, r, Action::Run("player.speed", json!(speed)));
                    }
                }
                let readout = [sx + 47.7, y + 16.4, 54.6, step];
                if let Some(reset) = plan.reset {
                    ui.rect(readout[0], readout[1], 54.6, step, step / 2., theme.hover);
                    hit(ui, readout, Action::Run("player.speed", json!(reset)));
                }
                center(
                    ui,
                    readout,
                    &format!("{rate:.2}×"),
                    (
                        13.,
                        600,
                        if plan.reset.is_none() {
                            theme.ink.with_a(115)
                        } else {
                            theme.ink
                        },
                    ),
                );
                let cw = (w - 26. - 3. * 5.6) / 4.;
                for (i, c) in plan.options.iter().enumerate() {
                    let r = [
                        x + 13. + (i % 4) as f32 * (cw + 5.6),
                        y + 23. + stepper + (i / 4) as f32 * (cell + 5.6),
                        cw,
                        cell,
                    ];
                    if c.active {
                        ui.rect(r[0], r[1], cw, cell, 8., theme.cta);
                    } else {
                        panel(ui, r, 8., theme.surface, theme.line);
                    }
                    center(
                        ui,
                        r,
                        &c.label,
                        if c.active {
                            (12., 600, theme.on_cta)
                        } else {
                            (12., 500, theme.muted)
                        },
                    );
                    hit(ui, r, c.action());
                }
            },
        );
    }
}

// Action objects are opaque here. In particular, a lyrics import can carry
// Confirm -> Input -> Run with a media/version guard and an input placeholder.
fn chips(f: &mut Flow<'_, '_>, items: &[Button], h: f32, download: bool) {
    let theme = f.ui.p;
    let gap = if download { 6. } else { 6.4 };
    let (mut dx, mut dy) = (0., 0.);
    for item in items {
        let width =
            (f.ui.measure(&item.label, 12., false) + if download { 26. } else { 22.8 }).min(f.w);
        if dx > 0. && dx + width > f.w {
            dx = 0.;
            dy += h + gap;
        }
        if f.draw {
            let r = [f.x + dx, f.y + dy, width, h];
            let (bg, border, color) = if item.active {
                (theme.hover, theme.strong, theme.ink)
            } else {
                (
                    theme.soft,
                    theme.line,
                    if download {
                        theme.muted
                    } else {
                        theme.secondary
                    },
                )
            };
            panel(f.ui, r, h / 2., bg, border);
            center(
                f.ui,
                r,
                &item.label,
                (
                    12.,
                    if item.active {
                        600
                    } else if download {
                        500
                    } else {
                        400
                    },
                    color,
                ),
            );
            hit(f.ui, r, item.action.clone());
        }
        dx += width + gap;
    }
    if !items.is_empty() {
        f.y += dy + h;
    }
}

fn control_notice(f: &mut Flow<'_, '_>, v: &str) {
    let theme = f.ui.p;
    let p = paragraph(
        f.ui,
        v,
        f.w - 8.,
        (13., 400, theme.muted),
        TextAlign::Left,
        true,
    );
    f.row(p.height() + 14., |ui, [x, y, w, h]| {
        ui.paint(x + 4., y + 7., w - 8., h - 14., |c| p.paint(c, (0., 0.)))
    });
}
fn track_control(f: &mut Flow<'_, '_>, b: &TrackWidget, touch: bool) {
    let theme = f.ui.p;
    let h = if touch { 44. } else { 32. };
    match b {
        TrackWidget::Buttons(items) => chips(f, items, h, false),
        TrackWidget::Row {
            title,
            meta,
            action,
            buttons,
            ..
        } => {
            f.row(48., |ui, r @ [x, y, w, _]| {
                left(
                    ui,
                    [x + 4., y + 2., w - 8., 21.],
                    title,
                    (14., 500, theme.ink),
                );
                left(
                    ui,
                    [x + 4., y + 25., w - 8., 18.],
                    meta,
                    (12., 400, theme.muted),
                );
                hit(ui, r, action.clone());
            });
            chips(f, buttons, h, false);
        }
        TrackWidget::Text(v) => {
            control_notice(f, v);
        }
    }
}

impl Drawer<'_> {
    fn subtitles(&self, f: &mut Flow<'_, '_>) -> Option<(usize, f32, f32)> {
        let theme = f.ui.p;
        let toggle = button(&self.tracks.general, "tracks.subtitles");
        let view = &self.tracks.captions;
        let blocks = if view.rows.is_empty() && toggle.is_none() {
            &self.tracks.general
        } else {
            &view.rows
        };
        let primary = view.primary.as_slice();
        let secondary = view.secondary.as_slice();
        let offsets = view.offsets.as_slice();
        let cues: Vec<_> = blocks
            .iter()
            .filter_map(|b| match b {
                TrackWidget::Row {
                    action: Action::Run("player.seek", v),
                    ..
                } => Some(v),
                _ => None,
            })
            .collect();
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct SubtitlePanel {
            primary: bool,
            secondary: bool,
            toggle: bool,
            search: bool,
            offsets: bool,
            total: String,
            off: String,
            dual: String,
            title: String,
            offset: String,
            query: String,
            no_matches: String,
            empty: Option<String>,
        }
        let plan = match decide::<SubtitlePanel>(
            &self.vm,
            "subtitles",
            json!({
                "primary": !primary.is_empty(), "secondary":!secondary.is_empty(),
                "toggle":toggle.is_some(),"offsets":offsets.len(),"rows":blocks.len(),"cues":cues.len(),
            }),
        ) {
            Ok(plan) => plan,
            Err(e) => {
                f.notice(&e);
                return None;
            }
        };
        let active = cues.iter().rposition(|v| {
            ms(&v["ms"]) <= self.status.position_ms
                && v["endMs"]
                    .as_u64()
                    .is_none_or(|end| end > self.status.position_ms)
        });
        let h = if self.touch { 44. } else { 32. };
        if plan.primary {
            f.row(h, |ui, [x, y, w, h]| {
                let progress = if cues.is_empty() {
                    String::new()
                } else if let Some(i) = active {
                    format!("{} / {}", i + 1, cues.len())
                } else {
                    plan.total.clone()
                };
                let tail = if progress.is_empty() {
                    0.
                } else {
                    ui.measure(&progress, 11.52, false) + 8.
                };
                right(ui, [x, y, w, h], &progress, (11.52, 400, theme.muted));
                let entries: Vec<_> = toggle
                    .into_iter()
                    .chain(primary)
                    .map(|b| {
                        let off = matches!(b.action, Action::Run("tracks.subtitles", _));
                        let label = if off { &plan.off } else { b.label.as_str() };
                        let on = if off { !b.active } else { b.active };
                        crate::tabs::Entry::new(label, on, b.action.clone())
                    })
                    .collect();
                crate::tabs::pill_strip(
                    ui,
                    "drawer.subtitles.tracks",
                    "drawer-subtitles",
                    x,
                    y,
                    (w - tail).max(1.),
                    h,
                    &entries,
                    13.,
                );
            });
            f.y += 7.2;
            f.row(1., |ui, [x, y, w, h]| ui.rect(x, y, w, h, 0., theme.line));
        } else if plan.toggle
            && let Some(btn) = toggle
        {
            f.row(58.4, |ui, b @ [x, y, w, h]| {
                card(ui, b);
                left(
                    ui,
                    [x + 15., y, w - 75., h],
                    &plan.title,
                    (13., 400, theme.ink),
                );
                hit(ui, b, btn.action.clone());
                switch(
                    ui,
                    "drawer.subtitles",
                    x + w - 13.,
                    y + h / 2.,
                    btn.active,
                    Action::None,
                );
            });
            f.y += 8.;
        }
        if plan.secondary || plan.offsets {
            f.row(h, |ui, [x, y, w, h]| {
                if plan.secondary
                    && let Some(first) = secondary.first()
                {
                    let selected = secondary.iter().find(|v| v.active).unwrap_or(first);
                    let value = if payload(&selected.action)["track"].is_null() {
                        &plan.off
                    } else {
                        &selected.label
                    };
                    let width = (ui.measure(value, 13., false) + 62.).min(w - 180.);
                    left(ui, [x, y, 26., h], &plan.dual, (12., 400, theme.muted));
                    let r = [x + 30.4, y, width, h];
                    panel(ui, r, h / 2., theme.soft, theme.line);
                    left(
                        ui,
                        [x + 45.4, y, width - 44., h],
                        value,
                        (13., 500, theme.ink),
                    );
                    ui.icon("down", x + width + 3., y + h / 2. - 7.5, 15., theme.muted);
                    hit(ui, r, Action::Menu(secondary.to_vec()));
                }
                if plan.offsets
                    && let Some(offsets) = offsets.get(..3)
                {
                    right(
                        ui,
                        [x, y, w - 123.2, h],
                        &plan.offset,
                        (12., 400, theme.muted),
                    );
                    let value = &view.shift;
                    for (i, (dx, width, title)) in [
                        (120., 32., "−"),
                        (84.8, 49.6, value.as_str()),
                        (32., 32., "+"),
                    ]
                    .into_iter()
                    .enumerate()
                    {
                        let r = [x + w - dx, y, width, h];
                        let disabled = i == 1 && view.synced;
                        let tint = |c: Color| if disabled { c.with_a(c.a() / 2) } else { c };
                        panel(ui, r, h / 2., tint(theme.soft), tint(theme.line));
                        center(
                            ui,
                            r,
                            title,
                            if i == 1 {
                                (12., 400, tint(theme.muted))
                            } else {
                                (14., 400, theme.secondary)
                            },
                        );
                        hit(ui, r, offsets[i].action.clone());
                    }
                }
            });
            f.y += 7.2;
            f.row(1., |ui, [x, y, w, h]| ui.rect(x, y, w, h, 0., theme.line));
        }
        let query = if plan.search {
            s(&self.route["drawerSubtitleQuery"]).trim().to_lowercase()
        } else {
            String::new()
        };
        if plan.search {
            f.y += 7.2;
            f.row(
                if self.touch { 46. } else { 38. },
                |ui, b @ [x, y, w, h]| {
                    panel(ui, b, h / 2., theme.soft, theme.line);
                    ui.icon("search", x + 12., y + h / 2. - 7.6, 15.2, theme.muted);
                    left(
                        ui,
                        [x + 34., y, w - 76., h],
                        if query.is_empty() {
                            &plan.query
                        } else {
                            &query
                        },
                        (
                            13.,
                            400,
                            if query.is_empty() {
                                theme.muted
                            } else {
                                theme.ink
                            },
                        ),
                    );
                    hit(
                        ui,
                        b,
                        Action::Input {
                            label: plan.query.clone(),
                            initial: query.clone(),
                            submit: Box::new(params(
                                json!({"kind":"findSubtitle","text":"$input"}),
                            )),
                        },
                    );
                    if !query.is_empty() {
                        ui.icon("close", x + w - 28., y + h / 2. - 7., 14., theme.muted);
                        ui.hit(
                            x + w - 42.,
                            y,
                            42.,
                            h,
                            params(json!({"kind":"findSubtitle","text":""})),
                        );
                    }
                },
            );
            f.y += 4.;
        }

        let mut active_cue_scroll = None;
        let mut matched_any = false;
        f.route_body("drawer.subtitles.tracks", |f| {
            let mut line_index = 0_usize;
            let mut line_actions = offsets.get(3..);
            for block in blocks {
                if matches!(
                    block,
                    TrackWidget::Row {
                        action: Action::Run("player.seek", _),
                        ..
                    }
                ) && let Some(actions) = line_actions.take()
                {
                    if !actions.is_empty() {
                        chips(f, actions, h, false);
                    }
                    f.y += 5.6;
                }
                match block {
                    TrackWidget::Row {
                        title,
                        meta,
                        action: Action::Run("player.seek", v),
                        buttons,
                        ..
                    } => {
                        let i = line_index;
                        line_index += 1;
                        let at = ms(&v["ms"]);
                        let end = v["endMs"]
                            .as_u64()
                            .or_else(|| cues.get(i + 1).map(|v| ms(&v["ms"])));
                        let translation = v["secondaryText"]
                            .as_str()
                            .or_else(|| meta.split_once(" · ").map(|v| v.1))
                            .unwrap_or("");
                        let stamp = meta.split(" · ").next().unwrap_or_default();
                        if !query.is_empty()
                            && !title.to_lowercase().contains(&query)
                            && !translation.to_lowercase().contains(&query)
                            && !stamp.to_lowercase().contains(&query)
                        {
                            continue;
                        }
                        matched_any = true;
                        let on = active == Some(i);
                        let icon = if self.touch { 44. } else { 38. };
                        let width = f.w - 76.4 - icon;
                        // Keep constant weight (400) across active/inactive cues
                        // so line-wrapping never jumps when playback advances.
                        let p = paragraph(
                            f.ui,
                            title,
                            width,
                            (13.5, 400, if on { theme.ink } else { theme.muted }),
                            TextAlign::Left,
                            true,
                        );
                        let second = (!translation.is_empty()).then(|| {
                            paragraph(
                                f.ui,
                                translation,
                                width,
                                (12., 400, theme.muted),
                                TextAlign::Left,
                                true,
                            )
                        });
                        let text_h = p.height() + second.as_ref().map_or(0., |q| q.height() + 2.24);
                        let line_h = (text_h + 17.36).max(if self.touch { 46. } else { 42. });
                        let row_y = f.y;
                        if on && query.is_empty() {
                            active_cue_scroll = Some((i, row_y, line_h));
                        }
                        f.row(line_h, |ui, b @ [x, y, w, h]| {
                            if !ui.visible_band(y, h) {
                                return;
                            }
                            let range =
                                end.map(|end| (at.saturating_sub(200), end.saturating_add(200)));
                            let looping = range.is_some_and(|(a, b)| self.looping(a, b));
                            if looping {
                                panel(ui, b, 10., ui.p.accent.with_a(26), ui.p.accent.with_a(61));
                            } else if on {
                                panel(ui, b, 10., theme.soft, theme.line);
                            }
                            left(
                                ui,
                                [x + 12.2, y + 10.92, 43.2, 17.86],
                                stamp,
                                (11.52, 400, if on { ui.p.accent } else { theme.muted }),
                            );
                            ui.paint(x + 63.4, y + 8.68, width, text_h, |c| {
                                p.paint(c, (0., 0.));
                                if let Some(second) = second {
                                    second.paint(c, (0., p.height() + 2.24));
                                }
                            });
                            hit(ui, b, Action::Run("player.seek", v.clone()));
                            if let Some((a, b)) = range {
                                self.loop_button(
                                    ui,
                                    [x + w - icon - 1., y + (h - icon) / 2., icon, icon],
                                    a,
                                    b,
                                );
                            }
                        });
                        if !buttons.is_empty() {
                            chips(f, buttons, h, false);
                        }
                        f.y += 3.2;
                        continue;
                    }
                    _ => track_control(f, block, self.touch),
                }
                f.y += 5.6;
            }
            if let Some(actions) = line_actions {
                if !actions.is_empty() {
                    chips(f, actions, h, false);
                }
                f.y += 5.6;
            }
            if !query.is_empty() && !matched_any {
                f.notice(&plan.no_matches);
            }
            if let Some(empty) = &plan.empty {
                f.notice(empty);
            }
        });
        active_cue_scroll
    }

    fn looping(&self, a: u64, b: u64) -> bool {
        matches!(self.points(),[Some(x),Some(y)] if x.abs_diff(a)<=250 && y.abs_diff(b)<=250)
    }
    fn loop_button(&self, ui: &mut Ui<'_>, r @ [x, y, w, h]: Box4, a: u64, b: u64) {
        let theme = ui.p;
        let end = b.max(a.saturating_add(600));
        let end = if self.status.duration_ms > 0 {
            end.min(self.status.duration_ms)
        } else {
            end
        };
        let on = self.looping(a, end);
        ui.icon(
            "repeat",
            x + (w - 14.72) / 2.,
            y + (h - 14.72) / 2.,
            14.72,
            if on {
                ui.p.accent
            } else {
                theme.muted.with_a(156)
            },
        );
        hit(
            ui,
            r,
            if on {
                run("queue.loopClear")
            } else {
                Action::Run("queue.loopRange", json!({"startMs":a,"endMs":end}))
            },
        );
    }
}

fn id(v: &Value) -> String {
    if v.is_number() {
        v.to_string()
    } else {
        s(v).to_owned()
    }
}

impl Drawer<'_> {
    fn video_id(&self) -> String {
        let current = &self.queue.extra["currentItem"];
        [
            &self.props["videoId"],
            &self.route["videoId"],
            &self.detail()["videoId"],
            &current["videoId"],
        ]
        .into_iter()
        .map(id)
        .find(|v| !v.is_empty())
        .unwrap_or_default()
    }
    fn part_id(&self) -> String {
        [
            &self.props["partId"],
            &self.route["partId"],
            &self.queue.extra["currentItem"]["partId"],
        ]
        .into_iter()
        .map(id)
        .find(|v| !v.is_empty())
        .unwrap_or_default()
    }

    fn queue(&self, f: &mut Flow<'_, '_>) {
        let theme = f.ui.p;
        let extra = &self.queue.extra;
        let parts = self.parts();
        let chapters = self.chapters();
        let mut tracks = Vec::new();
        if chapters.is_empty() && self.preferences.keep_chapters {
            for b in self.tracks.chapters.as_slice() {
                if let TrackWidget::Row {
                    title,
                    action: Action::Run("player.seek", v),
                    ..
                } = b
                {
                    tracks.push(json!({"title":title,"fromMs":v["ms"],"toMs":v["endMs"]}));
                }
            }
        }
        let chapters = if chapters.is_empty() {
            &tracks[..]
        } else {
            chapters
        };
        let season = self.season();
        let sections = list(&season["sections"]);
        let vid = self.video_id();
        let active = sections
            .iter()
            .position(|v| {
                list(&v["episodes"])
                    .iter()
                    .any(|ep| self.current_episode(ep, &vid))
            })
            .unwrap_or_default();
        let mut facts = self.queue_facts();
        let index = extra["currentIndex"].as_i64().unwrap_or(-1);
        facts.as_object_mut().unwrap().extend(json!({
           "sections":sections.len(),"chosenSection":self.route["drawerSeason"].as_u64().and_then(|i|u32::try_from(i).ok()),
           "playingSection":active,"tab":s(&self.route["drawerQueueTab"]),"current":index>=0,"currentIndex":index,
           "reorder":self.route["drawerReorder"]==true,"saving":self.queue.updating,"resolving":self.queue.resolving,
           "live":self.queue.live,"ready":extra["ready"]==true,"failed":self.queue.error.is_some(),
           "countdown":extra["autoNextSeconds"]
        }).as_object().unwrap().clone());
        let view = match decide::<QueuePlan>(&self.vm, "queue", facts) {
            Ok(v) => v,
            Err(e) => return f.notice(&e),
        };
        let tab = view.tab.as_str();
        f.row(57.2, |ui, r @ [x, y, w, h]| {
            card(ui, r);
            let label=&view.mode;
            let path=match view.icon.as_str(){
                "single"=>Some("M17 2l4 4-4 4 M3 11V9a3 3 0 0 1 3-3h15 M7 22l-4-4 4-4 M21 13v2a3 3 0 0 1-3 3H3 M11 11l1-1v4"),
                "shuffle"=>Some("M18 3l3 3-3 3 M18 15l3 3-3 3 M3 6h2c7 0 7 12 14 12h2 M3 18h2c2 0 3-1 5-3 M14 9c2-2 3-3 5-3h2"),
                _=>None
            };
            let bw = ui.measure(label, 13., false) + 48.4;
            let b = [x + 8.2, y + 11.6, bw, 34.];
            panel(ui, b, 17., theme.surface, theme.line);
            if let Some(svg) = path {
                glyph(ui, svg, x + 21.2, y + 21., 15.2, theme.ink);
            } else {
                ui.icon("repeat", x + 21.2, y + 21., 15.2, theme.ink);
            }
            left(ui, [x + 43.6, y, bw - 47., h], label, (13., 500, theme.ink));
            hit(ui, b, run("queue.mode"));
            let on=view.auto_next;
            left(
                ui,
                [x + w - 113., y, 54., h],
                &view.mode_caption,
                (13., 400, theme.secondary),
            );
            let toggle_x = (x + 8.2 + bw + 8.).min(x + w - 113.);
            ui.hit(
                toggle_x,
                y,
                (x + w - toggle_x).max(100.),
                h,
                Action::Run("queue.autoNext", json!({"enabled":view.next})),
            );
            switch(
                ui,
                "drawer.queue.autoNext",
                x + w - 13.,
                y + h / 2.,
                on,
                Action::None,
            );
        });
        if !view.options.is_empty() {
            f.y += 14.;
            let choices: Vec<_> = view
                .options
                .iter()
                .map(|item| {
                    Button::new(
                        &item.label,
                        params(json!({"kind":"chooseList","tab":item.key})),
                    )
                    .active(tab == item.key)
                })
                .collect();
            f.row(if self.touch { 48.4 } else { 42.4 }, |ui, b| {
                segments(ui, "drawer.queue.tabs", b, &choices, 13.)
            });
        }
        if tab.is_empty() {
            return;
        }
        f.y += 14.;
        f.route_body("drawer.queue.tabs", |f| {
            if tab == "season" {
                let episodes = self.season_head(f, view.chosen, view.enqueue);
                self.episode_list(f, "season", episodes, &view.filter);
            } else if tab == "chapters" {
                f.label(&view.chapter_title);
                f.y += 8.;
                self.episode_list(f, "chapters", chapters, &view.filter);
            } else {
                if view.parts {
                    f.label(&view.part_title);
                    f.y += 8.;
                    self.episode_list(f, "parts", parts, &view.filter);
                    if view.options.is_empty() && view.enqueue {
                        f.y += 14.;
                    }
                }
                if view.list {
                    self.queue_items(f, &view.panel);
                }
            }
        });
    }

    fn current_episode(&self, ep: &Value, vid: &str) -> bool {
        let pgc_ep = ms(&self.detail()["pgc"]["epId"]);
        (pgc_ep > 0 && pgc_ep == ms(&ep["epId"]))
            || (!vid.is_empty() && (episode_id(ep) == vid || ep["videoId"] == vid))
    }

    fn season_head(&self, f: &mut Flow<'_, '_>, chosen: usize, queue_enabled: bool) -> &[Value] {
        let theme = f.ui.p;
        let season = self.season();
        let sections = list(&season["sections"]);
        let vid = self.video_id();
        let current = |ep: &Value| self.current_episode(ep, &vid);
        let Some(section) = sections.get(chosen) else {
            return &[];
        };
        let count = self.episodes();
        let has_controls = sections.len() > 1 || queue_enabled;
        let cy = if self.touch { 44. } else { 36. };
        let card_h = if has_controls { 55. + cy } else { 47. };
        f.row(card_h, |ui, b @ [x, y, w, _]| {
            card(ui, b);
            let episodes: Vec<_> = sections.iter().flat_map(|v| list(&v["episodes"])).collect();
            let progress = episodes
                .iter()
                .position(|v| current(v))
                .map_or_else(|| format!("{count} 集"), |i| format!("{} / {count}", i + 1));
            left(
                ui,
                [x + 13., y + 13., w - 100., 21.],
                s(&season["title"]),
                (14., 600, theme.ink),
            );
            right(
                ui,
                [x + 13., y + 13., w - 26., 21.],
                &progress,
                (12., 400, theme.muted),
            );
            if sections.len() > 1 {
                let sw = if queue_enabled { w - 128. } else { w - 26. };
                let r = [x + 13., y + 42., sw, cy];
                panel(ui, r, cy / 2., theme.soft, theme.strong);
                left(
                    ui,
                    [x + 28., y + 42., (sw - 49.).max(1.), cy],
                    s(&section["title"]),
                    (13., 500, theme.ink),
                );
                ui.icon(
                    "down",
                    r[0] + sw - 30.,
                    y + 42. + cy / 2. - 7.,
                    14.,
                    theme.muted,
                );
                let choices = sections
                    .iter()
                    .enumerate()
                    .map(|(i, v)| {
                        Button::new(
                            s(&v["title"]),
                            params(json!({"kind":"chooseSeason","index":i})),
                        )
                        .active(i == chosen)
                    })
                    .collect();
                hit(ui, r, Action::Menu(choices));
            }
            if queue_enabled {
                let h = if self.touch { 40. } else { 34. };
                let r = [x + w - 107., y + 42. + (cy - h) / 2., 94., h];
                panel(ui, r, h / 2., theme.surface, theme.line);
                ui.icon(
                    "list-plus",
                    x + w - 94.,
                    r[1] + h / 2. - 7.2,
                    14.4,
                    theme.ink,
                );
                left(
                    ui,
                    [x + w - 74., r[1], 50., h],
                    "加入队列",
                    (12., 500, theme.ink),
                );
                let enqueue_items: Vec<Value> = episodes
                    .iter()
                    .map(|ep| {
                        let mut v = (*ep).clone();
                        v["videoId"] = json!(episode_id(ep));
                        v
                    })
                    .collect();
                hit(
                    ui,
                    r,
                    Action::Run("ui.enqueueAll", json!({"items": enqueue_items})),
                );
            }
        });
        f.y += 8.;
        list(&section["episodes"])
    }

    fn episode_list(
        &self,
        f: &mut Flow<'_, '_>,
        kind: &str,
        items: &[Value],
        filter: &EpisodeFilter,
    ) {
        let theme = f.ui.p;
        let chapter = kind == "chapters";
        let part = kind == "parts";
        let query = if items.len() >= filter.threshold {
            s(&self.route["drawerQuery"]).trim().to_lowercase()
        } else {
            String::new()
        };
        if items.len() >= filter.threshold {
            let hint = if chapter {
                &filter.chapters
            } else if part {
                &filter.parts
            } else {
                &filter.season
            };
            f.row(
                if self.touch { 46. } else { 38. },
                |ui, b @ [x, y, w, h]| {
                    panel(ui, b, h / 2., theme.soft, theme.line);
                    ui.icon("search", x + 12., y + h / 2. - 7.6, 15.2, theme.muted);
                    left(
                        ui,
                        [x + 34., y, w - 76., h],
                        if query.is_empty() { hint } else { &query },
                        (
                            13.,
                            400,
                            if query.is_empty() {
                                theme.muted
                            } else {
                                theme.ink
                            },
                        ),
                    );
                    hit(
                        ui,
                        b,
                        Action::Input {
                            label: hint.into(),
                            initial: query.clone(),
                            submit: Box::new(params(json!({"kind":"findEpisode","text":"$input"}))),
                        },
                    );
                    if !query.is_empty() {
                        ui.icon("close", x + w - 28., y + h / 2. - 7., 14., theme.muted);
                        ui.hit(
                            x + w - 42.,
                            y,
                            42.,
                            h,
                            params(json!({"kind":"findEpisode","text":""})),
                        );
                    }
                },
            );
            f.y += 8.;
        }
        let vid = self.video_id();
        let pid = self.part_id();
        let now = items
            .iter()
            .rposition(|v| ms(&v["fromMs"]) <= self.status.position_ms);
        let mut any = false;
        for (i, item) in items.iter().enumerate() {
            let name = item["label"].as_str().unwrap_or_else(|| s(&item["title"]));
            let idx = if chapter {
                time(ms(&item["fromMs"]))
            } else if part {
                format!("P{}", i + 1)
            } else {
                format!("{:02}", i + 1)
            };
            if !query.is_empty()
                && !name.to_lowercase().contains(&query)
                && !idx.to_lowercase().contains(&query)
            {
                continue;
            }
            if any {
                f.y += 3.2;
            }
            any = true;
            f.row(if !part && self.touch{50.}else{46.},|ui,b @ [x,y,w,h]|{
                let part_id=id(item.get("partId").unwrap_or(&item["id"]));
                let (on,action)=if chapter{
                    (now==Some(i),Action::Run("player.seek",json!({"ms":item["fromMs"]})))
                }else if part{
                    let on=if pid.is_empty(){i==0}else{part_id==pid};
                    (on,Action::Play{video_id:vid.clone(),part_id,title:s(&self.detail()["title"]).into(),cover:s(&self.detail()["coverResourceId"]).into(),start_ms:0})
                }else{
                    (
                        self.current_episode(item, &vid),
                        Action::Go(Route::new(
                            "detail",
                            json!({"videoId": episode_id(item), "partId": item["partId"], "tile": item}),
                        )),
                    )
                };
                if on && !chapter && query.is_empty() {
                    ui.scene.watch.drawer_episode.mark((kind,&vid,&pid,i),y,h);
                }
                if on{panel(ui,b,10.,theme.soft,theme.strong);}
                hit(ui,b,action);
                let weight=if on{600}else{400};
                let indent=if chapter || part{ui.measure(&idx,12.,on)+8.8}else{36.};
                left(ui,[x+12.2,y,indent,h],&idx,(12.,weight,theme.muted));
                let mut tail=12.2;
                if chapter{
                    let from=ms(&item["fromMs"]);
                    let to=item["toMs"].as_u64().or_else(||items.get(i+1)?.get("fromMs")?.as_u64()).unwrap_or(self.status.duration_ms);
                    tail=if self.touch{44.}else{36.};
                    self.loop_button(ui,[x+w-tail,y,tail,h],from,to);
                }else{
                    let duration=ms(&item["durationMs"]);
                    let stamp=if duration>0 || part{time(duration)}else{String::new()};
                    right(ui,[x+w-97.,y,84.8,h],&stamp,(12.,weight,theme.muted));
                    tail+=ui.measure(&stamp,12.,on)+8.;
                    let badge:String=s(&item["badge"]).chars().take(4).collect();
                    if !badge.is_empty(){
                        let width=ui.measure(&badge,11.,false)+10.;
                        let pill=[x+w-tail-width,y+h/2.-9.,width,18.];
                        panel(ui,pill,5.,theme.hover,theme.line);
                        center(ui,pill,&badge,(11.,400,theme.secondary));
                        tail+=width+6.;
                    }
                }
                left(ui,[x+12.2+indent,y,w-indent-tail-12.2,h],name,(13.,weight,theme.ink));
            });
        }
        if !any {
            f.notice(if chapter {
                "未找到匹配的章节"
            } else if part {
                "未找到匹配的分集"
            } else {
                "未找到匹配的剧集"
            });
        }
    }

    fn queue_items(&self, f: &mut Flow<'_, '_>, view: &QueueItems) {
        let theme = f.ui.p;
        let count = self.queue_count();
        let extra = &self.queue.extra;
        let reorder = view.reorder;
        let h = if count == 0 {
            18.
        } else if self.touch {
            40.
        } else {
            32.
        };
        f.row(h, |ui, [x, y, w, h]| {
            left(
                ui,
                [x + 3.2, y, w - 116., h],
                &view.heading,
                (12., 500, theme.muted),
            );
            let mut dx = x + w - 3.2;
            if let Some(button) = &view.clear {
                dx -= 44.8;
                let r = [dx, y, 44.8, h];
                center(ui, r, &button.label, (12., 500, theme.muted));
                hit(
                    ui,
                    r,
                    Action::Confirm(button.prompt.clone(), Box::new(run("queue.clear"))),
                );
            }
            if let Some(label) = &view.toggle {
                let r = [dx - 58., y, 54., h];
                panel(
                    ui,
                    r,
                    h / 2.,
                    if reorder { theme.hover } else { theme.soft },
                    theme.line,
                );
                center(
                    ui,
                    r,
                    label,
                    (12., 500, if reorder { theme.ink } else { theme.muted }),
                );
                hit(
                    ui,
                    r,
                    params(json!({"kind":"drawerReorder","enabled":!reorder})),
                );
            }
        });
        f.y += 8.;
        let loading = view.loading;
        let reorder_slots = f.ui.scene.disclosures.bind(
            f.ui.engine,
            "drawer.queue.reorder",
            reorder,
            f.ui.scene.reduced,
        );
        let notice = |f: &mut Flow<'_, '_>, text: &str| {
            control_notice(f, text);
            f.y += 6.;
        };
        let buttons = |f: &mut Flow<'_, '_>, items: Vec<Button>| {
            chips(f, &items, if self.touch { 44. } else { 32. }, false);
            f.y += 6.;
        };
        if let Some(next) = &view.countdown {
            notice(
                f,
                &format!("{}{}", next.prefix, s(&extra["autoNextTarget"]["title"])),
            );
            buttons(
                f,
                vec![
                    Button::new(&next.confirm, run("queue.confirmAutoNext")).active(true),
                    Button::new(&next.cancel, run("queue.cancelAutoNext")),
                ],
            );
        }
        for label in [&view.reading, &view.updating].into_iter().flatten() {
            notice(f, label);
        }
        if let (Some(label), Some((message, action))) = (&view.retry, &self.queue.error) {
            notice(f, message);
            buttons(f, vec![Button::new(label, action.clone())]);
        }
        if let Some(label) = &view.live {
            notice(f, label);
        }
        for (i, row) in list(&extra["items"]).iter().take(count).enumerate() {
            let title = if s(&row["title"]).is_empty() {
                s(&row["videoId"])
            } else {
                s(&row["title"])
            };
            let action = if view.blocked == Some(i) {
                Action::None
            } else {
                self.queue.row("queue.play", i)
            };
            if i > 0 {
                f.y += 3.2;
            }
            f.row(61.6, |ui, b @ [x, y, w, h]| {
                let on = extra["currentIndex"] == i;
                if on && !reorder {
                    ui.scene.watch.drawer_episode.mark(
                        ("queue", &extra["items"][i]["videoId"], i),
                        y,
                        h,
                    );
                }
                let size = if self.touch { 44. } else { 36. };
                let sub = format!(
                    "{} · {}",
                    s(&row["authorName"]),
                    time(ms(&row["durationMs"]))
                );
                let width = w - 24. - if reorder { size * 2. + 4. } else { size };
                if on {
                    panel(ui, b, 10., theme.soft, theme.strong);
                }
                left(
                    ui,
                    [x + 13., y + 8.6, width, 24.],
                    title,
                    (16., if on { 600 } else { 400 }, theme.ink),
                );
                left(
                    ui,
                    [x + 13., y + 35., width, 18.],
                    &sub,
                    (12., 400, theme.muted),
                );
                hit(ui, b, action.clone());
                if view.moves {
                    let (shift, opacity) = reorder_slots
                        .map(|(s, o)| (Some(s), Some(o)))
                        .unwrap_or((None, None));
                    crate::controls::layer(ui, shift, opacity, true, |ui| {
                        for (n, key, path) in [
                            (1., "queue.up", "M12 19V5 M5 12l7-7 7 7"),
                            (0., "queue.down", "M12 5v14 M5 12l7 7 7-7"),
                        ] {
                            let sx = x + w - size - 5. - n * (size + 4.);
                            let button = match key {
                                "queue.up" if i > 0 => Some(self.queue.row(key, i)),
                                "queue.down" if i + 1 < count => Some(self.queue.row(key, i)),
                                _ => None,
                            };
                            glyph(
                                ui,
                                path,
                                sx + size / 2. - 8.,
                                y + h / 2. - 8.,
                                16.,
                                if button.is_some() {
                                    theme.ink
                                } else {
                                    theme.muted.with_a(90)
                                },
                            );
                            ui.hit(sx, y, size, h, button.unwrap_or(Action::None));
                        }
                    });
                } else if view.remove {
                    let sx = x + w - size - 5.;
                    ui.icon(
                        "trash",
                        sx + size / 2. - 8.,
                        y + h / 2. - 8.,
                        16.,
                        theme.muted,
                    );
                    ui.hit(sx, y, size, h, self.queue.row("queue.remove", i));
                }
            });
        }
        if count == 0 {
            if loading {
                for i in 0..3 {
                    if i > 0 {
                        f.y += 3.2;
                    }
                    f.row(61.6, |ui, b @ [x, y, w, _]| {
                        card(ui, b);
                        let frac = [0.68, 0.56, 0.62][i];
                        ui.rect(x + 13., y + 13., (w - 42.) * frac, 14., 7., theme.hover);
                        ui.rect(x + 13., y + 37., (w - 42.) * 0.36, 11., 5.5, theme.hover);
                    });
                }
            } else if let Some(empty) = &view.empty {
                f.row(53.5, |ui, b| {
                    card(ui, b);
                    center(ui, b, empty, (13., 400, theme.muted));
                });
            }
        }
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct DanmakuMenu {
    guest: bool,
    display: String,
    count_label: String,
    send_label: String,
    hint: String,
    color: String,
    mode: u32,
    font_size: u32,
    modes: Vec<Choice>,
    colors: Vec<DanmakuColor>,
    area_label: String,
    areas: Vec<Choice>,
    sliders: [DanmakuSlider; 3],
    switches: Vec<DanmakuSwitch>,
}
#[derive(Deserialize)]
struct DanmakuColor {
    rgb: u32,
    value: String,
    active: bool,
}
#[derive(Deserialize)]
struct DanmakuSwitch {
    key: String,
    label: String,
    on: bool,
}
#[derive(Deserialize, Clone)]
struct DanmakuSlider {
    key: String,
    title: String,
    label: String,
    value: f32,
    min: f32,
    max: f32,
    step: f32,
}

impl Drawer<'_> {
    fn danmaku_count(&self) -> u64 {
        self.props["danmakuCount"]
            .as_u64()
            .unwrap_or(self.tracks.danmaku_count as u64)
    }

    fn danmaku(&self, f: &mut Flow<'_, '_>) {
        let theme = f.ui.p;
        let style = self
            .tracks
            .style
            .unwrap_or_else(|| crate::tracks::DanmakuStyle::read(&self.preferences.style));
        let menu = match decide::<DanmakuMenu>(
            &self.vm,
            "danmaku",
            json!({
                "guest":f.ui.auth["status"]=="anonymous",
                "mode":self.route["drawerDmMode"].as_u64().unwrap_or(1),
                "color":self.route["drawerDmColor"].as_str().unwrap_or("#FFFFFF"),
                "style":style,"count":self.danmaku_count()
            }),
        ) {
            Ok(menu) => menu,
            Err(message) => return f.notice(&message),
        };
        let toggle = button(&self.tracks.general, "tracks.danmaku");
        let enabled = toggle.map_or(self.props["danmakuEnabled"] == true, |t| t.active);
        f.row(62., |ui, b @ [x, y, w, h]| {
            card(ui, b);
            left(
                ui,
                [x + 15., y, 60., h],
                &menu.display,
                (14., 600, theme.ink),
            );
            left(
                ui,
                [x + 79., y, w - 146., h],
                &menu.count_label,
                (12., 400, theme.muted),
            );
            let action = toggle.map_or_else(|| run("player.danmaku"), |v| v.action.clone());
            hit(ui, b, action);
            switch(
                ui,
                "drawer.danmaku.enabled",
                x + w - 15.,
                y + h / 2.,
                enabled,
                Action::None,
            );
        });
        f.y += 14.;
        f.row(40.4,|ui,b @ [x,y,w,h]|{
            panel(ui,b,h/2.,theme.soft,theme.line);
            left(ui,[x+17.,y,w-82.,h],&menu.hint,(13.,400,ui.p.tertiary));
            right(ui,[x+17.,y,w-36.,h],&menu.send_label,(12.,550,theme.muted.with_a(140)));
            let send=Action::Run("danmaku.send",json!({"cid":self.part_id(),"partId":self.part_id(),"videoId":self.video_id(),
                "bvid":self.video_id(),"text":"$input","timeMs":self.status.position_ms,"color":menu.color,"mode":menu.mode,"fontSize":menu.font_size}));
            hit(ui,b,if menu.guest{Action::Go(Route::root("login"))}else{Action::Input{label:menu.hint.clone(),initial:String::new(),submit:Box::new(send)}});
        });
        f.y += 9.6;
        f.row(38.8, |ui, [x, y, w, h]| {
            let entries: Vec<_> = menu
                .modes
                .iter()
                .map(|c| crate::tabs::Entry::new(&c.label, c.active, c.action()))
                .collect();
            crate::tabs::segmented(ui, "drawer.danmaku.mode", x, y, w, h, &entries, 12.);
        });
        f.y += 9.6;
        f.row(28.4, |ui, [x, y, w, h]| {
            let gaps = menu.colors.len().saturating_sub(1).max(1) as f32;
            for (i, swatch) in menu.colors.iter().enumerate() {
                let left = x + 2.4 + i as f32 * (w - 26.8) / gaps;
                let top = y + 3.2;
                if swatch.active {
                    ui.rect(left - 4., top - 4., 30., 30., 15., theme.ink);
                    ui.rect(left - 2., top - 2., 26., 26., 13., theme.surface);
                }
                panel(
                    ui,
                    [left, top, 22., 22.],
                    11.,
                    Color::new(0xff000000 | swatch.rgb),
                    Color::new(0x5cffffff),
                );
                ui.hit(
                    left - 6.,
                    y,
                    34.,
                    h,
                    params(json!({"kind":"danmakuColor","value":swatch.value})),
                );
            }
        });
        f.y += 14.;
        let area_h = 40.4;
        f.row(262.4 + area_h, |ui, b @ [x, y, w, _]| {
            card(ui, b);
            let tw = w - 30.;
            for (slider_data, dy) in menu
                .sliders
                .iter()
                .zip([15., 121.2 + area_h, 190.3 + area_h])
            {
                let DanmakuSlider {
                    key,
                    title,
                    label,
                    value: v,
                    min,
                    max,
                    step,
                } = slider_data.clone();
                if !(min < max && step > 0.) {
                    continue;
                }
                let row = [x + 15., y + dy, tw, 19.5];
                left(ui, row, &title, (13., 400, theme.secondary));
                right(ui, row, &label, (12., 400, theme.muted));
                slider(
                    ui,
                    x + 15.,
                    y + dy + 41.1,
                    tw,
                    (v - min) / (max - min),
                    move |t| {
                        let value = ((min + (t * (max - min) / step).round() * step) * 100.).round()
                            as f64
                            / 100.;
                        Action::Run("tracks.style", json!({"key":key,"value":value}))
                    },
                );
            }
            left(
                ui,
                [x + 15., y + 84.1, tw, 19.5],
                &menu.area_label,
                (13., 400, theme.secondary),
            );
            let ty = y + 109.2;
            let entries: Vec<_> = menu
                .areas
                .iter()
                .map(|c| crate::tabs::Entry::new(&c.label, c.active, c.action()))
                .collect();
            crate::tabs::segmented(
                ui,
                "drawer.danmaku.area",
                x + 15.,
                ty,
                tw,
                area_h,
                &entries,
                13.,
            );
        });
        f.y += 14.;
        f.row(
            2. + 55.2 * menu.switches.len() as f32,
            |ui, b @ [x, y, w, _]| {
                card(ui, b);
                for (i, item) in menu.switches.iter().enumerate() {
                    let top = y + 1. + 55.2 * i as f32;
                    if i > 0 {
                        ui.rect(x + 15., top, w - 16., 1., 0., theme.line);
                    }
                    left(
                        ui,
                        [x + 15., top, w - 75., 55.2],
                        &item.label,
                        (13., 400, theme.ink),
                    );
                    let action = Action::Run("tracks.style", json!({"key":item.key}));
                    hit(ui, [x + 1., top, w - 2., 55.2], action);
                    switch(
                        ui,
                        &format!("drawer.danmaku.{}", item.key),
                        x + w - 15.,
                        top + 27.6,
                        item.on,
                        Action::None,
                    );
                }
            },
        );
        for block in &self.tracks.general {
            if matches!(block, TrackWidget::Row { .. } | TrackWidget::Text(_)) {
                track_control(f, block, self.touch);
            }
        }
    }
}

use crate::bindings::Program;
use crate::download_batch::{WINDOW, selectable};
fn decide_download(vm: &Program, event: &Value) -> Result<Value, String> {
    let key = match s(&event["op"]) {
        "guard" => "download.guard",
        "drawer" => "download.selection",
        "action" if event["mode"] == "audio" => "download.audio",
        "action" => "download.video",
        _ => return crate::download_batch::decide(vm, event),
    };
    // Guard errors (loading, stale part, etc.) are stable for this input too.
    let result = cached(key, event.clone(), |input| {
        vm.downloads::<Value>(input)
            .map_err(|_| "无法处理缓存操作，请重试".to_owned())
    })?;
    if let Some(error) = result["error"].as_str() {
        return Err(error.into());
    }
    Ok((*result).clone())
}

fn download_loading(props: &Value) -> bool {
    props["downloadLoading"] == true
        || props["downloadCandidatesLoading"] == true
        || (props["downloadPending"] == true && props["downloadCandidates"].is_null())
}

// Never infer "not cached" from video metadata or a missing host response.
fn download_candidates<'a>(vm: &Program, props: &'a Value) -> Result<&'a [Value], String> {
    let data = &props["downloadCandidates"];
    let error = [
        &props["downloadError"],
        &props["downloadCandidatesError"],
        &data["error"],
        data,
    ]
    .into_iter()
    .map(s)
    .find(|v| !v.is_empty());
    let items = list(data);
    let valid = !items.is_empty()
        && items.iter().all(|item| {
            !s(&item["key"]).is_empty()
                && !s(&item["videoId"]).is_empty()
                && !s(&item["partId"]).is_empty()
                && item["status"].is_string()
                && item["options"]["video"]["status"] == item["status"]
                && item["options"]["audio"]["status"] == item["status"]
        });
    let video = id(&props["videoId"]);
    let part = id(&props["partId"]);
    let matches = items.iter().any(|item| {
        item["isCurrent"] == true
            && (video.is_empty() || item["videoId"] == video)
            && (part.is_empty() || item["partId"] == part)
    });
    let plan = decide_download(
        vm,
        &json!({"op":"guard","loading":download_loading(props),
        "valid":valid,"matches":matches,"error":error.is_some()}),
    )?;
    if plan["showError"] == true
        && let Some(error) = error
    {
        return Err(error.into());
    }
    Ok(items)
}

fn download_status<'a>(item: &'a Value, mode: &str) -> &'a str {
    s(&item["options"][if mode.is_empty() { "any" } else { mode }]["label"])
}

// Recheck the hit against the latest host snapshot. A row carries its own
// identity, never a speculative copy of the selection after that click.
pub(crate) fn download_pick(
    rows: &Value,
    tray: &Value,
    hit: &Value,
    video: &str,
    part: &str,
) -> Option<Value> {
    let items = rows.as_array()?;
    let current = items.iter().find(|item| item["isCurrent"] == true)?;
    let source = current["key"].as_str()?;
    let mode = if tray["drawerAudio"] == true {
        "audio"
    } else {
        "video"
    };
    if source.is_empty()
        || hit["source"] != source
        || hit["mode"] != mode
        || current["videoId"] != video
        || (!part.is_empty() && current["partId"] != part)
    {
        return None;
    }
    let key = match hit.get("key")? {
        Value::Null => None,
        Value::String(k) if !k.is_empty() => Some(k.as_str()),
        _ => return None,
    };
    let selected_ids: std::collections::HashSet<_> = list(&tray["drawerDownloads"])
        .iter()
        .filter_map(Value::as_str)
        .collect();
    let mut available = 0;
    let mut found = false;
    let mut selected = Vec::new();
    let mut first = Vec::new();
    for item in items.iter().filter(|item| selectable(item, mode)) {
        let id = item["key"].as_str()?;
        available += 1;
        found |= key == Some(id);
        if selected_ids.contains(id) {
            if selected.len() >= WINDOW / 2 {
                return None;
            }
            selected.push(id);
        }
        if key.is_none() && first.len() < WINDOW / 2 {
            first.push(id);
        }
    }
    if available == 0 || (key.is_some() && !found) {
        return None;
    }
    Some(
        json!({"kind":"pickDownload","source":source,"key":key,"mode":mode,
        "available":available,"currentEligible":selectable(current,mode),
        "selected":selected,"first":first}),
    )
}

struct DownloadSelection<'a> {
    current: &'a str,
    available: Vec<&'a str>,
    chosen: Vec<&'a Value>,
    plan: Value,
}

fn download_selection<'a>(
    vm: &Program,
    items: &'a [Value],
    route: &Value,
    mode: &str,
    pending: bool,
    playing_quality: u32,
    qualities: &[u32],
) -> Result<DownloadSelection<'a>, String> {
    let current = items
        .iter()
        .find(|v| v["isCurrent"] == true)
        .map_or("", |v| s(&v["key"]));
    let eligible: Vec<_> = items.iter().filter(|v| selectable(v, mode)).collect();
    let available: Vec<_> = eligible.iter().map(|&v| s(&v["key"])).collect();
    let selected = route["drawerDownloads"].as_array().map(|keys| {
        let keys: std::collections::HashSet<_> = keys.iter().filter_map(Value::as_str).collect();
        available
            .iter()
            .enumerate()
            .filter_map(|(i, k)| keys.contains(*k).then_some(i))
            .take(WINDOW)
            .collect::<Vec<_>>()
    });
    let plan = decide_download(
        vm,
        &json!({"op":"drawer","available":available.len(),
        "current":available.iter().position(|k|*k==current),"selected":selected,
        "same":route["drawerDownloadFor"]==current,"limitHit":route["drawerLimit"]==true,
        "singleStatus":if let [item]=items {download_status(item,"")} else {""},
        "audio":mode=="audio","pending":pending,"playingQuality":playing_quality,"qualities":qualities,
        "quality":route["drawerQuality"].as_u64().and_then(|v|u32::try_from(v).ok())}),
    )?;
    let chosen = list(&plan["chosen"])
        .iter()
        .map(|i| {
            i.as_u64()
                .and_then(|i| eligible.get(i as usize))
                .copied()
                .ok_or("缓存分集已变化")
        })
        .collect::<Result<Vec<_>, _>>()?;
    Ok(DownloadSelection {
        current,
        available,
        chosen,
        plan,
    })
}

fn download_action(
    vm: &Program,
    items: &[&Value],
    mode: &str,
    quality: u32,
    pending: bool,
) -> Result<Action, String> {
    let plan = decide_download(
        vm,
        &json!({"op":"action","mode":mode,"quality":quality,"pending":pending,
        "count":items.len(),"ready":items.iter().all(|v|selectable(v,mode))}),
    )?;
    if plan["send"] != true {
        return Ok(Action::None);
    }
    let targets: Vec<_> = items
        .iter()
        .map(|&item| {
            let mut target = item.clone();
            if let Some(map) = target.as_object_mut() {
                map.remove("options");
            }
            target["mode"] = plan["mode"].clone();
            if let Some(q) = plan.get("quality") {
                target["quality"] = q.clone();
            }
            target
        })
        .collect();
    Ok(Action::Run(
        "player.downloadBatch",
        json!({"items":targets}),
    ))
}

impl Drawer<'_> {
    fn download_qualities(&self, f: &mut Flow<'_, '_>, batch: bool, plan: &Value) {
        let choices = match decide::<Vec<Choice>>(
            &self.vm,
            "download",
            json!({"values":plan["qualities"],"current":plan["quality"],"editable":plan["canEdit"]}),
        ) {
            Ok(v) => v,
            Err(e) => return f.notice(&e),
        };
        let buttons: Vec<_> = choices.iter().map(Choice::button).collect();
        let h = match (batch, self.touch) {
            (true, true) | (false, false) => 34.,
            (true, false) => 31.2,
            _ => 44.,
        };
        chips(f, &buttons, h, true);
    }
    fn download(&self, f: &mut Flow<'_, '_>, result: &Result<&[Value], String>) {
        let theme = f.ui.p;
        let item = match result {
            Ok(items) => &items[0],
            Err(message) => {
                f.notice(message);
                if download_loading(self.props) {
                    for _ in 0..2 {
                        f.row(40., |ui, b| panel(ui, b, 20., theme.soft, theme.line));
                        f.y += 8.;
                    }
                } else {
                    f.row(44., |ui, b| {
                        download_button(ui, b, "重试", true, more("download"))
                    });
                }
                return;
            }
        };
        let pending = self.props["downloadPending"] == true;
        let vm = f.ui.scene.script.program();
        let plan = match download_selection(
            &vm,
            std::slice::from_ref(item),
            self.route,
            "video",
            pending,
            self.video_quality_id(),
            &self.status.qualities,
        ) {
            Ok(selected) => selected.plan,
            Err(e) => {
                f.notice(&e);
                return;
            }
        };
        f.label(s(&plan["singleLabel"]));
        if selectable(item, "video") {
            f.y += 8.;
            self.download_qualities(f, false, &plan);
        }
        f.y += 16.;
        for (i, option) in list(&plan["modes"]).iter().enumerate() {
            let mode = s(&option["mode"]);
            if i > 0 {
                f.y += 8.;
            }
            let action =
                match download_action(&vm, &[item], mode, ms(&plan["quality"]) as u32, pending) {
                    Ok(action) => action,
                    Err(e) => {
                        f.notice(&e);
                        return;
                    }
                };
            f.row(if self.touch { 44. } else { 40. }, |ui, b| {
                download_button(
                    ui,
                    b,
                    s(&option["title"]),
                    option["primary"] == true,
                    action,
                );
            });
        }
    }

    fn batch_download(&self, f: &mut Flow<'_, '_>, height: f32, items: &[Value]) {
        let theme = f.ui.p;
        let start = f.y;
        let pending = self.props["downloadPending"] == true;
        let audio = self.route["drawerAudio"] == true;
        let mode = if audio { "audio" } else { "video" };
        let vm = f.ui.scene.script.program();
        let DownloadSelection {
            current,
            available,
            chosen,
            plan,
        } = match download_selection(
            &vm,
            items,
            self.route,
            mode,
            pending,
            self.video_quality_id(),
            &self.status.qualities,
        ) {
            Ok(selected) => selected,
            Err(e) => {
                f.notice(&e);
                return;
            }
        };
        let mode = s(&plan["mode"]);
        let available: std::collections::HashSet<_> = available.into_iter().collect();
        let chosen_keys: std::collections::HashSet<_> =
            chosen.iter().map(|v| s(&v["key"])).collect();
        let modes: Vec<_> = list(&plan["modes"])
            .iter()
            .map(|option| {
                let action = if option["intent"].is_object() {
                    params(option["intent"].clone())
                } else {
                    Action::None
                };
                Button::new(s(&option["label"]), action).active(option["active"] == true)
            })
            .collect();
        f.row(if self.touch { 44.4 } else { 40.4 }, |ui, b| {
            segments(ui, "drawer.download.mode", b, &modes, 12.)
        });
        if plan["showQualities"] == true {
            f.y += 7.2;
            self.download_qualities(f, true, &plan);
        }
        f.y += 7.2;
        let update = |key: Option<&str>| {
            params(json!({"kind":"pickDownload","key":key,"source":current,"mode":mode}))
        };
        f.row(
            if self.touch { 36. } else { 32. },
            |ui, b @ [x, y, w, h]| {
                left(
                    ui,
                    [x + 5.6, y, w - 116., h],
                    s(&plan["toggle"]),
                    (12.8, 500, theme.secondary),
                );
                right(ui, b, s(&plan["count"]), (12., 400, theme.muted));
                if plan["canSelect"] == true {
                    ui.hit(x, y, 86., h, update(None));
                }
            },
        );
        f.y += 8.;
        let notice = s(&plan["notice"]);
        let footer = if notice.is_empty() { 56.2 } else { 80.2 };
        let room = (height - (f.y - start) - footer).max(72.);
        f.row(room, |ui, b @ [x, y, w, h]| {
            panel(ui, b, 10., theme.soft, theme.line);
            ui.scroll("drawer-downloads", x + 5., y + 5., w - 10., h - 10., |ui| {
                let mut y = 0.;
                let w = w - 10.;
                let h = if self.touch { 44. } else { 42. };
                for item in items {
                    let key = s(&item["key"]);
                    let enabled = available.contains(key) && plan["canEdit"] == true;
                    let on = chosen_keys.contains(key);
                    if on {
                        panel(ui, [0., y, w, h], 7., theme.surface, theme.strong);
                    }
                    let top = y + (h - 18.) / 2.;
                    if on {
                        ui.rect(9.6, top, 18., 18., 5., theme.cta);
                        ui.icon("check", 12.6, top + 3., 12., theme.on_cta);
                    } else {
                        ui.border(9.6, top, 18., 18., 5., theme.strong);
                    }
                    let label = match download_status(item, mode) {
                        "" => time(ms(&item["durationMs"])),
                        status => status.to_owned(),
                    };
                    let tail = ui.measure(&label, 11.52, false) + 9.6;
                    left(
                        ui,
                        [36.4, y, w - tail - 45.2, h],
                        s(&item["displayTitle"]),
                        (
                            13.,
                            400,
                            if enabled {
                                theme.ink
                            } else {
                                theme.ink.with_a(133)
                            },
                        ),
                    );
                    right(
                        ui,
                        [w - tail, y, tail - 9.6, h],
                        &label,
                        (11.52, 400, ui.p.tertiary),
                    );
                    if enabled {
                        ui.hit(0., y, w, h, update(Some(key)));
                    }
                    y += h + 3.2;
                }
                y - 3.2
            });
        });
        f.y += 8.;
        f.row(1., |ui, [x, y, w, h]| ui.rect(x, y, w, h, 0., theme.line));
        f.y += 7.2;
        let action = match download_action(&vm, &chosen, mode, ms(&plan["quality"]) as u32, pending)
        {
            Ok(action) => action,
            Err(e) => {
                f.notice(&e);
                return;
            }
        };
        f.row(40., |ui, b| {
            download_button(ui, b, s(&plan["submit"]), true, action)
        });
        if !notice.is_empty() {
            f.row(24., |ui, b| center(ui, b, notice, (12., 400, theme.muted)));
        }
    }
}

fn download_button(
    ui: &mut Ui<'_>,
    b @ [x, y, w, h]: Box4,
    label: &str,
    primary: bool,
    action: Action,
) {
    let theme = ui.p;
    let disabled = action == Action::None;
    if primary {
        ui.rect(
            x,
            y,
            w,
            h,
            h / 2.,
            if disabled {
                theme.cta.with_a(115)
            } else {
                theme.cta
            },
        );
    } else {
        panel(ui, b, h / 2., theme.soft, theme.line);
    }
    center(
        ui,
        b,
        label,
        if primary {
            (14., 550, theme.on_cta)
        } else if disabled {
            (14., 500, theme.muted)
        } else {
            (14., 500, theme.ink)
        },
    );
    hit(ui, b, action);
}

#[cfg(test)]
mod download_tests {
    use super::*;

    fn program() -> Program {
        thread_local! {static VM:Program=crate::script::Script::new().unwrap().program();}
        VM.with(Clone::clone)
    }

    fn candidate(n: usize, raw: &str, mode: &str) -> Value {
        let mut plan=decide_download(&program(),&json!({"op":"rows","video":"BV1","part":"2","episodes":false,
            "rows":[{"video":"BV1","part":n.to_string(),"raw":raw,"mode":mode,"index":n-1,"label":""}]})).unwrap();
        plan["items"][0].take()
    }

    fn item(n: usize) -> Value {
        candidate(n, "", "")
    }

    #[test]
    fn missing_unknown_or_stale_candidates_show_an_error() {
        let mut props =
            json!({"videoId":"BV1","partId":"2","downloadCandidates":[item(1),item(2)]});
        assert_eq!(download_candidates(&program(), &props).unwrap().len(), 2);
        props["partId"] = "1".into();
        assert!(download_candidates(&program(), &props).is_err());
        props["partId"] = "2".into();
        props["downloadCandidates"][0]["status"] = Value::Null;
        assert!(download_candidates(&program(), &props).is_err());
        props["downloadError"] = "读取失败".into();
        assert_eq!(
            download_candidates(&program(), &props).unwrap_err(),
            "读取失败"
        );
        assert!(download_candidates(&program(), &json!({})).is_err());
    }

    #[test]
    fn changing_parts_resets_selection_and_changing_modes_rechecks_it() {
        let mut items: Vec<_> = (1..=5).map(item).collect();
        items[2] = candidate(3, "completed", "video");
        items[3] = candidate(4, "paused", "video");
        items[4] = candidate(5, "failed", "video");
        assert_eq!(items[2]["status"], "completed");
        assert_eq!(items[3]["status"], "active");
        assert_eq!(items[4]["status"], "failed");
        let mut route = json!({"drawerDownloads": ["BV1::1"], "drawerDownloadFor":"BV1::1"});
        let selected =
            download_selection(&program(), &items, &route, "video", false, 80, &[]).unwrap();
        assert_eq!(selected.current, "BV1::2");
        assert_eq!(selected.chosen, vec![&items[1]]);
        assert_eq!(selected.available, vec!["BV1::1", "BV1::2", "BV1::5"]);
        assert_eq!(download_status(&items[3], "video"), "已暂停");
        route["drawerDownloadFor"] = "BV1::2".into();
        route["drawerDownloads"] = json!(selected.available);
        let audio =
            download_selection(&program(), &items, &route, "audio", false, 80, &[]).unwrap();
        assert_eq!(audio.chosen, vec![&items[0], &items[1]]);
        assert_eq!(audio.available, vec!["BV1::1", "BV1::2"]);
    }

    #[test]
    fn picking_downloads_checks_the_current_host_projection_and_bounds_the_click() {
        let mut rows: Vec<_> = (1..=160).map(item).collect();
        rows[2] = candidate(3, "completed", "video");
        let rows = Value::Array(rows);
        let mut tray = json!({"drawerDownloads":["BV1::4","BV1::3","BV1::2"]});
        let mut hit = json!({"source":"BV1::2","key":"BV1::160","mode":"video"});
        let pick = download_pick(&rows, &tray, &hit, "BV1", "2").unwrap();
        assert_eq!(pick["available"], 159);
        assert_eq!(pick["key"], "BV1::160");
        assert_eq!(pick["selected"], json!(["BV1::2", "BV1::4"]));
        assert_eq!(pick["first"], json!([]));
        assert!(download_pick(&rows, &tray, &hit, "BV1", "4").is_none());
        assert!(download_pick(&rows, &tray, &hit, "BV2", "2").is_none());
        hit["key"] = "BV1::3".into();
        assert!(download_pick(&rows, &tray, &hit, "BV1", "2").is_none());
        hit["key"] = Value::Null;
        let all = download_pick(&rows, &tray, &hit, "BV1", "2").unwrap();
        assert!(list(&all["first"]).len() + list(&all["selected"]).len() <= WINDOW);
        assert!(!list(&all["first"]).contains(&json!("BV1::3")));
        tray["drawerAudio"] = true.into();
        assert!(download_pick(&rows, &tray, &hit, "BV1", "2").is_none());
    }

    #[test]
    fn both_single_buttons_and_batches_use_checked_dispatch() {
        let one = item(2);
        let two = item(3);
        for mode in ["video", "audio"] {
            for items in [vec![&one], vec![&one, &two]] {
                assert_eq!(
                    download_action(&program(), &items, mode, 80, true).unwrap(),
                    Action::None
                );
                let Action::Run("player.downloadBatch", payload) =
                    download_action(&program(), &items, mode, 80, false).unwrap()
                else {
                    panic!("missing batch preflight")
                };
                assert_eq!(list(&payload["items"]).len(), items.len());
                assert_eq!(payload["items"][0]["mode"], mode);
                assert_eq!(
                    payload["items"][0]["quality"].as_u64(),
                    (mode == "video").then_some(80)
                );
            }
        }
        let blocked = candidate(1, "completed", "video");
        assert_eq!(
            download_action(&program(), &[&blocked], "audio", 80, false).unwrap(),
            Action::None
        );
    }

    #[test]
    fn selections_never_exceed_thirty_items() {
        let items: Vec<_> = (1..=31).map(item).collect();
        let keys: Vec<_> = items.iter().map(|v| &v["key"]).collect();
        let route =
            json!({"drawerDownloadFor":"BV1::2", "drawerDownloads":keys, "drawerLimit":true});
        let selected =
            download_selection(&program(), &items, &route, "video", false, 80, &[]).unwrap();
        assert_eq!(selected.chosen.len(), 30);
        assert_eq!(selected.plan["limitHit"], true);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn audio_format_uses_real_hz_and_channel_count_per_field() {
        let unknown = StreamInfo {
            supplied: &Value::Null,
            observed: &Value::Null,
        };
        assert_eq!(unknown.audio_spec(), "—");
        let observed = json!({"audioCodecLabel":"Opus","audioSampleRate":44100,"audioChannels":1});
        let stream = StreamInfo {
            observed: &observed,
            ..unknown
        };
        assert_eq!(stream.audio_spec(), "Opus · 44.1 kHz · 单声道");
        let supplied = json!({"audioBitrateKbps":128,"audioSampleRate":0,"audioChannels":6});
        let partial = StreamInfo {
            supplied: &supplied,
            ..stream
        };
        assert_eq!(partial.audio_spec(), "Opus · 128 kbps · 44.1 kHz · 6 声道");
        assert!(!partial.hires_flac(30251));
        let supplied = json!({"audioSampleRate":22050,"audioChannels":2});
        let stereo = StreamInfo {
            supplied: &supplied,
            ..unknown
        };
        assert_eq!(stereo.audio_spec(), "22.05 kHz · 立体声");
    }

    #[test]
    fn scene_matching_preserves_node_order_and_ignores_runtime_ids() {
        let nodes = json!([
            {"pluginId":" vendor.a ", "nodeId":"filter", "instanceId":"first",
             "parameters":[1,null,-2.5], "configuration":{"preset":"warm","extra":{"on":true}}},
            {"pluginId":"$host","nodeId":"internal"},
            {"pluginId":"vendor.b","nodeId":"compress","parameters":{"bad":"NaN"},"configuration":{}}
        ]);
        let mut active: Vec<_> = list(&nodes).iter().filter_map(scene_node).collect();
        assert_eq!(
            active,
            vec![
                json!({"pluginId":"vendor.a","nodeId":"filter","parameters":{"0":1.0,"2":-2.5},
                   "configuration":{"extra":{"on":true},"preset":"warm"}}),
                json!({"pluginId":"vendor.b","nodeId":"compress"}),
            ]
        );
        let mut scene = json!({"nodes":active});
        scene["nodes"][0]["instanceId"] = json!("new");
        assert!(scene_matches(&scene, &active));
        active.swap(0, 1);
        assert!(!scene_matches(&scene, &active));
        active.swap(0, 1);
        active[0]["configuration"]["extra"]["on"] = json!(false);
        assert!(!scene_matches(&scene, &active));
        assert!(!scene_matches(&json!({"nodes":[]}), &[]));
    }

    fn scene_plan(active: bool, saved: usize) -> Rc<ScenePanel> {
        decide(
            &crate::script::Script::new().unwrap().program(),
            "plugins",
            json!({"nodes":1,"saved":saved,"count":1,"active":active,
            "loaded":true,"manage":true,"order":false,"bypassed":false,"names":1,"capacity":20}),
        )
        .unwrap()
    }
    #[test]
    fn unavailable_scene_can_be_copied_renamed_or_deleted_without_active_nodes() {
        let item =
            json!({"id":"s","name":"夜间","nodes":[{"pluginId":"missing","nodeId":"effect"}]});
        let plan = scene_plan(false, 1);
        let Action::Menu(menu) = plan.menu_action(&item, &[]) else {
            panic!()
        };
        let action = |label: &str| &menu.iter().find(|b| b.label == label).unwrap().action;
        assert_eq!(
            action("恢复场景"),
            &Action::Run("audioScenes.restore", json!({"id":"s"}))
        );
        let Action::Input {
            initial, submit, ..
        } = action("重命名")
        else {
            panic!()
        };
        assert_eq!(initial, "夜间");
        assert_eq!(
            **submit,
            Action::Run("audioScenes.rename", json!({"id":"s","name":"$input"}))
        );
        let Action::Input {
            initial, submit, ..
        } = action("另存为")
        else {
            panic!()
        };
        assert!(initial.is_empty());
        assert_eq!(
            **submit,
            Action::Run(
                "audioScenes.save",
                json!({"name":"$input","nodes":item["nodes"]})
            )
        );
        assert!(!menu.iter().any(|b| b.label == "用当前设置覆盖"));
        let Action::Confirm(_, remove) = plan.remove_action(&item) else {
            panic!()
        };
        assert_eq!(
            *remove,
            Action::Run("audioScenes.remove", json!({"id":"s"}))
        );
    }

    #[test]
    fn only_confirmed_overwrite_saves_active_nodes_with_an_id() {
        let nodes = [json!({"pluginId":"vendor.c","nodeId":"filter"})];
        let Action::Input { submit, .. } = scene_save(&nodes, &scene_plan(true, 1).save_title)
        else {
            panic!()
        };
        assert_eq!(
            *submit,
            Action::Run("audioScenes.save", json!({"name":"$input","nodes":nodes}))
        );
        let item = json!({"id":"s","name":"通勤"});
        let Action::Menu(menu) = scene_plan(true, 20).menu_action(&item, &nodes) else {
            panic!()
        };
        assert!(!menu.iter().any(|b| b.label == "另存为"));
        let overwrite = menu
            .into_iter()
            .find(|b| b.label == "用当前设置覆盖")
            .unwrap();
        let Action::Confirm(_, save) = overwrite.action else {
            panic!()
        };
        assert_eq!(
            *save,
            Action::Run(
                "audioScenes.save",
                json!({"id":"s","name":"通勤","nodes":nodes})
            )
        );
    }

    #[test]
    fn pgc_episode_id_formats_ep_prefix_and_ugc_keeps_video_id() {
        let pgc = json!({"isPgc": true, "epId": 987654, "videoId": "BV1IGNORED"});
        assert_eq!(episode_id(&pgc), "ep987654");

        let pgc_missing_ep = json!({"isPgc": true, "epId": 0, "videoId": "BV1FALLBACK"});
        assert_eq!(episode_id(&pgc_missing_ep), "BV1FALLBACK");

        let ugc = json!({"isPgc": false, "epId": 123, "videoId": "BV1UGC001"});
        assert_eq!(episode_id(&ugc), "BV1UGC001");

        let plain = json!({"videoId": "BV1PLAIN02"});
        assert_eq!(episode_id(&plain), "BV1PLAIN02");
    }
}
