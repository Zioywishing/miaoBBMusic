//! Native counterparts of favorites, watch later, history, messages and downloads.
//! Layout uses the viewport for CSS media queries and the parent content box
//! for grid tracks. The host owns requests, route changes and pending actions.
use crate::image_view::{ImageRole, ImageSpec};
use crate::model::{Action, Block, Button, Card, Page, Route};
use crate::ui::Ui;
use chrono::{DateTime, Local};
use serde_json::{Value, json};
use skia_safe::{
    Color, FontStyle, Paint, PaintCap, PaintJoin, PaintStyle, Path, Rect,
    font_style::{Slant, Weight, Width},
    textlayout::{
        Paragraph as SkParagraph, ParagraphBuilder, ParagraphStyle, TextAlign, TextStyle,
    },
};
use std::{collections::HashMap, sync::OnceLock, time::Instant};

const SEP: &str = " · ";
const POSTER_RATIO: f32 = 4.0 / 3.0;
const VIDEO_RATIO: f32 = 9.0 / 16.0;
// UiSelect trigger insets, chevron slot and two 1px borders.
const SELECT_EXTRA: f32 = 2. * (1. + dp(13.6) + dp(2.4)) + dp(10.4) + dp(6.72);

// Blink stores box lengths in 64ths of a CSS pixel. Truncate before
// multiplying a repeat count so long lists keep the same rhythm.
const fn dp(length: f32) -> f32 {
    (length * 64.0) as i32 as f32 / 64.0
}

fn s(value: &Value) -> &str {
    value.as_str().unwrap_or_default().trim()
}

fn n(value: &Value) -> u64 {
    value
        .as_u64()
        .or_else(|| s(value).parse().ok())
        .unwrap_or(0)
}

fn list(value: &Value) -> &[Value] {
    value.as_array().map_or(&[], Vec::as_slice)
}

fn first<'a>(value: &'a Value, keys: &[&str]) -> &'a str {
    keys.iter()
        .map(|key| s(&value[*key]))
        .find(|v| !v.is_empty())
        .unwrap_or("")
}

fn join(parts: &[&str]) -> String {
    parts
        .iter()
        .copied()
        .filter(|p| !p.is_empty())
        .collect::<Vec<_>>()
        .join(SEP)
}

fn cover(item: &Value) -> &str {
    first(item, &["coverResourceId", "coverUrl", "coverId"])
}

fn video_id(item: &Value) -> &str {
    first(item, &["videoId", "id", "bvid"])
}

fn param(key: &str, value: &str) -> Action {
    Action::Run("ui.params", json!({(key):value}))
}

fn input(label: &str, value: &str, action: Action) -> Action {
    Action::Input {
        label: label.into(),
        initial: value.into(),
        submit: Box::new(action),
    }
}

fn button<'a>(buttons: &'a [Button], label: &str) -> Option<&'a Button> {
    buttons.iter().find(|b| b.label == label)
}

fn action(buttons: &[Button], label: &str) -> Action {
    button(buttons, label).map_or(Action::None, |b| b.action.clone())
}

fn groups(page: &Page) -> impl Iterator<Item = &[Button]> {
    page.blocks.iter().filter_map(|b| match b {
        Block::Buttons(buttons) => Some(buttons.as_slice()),
        _ => None,
    })
}

fn group<'a>(page: &'a Page, label: &str) -> &'a [Button] {
    groups(page)
        .find(|g| button(g, label).is_some())
        .unwrap_or_default()
}

fn is_gate(ui: &Ui<'_>, page: &Page, auth_required: bool) -> bool {
    (auth_required && ui.auth["status"] != "authenticated")
        || page.extra["authRequired"] == true
        || groups(page)
            .flatten()
            .any(|b| matches!(&b.action, Action::Go(route) if route.name == "login"))
}

#[derive(Clone)]
struct RowData {
    title: String,
    meta: String,
    image: String,
    open: Action,
    buttons: Vec<Button>,
}

impl RowData {
    fn from_row(r: Row<'_>) -> Self {
        Self {
            title: r.title.to_owned(),
            meta: r.meta.to_owned(),
            image: r.image.to_owned(),
            open: r.open.clone(),
            buttons: r.buttons.to_vec(),
        }
    }

    fn as_row(&self) -> Row<'_> {
        Row {
            title: &self.title,
            meta: &self.meta,
            image: &self.image,
            open: &self.open,
            buttons: &self.buttons,
        }
    }
}

fn spinner_seconds() -> f64 {
    static EPOCH: OnceLock<Instant> = OnceLock::new();
    crate::motion::elapsed(EPOCH.get_or_init(crate::motion::now)).as_secs_f64()
}

fn loading_spinner(ui: &mut Ui<'_>, x: f32, y: f32, size: f32, color: Color) {
    let reduced = ui.scene.reduced;
    crate::controls::indicator(ui, [x, y, size, size], move |canvas| {
        let start = if reduced {
            135.0
        } else {
            (spinner_seconds() * 420.0 % 360.0) as f32
        };
        let mut paint = Paint::default();
        paint
            .set_anti_alias(true)
            .set_style(PaintStyle::Stroke)
            .set_stroke_width(2.0)
            .set_stroke_cap(PaintCap::Round)
            .set_color(color);
        canvas.draw_arc(
            Rect::from_xywh(1.0, 1.0, (size - 2.0).max(1.0), (size - 2.0).max(1.0)),
            start,
            270.0,
            false,
            &paint,
        );
    });
}

fn item_open_action(item: &Value) -> Action {
    let id = video_id(item);
    let business = s(&item["business"]);
    if item["invalid"] == true {
        return Action::None;
    }
    let kid = s(&item["kid"]);
    if business == "live" || id.starts_with("live_") || kid.starts_with("live_") {
        let room = match n(&item["roomId"]) {
            0 => [id, kid]
                .iter()
                .find_map(|id| id.strip_prefix("live_")?.parse::<u64>().ok())
                .unwrap_or(0),
            room => room,
        };
        return if room > 0 {
            Action::Go(Route::new("live", json!({"roomId": room})))
        } else {
            Action::None
        };
    }
    let article = business.starts_with("article")
        || id.to_ascii_lowercase().starts_with("cv")
        || kid == "article"
        || kid.starts_with("article_")
        || kid.starts_with("article-")
        || (item["badge"] == "专栏"
            && !["BV", "av", "ep", "ss"]
                .iter()
                .any(|prefix| id.starts_with(prefix)));
    if article {
        return Action::Run("history.articleNotice", Value::Null);
    }
    let video = if n(&item["epId"]) > 0 {
        format!("ep{}", n(&item["epId"]))
    } else if (business == "pgc" || id.is_empty()) && n(&item["seasonId"]) > 0 {
        format!("ss{}", n(&item["seasonId"]))
    } else if id.is_empty() {
        return Action::None;
    } else {
        id.to_owned()
    };
    let dur = n(&item["durationMs"]);
    let pos = n(&item["positionMs"]).max(n(&item["progressMs"]));
    let finished = item["watched"] == true
        || item["finished"] == true
        || (dur > 0 && pos > 0 && pos.saturating_add(1500) >= dur);
    let near_end = !item["progressMs"].is_null() && dur > 0 && pos.saturating_add(10_000) >= dur;
    let start = if finished || pos <= 5000 || near_end {
        0
    } else {
        pos
    };
    Action::Go(Route::new(
        "detail",
        json!({"videoId": video, "partId": item["partId"], "startMs": start}),
    ))
}

#[derive(Clone, Copy)]
struct Row<'a> {
    title: &'a str,
    meta: &'a str,
    image: &'a str,
    open: &'a Action,
    buttons: &'a [Button],
}

impl<'a> Row<'a> {
    fn from_block(block: &'a Block) -> Option<Self> {
        match block {
            Block::Row {
                title,
                meta,
                image,
                action,
                buttons,
            } => Some(Self {
                title,
                meta,
                image,
                open: action,
                buttons,
            }),
            _ => None,
        }
    }

    fn route(self) -> Option<&'a Route> {
        match self.open {
            Action::Go(route) | Action::Replace(route) => Some(route),
            _ => None,
        }
    }

    fn card(self) -> Card {
        Card {
            title: self.title.into(),
            meta: self.meta.into(),
            cover: self.image.into(),
            badge: String::new(),
            action: self.open.clone(),
        }
    }
}

fn rows(page: &Page) -> impl Iterator<Item = Row<'_>> {
    page.blocks.iter().filter_map(Row::from_block)
}

/// A horizontal strip with the same coordinate system as its containing LIM node.
#[derive(Clone, Copy)]
struct Strip {
    x: f32,
    y: f32,
    w: f32,
}

impl Strip {
    fn at(self, dx: f32, dy: f32, w: f32) -> Self {
        Self {
            x: self.x + dx,
            y: self.y + dy,
            w: w.max(0.0),
        }
    }
    fn down(self, dy: f32) -> Self {
        self.at(0., dy, self.w)
    }
    fn inset(self, dx: f32, dy: f32) -> Self {
        self.at(dx, dy, self.w - dx * 2.)
    }
    fn right(self, w: f32) -> Self {
        self.at(self.w - w, 0., w)
    }
    fn limit(self, max: f32) -> Self {
        self.inset((self.w - max).max(0.) * 0.5, 0.)
    }
    fn hit(self, ui: &mut Ui<'_>, h: f32, a: Action) {
        if self.w > 0. && h > 0. && !matches!(a, Action::None) {
            ui.hit(self.x, self.y, self.w, h, a);
        }
    }
    fn fill(self, ui: &mut Ui<'_>, h: f32, radius: f32, color: Color) {
        ui.rect(self.x, self.y, self.w, h, radius, color);
    }
    fn edge(self, ui: &mut Ui<'_>, h: f32, radius: f32, color: Color) {
        ui.border(self.x, self.y, self.w, h, radius, color);
    }
    fn label(self, ui: &mut Ui<'_>, text: &str, h: f32, size: f32, bold: bool, color: Color) {
        if !text.is_empty() && self.w > 0. {
            if bold {
                self.weighted(ui, text, h, size, 1.5, Weight::SEMI_BOLD, color);
            } else {
                ui.center(text, self.x, self.y, self.w, h, size, false, color);
            }
        }
    }
    fn weighted(
        self,
        ui: &mut Ui<'_>,
        text: &str,
        h: f32,
        size: f32,
        leading: f32,
        weight: Weight,
        color: Color,
    ) {
        if self.w <= 0. || text.is_empty() {
            return;
        }
        let p = paragraph(
            ui,
            text,
            self.w,
            size,
            leading,
            weight,
            color,
            Some(1),
            true,
        );
        self.down((h - p.height()) * 0.5).draw(ui, &p);
    }
    fn line(self, ui: &mut Ui<'_>, text: &str, h: f32, size: f32, bold: bool, color: Color) {
        if !text.is_empty() && self.w > 0. {
            let p = paragraph(
                ui,
                text,
                self.w,
                size,
                1.5,
                if bold {
                    Weight::SEMI_BOLD
                } else {
                    Weight::NORMAL
                },
                color,
                Some(1),
                false,
            );
            self.down((h - p.height()) * 0.5).draw(ui, &p);
        }
    }
    fn draw(self, ui: &mut Ui<'_>, p: &Paragraph) {
        if self.w > 0. && p.height() > 0. {
            ui.paint(self.x, self.y, self.w, p.height(), |canvas| {
                p.layout
                    .paint(canvas, (0., (p.height() - p.layout.height()) * 0.5))
            });
        }
    }
    fn icon(self, ui: &mut Ui<'_>, name: &str, h: f32, size: f32, color: Color) {
        let x = self.x + (self.w - size) * 0.5;
        let y = self.y + (h - size) * 0.5;
        let shared = match name {
            "queue" => Some("list-plus"),
            "reply" => Some("message-circle"),
            "like" => Some("thumb-up"),
            "chevron" => Some("down"),
            _ => None,
        };
        if let Some(mapped) = shared {
            ui.icon(mapped, x, y, size, color);
            return;
        }
        let path = match name {
            "lock" => "M7 11V7a5 5 0 0 1 10 0v4 M5 11h14q2 0 2 2v7q0 2-2 2H5q-2 0-2-2v-7q0-2 2-2Z",
            "liked" => {
                "M7 10l4-5V2q4 0 4 4l-1 4h6q2 0 2 2l-2 8q-.3 1-2 1H4q-2 0-2-2v-7q0-2 2-2h3v11"
            }
            "cloud" => "M7 19a5 5 0 0 1-1-9.9A7 7 0 0 1 19.5 11a4 4 0 0 1-.5 8Z",
            "calendar" => {
                "M5 4h14q2 0 2 2v14q0 2-2 2H5q-2 0-2-2V6q0-2 2-2Z M8 2v4 M16 2v4 M3 10h18"
            }
            _ => {
                ui.icon(name, x, y, size, color);
                return;
            }
        };
        // Only icons absent from src/icons.rs use inline paths. Keep the 24-unit
        // viewBox and 1.5-unit stroke weight shared with the app shell.
        ui.paint(x, y, size, size, |canvas| {
            if let Some(shape) = Path::from_svg(path) {
                let mut paint = Paint::default();
                paint
                    .set_color(color)
                    .set_anti_alias(true)
                    .set_style(if name == "liked" {
                        PaintStyle::StrokeAndFill
                    } else {
                        PaintStyle::Stroke
                    })
                    .set_stroke_width(1.5)
                    .set_stroke_join(PaintJoin::Round)
                    .set_stroke_cap(PaintCap::Round);
                canvas.save();
                canvas.scale((size / 24., size / 24.));
                canvas.draw_path(&shape, &paint);
                canvas.restore();
            }
        });
    }
}

pub(crate) type LibraryStyle = (f32, f32, Weight, Color, Option<usize>, bool);

struct Paragraph {
    layout: std::rc::Rc<SkParagraph>,
    height: f32,
}

impl Paragraph {
    fn height(&self) -> f32 {
        self.height
    }
    fn longest_line(&self) -> f32 {
        self.layout.longest_line()
    }
    fn max_intrinsic_width(&self) -> f32 {
        self.layout.max_intrinsic_width()
    }
}

// Measure and paint the same paragraph. In particular, quoted messages and
// two-line titles must reserve their real height before drawing the card.
fn paragraph(
    ui: &Ui<'_>,
    text: &str,
    width: f32,
    size: f32,
    leading: f32,
    weight: Weight,
    color: Color,
    lines: Option<usize>,
    center: bool,
) -> Paragraph {
    let _scope = lim_ui_core::profile::scope("LibraryText");
    let p = ui.scene.library_text.layout(
        text,
        width.max(1.),
        &(size, leading, weight, color, lines, center),
        || {
            let mut run = TextStyle::new();
            run.set_font_families(crate::ui::FONT_FAMILIES)
                .set_locale("zh-CN")
                .set_font_size(size)
                .set_color(color)
                .set_font_style(FontStyle::new(weight, Width::NORMAL, Slant::Upright))
                .set_height(leading)
                .set_height_override(true)
                .set_half_leading(true);
            let mut style = ParagraphStyle::new();
            style
                .set_text_style(&run)
                .set_max_lines(lines)
                .set_apply_rounding_hack(false);
            if lines.is_some() {
                style.set_ellipsis("…");
            }
            if center {
                style.set_text_align(TextAlign::Center);
            }
            let mut builder = ParagraphBuilder::new(&style, ui.fonts.clone());
            builder.add_text(text).build()
        },
    );
    let count = p.line_number().min(lines.unwrap_or(usize::MAX));
    Paragraph {
        layout: p,
        height: dp(size * leading) * count as f32,
    }
}

fn width(ui: &Ui<'_>, text: &str, size: f32, weight: Weight) -> f32 {
    let measured =
        paragraph(ui, text, 1e6, size, 1.5, weight, ui.p.ink, Some(1), false).longest_line();
    (measured * 64.).ceil() / 64.
}

fn panel(ui: &mut Ui<'_>, b: Strip, h: f32, r: f32) {
    b.fill(ui, h, if r == 16. { 20. } else { r }, ui.p.surface);
}

fn inner_color(ui: &Ui<'_>) -> Color {
    if ui.p.dark {
        Color::from_argb(20, 255, 255, 255)
    } else {
        Color::from_argb(20, 15, 23, 42)
    }
}

fn live_color(ui: &Ui<'_>) -> Color {
    if ui.p.dark {
        Color::from_rgb(251, 90, 122)
    } else {
        Color::from_rgb(220, 53, 69)
    }
}

fn coarse_pointer(ui: &Ui<'_>) -> bool {
    ui.settings["coarsePointer"]
        .as_bool()
        .unwrap_or(cfg!(target_os = "android"))
}

fn touch_controls(ui: &Ui<'_>) -> bool {
    ui.w <= 600. || coarse_pointer(ui)
}

fn control(ui: &Ui<'_>) -> f32 {
    if touch_controls(ui) { 44. } else { 36. }
}

fn icon_action(ui: &mut Ui<'_>, b: Strip, h: f32, icon: &str, size: f32, a: Action) {
    crate::components::icon_button(
        ui,
        Rect::from_xywh(b.x, b.y, b.w, h),
        icon,
        size,
        ui.p.muted,
        a,
    );
}

fn icon_label(
    ui: &mut Ui<'_>,
    b: Strip,
    h: f32,
    icon: &str,
    size: f32,
    text: &str,
    font: f32,
    gap: f32,
    color: Color,
) {
    let weight = if icon == "play" && text == "播放全部" {
        550.into()
    } else {
        Weight::MEDIUM
    };
    let tw = width(ui, text, font, weight).min((b.w - size - gap).max(0.));
    let left = (b.w - tw - gap - size) * 0.5;
    b.at(left, 0., size).icon(ui, icon, h, size, color);
    b.at(left + size + gap, 0., tw + 0.5)
        .weighted(ui, text, h, font, 1.25, weight, color);
}

fn select(ui: &mut Ui<'_>, b: Strip, h: f32, label: &str, items: Vec<Button>) {
    b.fill(ui, h, h * 0.5, ui.p.soft);
    b.edge(ui, h, h * 0.5, ui.p.line);
    let at = b.at(dp(14.6), 0., b.w - SELECT_EXTRA + 0.5);
    let p = paragraph(
        ui,
        label,
        at.w,
        13.,
        1.5,
        Weight::MEDIUM,
        ui.p.ink,
        Some(1),
        false,
    );
    at.down((h - p.height()) * 0.5).draw(ui, &p);
    let end = dp(14.6) + dp(2.4) + dp(6.72) * 0.5;
    b.right(end + 6.)
        .at(0., -dp(2.56) * 0.5, 12.)
        .icon(ui, "chevron", h, 11., ui.p.muted);
    if !items.is_empty() {
        b.hit(ui, h, Action::Menu(items));
    }
}

fn field(
    ui: &mut Ui<'_>,
    b: Strip,
    h: f32,
    text: &str,
    placeholder: &str,
    submit: Action,
    clear: Action,
) {
    let cloud_history = placeholder == "搜索 B 站云端历史…";
    let radius = if cloud_history { 10. } else { h * 0.5 };
    let left = if cloud_history {
        13.
    } else if ui.route.params["tab"] == "cloud" {
        15.4
    } else {
        14.6
    };
    let clear_width = if text.is_empty() {
        0.
    } else if cloud_history {
        24.
    } else if ui.w <= 600. {
        36.
    } else {
        30.4
    };
    b.fill(ui, h, radius, ui.p.soft);
    b.edge(ui, h, radius, ui.p.line);
    b.at(left, 0., 15.).icon(
        ui,
        "search",
        h,
        if cloud_history { 15. } else { 14.72 },
        ui.p.muted,
    );
    let dx = left
        + if ui.route.name == "history" {
            22.2
        } else {
            22.72
        };
    b.at(dx, 0., b.w - dx - clear_width - 12.).line(
        ui,
        if text.is_empty() { placeholder } else { text },
        h,
        13.,
        false,
        if text.is_empty() {
            ui.p.tertiary
        } else {
            ui.p.ink
        },
    );
    b.hit(ui, h, submit);
    if clear_width > 0. {
        let clear_box = b.at(
            b.w - clear_width - if cloud_history { 11.4 } else { 6.6 },
            (h - clear_width) * 0.5,
            clear_width,
        );
        icon_action(ui, clear_box, clear_width, "close", 14., clear);
    }
}

fn pill(ui: &mut Ui<'_>, b: Strip, h: f32, label: &str, primary: bool, a: Action) {
    crate::components::pill(
        ui,
        Rect::from_xywh(b.x, b.y, b.w, h),
        if primary { ui.p.cta } else { ui.p.soft },
        (!primary).then_some(ui.p.line),
    );
    b.label(
        ui,
        label,
        h,
        14.,
        primary,
        if primary { ui.p.on_cta } else { ui.p.ink },
    );
    b.hit(ui, h, a);
}

fn empty(ui: &mut Ui<'_>, b: Strip, message: &str, hint: &str, reset: Option<Button>) -> f32 {
    let gap = dp(match ui.route.name {
        "downloads" => 7.2,
        "favorites" if ui.route.params["tab"] != "cloud" => 10.4,
        "history" if ui.route.params["tab"] == "cloud" => 13.6,
        _ => 12.,
    });
    let p = paragraph(
        ui,
        message,
        b.w - 42.,
        14.,
        1.5,
        Weight::NORMAL,
        if ui.route.name == "downloads" {
            ui.p.secondary
        } else {
            ui.p.muted
        },
        None,
        true,
    );
    let hint = (!hint.is_empty()).then(|| {
        paragraph(
            ui,
            hint,
            b.w - 42.,
            12.,
            1.5,
            Weight::NORMAL,
            ui.p.muted,
            None,
            true,
        )
    });
    let bh = control(ui);
    let body = p.height()
        + hint.as_ref().map_or(0., |t| t.height() + gap)
        + reset.as_ref().map_or(0., |_| bh + gap);
    // App.vue's global .empty-state also sets min-height:45vh.
    let h = dp(ui.h * 0.45).max(body + 98.);
    panel(ui, b, h, 16.);
    let mut at = b.inset(21., (h - body) * 0.5);
    at.draw(ui, &p);
    at.y += p.height() + gap;
    if let Some(hint) = hint {
        at.draw(ui, &hint);
        at.y += hint.height() + gap;
    }
    if let Some(reset) = reset {
        let w = ui.measure(&reset.label, 14., false) + 34.;
        pill(
            ui,
            at.limit(w),
            bh,
            &reset.label,
            reset.active,
            reset.action,
        );
    }
    h
}

fn gate(
    ui: &mut Ui<'_>,
    b: Strip,
    page: &Page,
    icon: &str,
    title: &str,
    hint: &str,
    cta: &str,
    target: Option<Action>,
) -> f32 {
    let b = b.limit(448.).down(32.);
    let simple = icon.is_empty();
    let gap = if ui.route.name == "later" {
        12.
    } else {
        dp(13.6)
    };
    let lines = b.inset(29., 0.).limit(if simple { 448. } else { 352. });
    let p = paragraph(
        ui,
        hint,
        lines.w,
        if simple { 14. } else { 13. },
        if simple { 1.5 } else { 1.55 },
        Weight::NORMAL,
        ui.p.muted,
        None,
        true,
    );
    let bh = if ui.w <= 600. && simple {
        dp(42.4)
    } else {
        control(ui)
    };
    let heading = if simple {
        0.
    } else {
        dp(34.4) + gap + 22.5 + gap
    };
    let body = heading + p.height() + gap + bh;
    let h = (body + 82.).max(if simple || target.is_some() {
        dp(ui.h * 0.45)
    } else {
        0.
    });
    panel(ui, b, h, 16.);
    let start = b.down((h - body) * 0.5);
    if !simple {
        start.icon(ui, icon, 34.4, 34.4, ui.p.muted);
        start
            .down(dp(34.4) + gap)
            .label(ui, title, 22.5, 15., true, ui.p.ink);
    }
    lines.down((h - body) * 0.5 + heading).draw(ui, &p);
    let login = groups(page)
        .flatten()
        .find(|b| matches!(&b.action,Action::Go(r) if r.name=="login"));
    let primary = target.is_none();
    let a = target.unwrap_or_else(|| {
        login.map_or_else(|| Action::Go(Route::root("login")), |b| b.action.clone())
    });
    let width = ui.measure(cta, 14., primary) + if simple { 42. } else { 34. };
    pill(ui, start.down(body - bh).limit(width), bh, cta, primary, a);
    h + 64.
}

fn footer(ui: &mut Ui<'_>, b: Strip, page: &Page, text: &str, top: f32, bottom: f32) -> f32 {
    if page.next.is_some() {
        if ui.appending {
            let label = "加载更多…";
            let tw = ui.measure(label, 12., false);
            let total = 16. + 8. + tw;
            let sx = b.x + (b.w - total) * 0.5;
            let cy = b.y + top + 10.;
            loading_spinner(ui, sx, cy - 8., 16., ui.p.muted);
            ui.text(label, sx + 24., cy - 9., tw + 2., 12., false, ui.p.muted, 1);
            return top + 20. + bottom;
        }
        return 1.;
    }
    b.down(top).label(ui, text, 18., 12., false, ui.p.muted);
    top + 18. + bottom
}

fn routes(ui: &Ui<'_>, page: &Page, history: bool) -> Vec<Button> {
    let name = if history { "history" } else { "favorites" };
    let label = if history {
        "本地记录"
    } else {
        "本地收藏"
    };
    let initial = group(page, label);
    let pick = !s(&ui.route.params["pick"]).is_empty();
    let choices: &[(&str, &str)] = if history {
        &[("local", "本地"), ("cloud", "B 站云端")]
    } else {
        &[
            ("local", "本地收藏"),
            ("cloud", "B 站收藏"),
            ("later", "稍后再看"),
            ("pgc", "追番追剧"),
        ]
    };
    let current = if ui.route.name == "later" {
        "later"
    } else {
        match s(&ui.route.params["tab"]) {
            "" => "local",
            "timeline" => "pgc",
            value => value,
        }
    };
    choices
        .iter()
        .take(if pick { 2 } else { choices.len() })
        .map(|&(value, label)| {
            if pick {
                // Model tabs predate the draft. Keep both sections' changes
                // when replacing this screen, including while it is loading.
                let action = if ui.pending {
                    Action::None
                } else {
                    picker_tab(&ui.route.params, value)
                };
                return Button::new(label, action).active(current == value);
            }
            let target = if value == "later" {
                Route::root("later")
            } else if history && value == "local" {
                Route::root("history")
            } else {
                Route::new(name, json!({"tab":value}))
            };
            let lookup = if history {
                if value == "local" {
                    "本地记录"
                } else {
                    "B 站云端历史"
                }
            } else {
                label
            };
            let a =
                button(initial, lookup).map_or(Action::Replace(target), |btn| match &btn.action {
                    Action::Go(route) => Action::Replace(route.clone()),
                    other => other.clone(),
                });
            Button::new(label, a).active(current == value)
        })
        .collect()
}

fn skeleton_lines(ui: &mut Ui<'_>, b: Strip) {
    b.fill(ui, 12.8, 6., ui.p.soft);
    b.at(0., 23.2, b.w * 0.65).fill(ui, 12.8, 6., ui.p.soft);
}

fn grid(
    ui: &mut Ui<'_>,
    b: Strip,
    count: usize,
    columns: usize,
    dx: f32,
    dy: f32,
    mut tile: impl FnMut(&mut Ui<'_>, Strip, usize) -> f32,
) -> f32 {
    let (dx, dy) = (dp(dx), dp(dy));
    let cell = (b.w - dx * (columns - 1) as f32) / columns as f32;
    let edge = |column: usize| (cell as f64 * column as f64 * 64.).floor() as f32 / 64.;
    let mut top = 0.;
    for row in (0..count).step_by(columns) {
        if row != 0 {
            top += dy;
        }
        let mut height: f32 = 0.;
        for col in 0..columns.min(count - row) {
            let start = edge(col);
            height = height.max(tile(
                ui,
                b.at(start + col as f32 * dx, top, edge(col + 1) - start),
                row + col,
            ));
        }
        top += height;
    }
    top
}

fn duration(ms: u64) -> String {
    let seconds = ms / 1000;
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

fn date(value: &Value) -> Option<DateTime<Local>> {
    let stamp = n(value);
    if stamp == 0 {
        return None;
    }
    let ms = if stamp < 1_000_000_000_000 {
        stamp * 1000
    } else {
        stamp
    };
    DateTime::from_timestamp_millis(ms.try_into().ok()?).map(|d| d.with_timezone(&Local))
}

fn play_count(count: u64, later: bool) -> String {
    if later && count == 0 {
        return String::new();
    }
    let (divisor, unit) = if count >= 100_000_000 {
        (100_000_000., "亿")
    } else if count >= 10_000 {
        (10_000., "万")
    } else {
        return format!("{count}播放");
    };
    let value = count as f64 / divisor;
    let tenths = (value * 10.).floor();
    let rounded = tenths as u64 + u64::from(value.mul_add(10., -tenths) >= 0.5);
    let number = format!("{}.{}", rounded / 10, rounded % 10);
    let number = if later {
        number.trim_end_matches(".0")
    } else {
        &number
    };
    format!("{number}{unit}播放")
}

#[derive(Clone, Copy, PartialEq)]
enum Source {
    Local,
    Cloud,
    Later,
    History,
}

#[derive(Clone, Copy)]
struct Video<'a> {
    row: Row<'a>,
    item: &'a Value,
}

impl Video<'_> {
    fn invalid(&self, source: Source) -> bool {
        if self.item["invalid"] == true || self.row.meta == "视频已失效" {
            return true;
        }
        let has_bvid = !s(&self.item["bvid"]).is_empty();
        match source {
            Source::Cloud => !has_bvid || self.row.title == "已失效视频",
            Source::Later => {
                video_id(self.item).is_empty() || (!has_bvid && self.row.title == "已失效视频")
            }
            _ => false,
        }
    }
    fn author(&self) -> &str {
        first(self.item, &["authorName", "creator"])
    }
    fn queue(&self) -> Value {
        let id = self.row.route().map_or("", |r| s(&r.params["videoId"]));
        json!({
            "videoId":if id.is_empty(){video_id(self.item)}else{id},
            "partId":s(&self.item["partId"]), "title":self.row.title,"authorName":self.author(),
            "authorId":self.item["authorId"], "coverId":self.row.image, "durationMs":n(&self.item["durationMs"])
        })
    }
}

fn queue_action(start: bool, items: &[Value]) -> Action {
    if items.is_empty() {
        Action::None
    } else {
        Action::Run(
            if start { "ui.playAll" } else { "ui.enqueueAll" },
            json!({"items":items}),
        )
    }
}

fn video_menu(v: Video<'_>, source: Source, queue_enabled: bool) -> Action {
    let mut options = vec![];
    if v.row.route().is_some_and(|r| r.name == "detail") {
        if queue_enabled {
            let item = v.queue();
            options.push(Button::new(
                "下一个播放",
                Action::Run("queue.insertNext", item.clone()),
            ));
            options.push(Button::new("加入播放队列", queue_action(false, &[item])));
        }
        if source != Source::Later {
            options.push(Button::new(
                "加入稍后再看",
                Action::Run(
                    "watchLater.add",
                    json!({"videoId":video_id(v.item),"aid":v.item["aid"]}),
                ),
            ));
        }
        if n(&v.item["authorId"]) > 0 {
            let mid = &v.item["authorId"];
            options.push(Button::new(
                "前往 UP 主空间",
                Action::Go(Route::new("space", json!({"mid":mid}))),
            ));
            options.push(Button::new(
                "屏蔽此 UP 主",
                Action::Confirm(
                    format!("屏蔽「{}」？", v.author()),
                    Box::new(Action::Run(
                        "blocklist.addUp",
                        json!({"mid":mid,"name":v.author()}),
                    )),
                ),
            ));
        }
    }
    for btn in v.row.buttons {
        if btn.label == "整理"
            && let Action::Go(route) = &btn.action
        {
            for (mode, label) in [("move", "移至其他收藏夹"), ("copy", "复制到收藏夹")]
            {
                let mut target = route.clone();
                target.params["mode"] = json!(mode);
                target.params["sourceTitle"] = json!(v.row.title);
                options.push(Button::new(label, Action::Go(target)));
            }
        } else if btn.label == "移除" {
            let label = match source {
                Source::Local => "从收藏夹移除",
                Source::Cloud => "移出此收藏夹",
                Source::Later => "移出稍后再看",
                Source::History if matches!(btn.action, Action::Confirm(..)) => "删除云端历史",
                Source::History => "删除历史记录",
            };
            options.push(Button::new(label, btn.action.clone()));
        } else {
            options.push(btn.clone());
        }
    }
    if options.is_empty() {
        Action::None
    } else {
        Action::Menu(options)
    }
}

fn video_cover(
    ui: &mut Ui<'_>,
    b: Strip,
    video: Video<'_>,
    source: Source,
    progress: f32,
    badge: &str,
) {
    let r = if ui.w <= 600. { 8. } else { 12. };
    let h = dp(b.w * VIDEO_RATIO);
    b.fill(ui, h, r, ui.p.soft);
    if video.invalid(source) {
        let tag = b.limit(58.8).down((h - 26.4) * 0.5);
        tag.fill(ui, 26.4, 13.2, ui.p.surface);
        tag.edge(
            ui,
            26.4,
            13.2,
            if source == Source::Later {
                ui.p.line
            } else {
                ui.p.strong
            },
        );
        tag.label(
            ui,
            "已失效",
            26.4,
            12.,
            false,
            if source == Source::Later {
                ui.p.muted
            } else {
                ui.p.secondary
            },
        );
    } else {
        let right = if badge.is_empty() {
            None
        } else {
            let color = Color::from_rgb(242, 243, 245);
            let text = paragraph(
                ui,
                badge,
                b.w - 24.,
                11.,
                1.35,
                550.into(),
                color,
                Some(1),
                false,
            );
            let w = text.longest_line() + 12.;
            let bh = dp(18.85);
            let bottom = if progress > 0. { 9. } else { 6. };
            crate::scene::CoverBadge::new(
                (w, bh),
                (6., bottom),
                6.,
                Color::from_argb(199, 14, 15, 18),
                |c| {
                    text.layout
                        .paint(c, (6., (bh - text.layout.height()) * 0.5));
                },
            )
        };
        ui.decorated_cover(
            &video.row.card(),
            Rect::from_xywh(b.x, b.y, b.w, h),
            r,
            crate::scene::CoverDecor {
                right,
                progress: (progress > 0.).then_some((progress, ui.p.accent)),
                border: inner_color(ui),
                tint: (source == Source::Later && video.item["watched"] == true)
                    .then_some(ui.p.bg.with_a(71)),
                ..Default::default()
            },
        );
        return;
    }
    b.edge(ui, h, r, inner_color(ui));
    if source == Source::Later && video.item["watched"] == true {
        b.fill(ui, h, r, ui.p.bg.with_a(71));
    }
}

// Library tiles have an extra watched-time line and a destructive action
// specific to the current list. The cover still participates in LIM transitions.
fn video_tile(
    ui: &mut Ui<'_>,
    b: Strip,
    v: Video<'_>,
    source: Source,
    today: chrono::NaiveDate,
) -> f32 {
    let _scope = lim_ui_core::profile::scope("LibraryTile");
    let mobile = ui.w <= 600.;
    let touch = touch_controls(ui);
    let invalid = v.invalid(source);
    let small = ui.w <= 360. && !(source == Source::Cloud && invalid);
    let cw = if mobile {
        b.w.min(if small { 104. } else { 120. })
    } else {
        b.w
    };
    let ch = dp(cw * VIDEO_RATIO);
    // Include the largest caption (two lines, author, progress, wrapped date).
    // Keep measuring every row so the scroll range and hit geometry are exact.
    let mounted = ui.visible_band(b.y, ch + 140.);
    let item = v.item;
    let ms = n(&item["durationMs"]);
    let pos = n(&item["positionMs"]).max(n(&item["progressMs"]));
    let live = item["business"] == "live" || v.row.route().is_some_and(|r| r.name == "live");
    let article = matches!(v.row.open, Action::Run("history.articleNotice", _))
        || s(&item["business"]).starts_with("article")
        || video_id(item).starts_with("cv");
    let watched = item["watched"] == true || item["finished"] == true;
    if mounted {
        let progress = if article || live || invalid {
            0.
        } else if watched {
            100.
        } else if let Some(p) = item["progressPercent"].as_f64() {
            p.round() as f32
        } else if ms > 0 {
            ((pos as f64 / ms as f64) * 100.).round() as f32
        } else {
            0.
        };
        let hide_zero = source == Source::Later
            || (source == Source::History && ui.route.params["tab"] == "cloud");
        let badge = if article || live || (ms == 0 && hide_zero) {
            String::new()
        } else if source == Source::Local {
            format!("{}:{:02}", ms / 60_000, ms / 1000 % 60)
        } else {
            duration(ms)
        };
        video_cover(
            ui,
            b.at(0., 0., cw),
            v,
            source,
            progress.clamp(0., 100.) / 100.,
            &badge,
        );
    }
    let dx = if !mobile {
        0.
    } else if small {
        cw + 10.
    } else {
        cw + 12.
    };
    let dy = if mobile {
        if invalid { 0. } else { dp(0.8) }
    } else {
        ch + if invalid { dp(9.6) } else { 10. }
    };
    let caption = b.at(dx, dy, b.w - dx);
    let button_side = if invalid {
        match (mobile, source) {
            (true, Source::Later) => 42.4,
            (false, Source::Later) => 36.,
            (true, _) => 44.,
            _ => 32.,
        }
    } else if touch {
        44.
    } else {
        30.
    };
    let (mr, mt) = if invalid && source == Source::Later {
        (0., -3.2)
    } else if invalid {
        if mobile { (-8., -7.2) } else { (-4., -3.2) }
    } else if touch {
        (-8., -10.)
    } else {
        (-4., -4.)
    };
    let (mr, mt) = (dp(mr), dp(mt));
    let has_menu = if invalid {
        button(v.row.buttons, "移除").is_some_and(|btn| btn.action != Action::None)
    } else {
        !v.row.buttons.is_empty() || v.row.route().is_some_and(|r| r.name == "detail")
    };
    let title_w = caption.w - if has_menu { button_side + mr + 4. } else { 0. };
    let layout = || {
        paragraph(
            ui,
            if invalid && v.row.title.is_empty() {
                "已失效视频"
            } else {
                v.row.title
            },
            title_w,
            if mobile && !invalid { 13.44 } else { 14. },
            if mobile && !invalid { 1.42 } else { 1.45 },
            Weight::MEDIUM,
            if invalid {
                if source == Source::Later {
                    ui.p.muted
                } else {
                    ui.p.secondary
                }
            } else {
                ui.p.ink
            },
            Some(if invalid && source == Source::Cloud {
                1
            } else {
                2
            }),
            false,
        )
    };

    let title_height = if mounted {
        let title = layout();
        caption.draw(ui, &title);
        title.height()
    } else {
        // Only numerical measurements, never an item's action or image.
        // The font, line limit and empty-title fallback all depend on this key.
        use std::hash::{DefaultHasher, Hash, Hasher};
        thread_local! {
            static HEIGHTS: std::cell::RefCell<HashMap<u64, f32>> = std::cell::RefCell::default();
        }
        let mut hasher = DefaultHasher::new();
        (
            v.row.title,
            title_w.to_bits(),
            mobile,
            invalid,
            source == Source::Cloud,
        )
            .hash(&mut hasher);
        let key = hasher.finish();
        HEIGHTS.with_borrow_mut(|heights| {
            if heights.len() >= 4096 {
                heights.clear();
            }
            *heights.entry(key).or_insert_with(|| layout().height())
        })
    };
    let head = if !has_menu {
        title_height
    } else if invalid {
        title_height.max(button_side + mt)
    } else {
        title_height.max(26.)
    };
    let mut bottom = dy + head;
    let mut author = v.author().to_owned();
    if item["business"] == "pgc" {
        let subtitle = join(&[s(&item["badge"]), s(&item["showTitle"])]);
        if !subtitle.is_empty() {
            author = subtitle;
        }
    }
    if source == Source::Cloud && author.is_empty() {
        author = "未知 UP 主".into();
    }
    let mut stat = String::new();
    if invalid {
        if author.is_empty() && source == Source::Later {
            author = "视频已失效".into();
        }
    } else if source == Source::Later && watched {
        stat = "已看完".into();
    } else if source == Source::Later && pos > 0 {
        stat = format!("看到 {}", duration(pos));
    } else if matches!(source, Source::Later | Source::Cloud) {
        stat = play_count(n(&item["playCount"]), source == Source::Later);
    }
    let mut author_hit = None;
    if live || !author.is_empty() || !stat.is_empty() {
        let font = if mobile || invalid { 12. } else { 13. };
        let lh = dp(font * if invalid { 1.5 } else { 1.4 });
        if mounted {
            let meta = caption.down(head + 4.);
            let dot = ui.measure("·", font, false) + 2. * dp(5.6);
            let sep = if !author.is_empty() && (live || !stat.is_empty()) {
                dot
            } else {
                0.
            };
            let mut ax = 0.;
            if live {
                let on = item["liveStatus"] == 1;
                meta.at(0., (lh - 6.) * 0.5, 6.).fill(
                    ui,
                    6.,
                    3.,
                    if on { live_color(ui) } else { ui.p.strong },
                );
                let status = if on { "直播中" } else { "未开播" };
                ax = 10.8 + ui.measure(status, font, false);
                meta.at(10.8, 0., ax - 10.8).label(
                    ui,
                    status,
                    lh,
                    font,
                    false,
                    if on { ui.p.ink } else { ui.p.muted },
                );
                if sep > 0. {
                    meta.at(ax, 0., sep)
                        .label(ui, "·", lh, font, false, ui.p.tertiary);
                    ax += sep;
                }
            }
            let stat_w = if stat.is_empty() {
                0.
            } else {
                ui.measure(&stat, font, false)
            };
            let aw = ui
                .measure(&author, font, false)
                .min((meta.w - ax - stat_w - if live { 0. } else { sep }).max(0.));
            if !author.is_empty() {
                let name = meta.at(ax, 0., aw + 0.5);
                name.line(ui, &author, lh, font, false, ui.p.muted);
                if !live
                    && !invalid
                    && n(&item["authorId"]) > 0
                    && item["business"] != "pgc"
                    && source != Source::Local
                {
                    author_hit = Some((
                        name,
                        lh,
                        Action::Go(Route::new("space", json!({"mid":item["authorId"]}))),
                    ));
                }
            }
            if !stat.is_empty() {
                if sep > 0. {
                    meta.at(aw, 0., sep)
                        .label(ui, "·", lh, font, false, ui.p.tertiary);
                }
                meta.at(aw + sep, 0., meta.w - aw - sep)
                    .line(ui, &stat, lh, font, false, ui.p.muted);
            }
        }
        bottom += 4. + lh;
    }
    if source == Source::History {
        let position = if live {
            String::new()
        } else if article {
            "专栏文章".into()
        } else if watched || (ms > 0 && pos.saturating_add(1500) >= ms) {
            "已看完".into()
        } else if pos == 0 {
            "刚刚开始".into()
        } else {
            format!("看到 {}", duration(pos))
        };
        let time = date(&item["watchedAt"]).map_or_else(String::new, |d| {
            let searching =
                ui.route.params["tab"] == "cloud" && !s(&ui.route.params["keyword"]).is_empty();
            let fmt = if searching {
                "%m-%d"
            } else {
                match (today - d.date_naive()).num_days() {
                    ..=0 => "%H:%M",
                    1 => "昨天 %H:%M",
                    _ => "%m-%d",
                }
            };
            d.format(fmt).to_string()
        });
        let mut meta = caption.down(bottom - dy + 4.);
        let pw = ui.measure(&position, 12., false);
        if mounted && pw > 0. {
            meta.line(ui, &position, 18., 12., false, ui.p.muted);
        }
        if !time.is_empty() {
            let mut offset = if pw > 0. {
                pw + 2. * dp(5.6) + ui.measure("·", 12., false)
            } else {
                0.
            };
            if offset > 0. {
                if mounted {
                    meta.at(pw, 0., offset - pw)
                        .label(ui, "·", 18., 12., false, ui.p.muted);
                }
                if offset + ui.measure(&time, 12., false) > meta.w {
                    meta = meta.down(dp(23.6));
                    bottom += dp(23.6);
                    offset = 0.;
                }
            }
            if mounted {
                meta.at(offset, 0., meta.w - offset)
                    .line(ui, &time, 18., 12., false, ui.p.muted);
            }
        }
        if !position.is_empty() || !time.is_empty() {
            bottom += 22.;
        }
    }
    let h = ch.max(bottom);
    if !mounted {
        return h;
    }
    if !invalid {
        b.hit(ui, h, v.row.open.clone());
    }
    if let Some((name, lh, a)) = author_hit {
        name.hit(ui, lh, a);
    }
    if has_menu {
        let menu = if invalid {
            action(v.row.buttons, "移除")
        } else {
            video_menu(v, source, ui.settings["enablePlayQueue"] == true)
        };
        let target = caption.at(caption.w - button_side - mr, mt, button_side);
        let extra = if touch || invalid { 0. } else { 5. };
        let hit = target.inset(-extra, -extra);
        let hit_height = button_side + 2. * extra;
        // A narrow window enlarges the button. Only a coarse pointer
        // keeps the ellipsis visible when the tile isn't hovered.
        if invalid {
            target.icon(
                ui,
                "close",
                button_side,
                15.2,
                ui.p.muted.with_a(if touch { 199 } else { 217 }),
            );
        } else if coarse_pointer(ui) {
            target.icon(ui, "more", button_side, 16., ui.p.muted.with_a(199));
        } else if ui.hovered(hit.x, hit.y, hit.w, hit_height) {
            target.fill(ui, button_side, button_side * 0.5, ui.p.soft);
            target.icon(ui, "more", button_side, 16., ui.p.ink);
        } else if ui.hovered(b.x, b.y, b.w, h) {
            target.icon(ui, "more", button_side, 16., ui.p.muted.with_a(217));
        }
        hit.hit(ui, hit_height, menu);
    }
    h
}

fn videos(
    ui: &mut Ui<'_>,
    b: Strip,
    entries: &[Video<'_>],
    source: Source,
    placeholders: usize,
) -> f32 {
    let history = source == Source::History;
    let mobile = ui.w <= 600.;
    let dx = if history { 20. } else { 16. };
    let dy = if mobile {
        18.4
    } else if history {
        28.
    } else {
        21.6
    };
    let cols = if mobile {
        1
    } else {
        ((b.w + dx) / (216. + dx)).floor().max(1.) as usize
    };
    let today = Local::now().date_naive();
    let loading = entries.is_empty() && ui.loading;
    grid(
        ui,
        b,
        if loading { placeholders } else { entries.len() },
        cols,
        dx,
        dy,
        |ui, b, i| {
            if !loading {
                return video_tile(ui, b, entries[i], source, today);
            }
            let small = ui.w <= 360.;
            let w = if mobile {
                b.w.min(if small { 104. } else { 120. })
            } else {
                b.w
            };
            let h = dp(w * VIDEO_RATIO);
            let r = if mobile { 8. } else { 12. };
            b.at(0., 0., w).fill(ui, h, r, ui.p.soft);
            if mobile {
                let left = w + if small { 10. } else { 12. };
                let cap = b.at(left, dp(0.8), (b.w - left).max(0.));
                cap.at(0., 0., cap.w * 0.92).fill(ui, 13.5, 6., ui.p.soft);
                cap.at(0., 20., cap.w * 0.62).fill(ui, 12., 6., ui.p.soft);
                if history {
                    cap.at(0., 42., cap.w * 0.45).fill(ui, 12., 6., ui.p.soft);
                    h.max(86.)
                } else {
                    cap.at(0., 40., cap.w * 0.45).fill(ui, 12., 6., ui.p.soft);
                    h.max(59.)
                }
            } else {
                let cap = b.down(h + 10.);
                cap.at(0., 0., cap.w * 0.92).fill(ui, 14., 6., ui.p.soft);
                cap.at(0., 20., cap.w * 0.65).fill(ui, 14., 6., ui.p.soft);
                cap.at(0., 44., cap.w * 0.48).fill(ui, 13., 6., ui.p.soft);
                if history {
                    cap.at(0., 66., cap.w * 0.42).fill(ui, 12., 6., ui.p.soft);
                    h + 94.8
                } else {
                    h + 72.8
                }
            }
        },
    )
}

// FavoritesPageView, CloudFavoritesView and WatchLaterView share the two
// playback buttons, but use different padding and mobile wrapping rules.
struct QueueBar {
    source: Source,
    enabled: bool,
    font: f32,
    icon: f32,
    play: f32,
    enqueue: f32,
    gap: f32,
    h: f32,
    more: f32,
}

impl QueueBar {
    fn new(ui: &mut Ui<'_>, source: Source, more: bool) -> Self {
        let enabled = ui.settings["enablePlayQueue"] == true;
        let mobile = ui.w <= 600.;
        let tiny = ui.w <= 360.;
        let icon = if source == Source::Local { 14.72 } else { 14.4 };
        let (font, px, ex, gap, h) = match source {
            Source::Later if tiny => (12., 10.4, 8., 4.8, 38.),
            Source::Later => (13., 15.2, 12., 6.4, if mobile { 42.4 } else { control(ui) }),
            Source::Cloud if ui.w <= 380. => (13., 13.6, 11.2, 5.6, 40.),
            Source::Cloud => (13., 15.2, 12., 7.2, if mobile { 40. } else { control(ui) }),
            _ if tiny => (12.48, 11.2, 9.6, 5.6, 42.4),
            _ => (
                13.,
                15.2,
                12.,
                if mobile { 6.4 } else { 7.2 },
                if mobile { 42.4 } else { control(ui) },
            ),
        };
        let (gap, h, icon) = (dp(gap), dp(h), dp(icon));
        let play = width(ui, "播放全部", font, 550.into()) + icon + dp(7.2) + 2. + 2. * dp(px);
        let enqueue = width(ui, "加入队列", font, Weight::MEDIUM) + icon + dp(7.2) + 2. * dp(ex);
        let more = if !more {
            0.
        } else if source == Source::Later {
            h
        } else {
            control(ui)
        };
        Self {
            source,
            enabled,
            font,
            icon,
            play,
            enqueue,
            gap,
            h,
            more,
        }
    }
    fn width(&self) -> f32 {
        if !self.enabled {
            return self.more;
        }
        self.play
            + self.enqueue
            + self.gap
            + if self.more > 0. {
                self.more + self.gap
            } else {
                0.
            }
    }
    fn height(&self) -> f32 {
        if !self.enabled {
            return self.more;
        }
        self.h.max(self.more)
    }
    fn draw(&self, ui: &mut Ui<'_>, b: Strip, entries: &[Video<'_>], menu: Vec<Button>) {
        if self.enabled {
            let queue: Vec<_> = entries
                .iter()
                .filter(|v| !v.invalid(self.source) && v.row.route().is_some())
                .map(Video::queue)
                .collect();
            let alpha = if queue.is_empty() { 107 } else { 255 };
            let shrink = (self.width() - b.w).max(0.) * 0.5;
            let play = b.at(0., (self.height() - self.h) * 0.5, self.play - shrink);
            play.fill(ui, self.h, self.h * 0.5, ui.p.cta.with_a(alpha));
            icon_label(
                ui,
                play,
                self.h,
                "play",
                self.icon,
                "播放全部",
                self.font,
                7.2,
                ui.p.on_cta.with_a(alpha),
            );
            play.hit(ui, self.h, queue_action(true, &queue));
            let add = b.at(
                play.w + self.gap,
                (self.height() - self.h) * 0.5,
                self.enqueue - shrink,
            );
            icon_label(
                ui,
                add,
                self.h,
                "queue",
                self.icon,
                "加入队列",
                self.font,
                7.2,
                ui.p.secondary.with_a(alpha),
            );
            add.hit(ui, self.h, queue_action(false, &queue));
        }
        if self.more > 0. && !menu.is_empty() {
            let more = b.right(self.more).down((self.height() - self.more) * 0.5);
            if self.source == Source::Later {
                more.fill(ui, self.more, self.more * 0.5, ui.p.soft);
                more.edge(ui, self.more, self.more * 0.5, ui.p.line);
            }
            more.icon(
                ui,
                "more",
                self.more,
                dp(17.6),
                if self.source == Source::Later {
                    ui.p.secondary
                } else {
                    ui.p.ink
                },
            );
            more.hit(ui, self.more, Action::Menu(menu));
        }
    }
    fn draw_skeleton(&self, ui: &mut Ui<'_>, b: Strip) {
        if self.enabled {
            let shrink = (self.width() - b.w).max(0.) * 0.5;
            let play = b.at(
                0.,
                (self.height() - self.h) * 0.5,
                (self.play - shrink).max(40.),
            );
            play.fill(ui, self.h, self.h * 0.5, ui.p.soft);
            let add = b.at(
                play.w + self.gap,
                (self.height() - self.h) * 0.5,
                (self.enqueue - shrink).max(40.),
            );
            add.fill(ui, self.h, self.h * 0.5, ui.p.soft);
        }
        if self.more > 0. {
            let more = b.right(self.more).down((self.height() - self.more) * 0.5);
            more.fill(ui, self.more, self.more * 0.5, ui.p.soft);
        }
    }
}

fn later_row(item: &Value) -> RowData {
    let remove = Action::Run(
        "watchLater.remove",
        json!({"videoId": video_id(item), "aid": item["aid"]}),
    );
    RowData {
        title: s(&item["title"]).to_owned(),
        meta: String::new(),
        image: cover(item).to_owned(),
        open: item_open_action(item),
        buttons: vec![Button::new("移除", remove)],
    }
}

fn later(ui: &mut Ui<'_>, b: Strip, page: &Page) -> f32 {
    if is_gate(ui, page, true) {
        return gate(
            ui,
            b,
            page,
            "",
            "",
            "登录后管理 B 站稍后再看",
            "去登录",
            None,
        );
    }
    let data = &page.extra;
    let pending = ui.route.params["pending"] == true || ui.route.params["filter"] == "unwatched";
    let all = list(&data["items"]);
    let watched = all.iter().filter(|i| i["watched"] == true).count();
    let loading = ui.loading && all.is_empty();
    let mobile = ui.w <= 600.;
    let controls = groups(page).next().unwrap_or_default();
    let mut menu: Vec<Button> = controls
        .iter()
        .filter(|b| !matches!(b.action, Action::Replace(_)))
        .cloned()
        .collect();
    if menu.is_empty() && !all.is_empty() {
        if watched > 0 {
            menu.push(Button::new(
                "清理已看完",
                Action::Confirm(
                    "从稍后再看移除所有已看完的视频？".into(),
                    Box::new(Action::Run("watchLater.clearViewed", json!({}))),
                ),
            ));
        }
        menu.push(Button::new(
            "清空列表",
            Action::Confirm(
                "清空 B 站稍后再看的全部视频？".into(),
                Box::new(Action::Run("watchLater.clearAll", json!({}))),
            ),
        ));
    }
    let all_label = if loading {
        "全部".to_owned()
    } else {
        format!("全部 {}", all.len())
    };
    let unwatched_label = if loading {
        "未看完".to_owned()
    } else {
        format!("未看完 {}", all.len().saturating_sub(watched))
    };
    let all_action = Action::Replace(Route::root("later"));
    let unwatched_action = Action::Replace(Route::new("later", json!({"pending": true})));
    let filter_entries = [
        crate::tabs::Entry::new(&all_label, !pending, all_action.clone()),
        crate::tabs::Entry::new(&unwatched_label, pending, unwatched_action),
    ];
    crate::tabs::text_tabs(ui, "later.filter", b.x, b.y, b.w, &filter_entries, 14.);

    let row_list: Vec<Row<'_>> = rows(page).collect();
    let row_by_id: HashMap<&str, Row<'_>> = row_list
        .iter()
        .filter_map(|&r| {
            let vid = r.route().map(|rt| s(&rt.params["videoId"])).unwrap_or("");
            (!vid.is_empty()).then_some((vid, r))
        })
        .collect();
    let filtered_items: Vec<&Value> = all
        .iter()
        .filter(|i| !pending || i["watched"] != true)
        .collect();
    let exact_zip = row_list.len() == filtered_items.len();
    let owned_rows: Vec<RowData> = filtered_items
        .iter()
        .enumerate()
        .map(|(i, item)| {
            let vid = video_id(item);
            if let Some(&r) = row_by_id.get(vid) {
                RowData::from_row(r)
            } else if exact_zip {
                RowData::from_row(row_list[i])
            } else {
                later_row(item)
            }
        })
        .collect();
    let entries: Vec<Video<'_>> = owned_rows
        .iter()
        .zip(filtered_items.iter().copied())
        .map(|(row, item)| Video {
            row: row.as_row(),
            item,
        })
        .collect();

    let bar = QueueBar::new(ui, Source::Later, loading || !menu.is_empty());
    let mut y = 56.;
    let mut body_h = 0.;
    crate::tabs::route_body(ui, "later.filter", |ui| {
        if loading {
            bar.draw_skeleton(ui, b.down(y));
            y += bar.height() + if mobile { 16. } else { 20. };
            body_h = y + videos(ui, b.down(y), &[], Source::Later, 8);
            return;
        }
        if !all.is_empty() {
            bar.draw(ui, b.down(y), &entries, menu);
            y += bar.height() + if mobile { 16. } else { 20. };
        }
        body_h = y + if entries.is_empty() {
            if pending {
                empty(
                    ui,
                    b.down(y),
                    "列表里的视频都看完了",
                    "",
                    Some(Button::new(&all_label, all_action)),
                )
            } else {
                empty(
                    ui,
                    b.down(y),
                    "稍后再看列表为空",
                    "可在任意视频卡片「⋯」或播放页一键加入",
                    None,
                )
            }
        } else {
            videos(ui, b.down(y), &entries, Source::Later, 8)
        };
    });
    body_h
}

fn folder_paths<'a>(node: &'a Value, prefix: &str, out: &mut Vec<(&'a Value, String)>) {
    if !node.is_object() {
        return;
    }
    let name = s(&node["name"]);
    let path = if prefix.is_empty() {
        name.into()
    } else {
        format!("{prefix} / {name}")
    };
    out.push((node, path.clone()));
    for child in list(&node["children"]) {
        folder_paths(child, &path, out);
    }
}

fn folder_cards_skeleton(ui: &mut Ui<'_>, b: Strip, title: &str, count: usize) -> f32 {
    let p = ui.p;
    let cw = (b.w - 12.) * 0.5;
    let ch = (cw * 9. / 16.).min(182.);
    let pitch = ch + 84.;
    b.line(ui, title, 44., 15., true, p.ink);
    for index in 0..count {
        let left = b.x + (index % 2) as f32 * (cw + 12.);
        let top = b.y + 56. + (index / 2) as f32 * pitch;
        ui.rect(left + 14., top - 8., cw - 28., ch, 13., p.strong);
        ui.rect(left + 7., top - 4., cw - 14., ch, 15., p.surface);
        ui.rect(left, top, cw, ch, 16., p.soft);
        ui.rect(left, top + ch + 10., (cw * 0.72).max(20.), 14., 6., p.soft);
        ui.rect(left, top + ch + 34., (cw * 0.44).max(20.), 12., 6., p.soft);
    }
    56. + count.div_ceil(2) as f32 * pitch
}

fn folder_cards(
    ui: &mut Ui<'_>,
    b: Strip,
    title: &str,
    folders: &[Row<'_>],
    create: Action,
) -> f32 {
    let p = ui.p;
    let cw = (b.w - 12.) * 0.5;
    let ch = (cw * 9. / 16.).min(182.);
    let pitch = ch + 84.;
    b.line(ui, title, 44., 15., true, p.ink);
    if !matches!(create, Action::None) {
        let plus_r = Rect::from_xywh(b.x + b.w - 44., b.y, 44., 44.);
        crate::components::icon_button(ui, plus_r, "plus", 19., p.ink, create);
    }
    for (index, row) in folders.iter().enumerate() {
        let left = b.x + (index % 2) as f32 * (cw + 12.);
        let top = b.y + 56. + (index / 2) as f32 * pitch;
        ui.rect(left + 14., top - 8., cw - 28., ch, 13., p.strong);
        ui.rect(left + 7., top - 4., cw - 14., ch, 15., p.surface);
        ui.rect(left, top, cw, ch, 16., p.soft);
        if row.image.is_empty() {
            ui.icon(
                "favorites",
                left + cw / 2. - 13.,
                top + ch / 2. - 13.,
                26.,
                p.muted,
            );
        } else {
            ui.cover(&row.card(), left, top, cw, ch, 16.);
        }
        let label_w = if row.buttons.is_empty() { cw } else { cw - 36. };
        ui.text(row.title, left, top + ch + 8., label_w, 15., true, p.ink, 1);
        let meta = row
            .meta
            .split('·')
            .map(str::trim)
            .find(|v| v.contains("个视频"))
            .unwrap_or(row.meta);
        ui.text(meta, left, top + ch + 32., label_w, 13., false, p.muted, 1);
        ui.hit(left, top, cw, ch + 56., row.open.clone());
        if !row.buttons.is_empty() {
            crate::components::icon_button(
                ui,
                Rect::from_xywh(left + cw - 40., top + ch, 44., 44.),
                "more",
                18.,
                p.muted,
                Action::Menu(row.buttons.to_vec()),
            );
        }
    }
    56. + folders.len().div_ceil(2) as f32 * pitch
}

fn find_local_folder<'a>(node: &'a Value, id: &str) -> Option<&'a Value> {
    if !node.is_object() || id.is_empty() {
        return None;
    }
    if node["id"] == id {
        return Some(node);
    }
    list(&node["children"])
        .iter()
        .find_map(|child| find_local_folder(child, id))
}

fn build_local_folders(page: &Page) -> Vec<RowData> {
    let root = &page.extra["favorites"];
    let row_by_id: HashMap<&str, Row<'_>> = rows(page)
        .filter_map(|row| {
            let r = row.route()?;
            (r.name == "favorites").then_some((s(&r.params["folderId"]), row))
        })
        .collect();
    if !root.is_object() {
        return rows(page)
            .filter(|row| row.route().is_some_and(|r| r.name == "favorites"))
            .map(RowData::from_row)
            .collect();
    }
    let videos: HashMap<&str, &Value> = list(&page.extra["favoriteVideos"])
        .iter()
        .map(|v| (video_id(v), v))
        .collect();
    let mut flat = Vec::new();
    folder_paths(root, "", &mut flat);
    flat.into_iter()
        .map(|(node, _)| {
            let cid = s(&node["id"]);
            if let Some(&r) = row_by_id.get(cid) {
                return RowData::from_row(r);
            }
            let title = s(&node["name"]);
            let vids = list(&node["videoIds"]);
            let img = vids
                .iter()
                .find_map(|item| videos.get(s(item)).map(|v| cover(v)))
                .unwrap_or("");
            let buttons = if node["id"] == root["id"] {
                vec![]
            } else {
                vec![
                    Button::new(
                        "重命名",
                        input(
                            "收藏夹新名称",
                            title,
                            Action::Run(
                                "favorite.renameNode",
                                json!({"nodeId": cid, "name": "$input"}),
                            ),
                        ),
                    ),
                    Button::new(
                        "删除",
                        Action::Confirm(
                            format!("删除“{title}”和其中的所有收藏及子收藏夹？"),
                            Box::new(Action::Run("favorite.deleteNode", json!({"nodeId": cid}))),
                        ),
                    ),
                ]
            };
            RowData {
                title: title.to_owned(),
                meta: format!(
                    "{} 个视频 · {} 个子收藏夹",
                    vids.len(),
                    list(&node["children"]).len()
                ),
                image: img.to_owned(),
                open: Action::Go(Route::new("favorites", json!({"folderId": cid}))),
                buttons,
            }
        })
        .collect()
}

fn active_local_folder_id<'a>(ui: &'a Ui<'_>, page: &'a Page) -> &'a str {
    let root = &page.extra["favorites"];
    let param_id = s(&ui.route.params["folderId"]);
    if !param_id.is_empty() && (!root.is_object() || find_local_folder(root, param_id).is_some()) {
        return param_id;
    }
    let extra_id = s(&page.extra["folderId"]);
    if !extra_id.is_empty() && (!root.is_object() || find_local_folder(root, extra_id).is_some()) {
        return extra_id;
    }
    list(&root["children"])
        .first()
        .map(|n| s(&n["id"]))
        .filter(|id| !id.is_empty())
        .unwrap_or_else(|| s(&root["id"]))
}

fn local_favorites(ui: &mut Ui<'_>, b: Strip, page: &Page) -> f32 {
    let folders = build_local_folders(page);
    let wide = ui.w > crate::chrome::NARROW;
    let has_folder_param = !s(&ui.route.params["folderId"]).is_empty();
    if !wide && has_folder_param {
        return local_detail(ui, b, page, &folders);
    }
    if !wide {
        if folders.is_empty() && ui.loading {
            return folder_cards_skeleton(ui, b, "我的收藏夹", 4);
        }
        if folders.is_empty() {
            return local_detail(ui, b, page, &folders);
        }
        let root = &page.extra["favorites"];
        let add = input(
            "收藏夹名称",
            "",
            Action::Run(
                "favorite.createFolder",
                json!({"parentId":root["id"],"name":"$input"}),
            ),
        );
        let folder_rows: Vec<Row<'_>> = folders.iter().map(RowData::as_row).collect();
        return folder_cards(ui, b, "我的收藏夹", &folder_rows, add);
    }
    let width = (b.w * 0.28).clamp(180., 256.);
    let rail = b.at(0., 0., width);
    let root = &page.extra["favorites"];
    let root_id = if s(&root["id"]).is_empty() {
        json!("root")
    } else {
        root["id"].clone()
    };
    let add = input(
        "收藏夹名称",
        "",
        Action::Run(
            "favorite.createFolder",
            json!({"parentId": root_id, "name":"$input"}),
        ),
    );
    rail.line(ui, "我的收藏夹", 44., 15., true, ui.p.ink);
    crate::components::icon_button(
        ui,
        Rect::from_xywh(rail.x + rail.w - 44., rail.y, 44., 44.),
        "plus",
        18.,
        ui.p.ink,
        add,
    );
    let rh = 64.;
    let active_id = active_local_folder_id(ui, page).to_owned();
    let rail_h = if folders.is_empty() && ui.loading {
        for i in 0..4 {
            let ry = rail.y + 52. + i as f32 * rh;
            ui.rect(rail.x + 10., ry + 10., 40., 40., 10., ui.p.soft);
            ui.rect(
                rail.x + 60.,
                ry + 12.,
                (width - 76.).max(20.) * 0.72,
                13.,
                6.,
                ui.p.soft,
            );
            ui.rect(
                rail.x + 60.,
                ry + 34.,
                (width - 76.).max(20.) * 0.45,
                11.,
                6.,
                ui.p.soft,
            );
        }
        52. + 4. * rh
    } else if folders.is_empty() {
        52.
    } else {
        let height = (folders.len() as f32 * rh).min((ui.h - 216.).max(144.));
        ui.scroll("local-folders", rail.x, rail.y + 52., width, height, |ui| {
            for (i, row_data) in folders.iter().enumerate() {
                let row = row_data.as_row();
                let Some(route) = row.route() else { continue };
                let y = i as f32 * rh;
                let selected = s(&route.params["folderId"]) == active_id;
                if selected {
                    ui.rect(0., y, width, rh - 4., 16., ui.p.surface);
                }
                if row.image.is_empty() {
                    ui.icon("favorites", 20., y + 18., 22., ui.p.muted);
                } else {
                    ui.image_view(
                        ImageSpec::new(row.image, ImageRole::Thumbnail, 10., y + 10., 40., 40., 10.)
                            .with_backdrop(ui.p.soft),
                    );
                }
                ui.text(
                    row.title,
                    60.,
                    y + 6.,
                    width - 68.,
                    14.,
                    selected,
                    ui.p.ink,
                    1,
                );
                ui.text(
                    row.meta.split('·').next().unwrap_or(""),
                    60.,
                    y + 30.,
                    width - 68.,
                    12.,
                    false,
                    ui.p.muted,
                    1,
                );
                ui.hit(0., y, width, rh - 4., Action::Replace(route.clone()));
            }
            folders.len() as f32 * rh
        });
        height + 52.
    };
    rail_h.max(local_detail(
        ui,
        b.at(width + 24., 0., b.w - width - 24.),
        page,
        &folders,
    ))
}

fn local_detail(ui: &mut Ui<'_>, b: Strip, page: &Page, folder_list: &[RowData]) -> f32 {
    let data = &page.extra;
    let mobile = ui.w <= 600.;
    let tiny = ui.w <= 360.;
    let gap = if mobile { 16. } else { 20. };
    let control = control(ui);
    let folder_id = active_local_folder_id(ui, page).to_owned();
    let folder_id = folder_id.as_str();
    let mut paths = Vec::new();
    folder_paths(&data["favorites"], "", &mut paths);
    let folders: HashMap<_, _> = folder_list
        .iter()
        .filter_map(|row| {
            let r = row.as_row().route()?;
            (r.name == "favorites").then_some((s(&r.params["folderId"]), row.as_row()))
        })
        .collect();
    let select_folder = |id: &str| {
        let mut route = folders
            .get(id)
            .and_then(|r| r.route())
            .cloned()
            .unwrap_or_else(|| Route::new("favorites", json!({"folderId":id})));
        route.params["localSort"] = ui.route.params["localSort"].clone();
        Action::Replace(route)
    };
    let choices = paths
        .iter()
        .map(|(node, label)| {
            let id = s(&node["id"]);
            Button::new(label, select_folder(id)).active(id == folder_id)
        })
        .collect();
    let (selected, path) = paths
        .iter()
        .find(|(node, _)| node["id"] == folder_id)
        .map_or(
            (&data["favorites"], s(&data["favorites"]["name"])),
            |(node, p)| (*node, p.as_str()),
        );
    let controls = group(page, "新建收藏夹");
    let create_action = button(controls, "新建收藏夹")
        .map(|b| b.action.clone())
        .unwrap_or_else(|| {
            input(
                "收藏夹名称",
                "",
                Action::Run(
                    "favorite.createFolder",
                    json!({"parentId": if folder_id.is_empty() { "root" } else { folder_id }, "name": "$input"}),
                ),
            )
        });
    let mut menu = folders
        .get(folder_id)
        .map_or_else(Vec::new, |r| r.buttons.to_vec());
    menu.extend([
        Button::new(
            "导出全部备份 (.json)",
            input(
                "保存到新的 .json 文件，输入完整路径",
                "",
                Action::Run("library.exportJson", json!({"path":"$input"})),
            ),
        ),
        Button::new(
            "导入备份 (.json)",
            input(
                "输入要合并的 .json 备份文件完整路径",
                "",
                Action::Run("library.importJson", json!({"path":"$input"})),
            ),
        ),
    ]);
    menu.extend(controls.iter().filter(|i| i.label != "新建收藏夹").cloned());
    let lookup: HashMap<_, _> = list(&data["favoriteVideos"])
        .iter()
        .map(|item| (video_id(item), item))
        .collect();
    let row_by_vid: HashMap<&str, Row<'_>> = rows(page)
        .filter_map(|row| {
            let r = row.route()?;
            (r.name == "detail").then_some((s(&r.params["videoId"]), row))
        })
        .collect();
    let owned_entries: Vec<(RowData, &Value)> = if selected.is_object() {
        list(&selected["videoIds"])
            .iter()
            .filter_map(|vid_val| {
                let vid = s(vid_val);
                let item = *lookup.get(vid)?;
                let row_data = if let Some(&r) = row_by_vid.get(vid) {
                    RowData::from_row(r)
                } else {
                    let title = s(&item["title"]);
                    RowData {
                        title: if title.is_empty() {
                            vid.to_owned()
                        } else {
                            title.to_owned()
                        },
                        meta: String::new(),
                        image: cover(item).to_owned(),
                        open: Action::Go(Route::new("detail", json!({"videoId": vid}))),
                        buttons: vec![Button::new(
                            "移除",
                            Action::Confirm(
                                "从当前收藏夹移除这个视频？".into(),
                                Box::new(Action::Run(
                                    "favorite.removeVideo",
                                    json!({"folderId": folder_id, "videoId": vid}),
                                )),
                            ),
                        )],
                    }
                };
                Some((row_data, item))
            })
            .collect()
    } else {
        rows(page)
            .filter_map(|row| {
                let r = row.route()?;
                let item = *lookup.get(s(&r.params["videoId"]))?;
                (r.name == "detail").then_some((RowData::from_row(row), item))
            })
            .collect()
    };
    let entries: Vec<_> = owned_entries
        .iter()
        .map(|(row, item)| Video {
            row: row.as_row(),
            item,
        })
        .collect();
    // Child chips and folder selector have different scopes.
    let children: Vec<_> = list(&selected["children"])
        .iter()
        .map(|node| Button::new(s(&node["name"]), select_folder(s(&node["id"]))))
        .collect();
    let loading = ui.loading && entries.is_empty() && !selected.is_object();
    let has = !entries.is_empty() || loading;
    let px = dp(if tiny {
        11.4
    } else if mobile {
        13.
    } else {
        15.4
    });
    let py = dp(if tiny { 9.8 } else { 11.4 });
    let toolbar = b.inset(px, py);
    let bar = QueueBar::new(ui, Source::Local, true);
    let actions_w = if has { bar.width() } else { control };
    let folder_w = if loading {
        132.
    } else {
        width(ui, path, 13., Weight::MEDIUM) + SELECT_EXTRA
    };
    // The shared .icon-button rule fixes the plus button at 40px wide.
    let plus = 40.;
    let wrap = has && (mobile || folder_w + plus + dp(6.4) + 16. + actions_w > toolbar.w);
    let split = dp(if tiny {
        8.
    } else if mobile {
        8.8
    } else {
        12.
    });
    let spacing = dp(if tiny {
        5.6
    } else if mobile {
        8.
    } else {
        16.
    });
    let max_w = toolbar.w - plus - dp(6.4) - if wrap { 0. } else { actions_w + spacing };
    let sw = if mobile { max_w } else { folder_w.min(max_w) };
    let h = 2. * py + control + if wrap { split + bar.height() } else { 0. };
    panel(ui, b, h, 16.);
    if loading {
        toolbar
            .at(0., 0., sw.max(40.))
            .fill(ui, control, control * 0.5, ui.p.soft);
        let tools = if wrap {
            toolbar.down(control + split)
        } else {
            toolbar.right(actions_w)
        };
        bar.draw_skeleton(ui, tools);
        let mut y = h + gap;
        // Preserve search & sort bar space during initial loading.
        let ih = if mobile { dp(44.4) } else { 38. };
        let sort_w = 112.;
        let s_wrap = b.w < 224. + dp(10.4) + sort_w;
        let sh = if s_wrap {
            ih + dp(10.4) + control
        } else {
            ih.max(control)
        };
        let fw = (if s_wrap { b.w } else { b.w - sort_w - dp(10.4) }).min(if mobile {
            b.w
        } else {
            384.
        });
        let fy = if s_wrap { y } else { y + dp((sh - ih) * 0.5) };
        b.at(0., fy, fw).fill(ui, ih, ih * 0.5, ui.p.soft);
        let target = if s_wrap {
            b.at(0., y + ih + dp(10.4), sort_w)
        } else {
            b.right(sort_w).down(y + dp((sh - control) * 0.5))
        };
        target.fill(ui, control, control * 0.5, ui.p.soft);
        y += sh + gap;
        return y + videos(ui, b.down(y), &[], Source::Local, 6);
    }
    select(ui, toolbar.at(0., 0., sw), control, path, choices);
    let add = toolbar.at(sw + dp(6.4), 0., plus);
    crate::components::icon_button(
        ui,
        Rect::from_xywh(add.x, add.y, plus, control),
        "plus",
        dp(17.6),
        ui.p.ink,
        create_action,
    );
    if !entries.is_empty() {
        let tools = if wrap {
            toolbar.down(control + split)
        } else {
            toolbar.right(actions_w)
        };
        bar.draw(ui, tools, &entries, menu);
    } else {
        let more = toolbar.right(control);
        crate::components::icon_button(
            ui,
            Rect::from_xywh(more.x, more.y, control, control),
            "more",
            dp(17.6),
            ui.p.ink,
            Action::Menu(menu),
        );
    }
    let mut y = h + gap;
    let query = s(&ui.route.params["localQuery"]).to_string();
    let key = s(&ui.route.params["localSort"]).to_string();
    let reset = param("localQuery", "");
    if !entries.is_empty() || !query.is_empty() {
        let options = [
            ("added", "默认顺序"),
            ("title", "标题"),
            ("author", "UP 主"),
            ("duration", "时长"),
        ];
        let sort = options
            .iter()
            .find(|(k, _)| *k == key)
            .unwrap_or(&options[0]);
        let choices = options
            .iter()
            .map(|&(k, label)| Button::new(label, param("localSort", k)).active(k == sort.0))
            .collect();
        let iw = width(ui, sort.1, 13., Weight::MEDIUM) + SELECT_EXTRA;
        let wrap = b.w < 224. + dp(10.4) + iw;
        let ih = if mobile { dp(44.4) } else { 38. };
        let fw =
            (if wrap { b.w } else { b.w - iw - dp(10.4) }).min(if mobile { b.w } else { 384. });
        let height = if wrap {
            ih + dp(10.4) + control
        } else {
            ih.max(control)
        };
        let field_y = if wrap { y } else { y + dp((height - ih) * 0.5) };
        field(
            ui,
            b.at(0., field_y, fw),
            ih,
            &query,
            "搜收藏夹…",
            input("筛选当前收藏夹", &query, param("localQuery", "$input")),
            reset.clone(),
        );
        let target = if wrap {
            b.at(0., y + ih + dp(10.4), iw)
        } else {
            b.right(iw).down(y + dp((height - control) * 0.5))
        };
        select(ui, target, control, sort.1, choices);
        y += height + gap;
    }
    if !children.is_empty() {
        let mut dx = 0.;
        for child in &children {
            let w = (width(ui, &child.label, 13., Weight::MEDIUM)
                + 2. * dp(14.6)
                + dp(7.2)
                + dp(14.72))
            .min(b.w);
            if dx > 0. && dx + w > b.w {
                dx = 0.;
                y += 44.;
            }
            let chip = b.at(dx, y, w);
            panel(ui, chip, 36., 18.);
            chip.at(dp(14.6), 0., dp(14.72))
                .icon(ui, "folder", 36., dp(14.72), ui.p.muted);
            let label_x = dp(14.6) + dp(7.2) + dp(14.72);
            chip.at(label_x, 0., w - label_x - dp(14.6) + 0.5).weighted(
                ui,
                &child.label,
                36.,
                13.,
                1.25,
                Weight::MEDIUM,
                ui.p.secondary,
            );
            chip.hit(ui, 36., child.action.clone());
            dx += w + 8.;
        }
        y += 36. + 20.;
    }
    let query_lower = query.to_lowercase();
    let mut filtered: Vec<_> = entries
        .into_iter()
        .filter(|v| {
            query_lower.is_empty()
                || v.row.title.to_lowercase().contains(&query_lower)
                || v.author().to_lowercase().contains(&query_lower)
        })
        .collect();
    match key.as_str() {
        "title" => filtered.sort_by_key(|v| v.row.title),
        "author" => filtered.sort_by(|a, b| {
            a.author()
                .cmp(b.author())
                .then(a.row.title.cmp(b.row.title))
        }),
        "duration" => filtered.sort_by_key(|v| std::cmp::Reverse(n(&v.item["durationMs"]))),
        _ => {}
    }
    if filtered.is_empty() && !ui.loading {
        if !query.is_empty() {
            y += empty(
                ui,
                b.down(y),
                &format!("当前收藏夹中没有匹配「{query}」的视频"),
                "",
                Some(Button::new("清除筛选", reset)),
            );
        } else if children.is_empty() {
            y += empty(ui, b.down(y), "这个收藏夹还是空的", "", None);
        }
    } else {
        y += videos(ui, b.down(y), &filtered, Source::Local, 6);
    }
    y
}

fn create_cloud(page: &Page) -> Action {
    let choices = group(page, "新建私密收藏夹");
    if choices.is_empty() {
        Action::None
    } else {
        Action::Menu(choices.to_vec())
    }
}

fn picker_tab(params: &Value, tab: &str) -> Action {
    // Avoid copying transient player state from the render-only route.
    let mut next = json!({"pick":params["pick"],"tab":tab});
    for (key, value) in params.as_object().into_iter().flatten() {
        if key.starts_with(PICK_LOCAL) || key.starts_with(PICK_CLOUD) || key == "folderId" {
            next[key] = value.clone();
        }
    }
    Action::Replace(Route::new("favorites", next))
}

// App merges ui.params at the top level. One key per folder keeps rapid
// taps on different rows independent, even before the next paint.
const PICK_LOCAL: &str = "pick.local.";
const PICK_CLOUD: &str = "pick.cloud.";

fn picker_choice(params: &Value, button: &Button) -> (bool, Action) {
    // The model describes the original membership and the native operation.
    // A checkbox only edits this route. Never forward the row's operation.
    let key = match &button.action {
        Action::Run("favorite.addVideo" | "favorite.removeVideo", data) => {
            let id = s(&data["folderId"]);
            if id.is_empty() {
                return (button.active, Action::None);
            }
            format!("{PICK_LOCAL}{id}")
        }
        Action::Run("cloudFavorites.deal", data) => {
            let field = if button.active {
                "delFolderIds"
            } else {
                "addFolderIds"
            };
            let id = n(&data[field][0]);
            if id == 0 {
                return (button.active, Action::None);
            }
            format!("{PICK_CLOUD}{id}")
        }
        _ => return (button.active, Action::None),
    };
    let checked = params[&key].as_bool().unwrap_or(button.active);
    // A null patch clears the override when the initial value is restored.
    let next = (checked == button.active).then_some(!checked);
    (checked, Action::Run("ui.params", json!({(key):next})))
}

fn picker_submit(params: &Value) -> Action {
    let (mut add_local, mut del_local) = (Vec::new(), Vec::new());
    let (mut add_cloud, mut del_cloud) = (Vec::new(), Vec::new());
    for (key, value) in params.as_object().into_iter().flatten() {
        let Some(checked) = value.as_bool() else {
            continue;
        };
        if let Some(id) = key.strip_prefix(PICK_LOCAL) {
            (if checked {
                &mut add_local
            } else {
                &mut del_local
            })
            .push(id);
        } else if let Some(id) = key
            .strip_prefix(PICK_CLOUD)
            .and_then(|id| id.parse::<u64>().ok())
        {
            (if checked {
                &mut add_cloud
            } else {
                &mut del_cloud
            })
            .push(id);
        }
    }
    Action::Run(
        "favorite.applySelection",
        json!({
            "videoId": params["pick"],
            "addNodeIds": add_local, "removeNodeIds": del_local,
            "addFolderIds": add_cloud, "delFolderIds": del_cloud,
        }),
    )
}

fn picker_actions(params: &Value, pending: bool, loading: bool) -> (Action, Action) {
    if pending {
        (Action::None, Action::None)
    } else if loading {
        (Action::Back, Action::None)
    } else {
        (Action::Back, picker_submit(params))
    }
}

fn picker(ui: &mut Ui<'_>, b: Strip, page: &Page, cloud: bool) -> f32 {
    let b = b.limit(448.);
    let mode = s(&ui.route.params["mode"]).to_string();
    let organize = n(&ui.route.params["srcFolderId"]) > 0;
    let title = if organize {
        match mode.as_str() {
            "move" => "移动至收藏夹",
            "copy" => "复制至收藏夹",
            _ => "选择目标收藏夹",
        }
    } else {
        "收藏到"
    };
    let entries: Vec<_> = rows(page).collect();
    let loading = entries.is_empty() && ui.loading;
    let hint = s(&ui.route.params["sourceTitle"]).to_owned();
    let extra = if hint.is_empty() { 0. } else { 29.12 };
    let step = if organize { 44. } else { 47.2 };
    let row_count = if loading { 4 } else { entries.len().max(1) };
    let h = 42. + extra + row_count as f32 * step + if organize { 14. } else { 72. };
    panel(ui, b, h, 16.);
    let body = b.inset(16., 8.);
    body.line(ui, title, 28., 16., true, ui.p.ink);
    if organize {
        icon_action(ui, body.right(36.), 36., "plus", 17.6, create_cloud(page));
    }
    let mut at = body.down(34.);
    if !hint.is_empty() {
        at.line(ui, &hint, 18.72, 12.48, false, ui.p.muted);
        at.y += extra;
    }
    if loading {
        for i in 0..4 {
            if organize {
                at.at(12., 14., 16.).fill(ui, 16., 4., ui.p.soft);
                at.down(43.).fill(ui, 1., 0., ui.p.line);
            } else {
                at.at(10.4, 13., 18.).fill(ui, 18., 5., ui.p.soft);
            }
            let bar_w = (at.w - 64.).max(40.) * [0.58, 0.72, 0.46, 0.64][i];
            at.at(38., 15., bar_w).fill(ui, 14., 6., ui.p.soft);
            if cloud {
                at.at(at.w - 52., 16., 40.).fill(ui, 12., 6., ui.p.soft);
            }
            at.y += step;
        }
    }
    for row in entries.iter() {
        let count = row.meta.rsplit(SEP).next().unwrap_or_default();
        let (selected, a) = if organize {
            let a = match mode.as_str() {
                "" => Action::Menu(row.buttons.to_vec()),
                "move" => action(row.buttons, "移到此处"),
                _ => action(row.buttons, "复制到此"),
            };
            (false, a)
        } else {
            row.buttons.first().map_or((false, Action::None), |button| {
                picker_choice(&ui.route.params, button)
            })
        };
        if !ui.pending && ui.hovered(at.x, at.y, at.w, 44.) {
            at.fill(ui, 44., 10., ui.p.soft);
        }
        let mut end = at.w - 12.;
        if cloud {
            let tw = ui.measure(count, 12., false);
            end -= tw;
            at.at(end, 0., tw + 1.)
                .label(ui, count, 44., 12., false, ui.p.muted);
            end -= 10.;
            if row.meta.starts_with("私密") {
                end -= 18.;
                at.at(end, 0., 12.).icon(ui, "lock", 44., 12., ui.p.muted);
            }
        }
        if organize {
            at.at(12., 0., 16.).icon(ui, "folder", 44., 16., ui.p.muted);
            at.down(43.).fill(ui, 1., 0., ui.p.line);
        } else {
            let check = at.at(10.4, 13., 18.);
            check.fill(ui, 18., 5., if selected { ui.p.cta } else { ui.p.soft });
            check.edge(ui, 18., 5., ui.p.strong);
            if selected {
                check.icon(ui, "check", 18., 14., ui.p.on_cta);
            }
        }
        at.at(38., 0., end - 38.)
            .line(ui, row.title, 44., 14., false, ui.p.ink);
        if !ui.pending {
            at.hit(ui, 44., a);
        }
        at.y += step;
    }
    if !loading && entries.is_empty() && page.extra["pickerError"] == true {
        at.line(ui, "云端收藏夹加载失败", 44., 13., false, ui.p.muted);
        let retry = if ui.pending {
            Action::None
        } else {
            Action::Refresh
        };
        pill(ui, at.right(64.), 44., "重试", false, retry);
        at.y += step;
    } else if !loading && entries.is_empty() {
        at.label(
            ui,
            if organize {
                "暂无其他自建收藏夹"
            } else {
                "暂无可用的收藏夹"
            },
            44.,
            13.,
            false,
            ui.p.muted,
        );
        at.y += step;
    }
    if !organize {
        let footer = at.down(dp(13.6));
        let width = ((at.w - 8.) * 0.5).clamp(0., 80.);
        let h = control(ui);
        let (cancel, submit) = picker_actions(&ui.route.params, ui.pending, ui.loading);
        let label = if ui.pending { "保存中…" } else { "完成" };
        at.fill(ui, 1., 0., ui.p.line);
        pill(
            ui,
            footer.at(at.w - 2. * width - 8., 0., width),
            h,
            "取消",
            false,
            cancel,
        );
        pill(ui, footer.right(width), h, label, true, submit);
    }
    h
}

fn synthesize_cloud_folder_row(folder: &Value) -> RowData {
    let id = n(&folder["id"]);
    let title = s(&folder["title"]);
    let collected = folder["ownership"] == "collected";
    let scope = if collected {
        "已订阅"
    } else if folder["isPrivate"] == true {
        "私密"
    } else {
        "公开"
    };
    let buttons = if collected {
        vec![Button::new(
            "取消订阅",
            Action::Confirm(
                format!("取消订阅“{title}”？"),
                Box::new(Action::Run(
                    "cloudFavorites.unsubscribe",
                    json!({"folderId": id}),
                )),
            ),
        )]
    } else {
        let default = folder["isDefault"] == true;
        let private = folder["isPrivate"] == true;
        let edit = |field: &str, value: Value| {
            let mut payload = json!({
                "folderId": id,
                "title": title,
                "intro": s(&folder["intro"]),
                "isPrivate": private,
                "isDefault": default,
                "ownership": "created",
            });
            payload[field] = value;
            payload
        };
        let mut btns = Vec::new();
        if !default {
            btns.push(Button::new(
                "重命名",
                input(
                    "收藏夹新名称",
                    title,
                    Action::Run("cloudFavorites.edit", edit("title", json!("$input"))),
                ),
            ));
        }
        btns.push(Button::new(
            "编辑简介",
            input(
                "收藏夹简介",
                s(&folder["intro"]),
                Action::Run("cloudFavorites.edit", edit("intro", json!("$input"))),
            ),
        ));
        let visibility = if private { "公开" } else { "私密" };
        btns.push(Button::new(
            format!("设为{visibility}"),
            Action::Confirm(
                format!("将“{title}”设为{visibility}收藏夹？"),
                Box::new(Action::Run(
                    "cloudFavorites.edit",
                    edit("isPrivate", json!(!private)),
                )),
            ),
        ));
        if !default {
            btns.push(Button::new(
                "删除",
                Action::Confirm(
                    format!("删除 B 站收藏夹“{title}”和其中的所有收藏？"),
                    Box::new(Action::Run(
                        "cloudFavorites.delete",
                        json!({"folderId": id, "isDefault": false, "ownership": "created"}),
                    )),
                ),
            ));
        }
        btns
    };
    RowData {
        title: title.to_owned(),
        meta: join(&[
            scope,
            s(&folder["ownerName"]),
            &format!("{} 个视频", n(&folder["mediaCount"])),
        ]),
        image: cover(folder).to_owned(),
        open: Action::Go(Route::new(
            "favorites",
            json!({"tab": "cloud", "folderId": id, "readOnly": collected, "subscribed": collected}),
        )),
        buttons,
    }
}

fn cloud_rail(
    ui: &mut Ui<'_>,
    b: Strip,
    page: &Page,
    folders: &[(&Value, Row<'_>)],
    selected: u64,
) -> f32 {
    let pad = dp(14.6);
    let inner = b.inset(pad, pad);
    let ctl = if ui.w <= 600. { 40. } else { 32. };
    let row_h = 19.5 + dp(2.88) + dp(17.28) + 2. * dp(8.2);
    let header_h = ctl + 4. + 8.;
    if ui.loading && folders.is_empty() {
        let h = 2. * pad + header_h + 4. * row_h + 3. * 4.;
        panel(ui, b, h, 16.);
        let head = inner.inset(4., 0.);
        head.at(0., (ctl - 14.) * 0.5, 96.)
            .fill(ui, 14., 6., ui.p.soft);
        let list_box = inner.down(header_h);
        for i in 0..4 {
            let at = list_box.down(i as f32 * (row_h + 4.));
            at.at(dp(9.8), dp((row_h - 31.5) * 0.5), 56.)
                .fill(ui, 31.5, 7., ui.p.soft);
            let dw = (at.w - 2. * dp(9.8) - 56. - dp(10.4)).max(20.);
            let details = at.at(dp(9.8) + 56. + dp(10.4), dp(8.2), dw);
            details.at(0., 3., dw * 0.72).fill(ui, 13., 6., ui.p.soft);
            details
                .at(0., dp(24.38), dw * 0.45)
                .fill(ui, 11., 6., ui.p.soft);
        }
        return h;
    }
    let created = folders
        .iter()
        .filter(|(f, _)| f["ownership"] != "collected")
        .count();
    let subscribed = folders.len() - created;
    let items_height = |count: usize| count as f32 * row_h + count.saturating_sub(1) as f32 * 4.;
    let sub_header = if subscribed > 0 {
        8. + 8. + 1. + 12. + 18. + 4. + 8.
    } else {
        0.
    };
    let list_h = items_height(created) + sub_header + items_height(subscribed);
    let header = 2. * pad + header_h;
    let height = if ui.w <= crate::chrome::NARROW {
        list_h
    } else {
        list_h.min((ui.h - 60. - 84. - header).max(row_h))
    };
    let h = header + height;
    panel(ui, b, h, 16.);
    let head = inner.inset(4., 0.);
    head.at(0., 0., head.w - 2. * ctl - 12.).line(
        ui,
        &format!("我的收藏夹 ({created})"),
        ctl,
        12.,
        false,
        ui.p.muted,
    );
    icon_action(
        ui,
        head.at(head.w - 2. * ctl - 4., 0., ctl),
        ctl,
        "plus",
        14.72,
        create_cloud(page),
    );
    icon_action(ui, head.right(ctl), ctl, "refresh", 14.72, Action::Refresh);
    let draw = |ui: &mut Ui<'_>, mut at: Strip| {
        for collected in [false, true] {
            if collected {
                if subscribed == 0 {
                    break;
                }
                if created > 0 {
                    at.y -= 4.;
                }
                at.down(16.).fill(ui, 1., 0., ui.p.line);
                at.inset(4., 29.).line(
                    ui,
                    &format!("订阅的收藏夹 ({subscribed})"),
                    18.,
                    12.,
                    false,
                    ui.p.muted,
                );
                at.y += sub_header;
            }
            for &(folder, row) in folders
                .iter()
                .filter(|(f, _)| (f["ownership"] == "collected") == collected)
            {
                let active = n(&folder["id"]) == selected;
                if active {
                    at.fill(ui, row_h, 10., ui.p.soft);
                    at.edge(ui, row_h, 10., ui.p.line);
                }
                let thumb = at.at(dp(9.8), dp((row_h - 31.5) * 0.5), 56.);
                thumb.fill(ui, 31.5, 7., ui.p.soft);
                // Cover requests can fail even for a nonempty proxy URL.
                // A resolved cover paints over the same fallback as an empty URL.
                thumb.icon(ui, "folder", 31.5, 16., ui.p.muted);
                if !row.image.is_empty() {
                    ui.image_layer(row.image, thumb.x, thumb.y, 56., 31.5, 7.);
                }
                thumb.edge(ui, 31.5, 7., inner_color(ui));
                let details = at.at(
                    dp(9.8) + 56. + dp(10.4),
                    dp(8.2),
                    at.w - 2. * dp(9.8) - 56. - dp(10.4),
                );
                details.line(ui, row.title, 19.5, 13., active, ui.p.ink);
                let count = format!("{} 个视频", n(&folder["mediaCount"]));
                details
                    .down(dp(22.38))
                    .line(ui, &count, dp(17.28), 11.52, false, ui.p.muted);
                if folder["isPrivate"] == true {
                    let x = ui.measure(&count, 11.52, false) + 5.6;
                    details
                        .at(x, 22.38, 12.48)
                        .icon(ui, "lock", 17.28, 12.48, ui.p.muted);
                }
                let open = match row.open {
                    Action::Go(route) if ui.w > crate::chrome::NARROW => {
                        Action::Replace(route.clone())
                    }
                    other => other.clone(),
                };
                at.hit(ui, row_h, open);
                at.y += row_h + 4.;
            }
        }
    };
    let list_box = inner.down(header_h);
    if height < list_h {
        ui.scroll(
            "favorites.folders",
            list_box.x,
            list_box.y,
            list_box.w,
            height,
            |ui| {
                draw(
                    ui,
                    Strip {
                        x: 0.,
                        y: 0.,
                        w: list_box.w,
                    },
                );
                list_h
            },
        );
    } else {
        draw(ui, list_box);
    }
    h
}

fn cloud_detail(
    ui: &mut Ui<'_>,
    b: Strip,
    page: &Page,
    selected: Option<(&Value, Row<'_>)>,
    entries: &[Video<'_>],
) -> f32 {
    let data = &page.extra;
    let mobile = ui.w <= 600.;
    let folder = selected.map_or(&Value::Null, |(f, _)| f);
    let mut y = 0.;
    if ui.w <= crate::chrome::NARROW && !list(&data["folders"]).is_empty() {
        let back = b.at(0., 0., 120.);
        icon_label(
            ui,
            back,
            40.,
            "back",
            17.6,
            "返回收藏夹",
            13.,
            5.6,
            ui.p.muted,
        );
        back.hit(ui, 40., Action::Back);
        y += 58.4;
    }
    if data["resourcesError"] == true {
        return y + empty(
            ui,
            b.down(y),
            "暂时无法加载收藏夹视频",
            "",
            Some(Button::new("重试", Action::Refresh)),
        );
    }
    let bar = QueueBar::new(ui, Source::Cloud, true);
    let py = dp(if mobile { 13.8 } else { 15.4 });
    let pad_x = dp(if mobile { 15.4 } else { 18.6 });
    if ui.loading && selected.is_none() && entries.is_empty() {
        let body = b.inset(pad_x, y + py);
        let wrap = body.w < 192. + 16. + bar.width();
        let text_h = 24. + dp(3.2) + 18.;
        let h = py * 2.
            + if wrap {
                text_h + dp(13.6) + bar.height()
            } else {
                text_h.max(bar.height())
            };
        panel(ui, b.down(y), h, 16.);
        let text_w = if wrap {
            body.w
        } else {
            (body.w - bar.width() - 16.).max(40.)
        };
        let copy = body.at(
            0.,
            if wrap {
                0.
            } else {
                (h - py * 2. - text_h) * 0.5
            },
            text_w,
        );
        copy.at(0., 3., (text_w * 0.55).min(180.))
            .fill(ui, 18., 6., ui.p.soft);
        copy.at(0., dp(29.2), (text_w * 0.35).min(110.))
            .fill(ui, 13., 6., ui.p.soft);
        let tools = if wrap {
            body.at(0., text_h + dp(13.6), body.w.min(bar.width()))
        } else {
            body.right(bar.width())
                .down(dp((text_h - bar.height()) * 0.5))
        };
        bar.draw_skeleton(ui, tools);
        y += h + dp(18.4);
        // Reserve sort/search toolbar height matching loaded layout.
        let sort_h = if mobile { 42.4 + 8.8 + 40. } else { 38. };
        if mobile {
            b.down(y).fill(ui, 42.4, 21.2, ui.p.soft);
            b.at(0., y + 42.4 + 8.8, b.w.min(240.))
                .fill(ui, 40., 20., ui.p.soft);
        } else {
            b.at(0., y, b.w.min(236.)).fill(ui, 36., 18., ui.p.soft);
            if b.w >= 544. {
                b.right(288.).down(y).fill(ui, 38., 19., ui.p.soft);
            }
        }
        y += sort_h + dp(18.4);
        return y + videos(ui, b.down(y), &[], Source::Cloud, 6);
    }
    let title = if s(&folder["title"]).is_empty() {
        s(&data["title"])
    } else {
        s(&folder["title"])
    };
    let count = folder["mediaCount"]
        .as_u64()
        .unwrap_or_else(|| n(&data["mediaCount"]));
    let mut subtitle = format!("共 {count} 个视频");
    if folder["ownership"] == "collected" {
        subtitle = join(&[&subtitle, "订阅", s(&folder["ownerName"])]);
    }
    let intro = if s(&folder["intro"]).is_empty() {
        s(&data["intro"])
    } else {
        s(&folder["intro"])
    };
    let filters = group(page, "最近收藏");
    let mut menu = vec![];
    menu.push(Button::new("导入到本地", action(filters, "导入本地")));
    menu.push(Button::new("刷新收藏夹", Action::Refresh));
    if let Some((folder, row)) = selected
        && folder["ownership"] != "collected"
    {
        let edits: Vec<_> = row
            .buttons
            .iter()
            .filter(|btn| btn.label != "删除")
            .cloned()
            .collect();
        if !edits.is_empty() {
            menu.push(Button::new("编辑收藏夹", Action::Menu(edits)));
        }
    }
    menu.extend(
        filters
            .iter()
            .filter(|btn| matches!(btn.label.as_str(), "清理失效视频" | "订阅" | "取消订阅"))
            .cloned(),
    );
    if let Some((_, row)) = selected {
        if let Some(btn) = button(row.buttons, "删除") {
            menu.push(Button::new("删除收藏夹", btn.action.clone()));
        }
        if let Some(btn) = button(row.buttons, "取消订阅") {
            menu.push(btn.clone());
        }
    }
    let body = b.inset(pad_x, y + py);
    let wrap = body.w < 192. + 16. + bar.width();
    let text_w = if wrap {
        body.w
    } else {
        body.w - bar.width() - 16.
    };
    let intro = (!intro.is_empty()).then(|| {
        paragraph(
            ui,
            intro,
            text_w,
            13.,
            1.5,
            Weight::NORMAL,
            ui.p.secondary,
            Some(2),
            false,
        )
    });
    let text_h = 24.
        + dp(3.2)
        + 18.
        + intro
            .as_ref()
            .map_or(0., |p| p.height() + dp(3.2) + dp(2.4));
    let h = py * 2.
        + if wrap {
            text_h + dp(13.6) + bar.height()
        } else {
            text_h.max(bar.height())
        };
    panel(ui, b.down(y), h, 16.);
    let copy = body.at(
        0.,
        if wrap {
            0.
        } else {
            (h - py * 2. - text_h) * 0.5
        },
        text_w,
    );
    let private = folder["isPrivate"] == true;
    let max_title = text_w - if private { 21.2 } else { 0. };
    copy.at(0., 0., max_title)
        .line(ui, title, 24., 16., true, ui.p.ink);
    if private {
        let dx = ui.measure(title, 16., true).min(max_title) + 7.2;
        copy.at(dx, 0., 14.).icon(ui, "lock", 24., 14., ui.p.muted);
    }
    copy.down(dp(27.2))
        .line(ui, &subtitle, 18., 12., false, ui.p.muted);
    if let Some(p) = intro {
        copy.down(42. + 2. * dp(3.2) + dp(2.4)).draw(ui, &p);
    }
    let tools = if wrap {
        body.at(0., text_h + dp(13.6), body.w.min(bar.width()))
    } else {
        body.right(bar.width())
            .down(dp((text_h - bar.height()) * 0.5))
    };
    if ui.loading && entries.is_empty() {
        bar.draw_skeleton(ui, tools);
    } else {
        bar.draw(ui, tools, entries, menu);
    }
    y += h + dp(18.4);
    let keyword = s(&ui.route.params["keyword"]).to_owned();
    let search = count >= 12 || !keyword.is_empty();
    let reset = filters
        .iter()
        .find(|i| i.label.starts_with("清除"))
        .map_or_else(
            || {
                let mut next = ui.route.params.clone();
                next["page"] = json!(1);
                next["keyword"] = Value::Null;
                Action::Replace(Route::new("favorites", next))
            },
            |i| i.action.clone(),
        );
    let search_action = button(filters, "搜索")
        .map(|b| b.action.clone())
        .unwrap_or_else(|| {
            let mut next = ui.route.params.clone();
            next["page"] = json!(1);
            next["keyword"] = json!("$input");
            input(
                "搜索收藏夹",
                &keyword,
                Action::Replace(Route::new("favorites", next)),
            )
        });
    let current_order = ui.route.params["order"].as_str().unwrap_or("mtime");
    if count > 0 || !keyword.is_empty() {
        let order_opts = [
            ("mtime", "最近收藏"),
            ("view", "最多播放"),
            ("pubtime", "最新投稿"),
        ];
        let order_entries: Vec<_> = order_opts
            .iter()
            .enumerate()
            .map(|(idx, &(value, label))| {
                let act = filters.get(idx).map_or_else(
                    || {
                        let mut next = ui.route.params.clone();
                        next["page"] = json!(1);
                        next["order"] = json!(value);
                        Action::Replace(Route::new("favorites", next))
                    },
                    |btn| btn.action.clone(),
                );
                crate::tabs::Entry::new(label, current_order == value, act)
            })
            .collect();
        if search && mobile {
            field(
                ui,
                b.down(y),
                42.4,
                &keyword,
                "搜收藏夹…",
                search_action.clone(),
                reset.clone(),
            );
            y += 42.4 + 8.8;
        }
        let strip_h = if touch_controls(ui) { 40. } else { 36. };
        let strip_natural: f32 = order_entries
            .iter()
            .map(|e| (ui.measure(e.label, 13., e.active) + 28.).max(44.))
            .sum::<f32>()
            + 6. * order_entries.len().saturating_sub(1) as f32;
        let wrap_search = search && !mobile && b.w < strip_natural + 16. + 288.;
        let strip_w = if search && !mobile && !wrap_search {
            (b.w - 288. - 16.).max(120.)
        } else {
            b.w
        };
        let th = crate::tabs::pill_strip(
            ui,
            "cloud.order",
            "library.sort",
            b.x,
            b.y + y,
            strip_w,
            strip_h,
            &order_entries,
            13.,
        );
        if search && !mobile {
            let field_box = if wrap_search {
                b.at(0., y + th + 10.4, b.w.min(288.))
            } else {
                b.right(288.).down(y + (th - 38.).max(0.) * 0.5)
            };
            field(
                ui,
                field_box,
                38.,
                &keyword,
                "搜收藏夹…",
                search_action,
                reset.clone(),
            );
            y += if wrap_search {
                th + 10.4 + 38.
            } else {
                th.max(38.)
            };
        } else {
            y += th;
        }
        y += dp(18.4);
    }
    let mut body_h = 0.;
    crate::tabs::route_body(ui, "cloud.order", |ui| {
        if entries.is_empty() && !ui.loading {
            body_h = if keyword.is_empty() {
                empty(ui, b.down(y), "这个收藏夹还是空的", "", None)
            } else {
                empty(
                    ui,
                    b.down(y),
                    &format!("未找到包含「{keyword}」的收藏视频"),
                    "",
                    Some(Button::new("清除搜索", reset)),
                )
            };
            return;
        }
        let mut h = videos(ui, b.down(y), entries, Source::Cloud, 6);
        if !entries.is_empty() {
            h += dp(18.4);
            h += footer(
                ui,
                b.down(y + h),
                page,
                &format!("已加载全部 {} 个条目", entries.len()),
                16.,
                8.,
            );
        }
        body_h = h;
    });
    y + body_h
}

fn cloud_favorites(ui: &mut Ui<'_>, b: Strip, page: &Page) -> f32 {
    let public = ui.route.params["readOnly"] == true
        && ui.route.params["subscribed"] != true
        && n(&ui.route.params["folderId"]) > 0;
    if is_gate(ui, page, !public) {
        return gate(
            ui,
            b,
            page,
            "cloud",
            "未登录 B 站账号",
            "登录后可同步浏览 B 站云端收藏夹、一键播放或导入本地",
            "去登录",
            None,
        );
    }
    let folders = list(&page.extra["folders"]);
    let folder_row_by_id: HashMap<u64, Row<'_>> = rows(page)
        .filter_map(|r| {
            let rt = r.route()?;
            (rt.name == "favorites").then_some((n(&rt.params["folderId"]), r))
        })
        .collect();
    let owned_folder_rows: Vec<(&Value, RowData)> = folders
        .iter()
        .map(|f| {
            let id = n(&f["id"]);
            let rd = folder_row_by_id
                .get(&id)
                .map(|&r| RowData::from_row(r))
                .unwrap_or_else(|| synthesize_cloud_folder_row(f));
            (f, rd)
        })
        .collect();
    let folder_rows: Vec<(&Value, Row<'_>)> = owned_folder_rows
        .iter()
        .map(|(f, rd)| (*f, rd.as_row()))
        .collect();
    let param_fid = n(&ui.route.params["folderId"]);
    let selected = if param_fid > 0 {
        param_fid
    } else if !page.extra["folderId"].is_null() {
        n(&page.extra["folderId"])
    } else {
        folders.first().map_or(0, |f| n(&f["id"]))
    };
    let current = folder_rows
        .iter()
        .find(|(f, _)| n(&f["id"]) == selected)
        .copied();
    let mobile = ui.w <= crate::chrome::NARROW;
    if !public && mobile && param_fid == 0 {
        if ui.loading && folder_rows.is_empty() {
            return folder_cards_skeleton(ui, b, "我创建的", 4);
        }
        if !folder_rows.is_empty() {
            let mut height = 0.;
            for subscribed in [false, true] {
                let group: Vec<_> = folder_rows
                    .iter()
                    .filter(|(f, _)| (f["ownership"] == "collected") == subscribed)
                    .map(|(_, r)| *r)
                    .collect();
                if subscribed && group.is_empty() {
                    continue;
                }
                height += folder_cards(
                    ui,
                    b.down(height),
                    if subscribed {
                        "我订阅的"
                    } else {
                        "我创建的"
                    },
                    &group,
                    if subscribed {
                        Action::None
                    } else {
                        create_cloud(page)
                    },
                );
            }
            return height;
        }
    }
    if !public && !ui.loading && folder_rows.is_empty() && selected == 0 {
        return empty(
            ui,
            b,
            "还没有创建 B 站收藏夹",
            "",
            Some(Button::new("新建收藏夹", create_cloud(page)).active(true)),
        );
    }
    let mut rail = 0.;
    let mut main = b;
    if !public && !mobile {
        rail = cloud_rail(ui, b.at(0., 0., 264.), page, &folder_rows, selected);
        main = b.at(288., 0., b.w - 288.);
    }
    let entries: Vec<_> = rows(page)
        .filter(|r| r.route().is_none_or(|t| t.name != "favorites"))
        .zip(list(&page.extra["items"]))
        .map(|(row, item)| Video { row, item })
        .collect();
    rail.max(cloud_detail(ui, main, page, current, &entries))
}

fn history_tools(
    ui: &mut Ui<'_>,
    b: Strip,
    page: &Page,
    cloud: bool,
    total: usize,
    keyword: &str,
) -> (f32, Action) {
    let controls = group(page, "搜索历史");
    let default_search = {
        let mut next = json!({
            "tab": ui.route.params["tab"],
            "business": ui.route.params["business"],
            "keyword": "$input",
        });
        if !cloud {
            next["query"] = Value::Null;
        }
        input(
            "输入标题或 UP 主名称",
            keyword,
            Action::Replace(Route::new("history", next)),
        )
    };
    let search = button(controls, "搜索历史").map_or(default_search, |btn| btn.action.clone());
    let default_clear = Action::Replace(Route::new(
        "history",
        json!({
            "tab": ui.route.params["tab"],
            "business": ui.route.params["business"],
        }),
    ));
    let clear = controls
        .iter()
        .find(|btn| btn.label.starts_with("清除"))
        .map_or(default_clear, |btn| btn.action.clone());
    let mobile = ui.w <= 600.;
    if !cloud {
        let show = total >= 10 || !keyword.is_empty();
        let stacked = ui.w <= 480. && show;
        let count = if total > 0 {
            format!("{total} 条记录")
        } else {
            String::new()
        };
        let ctl = if mobile { dp(42.4) } else { control(ui) };
        let field_h = if mobile { dp(42.4) } else { 38. };
        let h = if show && !stacked {
            ctl.max(field_h)
        } else {
            ctl
        };
        let clear_w = ui.measure("清空历史", 13., false) + dp(14.4) + dp(7.2) + 2. * dp(13.6);
        let title_w = ui.measure(&count, 13., false) + 0.5;
        b.at(0., 0., title_w)
            .line(ui, &count, h, 13., false, ui.p.muted);
        let erase = b.right(clear_w).down((h - ctl) * 0.5);
        icon_label(
            ui,
            erase,
            ctl,
            "trash",
            14.4,
            "清空历史",
            13.,
            7.2,
            if total > 0 {
                ui.p.muted
            } else {
                ui.p.muted.with_a(107)
            },
        );
        if total > 0 {
            let clear_local = button(controls, "清空本地记录").map_or_else(
                || {
                    Action::Confirm(
                        "清空这台设备上的全部观看记录？".into(),
                        Box::new(Action::Run("history.clear", json!({}))),
                    )
                },
                |btn| btn.action.clone(),
            );
            erase.hit(ui, ctl, clear_local);
        }
        if show {
            let gap = if mobile { 8.8 } else { 10.4 };
            let fw = (b.w - title_w - clear_w - 2. * gap).min(if mobile { b.w } else { 288. });
            let field_box = if stacked {
                b.down(h + 9.6)
            } else {
                b.at(b.w - clear_w - gap - fw, (h - field_h) * 0.5, fw)
            };
            field(
                ui,
                field_box,
                field_h,
                keyword,
                "搜索历史记录",
                search,
                clear.clone(),
            );
        }
        return (
            h + if stacked { dp(9.6) + field_h } else { 0. } + dp(21.6),
            clear,
        );
    }
    let gap = if mobile { 16. } else { 20. };
    let stacked = ui.w <= crate::chrome::NARROW;
    let current_biz = ui.route.params["business"].as_str().unwrap_or("all");
    let raw_filters = group(page, "全部");
    let biz_defs = [
        ("all", "全部"),
        ("archive", "视频"),
        ("pgc", "番剧"),
        ("live", "直播"),
    ];
    let biz_entries: Vec<_> = biz_defs
        .iter()
        .enumerate()
        .map(|(idx, &(value, label))| {
            let act = raw_filters.get(idx).map_or_else(
                || {
                    Action::Replace(Route::new(
                        "history",
                        json!({"tab": "cloud", "business": value, "keyword": keyword}),
                    ))
                },
                |btn| btn.action.clone(),
            );
            crate::tabs::Entry::new(label, current_biz == value, act)
        })
        .collect();
    let fw = if stacked { b.w } else { 256. };
    let filter_box = b.at(
        0.,
        2.,
        (b.w - if stacked { 48. } else { 64. + fw }).max(100.),
    );
    crate::tabs::pill_strip(
        ui,
        "history.business",
        "history.filter",
        filter_box.x,
        filter_box.y,
        filter_box.w,
        36.,
        &biz_entries,
        13.,
    );
    let menu = controls
        .iter()
        .filter(|b| b.label != "搜索历史" && !b.label.starts_with("清除"))
        .map(|b| {
            if matches!(b.action, Action::Run("history.cloudShadowSet", _)) {
                Button::new("暂停记录云端历史", b.action.clone()).active(b.active)
            } else {
                b.clone()
            }
        })
        .collect::<Vec<_>>();
    icon_action(
        ui,
        b.right(44.),
        44.,
        "more",
        18.,
        if menu.is_empty() {
            Action::None
        } else {
            Action::Menu(menu)
        },
    );
    let field_box = if stacked {
        b.down(50.)
    } else {
        b.at(b.w - 52. - fw, 2., fw)
    };
    field(
        ui,
        field_box,
        if stacked { 40. } else { 36. },
        keyword,
        "搜索 B 站云端历史…",
        search,
        clear.clone(),
    );
    let mut y = if stacked { 90. } else { 40. };
    let paused = page.extra["paused"] == true;
    crate::components::disclosure(ui, "history.paused", paused, |ui| {
        let at = b.down(y + gap);
        let content = at.inset(16.2, 11.4);
        let label = "已暂停记录 B 站云端观看历史";
        let wrap = ui.measure(label, 13., false) + 24. + 10.4 + 75.6 > content.w;
        let bh = 54.8 + if wrap { 29.9 } else { 0. };
        panel(ui, at, bh, 12.);
        let th = if wrap { 19.5 } else { 32. };
        content
            .at(0., 0., 16.)
            .icon(ui, "pause", th, 16., ui.p.muted);
        content
            .at(24., 0., content.w - 24.)
            .line(ui, label, th, 13., false, ui.p.ink);
        let resume = if wrap {
            content.at(0., 29.9, 75.6)
        } else {
            content.right(75.6)
        };
        let resume_action = button(controls, "恢复云端记录").map_or_else(
            || Action::Run("history.cloudShadowSet", json!({"paused": false})),
            |btn| btn.action.clone(),
        );
        crate::components::pill(
            ui,
            Rect::from_xywh(resume.x, resume.y, resume.w, 32.),
            Color::TRANSPARENT,
            Some(ui.p.strong),
        );
        resume.label(ui, "恢复记录", 32., 12., false, ui.p.ink);
        resume.hit(ui, 32., resume_action);
        y += gap + bh;
    });
    let has_keyword = !keyword.is_empty();
    crate::components::disclosure(ui, "history.searchBanner", has_keyword, |ui| {
        let at = b.down(y + gap);
        at.at(0., 0., at.w - 80.8).line(
            ui,
            &format!("关键词“{keyword}”的云端历史结果"),
            32.,
            13.,
            false,
            ui.p.muted,
        );
        at.right(68.8)
            .label(ui, "清除搜索", 32., 12., false, ui.p.ink);
        at.right(68.8).hit(ui, 32., clear.clone());
        y += gap + 32.;
    });
    (y + gap, clear)
}

fn history_bucket(stamp: &Value, today: chrono::NaiveDate) -> usize {
    match date(stamp).map(|d| (today - d.date_naive()).num_days()) {
        Some(..=0) => 0,
        Some(1) => 1,
        Some(2..=6) => 2,
        _ => 3,
    }
}

fn history_row(item: &Value, cloud: bool) -> RowData {
    let remove = if cloud {
        Action::Confirm(
            "从 B 站云端历史中移除这条记录？".into(),
            Box::new(Action::Run(
                "history.cloudRemove",
                json!({"kid": item["kid"], "videoId": item["videoId"], "aid": item["aid"]}),
            )),
        )
    } else {
        Action::Run("history.remove", json!({"videoId": item["videoId"]}))
    };
    RowData {
        title: s(&item["title"]).to_owned(),
        meta: String::new(),
        image: cover(item).to_owned(),
        open: item_open_action(item),
        buttons: vec![Button::new("移除", remove)],
    }
}

fn history(ui: &mut Ui<'_>, b: Strip, page: &Page) -> f32 {
    let cloud = ui.route.params["tab"] == "cloud";
    if is_gate(ui, page, cloud) {
        return gate(
            ui,
            b,
            page,
            "",
            "",
            "登录后同步查看 B 站云端观看历史，支持跨设备断点续播。",
            "去登录",
            None,
        );
    }
    let all = list(&page.extra["items"]);
    let keyword = first(&ui.route.params, &["keyword", "query"]).to_owned();
    let query = keyword.to_lowercase();
    let (mut y, reset) = history_tools(ui, b, page, cloud, all.len(), &keyword);
    let searching = cloud && !query.is_empty();
    let row_list: Vec<Row<'_>> = rows(page).collect();
    let filtered_items: Vec<&Value> = all
        .iter()
        .filter(|i| {
            cloud
                || query.is_empty()
                || ["title", "authorName", "videoId"]
                    .iter()
                    .any(|key| s(&i[*key]).to_lowercase().contains(&query))
        })
        .collect();
    let row_by_id: HashMap<&str, Row<'_>> = row_list
        .iter()
        .filter_map(|&r| {
            let vid = r.route().map(|rt| s(&rt.params["videoId"])).unwrap_or("");
            (!vid.is_empty()).then_some((vid, r))
        })
        .collect();
    let exact_zip = row_list.len() == filtered_items.len();
    let owned_rows: Vec<RowData> = filtered_items
        .iter()
        .enumerate()
        .map(|(i, item)| {
            let vid = video_id(item);
            if let Some(&r) = row_by_id.get(vid) {
                RowData::from_row(r)
            } else if exact_zip {
                RowData::from_row(row_list[i])
            } else {
                history_row(item, cloud)
            }
        })
        .collect();
    let mut entries: Vec<_> = owned_rows
        .iter()
        .zip(filtered_items.iter().copied())
        .map(|(row, item)| Video {
            row: row.as_row(),
            item,
        })
        .collect();
    if !searching {
        if !query.is_empty() {
            entries.retain(|v| {
                v.row.title.to_lowercase().contains(&query)
                    || v.author().to_lowercase().contains(&query)
            });
        }
        entries.sort_by_key(|v| {
            std::cmp::Reverse(date(&v.item["watchedAt"]).map(|t| t.timestamp_millis()))
        });
    }
    let mut body_h = 0.;
    let draw_body = |ui: &mut Ui<'_>| {
        if entries.is_empty() {
            if ui.loading {
                let mut sy = 0.;
                if !searching {
                    // Reserve the exact "今天" section header (33.9 dp) so the grid never jumps.
                    b.at(0., y + 2., 48.).fill(ui, 15., 6., ui.p.soft);
                    sy += dp(33.9);
                }
                body_h = sy
                    + videos(
                        ui,
                        b.down(y + sy),
                        &[],
                        Source::History,
                        if cloud && !searching { 8 } else { 6 },
                    );
                return;
            }
            let (text, cta) = if searching {
                (
                    format!("未找到与“{keyword}”匹配的云端历史记录。"),
                    Some(Button::new("清除搜索", reset)),
                )
            } else if cloud {
                let kind = match s(&ui.route.params["business"]) {
                    "archive" => "视频",
                    "live" => "直播",
                    "pgc" => "番剧与影视",
                    _ => "云端",
                };
                (format!("暂无{kind}观看历史"), None)
            } else if !query.is_empty() {
                (
                    "没有找到匹配的观看记录".to_string(),
                    Some(Button::new("清除筛选", reset)),
                )
            } else {
                ("还没有观看历史".to_string(), None)
            };
            body_h = empty(ui, b.down(y), &text, "", cta);
            return;
        }
        let mut cy = y;
        if searching {
            cy += videos(ui, b.down(cy), &entries, Source::History, 6);
        } else {
            let today = Local::now().date_naive();
            let mut buckets = [vec![], vec![], vec![], vec![]];
            for v in entries {
                buckets[history_bucket(&v.item["watchedAt"], today)].push(v);
            }
            let mut first = true;
            for (label, bucket) in ["今天", "昨天", "本周", "更早"].into_iter().zip(buckets)
            {
                if bucket.is_empty() {
                    continue;
                }
                if !first {
                    cy += dp(29.6);
                }
                first = false;
                let width = ui.measure(label, 13., true) + 0.26;
                b.down(cy).line(ui, label, 19.5, 13., true, ui.p.muted);
                b.at(width + dp(7.2), cy + 1., 72.).line(
                    ui,
                    &bucket.len().to_string(),
                    18.,
                    12.,
                    false,
                    ui.p.tertiary,
                );
                cy += dp(33.9);
                cy += videos(ui, b.down(cy), &bucket, Source::History, 6);
            }
        }
        if cloud {
            let gap = if ui.w <= 600. { 16. } else { 20. };
            cy += gap;
            if page.next.is_none() {
                cy += 1. + gap;
            }
            cy += footer(
                ui,
                b.down(cy),
                page,
                if searching {
                    "已显示全部搜索结果"
                } else {
                    "已显示全部云端历史"
                },
                20.,
                8.,
            );
        }
        body_h = cy - y;
    };
    if cloud {
        crate::tabs::route_body(ui, "history.business", draw_body);
    } else {
        draw_body(ui);
    }
    y += body_h;
    y
}

fn follows(ui: &mut Ui<'_>, b: Strip, page: &Page, timeline: bool) -> f32 {
    let kind = n(&ui.route.params["followType"]).max(1);
    let status = n(&ui.route.params["followStatus"]).min(3) as usize;
    let options = group(page, "追番");
    let font = if ui.w <= 360. { 12.5 } else { 13. };
    let compact = ui.w <= 680.;
    let seg_h = if compact { 40. } else { 36. };
    let seg_w = (if compact { 216f32 } else { 228f32 }).min(b.w);
    let kind_entries = [
        crate::tabs::Entry::new(
            "追番",
            !timeline && kind == 1,
            button(options, "追番").map_or_else(
                || {
                    Action::Replace(Route::new(
                        "favorites",
                        json!({"tab": "pgc", "followType": 1}),
                    ))
                },
                |b| b.action.clone(),
            ),
        ),
        crate::tabs::Entry::new(
            "追剧",
            !timeline && kind == 2,
            button(options, "追剧").map_or_else(
                || {
                    Action::Replace(Route::new(
                        "favorites",
                        json!({"tab": "pgc", "followType": 2}),
                    ))
                },
                |b| b.action.clone(),
            ),
        ),
        crate::tabs::Entry::new(
            "时间表",
            timeline,
            button(group(page, "追番日历"), "追番日历").map_or_else(
                || Action::Replace(Route::new("favorites", json!({"tab": "timeline"}))),
                |b| b.action.clone(),
            ),
        ),
    ];
    let th = crate::tabs::segmented(ui, "pgc.kind", b.x, b.y, seg_w, seg_h, &kind_entries, font);
    let tw = seg_w;
    if timeline {
        let mut sched_h = 0.;
        crate::tabs::route_body(ui, "pgc.kind", |ui| {
            sched_h = schedule(ui, b.down(th + 16.), page);
        });
        return th + 16. + sched_h;
    }
    if is_gate(ui, page, true) {
        return th
            + 16.
            + gate(
                ui,
                b.down(th + 16.),
                page,
                "film",
                "未登录 B 站账号",
                "登录后同步查看你的追番与追剧清单及续看进度，也可切至上方「时间表」免登录浏览本周新番排期",
                "去登录",
                None,
            );
    }
    let raw_statuses = group(page, "全部");
    let status_labels = ["全部", "想看", "在看", "看过"];
    let status_entries: Vec<_> = status_labels
        .iter()
        .enumerate()
        .map(|(i, &label)| {
            let act = raw_statuses.get(i).map_or_else(
                || {
                    Action::Replace(Route::new(
                        "favorites",
                        json!({"tab": "pgc", "followType": kind, "followStatus": i}),
                    ))
                },
                |btn| btn.action.clone(),
            );
            crate::tabs::Entry::new(label, status == i, act)
        })
        .collect();
    let status_box = if compact {
        b.down(th + dp(7.2))
    } else {
        b.at(tw + 16., (th - 44.) * 0.5, (b.w - tw - 16. - 76.).max(160.))
    };
    let sh = crate::tabs::text_tabs(
        ui,
        "pgc.status",
        status_box.x,
        status_box.y,
        status_box.w,
        &status_entries,
        13.,
    );
    if compact {
        status_box.down(sh).fill(ui, 1., 0., ui.p.line);
    }
    let y = th + 16. + if compact { dp(7.2) + sh + 1. } else { 0. };
    let items = list(&page.extra["items"]);
    let entries: Vec<_> = rows(page).zip(items).collect();
    let total = page.extra["total"].as_u64().unwrap_or(items.len() as u64);
    let loading = ui.loading && entries.is_empty();
    if !loading {
        let text = format!("共 {total} 部");
        let width = ui.measure(&text, 12., false) + 1.;
        b.right(width).label(ui, &text, th, 12., false, ui.p.muted);
    }
    let mut body_h = 0.;
    crate::tabs::route_body(ui, "pgc.kind", |ui| {
        crate::tabs::route_body(ui, "pgc.status", |ui| {
            if !loading && entries.is_empty() {
                let noun = if kind == 2 { "影视" } else { "番剧" };
                let (heading, hint, cta, target) = if status == 0 {
                    (
                        if kind == 2 {
                            "还没有追剧记录"
                        } else {
                            "还没有追番记录"
                        }
                        .to_string(),
                        "可在搜索页「番剧 / 影视」或播放页一键加入",
                        "去搜索发现",
                        Action::Go(Route::root("search")),
                    )
                } else {
                    (
                        format!("暂无「{}」的{noun}", status_labels[status]),
                        "可在卡片更多菜单或播放页调整观影状态",
                        "查看全部",
                        status_entries[0].action.clone(),
                    )
                };
                body_h = gate(
                    ui,
                    b.down(y),
                    page,
                    "film",
                    &heading,
                    hint,
                    cta,
                    Some(target),
                );
                return;
            }
            let small = ui.w <= 420.;
            let pad = if small { 13. } else { dp(14.6) };
            let gap = if small { 12. } else { dp(14.4) };
            let pw = if small { 72. } else { 88. };
            let ph = dp(pw * POSTER_RATIO);
            let cols = if compact {
                1
            } else {
                ((b.w + 16.) / 320.).floor().max(1.) as usize
            };
            let mut h = grid(
                ui,
                b.down(y),
                if loading { 6 } else { entries.len() },
                cols,
                16.,
                if compact { 12. } else { 16. },
                |ui, b, i| {
                    let h = ph + 2. * pad;
                    panel(ui, b, h, 12.);
                    let inner = b.inset(pad, pad);
                    let poster = inner.at(0., 0., pw);
                    let text = inner.at(pw + gap, 0., inner.w - pw - gap);
                    poster.fill(ui, ph, 10., ui.p.soft);
                    if loading {
                        text.at(0., 0., text.w * 0.78).fill(ui, 16., 6., ui.p.soft);
                        text.at(0., 24., text.w * 0.52)
                            .fill(ui, 13.12, 6., ui.p.soft);
                        text.at(0., ph - 13.12, text.w * 0.62)
                            .fill(ui, 13.12, 6., ui.p.soft);
                        return h;
                    }
                    let (row, item) = entries[i];
                    ui.cover(&row.card(), poster.x, poster.y, pw, ph, 10.);
                    poster.edge(ui, ph, 10., inner_color(ui));
                    b.hit(ui, h, row.open.clone());
                    let menu_size = if touch_controls(ui) { 40. } else { 32. };
                    let title = paragraph(
                        ui,
                        row.title,
                        text.w - menu_size - 2.4,
                        if small { 14. } else { 14.72 },
                        1.4,
                        Weight::SEMI_BOLD,
                        ui.p.ink,
                        Some(2),
                        false,
                    );
                    text.draw(ui, &title);
                    let selected = row
                        .buttons
                        .iter()
                        .find(|b| b.active)
                        .map_or("", |b| b.label.as_str());
                    let meta = join(&[
                        s(&item["seasonTypeName"]),
                        s(&item["indexShow"]),
                        if status == 0 { selected } else { "" },
                    ]);
                    text.down(title.height().max(40.) + dp(5.6))
                        .line(ui, &meta, 17.5, 12.5, false, ui.p.muted);
                    let progress = s(&item["progress"]);
                    let line = text.down(ph - dp(16.848));
                    if progress.is_empty() || progress == "尚未观看" {
                        line.line(ui, "尚未观看", 16.848, 12.48, false, ui.p.muted);
                    } else {
                        line.at(0., 0., 13.)
                            .icon(ui, "history", 16.848, 13., ui.p.muted);
                        line.at(18.6, 0., line.w - 18.6).line(
                            ui,
                            progress,
                            16.848,
                            12.48,
                            false,
                            ui.p.secondary,
                        );
                    }
                    let menu = row
                        .buttons
                        .iter()
                        .map(|btn| {
                            let label = match btn.label.as_str() {
                                "想看" | "在看" | "看过" => format!("标记为{}", btn.label),
                                "取消追看" => if kind == 2 {
                                    "取消追剧"
                                } else {
                                    "取消追番"
                                }
                                .into(),
                                other => other.into(),
                            };
                            Button::new(label, btn.action.clone()).active(btn.active)
                        })
                        .collect();
                    icon_action(
                        ui,
                        text.at(text.w - menu_size + 4., -4., menu_size),
                        menu_size,
                        "more",
                        16.,
                        Action::Menu(menu),
                    );
                    h
                },
            );
            if !loading {
                h += 16.
                    + footer(
                        ui,
                        b.down(y + h + 16.),
                        page,
                        &format!("已显示全部 {total} 部"),
                        dp(5.6),
                        12.,
                    );
            }
            body_h = h;
        });
    });
    y + body_h
}

// usePgcTimeline exposes a seven-day window even when the host supplies
// more days. Keep each episode and its host action together while sorting.
fn week_window(days: &[Value]) -> std::ops::Range<usize> {
    let today = days.iter().position(|d| d["isToday"] == true).unwrap_or(0);
    let start = today.saturating_sub(3).min(days.len().saturating_sub(7));
    start..(start + 7).min(days.len())
}

fn schedule_episode_row(item: &Value) -> RowData {
    let published = item["published"] == true;
    let id = if published && item["delayed"] != true && n(&item["epId"]) > 0 {
        format!("ep{}", n(&item["epId"]))
    } else {
        format!("ss{}", n(&item["seasonId"]))
    };
    RowData {
        title: s(&item["title"]).to_owned(),
        meta: String::new(),
        image: cover(item).to_owned(),
        open: if id == "ss0" {
            Action::None
        } else {
            Action::Go(Route::new("detail", json!({"videoId": id})))
        },
        buttons: vec![],
    }
}

fn schedule(ui: &mut Ui<'_>, b: Strip, page: &Page) -> f32 {
    let kind = n(&ui.route.params["timelineType"]).max(1);
    let days = list(&page.extra["days"]);
    let selected = days
        .iter()
        .find(|d| !ui.route.params["date"].is_null() && d["date"] == ui.route.params["date"])
        .or_else(|| days.iter().find(|d| d["isToday"] == true))
        .or_else(|| days.first());
    let episodes = selected.map_or(&[][..], |d| list(&d["episodes"]));
    let mut owned_entries: Vec<(RowData, &Value)> = episodes
        .iter()
        .map(|item| (schedule_episode_row(item), item))
        .collect();
    owned_entries.sort_by_key(|(_, item)| n(&item["pubTs"]));
    let raw_types = group(page, "国创");
    let type_entries = [
        crate::tabs::Entry::new(
            "番剧",
            kind == 1,
            button(raw_types, "番剧").map_or_else(
                || {
                    Action::Replace(Route::new(
                        "favorites",
                        json!({"tab": "timeline", "timelineType": 1}),
                    ))
                },
                |btn| btn.action.clone(),
            ),
        ),
        crate::tabs::Entry::new(
            "国创",
            kind == 4,
            button(raw_types, "国创").map_or_else(
                || {
                    Action::Replace(Route::new(
                        "favorites",
                        json!({"tab": "timeline", "timelineType": 4}),
                    ))
                },
                |btn| btn.action.clone(),
            ),
        ),
    ];
    let th = crate::tabs::text_tabs(
        ui,
        "timeline.kind",
        b.x,
        b.y,
        (b.w - 92.).max(120.),
        &type_entries,
        14.,
    );
    b.down(th).fill(ui, 1., 0., ui.p.line);
    let th = th + 1.;
    let mut y = th + dp(14.4);
    let loading = ui.loading && days.is_empty();
    let strip_h = 50.;
    let strip_total = strip_h + dp(17.6); // exact 67.6 dp matching loaded/skeleton
    if !days.is_empty() {
        let count = format!("当日 {} 部", owned_entries.len());
        let width = ui.measure(&count, 12.48, false) + 1.;
        b.right(width)
            .label(ui, &count, th, 12.48, false, ui.p.muted);
        let window = week_window(days);
        let selected_date = selected.map(|d| s(&d["date"])).unwrap_or("");
        let day_labels: Vec<(String, bool, Action)> = days[window]
            .iter()
            .map(|day| {
                let today = day["isToday"] == true;
                let week = if today {
                    "今天"
                } else {
                    ["", "周一", "周二", "周三", "周四", "周五", "周六", "周日"]
                        [n(&day["dayOfWeek"]).min(7) as usize]
                };
                let date_str = s(&day["date"]);
                let label = if date_str.is_empty() {
                    week.to_owned()
                } else {
                    format!("{week} {date_str}")
                };
                let active = date_str == selected_date;
                let act = Action::Replace(Route::new(
                    "favorites",
                    json!({"tab": "timeline", "timelineType": kind, "date": day["date"]}),
                ));
                (label, active, act)
            })
            .collect();
        let day_entries: Vec<_> = day_labels
            .iter()
            .map(|(label, active, act)| crate::tabs::Entry::new(label, *active, act.clone()))
            .collect();
        crate::tabs::pill_strip(
            ui,
            "timeline.day",
            "favorites.timeline",
            b.x,
            b.y + y,
            b.w,
            strip_h,
            &day_entries,
            13.,
        );
        y += strip_total;
    } else if loading {
        ui.hscroll("favorites.timeline", b.x, b.y + y, b.w, strip_h, |ui| {
            let mut x = 0.;
            for _ in 0..7 {
                ui.rect(x, 0., 84., strip_h, strip_h * 0.5, ui.p.soft);
                x += 90.;
            }
            x
        });
        y += strip_total;
    }
    let mut body_h = 0.;
    crate::tabs::route_body(ui, "timeline.kind", |ui| {
        crate::tabs::route_body(ui, "timeline.day", |ui| {
            if !loading && owned_entries.is_empty() {
                let at = b.limit(448.).down(y + 24.);
                panel(ui, at, 135.75, 16.);
                at.down(37.).icon(ui, "calendar", 29.6, 29.6, ui.p.muted);
                at.down(78.6)
                    .label(ui, "当天暂无排期更新", 20.15, 13., false, ui.p.muted);
                body_h = 183.75;
                return;
            }
            let single = ui.w <= 680.;
            let small = ui.w <= 420.;
            let pad = dp(if small { 12.2 } else { 13.8 });
            let gap = dp(if small { 10.4 } else { 13.6 });
            let pw = if small { 64. } else { 72. };
            let ph = dp(pw * POSTER_RATIO);
            body_h = grid(
                ui,
                b.down(y),
                if loading { 4 } else { owned_entries.len() },
                if single { 1 } else { 2 },
                13.6,
                if single { 11.2 } else { 13.6 },
                |ui, b, i| {
                    let area = b.inset(pad, pad);
                    let poster = area.at(0., 0., pw);
                    let body = area.at(pw + gap, 0., area.w - pw - gap);
                    if loading {
                        let h = 2. * pad + ph;
                        panel(ui, b, h, 12.);
                        poster.fill(ui, ph, 8., ui.p.soft);
                        body.at(0., 0., body.w * 0.55).fill(ui, 12.8, 6., ui.p.soft);
                        skeleton_lines(ui, body.down(20.));
                        body.at(0., ph - 12., body.w * 0.4)
                            .fill(ui, 12., 6., ui.p.soft);
                        return h;
                    }
                    let (row_data, item) = &owned_entries[i];
                    let row = row_data.as_row();
                    let title = paragraph(
                        ui,
                        if row.title.is_empty() {
                            "未命名番剧"
                        } else {
                            row.title
                        },
                        body.w,
                        if small { 14. } else { 14.72 },
                        1.4,
                        Weight::SEMI_BOLD,
                        ui.p.ink,
                        Some(2),
                        false,
                    );
                    let follows = s(&item["follows"]);
                    let line_gap = dp(4.8);
                    let body_h = 16.875
                        + line_gap
                        + title.height()
                        + if follows.is_empty() {
                            0.
                        } else {
                            line_gap + dp(3.2) + 18.
                        };
                    let h = ph.max(body_h) + 2. * pad;
                    let body = body.down(dp((ph - body_h).max(0.) * 0.5));
                    panel(ui, b, h, 12.);
                    poster.fill(ui, ph, 8., ui.p.soft);
                    ui.cover(&row.card(), poster.x, poster.y, pw, ph, 8.);
                    poster.edge(ui, ph, 8., inner_color(ui));
                    let published = item["published"] == true && item["delayed"] != true;
                    let idx = s(&item["pubIndex"]);
                    let reason = s(&item["delayReason"]);
                    let state = if item["delayed"] == true {
                        if reason.is_empty() {
                            "本周停更"
                        } else {
                            reason
                        }
                        .to_string()
                    } else if published {
                        if idx.is_empty() {
                            "已更新".to_owned()
                        } else {
                            format!("更新至 {idx}")
                        }
                    } else {
                        join(&[idx, "待开播"])
                    };
                    let time = if s(&item["pubTime"]).is_empty() {
                        "--:--"
                    } else {
                        s(&item["pubTime"])
                    };
                    let tw = ui.measure(time, 12.5, true);
                    let dot = ui.measure("·", 12.5, false) + line_gap * 2.;
                    body.at(0., 0., tw + 0.5).line(
                        ui,
                        time,
                        16.875,
                        12.5,
                        true,
                        if published { ui.p.ink } else { ui.p.muted },
                    );
                    body.at(tw, 0., dot)
                        .label(ui, "·", 16.875, 12.5, false, ui.p.muted);
                    body.at(tw + dot, 0., body.w - tw - dot).line(
                        ui,
                        &state,
                        16.875,
                        12.5,
                        false,
                        if published {
                            ui.p.secondary
                        } else {
                            ui.p.muted
                        },
                    );
                    body.down(16.875 + line_gap).draw(ui, &title);
                    if !follows.is_empty() {
                        body.down(body_h - 18.)
                            .line(ui, follows, 18., 12., false, ui.p.muted);
                    }
                    b.hit(ui, h, row.open.clone());
                    h
                },
            );
        });
    });
    y + body_h
}

const MESSAGE_TABS: [(&str, &str, &str); 4] = [
    ("reply", "回复我的", "暂无回复消息"),
    ("at", "@我的", "暂无 @ 我的消息"),
    ("like", "收到的赞", "暂无收到的赞"),
    ("system", "系统通知", "暂无系统通知"),
];

fn message_tabs(ui: &mut Ui<'_>, b: Strip, page: &Page, active: usize) -> f32 {
    let controls = groups(page).next().unwrap_or_default();
    let font = if b.w < 325. { 13. } else { 15. };
    let entries: Vec<_> = MESSAGE_TABS
        .iter()
        .enumerate()
        .map(|(i, &(key, label, _))| {
            let selected = i == active;
            let action = controls.get(i).map_or_else(
                || Action::Replace(Route::new("messages", json!({"tab": key}))),
                |btn| btn.action.clone(),
            );
            crate::tabs::Entry::new(label, selected, action)
                .with_dot(!selected && n(&page.extra["unread"][key]) > 0)
        })
        .collect();
    crate::tabs::text_tabs(ui, "messages", b.x, b.y, b.w, &entries, font)
}

fn relative_time(stamp: &Value, now: &DateTime<Local>) -> String {
    let Some(time) = date(stamp) else {
        return String::new();
    };
    match now.signed_duration_since(time).num_seconds() {
        ..=59 => "刚刚".into(),
        secs @ 60..=3599 => format!("{}分钟前", secs / 60),
        secs @ 3600..=86399 => format!("{}小时前", secs / 3600),
        secs @ 86400..=604799 => format!("{}天前", secs / 86400),
        _ => time.format("%Y-%m-%d").to_string(),
    }
}

const MESSAGE_NOTICE: &str = "暂不支持站内查看该类型内容的原评论，可点击头像查看对方空间";

fn dynamic_message_id(target: &Value) -> &str {
    let explicit = s(&target["dynamicId"]);
    if !explicit.is_empty() {
        return explicit;
    }
    if n(&target["replyType"]) == 17 || s(&target["oidStr"]).len() >= 17 {
        return s(&target["oidStr"]);
    }
    ""
}

fn message_target(item: &Value, row: Row<'_>) -> Action {
    let target = &item["target"];
    if target.is_null() {
        return action(row.buttons, "个人空间");
    }
    if !s(&target["bvid"]).is_empty() && target["kind"] != "other" {
        let mut route = row
            .route()
            .filter(|r| r.name == "detail")
            .cloned()
            .unwrap_or_else(|| Route::new("detail", json!({"videoId":target["bvid"]})));
        route.params["tab"] = json!("comments");
        route.params["watchSide"] = json!("comments");
        route.params["watchMobile"] = json!("comments");
        if n(&target["rpid"]) > 0 {
            route.params["focusRpid"] = target["rpid"].clone();
        }
        if n(&target["rootRpid"]) > 0 {
            route.params["focusRootRpid"] = target["rootRpid"].clone();
        }
        return Action::Go(route);
    }
    if target["kind"] == "dynamic" {
        let dyn_id = dynamic_message_id(target);
        if !dyn_id.is_empty() {
            let mut params = json!({"dynamicId": dyn_id});
            if !s(&target["oidStr"]).is_empty() {
                params["oidStr"] = target["oidStr"].clone();
            }
            if n(&target["replyType"]) > 0 {
                params["replyType"] = target["replyType"].clone();
            }
            if n(&target["rpid"]) > 0 {
                params["focusRpid"] = target["rpid"].clone();
            }
            if n(&target["rootRpid"]) > 0 {
                params["focusRootRpid"] = target["rootRpid"].clone();
            }
            return Action::Go(Route::new("dynamic", params));
        }
        if n(&target["oidStr"]) > 0 && matches!(n(&target["replyType"]), 11 | 17) {
            let mut params = json!({
                "replyType": target["replyType"],
                "oidStr": target["oidStr"],
            });
            if n(&target["rpid"]) > 0 {
                params["focusRpid"] = target["rpid"].clone();
            }
            if n(&target["rootRpid"]) > 0 {
                params["focusRootRpid"] = target["rootRpid"].clone();
            }
            return Action::Go(Route::new("comments", params));
        }
    }
    param("messageNotice", "unsupported")
}

struct Message<'a> {
    row: Row<'a>,
    item: &'a Value,
    body: Strip,
    h: f32,
    avatar: f32,
    pad: f32,
    thumb: bool,
    touch: bool,
    system: bool,
    time: String,
    time_w: f32,
    name: Paragraph,
    summary: Option<Paragraph>,
    wrap: bool,
    content: Option<Paragraph>,
    quote: Option<Paragraph>,
    like: Option<&'a Button>,
}

impl<'a> Message<'a> {
    fn layout(
        ui: &mut Ui<'_>,
        b: Strip,
        item: &'a Value,
        row: Row<'a>,
        now: &DateTime<Local>,
    ) -> Self {
        let mobile = ui.w <= 600.;
        let touch = touch_controls(ui);
        let px = 0.;
        let pad = dp(if ui.w <= 400. {
            13.6
        } else if mobile {
            14.4
        } else {
            16.
        });
        let avatar = if mobile { 40. } else { 44. };
        let gap = dp(if mobile { 11.2 } else { 12.8 });
        let system = item["kind"] == "system";
        let thumb = !system && ui.w >= 360. && !cover(&item["target"]).is_empty();
        let left = px + if system { 0. } else { avatar + gap };
        // The empty auto thumbnail track still contributes a grid gap.
        let right = px + if thumb { 72. + gap } else { 0. };
        let body = b.at(left, pad, b.w - left - right);
        let time = relative_time(&item["time"], now);
        let time_w = if time.is_empty() {
            0.
        } else {
            ui.measure(&time, 11.84, false)
        };
        let head_w = (body.w - time_w - if time_w > 0. { 8. } else { 0. }).max(1.);
        let title = if system {
            if s(&item["title"]).is_empty() {
                "系统通知"
            } else {
                s(&item["title"])
            }
        } else {
            s(&item["actorName"])
        };
        let name = paragraph(
            ui,
            title,
            head_w,
            if system { 14.08 } else { 13.125 },
            1.45,
            Weight::SEMI_BOLD,
            ui.p.ink,
            None,
            false,
        );
        let summary = if system {
            None
        } else {
            let label = match s(&item["kind"]) {
                "reply" => "回复了你的评论",
                "at" => "@了你",
                "like" => "赞了你的内容",
                _ => "",
            };
            let extra = n(&item["extraActorsCount"]);
            let text = if extra > 0 {
                format!("等 {} 人{label}", extra + 1)
            } else {
                label.into()
            };
            Some(paragraph(
                ui,
                &text,
                head_w,
                13.125,
                1.45,
                Weight::NORMAL,
                ui.p.muted,
                None,
                false,
            ))
        };
        let wrap = summary
            .as_ref()
            .is_some_and(|p| name.longest_line() + dp(5.6) + p.max_intrinsic_width() > head_w);
        let mut height = name.height()
            + if wrap {
                dp(2.4) + summary.as_ref().map_or(0., |p| p.height())
            } else {
                0.
            };
        let content = s(&item["content"]);
        let content = (!content.is_empty()).then(|| {
            paragraph(
                ui,
                content,
                body.w,
                14.08,
                1.55,
                Weight::NORMAL,
                ui.p.ink,
                None,
                false,
            )
        });
        if let Some(p) = &content {
            height += dp(6.4) + p.height();
        }
        let text = s(&item["sourceExcerpt"]);
        let quote = (!system && !text.is_empty()).then(|| {
            paragraph(
                ui,
                text,
                body.w - 2. * dp(11.2) - 2.,
                12.48,
                1.45,
                Weight::NORMAL,
                ui.p.muted,
                Some(2),
                false,
            )
        });
        if let Some(p) = &quote {
            height += dp(6.4) + 2. * dp(7.2) + p.height();
        }
        let like = row.buttons.iter().find(|b| {
            item["target"]["kind"] != "other"
                && matches!(&b.action, Action::Run("comments.like", _))
        });
        if like.is_some() {
            height += dp(6.4) + if touch { 36. } else { dp(2.4) + 28. };
        }
        if !system {
            height = height.max(if thumb { 42. } else { avatar });
        }
        Self {
            row,
            item,
            body,
            h: height + pad * 2.,
            avatar,
            pad,
            thumb,
            touch,
            system,
            time,
            time_w,
            name,
            summary,
            wrap,
            content,
            quote,
            like,
        }
    }

    fn draw(&self, ui: &mut Ui<'_>, b: Strip) {
        let row = self.row;
        let actor = action(row.buttons, "个人空间");
        let target = message_target(self.item, row);
        b.hit(ui, self.h, target.clone());
        let body = Strip {
            y: b.y + self.pad,
            ..self.body
        };
        if !self.system {
            let px = 0.;
            let avatar = b.at(px, self.pad, self.avatar);
            let side = self.avatar;
            let name = s(&self.item["actorName"]);
            crate::components::avatar(
                ui,
                avatar.x,
                avatar.y,
                side,
                row.image,
                crate::components::Avatar::Creator(if name.is_empty() { "B" } else { name }, 13.12),
            );
            avatar.hit(ui, side, actor);
            if self.thumb {
                let t = b.at(b.w - px - 72., self.pad + 24., 72.);
                ui.image_view(
                    ImageSpec::new(
                        cover(&self.item["target"]),
                        ImageRole::Thumbnail,
                        t.x,
                        t.y,
                        72.,
                        42.,
                        10.,
                    )
                    .with_backdrop(ui.p.soft),
                );
                t.edge(ui, 42., 10., inner_color(ui));
                t.hit(ui, 42., row.open.clone());
            }
        }
        body.draw(ui, &self.name);
        let mut y = self.name.height();
        if let Some(p) = &self.summary {
            if self.wrap {
                body.down(y + dp(2.4)).draw(ui, p);
                y += dp(2.4) + p.height();
            } else {
                let x = self.name.longest_line() + dp(5.6);
                body.at(x, 0., body.w - x).draw(ui, p);
            }
        }
        body.right(self.time_w + 0.5)
            .line(ui, &self.time, dp(19.04), 11.84, false, ui.p.muted);
        if let Some(p) = &self.content {
            body.down(y + dp(6.4)).draw(ui, p);
            y += dp(6.4) + p.height();
        }
        if let Some(p) = &self.quote {
            let at = body.down(y + dp(6.4));
            let h = p.height() + 2. * dp(7.2);
            at.fill(ui, h, 10., ui.p.soft);
            at.at(0., 5., 2.).fill(ui, h - 10., 1., ui.p.strong);
            at.at(dp(13.2), dp(7.2), at.w - 2. * dp(11.2) - 2.)
                .draw(ui, p);
            at.hit(ui, h, target);
            y += dp(6.4) + h;
        }
        if let Some(btn) = self.like {
            let pad = dp(if self.touch { 8.8 } else { 5.6 });
            let gap = if self.touch { 8. } else { 12. };
            let h = if self.touch { 36. } else { 28. };
            let at = body.down(y + dp(6.4) + dp(2.4));
            let mut x = -pad;
            for (label, icon, active, a) in [
                (
                    if btn.active { "已赞" } else { "赞" },
                    if btn.active { "liked" } else { "like" },
                    btn.active,
                    btn.action.clone(),
                ),
                ("回复", "reply", false, action(row.buttons, "回复")),
            ] {
                let w = ui.measure(label, 12., false) + 2. * pad + dp(4.8) + dp(13.6);
                let target = at.at(x, 0., w);
                let color = if active {
                    if ui.p.dark {
                        ui.p.accent
                    } else {
                        Color::from_rgb(189, 51, 93)
                    }
                } else {
                    ui.p.muted
                };
                icon_label(ui, target, h, icon, 13.6, label, 12., 4.8, color);
                if !ui.pending {
                    if self.touch {
                        target.down(-4.).hit(ui, h + 8., a);
                    } else {
                        target.hit(ui, h, a);
                    }
                }
                x += w + gap;
            }
        }
    }
}

pub fn messages_header_height(ui: &Ui<'_>, page: &Page) -> f32 {
    if is_gate(ui, page, true)
        || (!ui.loading && page.extra.is_null() && !is_gate(ui, page, false))
        || page.blocks.iter().any(|b| matches!(b, Block::Grid(_)))
    {
        return 0.;
    }
    44.
}

pub fn messages_header(ui: &mut Ui<'_>, page: &Page, x: f32, y: f32, w: f32) -> f32 {
    let b = Strip { x, y, w }.limit(976.);
    let active = MESSAGE_TABS
        .iter()
        .position(|(key, _, _)| ui.route.params["tab"] == *key)
        .unwrap_or(0);
    message_tabs(ui, b, page, active)
}

pub fn messages_content(ui: &mut Ui<'_>, page: &Page, x: f32, y: f32, w: f32) -> f32 {
    let b = Strip { x, y, w }.limit(976.);
    let active = MESSAGE_TABS
        .iter()
        .position(|(key, _, _)| ui.route.params["tab"] == *key)
        .unwrap_or(0);
    messages_body(ui, b, page, active) + 16.
}

fn messages(ui: &mut Ui<'_>, b: Strip, page: &Page) -> f32 {
    if is_gate(ui, page, true) {
        let ctl = control(ui);
        let desktop = ui.w > crate::chrome::NARROW;
        let body = 32. + 13.6 + if desktop { 31.2 + 13.6 } else { 0. } + 20.64 + 13.6 + ctl;
        let h = (ui.h * 0.5).max(body + 64.);
        let mut at = b.down((h - body) * 0.5);
        at.icon(ui, "messages", 32., 32., ui.p.muted);
        at.y += 45.6;
        if desktop {
            at.label(ui, "消息中心", 31.2, 20.8, true, ui.p.ink);
            at.y += 44.8;
        }
        at.label(
            ui,
            "登录后查看 B 站回复、@ 与点赞通知",
            20.64,
            13.76,
            false,
            ui.p.muted,
        );
        let login = groups(page)
            .flatten()
            .find(|b| matches!(&b.action, Action::Go(r) if r.name == "login"));
        pill(
            ui,
            at.down(34.24).limit(76.),
            ctl,
            "去登录",
            true,
            login.map_or_else(|| Action::Go(Route::root("login")), |b| b.action.clone()),
        );
        return h;
    }
    let active = MESSAGE_TABS
        .iter()
        .position(|(key, _, _)| ui.route.params["tab"] == *key)
        .unwrap_or(0);
    let top = message_tabs(ui, b, page, active) + 8.;
    top + messages_body(ui, b.down(top), page, active)
}

fn messages_body(ui: &mut Ui<'_>, b: Strip, page: &Page, active: usize) -> f32 {
    let mut top = 0.;
    let mut body_h = 0.;
    crate::tabs::route_body(ui, "messages", |ui| {
        if ui.route.params["messageNotice"] == "unsupported" {
            let box_ = b.down(top);
            let copy = box_.at(
                dp(13.8) + 15. + dp(7.2),
                0.,
                box_.w - dp(13.8) - 15. - dp(7.2) - dp(10.4) - 28. - dp(11.4),
            );
            let text = paragraph(
                ui,
                MESSAGE_NOTICE,
                copy.w,
                13.,
                1.45,
                Weight::NORMAL,
                ui.p.muted,
                None,
                false,
            );
            let h = text.height().max(28.) + 2. * dp(9.8);
            box_.fill(ui, h, 10., ui.p.soft);
            box_.edge(ui, h, 10., ui.p.line);
            box_.at(dp(13.8), 0., 15.)
                .icon(ui, "info", h, 15., ui.p.tertiary);
            copy.down((h - text.height()) * 0.5).draw(ui, &text);
            icon_action(
                ui,
                box_.at(b.w - dp(11.4) - 28., (h - 28.) * 0.5, 28.),
                28.,
                "close",
                15.,
                param("messageNotice", ""),
            );
            top += h + 16.;
        }
        let list_box = b.down(top);
        let mobile = ui.w <= 600.;
        let items = list(&page.extra["items"]);
        if items.is_empty() {
            if ui.loading {
                let pad = dp(if ui.w <= 400. {
                    13.6
                } else if mobile {
                    14.4
                } else {
                    16.
                });
                let avatar = if mobile { 40. } else { 44. };
                let gap = dp(if mobile { 11.2 } else { 12.8 });
                let system = active == 3;
                let left = if system { 0. } else { avatar + gap };
                let row_h = pad * 2. + 64.;
                let mut at = list_box.inset(1., 1.);
                for i in 0..5 {
                    if i > 0 {
                        at.fill(ui, 1., 0., ui.p.line);
                        at.y += 1.;
                    }
                    if !system {
                        at.at(0., pad, avatar)
                            .fill(ui, avatar, avatar * 0.5, ui.p.soft);
                    }
                    let lines = at.at(left, pad, (at.w - left).max(20.));
                    lines
                        .at(0., 0., 156_f32.min(lines.w))
                        .fill(ui, 14., 6., ui.p.soft);
                    lines
                        .at(0., 24., lines.w * 0.88)
                        .fill(ui, 14., 6., ui.p.soft);
                    lines
                        .at(0., 46., lines.w * 0.58)
                        .fill(ui, 13., 6., ui.p.soft);
                    at.y += row_h;
                }
                body_h = 2. + 5. * row_h + 4.;
                return;
            }
            list_box.label(ui, MESSAGE_TABS[active].2, 224., 13.76, false, ui.p.muted);
            body_h = 224.;
            return;
        }
        let now = Local::now();
        let messages: Vec<_> = rows(page)
            .zip(items)
            .map(|(row, item)| Message::layout(ui, list_box.inset(1., 1.), item, row, &now))
            .collect();
        let h = 2.
            + messages.iter().map(|item| item.h).sum::<f32>()
            + messages.len().saturating_sub(1) as f32;

        let mut at = list_box.inset(1., 1.);
        for (index, msg) in messages.iter().enumerate() {
            if index > 0 {
                at.fill(ui, 1., 0., ui.p.line);
                at.y += 1.;
            }
            msg.draw(ui, at);
            at.y += msg.h;
        }
        body_h = h + 1. + footer(ui, list_box.down(h + 1.), page, "已浏览全部消息", 20., 12.);
    });
    top + body_h
}

const GB: u64 = 1024 * 1024 * 1024;

fn bytes(value: u64) -> String {
    let mut scale = 1_u64;
    let mut unit = 0;
    while unit < 4 && value >= scale * 1024 {
        scale *= 1024;
        unit += 1;
    }
    let prec = [0, 0, 1, 2, 2][unit];
    let factor = 10_u128.pow(prec);
    let rounded = (value as u128 * factor + scale as u128 / 2) / scale as u128;
    let whole = rounded / factor;
    let suffix = ["B", "KB", "MB", "GB", "TB"][unit];
    if prec == 0 {
        format!("{whole} {suffix}")
    } else {
        format!(
            "{whole}.{:0width$} {suffix}",
            rounded % factor,
            width = prec as usize
        )
    }
}

fn download_meta(item: &Value) -> (String, f32) {
    let size = n(&item["totalBytes"]);
    let used = n(&item["downloadedBytes"]);
    let percent = if size > 0 {
        (used as f64 / size as f64 * 100.).round().min(100.) as u64
    } else {
        0
    };
    let audio = item["mode"] == "audio";
    let quality = if audio {
        "仅音频".to_string()
    } else if !s(&item["qualityLabel"]).is_empty() {
        s(&item["qualityLabel"]).to_string()
    } else {
        match n(&item["quality"]) {
            120.. => "4K".into(),
            116.. => "1080P60".into(),
            80.. => "1080P".into(),
            64.. => "720P".into(),
            32.. => "480P".into(),
            0 => "视频".into(),
            q => format!("{q}P"),
        }
    };
    let text = match s(&item["status"]) {
        "completed" => {
            let size = bytes(size.max(used));
            if audio {
                format!("离线音频 · {size}")
            } else {
                format!("离线可用 · {quality} · {size}")
            }
        }
        "paused" => format!("已暂停 · {percent}% · {quality}"),
        "queued" => format!("等待下载 · {quality}"),
        "downloading" => {
            let speed = n(&item["speedBytesPerSec"]);
            let label = if speed > 0 {
                format!("{}/s", bytes(speed))
            } else {
                "准备中".to_owned()
            };
            format!("{percent}% · {label} · {quality}")
        }
        _ => {
            let error = s(&item["error"]);
            let raw = error.to_ascii_lowercase();
            let compact = raw.split_whitespace().collect::<String>();
            if compact.contains("code-101") || compact.contains("code-401") {
                "请先登录 B 站账号".into()
            } else if ["code-352", "code-412", "code-799", "http412", "http429"]
                .iter()
                .any(|key| compact.contains(key))
            {
                "请求过于频繁或触发安全校验，请稍后再试".into()
            } else if error.contains("啥都木有") || compact.contains("code-404") {
                "内容已不存在或已被删除".into()
            } else if error
                .chars()
                .any(|c| ('\u{4e00}'..='\u{9fff}').contains(&c))
                && ![
                    "://",
                    "bilibili returned api code",
                    "error:",
                    "network error",
                    "bilibili transport failed",
                    "failed to fetch",
                    "load failed",
                    "econnrefused",
                    "etimedout",
                    "aborterror",
                    "hls_",
                    "media_",
                    "unexpected_error",
                    "bootstrap_failed",
                ]
                .iter()
                .any(|key| raw.contains(key))
            {
                error.to_string()
            } else {
                "下载中断".into()
            }
        }
    };
    (text, percent as f32 / 100.)
}

fn download_header(ui: &mut Ui<'_>, b: Strip, page: &Page, loading: bool) -> f32 {
    let mobile = ui.w <= 600.;
    let ctl = control(ui);
    let desktop = ui.w > crate::chrome::NARROW;
    let py = dp(if mobile { 16.2 } else { 18.6 });
    let inner = b.inset(if mobile { 17. } else { 21. }, py);
    if loading {
        let heading_h: f32 = if desktop { 53.5 } else { 19.5 };
        let wrap = ui.w <= 420.;
        let top = if wrap {
            heading_h + dp(10.4) + ctl
        } else {
            heading_h.max(ctl)
        };
        let h = 2. * py + top + dp(13.6) + 6.;
        panel(ui, b, h, 16.);
        let heading = inner.down(if wrap { 0. } else { (top - heading_h) * 0.5 });
        if desktop {
            heading.line(ui, "离线缓存", 30., 20., true, ui.p.ink);
        }
        heading
            .down(heading_h - 16.5)
            .at(0., 0., 136_f32.min(inner.w))
            .fill(ui, 14., 6., ui.p.soft);
        let tools = if wrap {
            inner.down(heading_h + dp(10.4))
        } else {
            inner.right(112.).down((top - ctl) * 0.5)
        };
        tools
            .at(0., 0., 112_f32.min(tools.w))
            .fill(ui, ctl, ctl * 0.5, ui.p.soft);
        inner.down(top + dp(13.6)).fill(ui, 6., 3., ui.p.soft);
        return h;
    }
    let used = n(&page.extra["totalBytes"]);
    let quota = page.extra["quotaBytes"]
        .as_u64()
        .filter(|v| *v > 0)
        .unwrap_or(2 * GB);
    let ratio = (used as f64 / quota as f64).min(1.);
    let warning = ratio >= 0.9;
    let quota_text = if quota.is_multiple_of(GB) {
        format!("{} GB", quota / GB)
    } else {
        bytes(quota)
    };
    let summary = format!("已用 {} / {quota_text}", bytes(used));
    let controls = group(page, "1 GB");
    let clear = button(controls, "清空下载");
    let quota_label = format!("上限 {quota_text}");
    let mut presets: Vec<_> = controls
        .iter()
        .filter(|item| item.label != "清空下载")
        .map(|btn| {
            Button::new(format!("上限 {}", btn.label), btn.action.clone()).active(btn.active)
        })
        .collect();
    if !presets.iter().any(|btn| btn.active) {
        presets.insert(0, Button::new(&quota_label, Action::None).active(true));
    }
    let select_w = (width(ui, &quota_label, 13., Weight::MEDIUM) + SELECT_EXTRA).max(108.);
    let clear_w = ui.measure("清空全部", 13., false) + 26.;
    let tools_w = select_w + if clear.is_some() { clear_w + 8. } else { 0. };
    let wrap = ui.w <= 420. || ui.measure(&summary, 13., false) + 16. + tools_w > inner.w;
    let heading_h: f32 = if desktop { 53.5 } else { 19.5 };
    let top = if wrap {
        heading_h + dp(10.4) + ctl
    } else {
        heading_h.max(ctl)
    };
    let h = 2. * py + top + dp(13.6) + 6. + if warning { dp(13.6) + 18. } else { 0. };
    panel(ui, b, h, 16.);
    let heading = inner.down(if wrap { 0. } else { (top - heading_h) * 0.5 });
    if desktop {
        heading.line(ui, "离线缓存", 30., 20., true, ui.p.ink);
    }
    heading
        .down(heading_h - 19.5)
        .line(ui, &summary, 19.5, 13., false, ui.p.muted);
    let tools = if wrap {
        inner.down(heading_h + dp(10.4))
    } else {
        inner.right(tools_w).down((top - ctl) * 0.5)
    };
    select(
        ui,
        tools.at(0., 0., select_w.min(tools.w)),
        ctl,
        &quota_label,
        presets,
    );
    if let Some(clear) = clear {
        let at = if ui.w <= 420. {
            tools.right(clear_w)
        } else {
            tools.at(select_w + 8., 0., clear_w)
        };
        at.fill(
            ui,
            ctl,
            ctl * 0.5,
            ui.p.danger.with_a(if ui.p.dark { 33 } else { 23 }),
        );
        at.label(ui, "清空全部", ctl, 13., false, ui.p.danger);
        at.hit(ui, ctl, clear.action.clone());
    }
    let track = inner.down(top + dp(13.6));
    track.fill(ui, 6., 3., ui.p.soft);
    let fill = dp(track.w * (ratio * 100.).round() as f32 / 100.);
    if fill > 0. {
        track
            .at(0., 0., fill)
            .fill(ui, 6., 3., if warning { ui.p.danger } else { ui.p.cta });
    }
    if warning {
        track
            .down(19.6)
            .line(ui, "缓存空间接近上限", 18., 12., false, ui.p.danger);
    }
    h
}

fn download_tabs(
    ui: &mut Ui<'_>,
    b: Strip,
    page: &Page,
    tab: &str,
    done: usize,
    active: usize,
    completed_entries: &[Video<'_>],
    loading: bool,
) -> f32 {
    let tiny = ui.w <= 380.;
    let mobile = ui.w <= 600.;
    let th = if mobile && !tiny { 44. } else { 40. };
    let font = if tiny { 12. } else { 13. };
    let count_gap = if tiny { 4. } else { dp(5.6) };
    if loading {
        let sw = b.w.min(288.);
        let track = Rect::from_xywh(b.x, b.y, sw, th);
        crate::components::pill(ui, track, ui.p.soft, Some(ui.p.line));
        let cell = (sw - 6.) / 3.;
        crate::components::pill(
            ui,
            Rect::from_xywh(b.x + 3., b.y + 3., cell, th - 6.),
            ui.p.surface_elevated,
            ui.p.dark.then_some(ui.p.line),
        );
        for i in 0..3 {
            let cx = b.x + 3. + i as f32 * cell + (cell - 36.) * 0.5;
            ui.rect(cx, b.y + (th - 12.) * 0.5, 36., 12., 6., ui.p.soft);
        }
        return th;
    }
    let play = ui.settings["enablePlayQueue"] == true && tab != "active" && done >= 2;
    let play_w = if play {
        ui.measure("全部连播", font, false) + 13.6 + count_gap + if tiny { 22.8 } else { 29.2 }
    } else {
        0.
    };
    let all_label = format!("全部 {}", done + active);
    let done_label = format!("已完成 {done}");
    let active_label = format!("下载中 {active}");
    let buttons = group(page, "全部");
    let action_for = |category: &str| {
        if category == "all" {
            buttons
                .iter()
                .find(|btn| {
                    matches!(&btn.action, Action::Replace(r) if r.name == "downloads" && (r.params.is_null() || r.params["tab"].is_null() || r.params["tab"] == "all"))
                })
                .map_or_else(|| Action::Replace(Route::root("downloads")), |btn| btn.action.clone())
        } else {
            buttons
                .iter()
                .find(|btn| {
                    matches!(&btn.action, Action::Replace(r) if r.name == "downloads" && r.params["tab"] == category)
                })
                .map_or_else(
                    || Action::Replace(Route::new("downloads", json!({"tab": category}))),
                    |btn| btn.action.clone(),
                )
        }
    };
    let entries = [
        crate::tabs::Entry::new(
            &all_label,
            !matches!(tab, "completed" | "active"),
            action_for("all"),
        ),
        crate::tabs::Entry::new(&done_label, tab == "completed", action_for("completed")),
        crate::tabs::Entry::new(&active_label, tab == "active", action_for("active")),
    ];
    let gap = if tiny { 6. } else { 10. };
    let min_seg = 240_f32.min(b.w);
    let wrap_play = play && b.w < min_seg + gap + play_w;
    let seg_w = if play && !wrap_play {
        (b.w - play_w - gap).min(312.).max(min_seg)
    } else {
        b.w.min(312.)
    };
    crate::tabs::segmented(ui, "downloads.tab", b.x, b.y, seg_w, th, &entries, font);
    let mut total_h = th;
    if play {
        let ph = if mobile && !tiny { 44. } else { 36. };
        let btn = if wrap_play {
            total_h = th + 10. + ph;
            b.at(0., th + 10., play_w.min(b.w))
        } else {
            b.right(play_w).down((th - ph) * 0.5)
        };
        crate::components::pill(
            ui,
            Rect::from_xywh(btn.x, btn.y, btn.w, ph),
            ui.p.soft,
            Some(ui.p.line),
        );
        icon_label(
            ui,
            btn,
            ph,
            "play",
            13.6,
            "全部连播",
            font,
            count_gap,
            ui.p.ink,
        );
        let queue: Vec<_> = completed_entries
            .iter()
            .map(|entry| {
                let mut item = entry.queue();
                if s(&item["partId"]).is_empty() {
                    item["partId"] = json!(format!("{}-part-1", s(&item["videoId"])));
                }
                item
            })
            .collect();
        btn.hit(ui, ph, queue_action(true, &queue));
    }
    total_h
}

struct Download<'a> {
    entry: Video<'a>,
    title: Paragraph,
    meta: Paragraph,
    progress: f32,
    track: bool,
    error: bool,
    area: Strip,
    thumb: Strip,
    heading: Strip,
    status: Strip,
    actions: Strip,
    ctl: f32,
    gap: f32,
    h: f32,
}

impl<'a> Download<'a> {
    fn layout(ui: &mut Ui<'_>, b: Strip, entry: Video<'a>) -> Self {
        let small = ui.w <= 420.;
        let mobile = ui.w <= 600.;
        let ctl = if mobile { 44. } else { 36. };
        let py = dp(if mobile && !small { 12.8 } else { 13.6 });
        let area = b.inset(if mobile { dp(14.4) } else { 16. }, py);
        let gap = if small { dp(2.4) } else { 4. };
        let dx = dp(if small { 10.4 } else { 14.4 });
        let cw = if small { 72. } else { 104. };
        let ch = dp(cw * VIDEO_RATIO);
        let error = entry.item["status"] == "failed";
        let track = !error && entry.item["status"] != "completed";
        let aw = if error {
            ctl + gap + 24. + 17.6 + 4. + ui.measure("重试", 12., false)
        } else if track {
            ctl * 2. + gap
        } else {
            ctl
        };
        let title_w = area.w - cw - dx - if small { 0. } else { aw + dx };
        let status_w = area.w - aw - dx - if small { 0. } else { cw + dx };
        let title = paragraph(
            ui,
            if s(&entry.item["title"]).is_empty() {
                entry.row.title
            } else {
                s(&entry.item["title"])
            },
            title_w,
            14.,
            1.42,
            Weight::MEDIUM,
            ui.p.ink,
            Some(2),
            false,
        );
        let (text, progress) = download_meta(entry.item);
        let meta = paragraph(
            ui,
            &text,
            status_w,
            12.,
            if error { 1.4 } else { 1.5 },
            Weight::NORMAL,
            if error { ui.p.danger } else { ui.p.muted },
            Some(if error { 2 } else { 1 }),
            false,
        );
        let title_h = title.height().max(40.);
        let status_h = meta.height() + if track { dp(4.8) + dp(2.4) + 3. } else { 0. };
        let (thumb, heading, status, actions, h) = if small {
            let first = ch.max(title_h);
            let second = ctl.max(status_h);
            (
                area.at(0., (first - ch) * 0.5, cw),
                area.at(cw + dx, (first - title_h) * 0.5, title_w),
                area.at(0., first + 8. + (second - status_h) * 0.5, status_w),
                area.right(aw).down(first + 8. + (second - ctl) * 0.5),
                first + 8. + second + 2. * py,
            )
        } else {
            let copy_h = title_h + 4. + status_h;
            let content = copy_h.max(ch).max(ctl);
            let ty = (content - copy_h) * 0.5;
            (
                area.at(0., (content - ch) * 0.5, cw),
                area.at(cw + dx, ty, title_w),
                area.at(cw + dx, ty + title_h + 4., status_w),
                area.right(aw).down((content - ctl) * 0.5),
                content + 2. * py,
            )
        };
        Self {
            entry,
            title,
            meta,
            progress,
            track,
            error,
            area: b,
            thumb,
            heading,
            status,
            actions,
            ctl,
            gap,
            h,
        }
    }

    fn draw(&self, ui: &mut Ui<'_>, first: bool) {
        if !first {
            self.area
                .at(16., 0., self.area.w - 16.)
                .fill(ui, 1., 0., ui.p.line);
        }
        let row = self.entry.row;
        let completed = self.entry.item["status"] == "completed";
        let right = self.actions.right(self.ctl);
        let play_w = (right.x - self.area.x - 8.).max(0.);
        let hovered_play = completed && ui.hovered(self.area.x, self.area.y, play_w, self.h);
        if hovered_play {
            self.area.at(6., 4., (self.area.w - 12.).max(0.)).fill(
                ui,
                (self.h - 8.).max(0.),
                12.,
                ui.p.hover,
            );
        }
        let ch = dp(self.thumb.w * VIDEO_RATIO);
        let r = if ui.w <= 420. { 8. } else { 10. };
        self.thumb.fill(ui, ch, r, ui.p.soft);
        ui.cover(&row.card(), self.thumb.x, self.thumb.y, self.thumb.w, ch, r);
        if completed {
            let badge = if hovered_play { 26. } else { 22. };
            let bx = self.thumb.x + (self.thumb.w - badge) * 0.5;
            let by = self.thumb.y + (ch - badge) * 0.5;
            ui.rect(
                bx,
                by,
                badge,
                badge,
                badge * 0.5,
                Color::from_argb(if hovered_play { 184 } else { 128 }, 14, 15, 18),
            );
            ui.icon(
                "play",
                bx + (badge - 12.) * 0.5 + 0.5,
                by + (badge - 12.) * 0.5,
                12.,
                Color::WHITE,
            );
        }
        self.thumb.edge(ui, ch, r, inner_color(ui));
        self.heading
            .down((40. - self.title.height()).max(0.) * 0.5)
            .draw(ui, &self.title);
        self.status.draw(ui, &self.meta);
        if self.track {
            let bar = self.status.down(self.meta.height() + dp(4.8) + dp(2.4));
            bar.fill(ui, 3., 1.5, ui.p.soft);
            if self.progress > 0. {
                bar.at(0., 0., bar.w * self.progress)
                    .fill(ui, 3., 1.5, ui.p.cta);
            }
        }
        if completed {
            self.area
                .at(0., 0., play_w)
                .hit(ui, self.h, row.open.clone());
            icon_action(
                ui,
                right,
                self.ctl,
                "trash",
                16.,
                action(row.buttons, "删除"),
            );
        } else {
            let left = self
                .actions
                .at(0., 0., self.actions.w - self.ctl - self.gap);
            if self.error {
                left.fill(ui, self.ctl, self.ctl * 0.5, ui.p.soft);
                icon_label(ui, left, self.ctl, "retry", 17.6, "重试", 12., 4., ui.p.ink);
                left.hit(ui, self.ctl, action(row.buttons, "重试"));
            } else {
                let paused = self.entry.item["status"] == "paused";
                icon_action(
                    ui,
                    left,
                    self.ctl,
                    if paused { "play" } else { "pause" },
                    16.,
                    action(row.buttons, if paused { "继续" } else { "暂停" }),
                );
            }
            icon_action(
                ui,
                right,
                self.ctl,
                "close",
                16.,
                action(row.buttons, "取消"),
            );
        }
    }
}

fn synthesize_download_row(item: &Value) -> RowData {
    let status = s(&item["status"]);
    let title = s(&item["title"]);
    let part = s(&item["partTitle"]);
    let full_title = if !part.is_empty() && !title.contains(part) {
        join(&[title, part])
    } else {
        title.to_owned()
    };
    let id = json!({"id": item["id"]});
    let done = status == "completed";
    let mut controls = vec![];
    match status {
        "completed" => {}
        "paused" | "failed" => {
            controls.push(Button::new(
                if status == "failed" {
                    "重试"
                } else {
                    "继续"
                },
                Action::Run("downloads.resume", id.clone()),
            ));
        }
        _ => {
            controls.push(Button::new(
                "暂停",
                Action::Run("downloads.pause", id.clone()),
            ));
        }
    }
    controls.push(if done {
        Button::new(
            "删除",
            Action::Confirm(
                "删除此分集的离线文件？".into(),
                Box::new(Action::Run("downloads.remove", id)),
            ),
        )
    } else {
        Button::new(
            "取消",
            Action::Confirm(
                "取消任务并移除已下载的部分？".into(),
                Box::new(Action::Run("downloads.cancel", id)),
            ),
        )
    });
    let open = if done {
        Action::Play {
            video_id: video_id(item).into(),
            part_id: s(&item["partId"]).into(),
            title: full_title.clone(),
            cover: cover(item).into(),
            start_ms: 0,
        }
    } else {
        Action::Go(Route::new(
            "detail",
            json!({"videoId": video_id(item), "partId": item["partId"]}),
        ))
    };
    RowData {
        title: full_title,
        meta: String::new(),
        image: cover(item).to_owned(),
        open,
        buttons: controls,
    }
}

fn downloads_skeleton(ui: &mut Ui<'_>, list: Strip) -> f32 {
    let small = ui.w <= 420.;
    let mobile = ui.w <= 600.;
    let ctl = if mobile { 44. } else { 36. };
    let py = dp(if mobile && !small { 12.8 } else { 13.6 });
    let px = if mobile { dp(14.4) } else { 16. };
    let dx = dp(if small { 10.4 } else { 14.4 });
    let cw = if small { 72. } else { 104. };
    let ch = dp(cw * VIDEO_RATIO);
    let r = if small { 8. } else { 10. };
    let row_h = if small {
        ch.max(40.) + 8. + ctl + 2. * py
    } else {
        62_f32.max(ch).max(ctl) + 2. * py
    };
    let total_h = row_h * 4. + 2.;
    panel(ui, list, total_h, 16.);
    for i in 0..4 {
        let row = list.inset(1., 1. + i as f32 * row_h);
        if i > 0 {
            row.at(16., 0., row.w - 16.).fill(ui, 1., 0., ui.p.line);
        }
        let area = row.inset(px, py);
        if small {
            let first = ch.max(40.);
            area.at(0., (first - ch) * 0.5, cw)
                .fill(ui, ch, r, ui.p.soft);
            let tw = (area.w - cw - dx).max(20.);
            area.at(cw + dx, 2., tw * 0.85).fill(ui, 14., 6., ui.p.soft);
            area.at(cw + dx, 22., tw * 0.55)
                .fill(ui, 14., 6., ui.p.soft);
            area.at(
                0.,
                first + 8. + (ctl - 12.) * 0.5,
                (area.w - ctl - 16.).min(160.),
            )
            .fill(ui, 12., 6., ui.p.soft);
            area.right(ctl)
                .down(first + 8.)
                .fill(ui, ctl, ctl * 0.5, ui.p.soft);
        } else {
            let content = 62_f32.max(ch).max(ctl);
            area.at(0., (content - ch) * 0.5, cw)
                .fill(ui, ch, r, ui.p.soft);
            let tw = (area.w - cw - dx - ctl - dx).max(20.);
            area.at(cw + dx, (content - 58.) * 0.5, tw * 0.78)
                .fill(ui, 14., 6., ui.p.soft);
            area.at(cw + dx, (content - 58.) * 0.5 + 22., tw * 0.52)
                .fill(ui, 14., 6., ui.p.soft);
            area.at(cw + dx, (content - 58.) * 0.5 + 44., tw * 0.38)
                .fill(ui, 12., 6., ui.p.soft);
            area.right(ctl)
                .down((content - ctl) * 0.5)
                .fill(ui, ctl, ctl * 0.5, ui.p.soft);
        }
    }
    total_h
}

fn downloads(ui: &mut Ui<'_>, b: Strip, page: &Page) -> f32 {
    let b = b.limit(768.);
    let all = list(&page.extra["items"]);
    let loading = ui.loading && !page.extra["items"].is_array();
    let done = all.iter().filter(|i| i["status"] == "completed").count();
    let active = all.len() - done;
    let tab = match s(&ui.route.params["tab"]) {
        "completed" => "completed",
        "active" => "active",
        _ => "all",
    };
    let row_list: Vec<Row<'_>> = rows(page).collect();
    let row_by_id: HashMap<String, Row<'_>> = row_list
        .iter()
        .filter_map(|&r| {
            let id = r.buttons.iter().find_map(|btn| match &btn.action {
                Action::Run(_, v) => Some(v["id"].to_string()),
                Action::Confirm(_, inner) => match inner.as_ref() {
                    Action::Run(_, v) => Some(v["id"].to_string()),
                    _ => None,
                },
                _ => None,
            })?;
            (!id.is_empty() && id != "null").then_some((id, r))
        })
        .collect();
    let build_entries = |filter: fn(&Value) -> bool| -> (Vec<RowData>, Vec<&Value>) {
        let items: Vec<&Value> = all.iter().filter(|item| filter(item)).collect();
        let owned: Vec<RowData> = items
            .iter()
            .map(|item| {
                let key = item["id"].to_string();
                row_by_id
                    .get(&key)
                    .map(|&r| RowData::from_row(r))
                    .unwrap_or_else(|| synthesize_download_row(item))
            })
            .collect();
        (owned, items)
    };
    let (completed_rows, completed_items) = build_entries(|i| i["status"] == "completed");
    let completed_videos: Vec<Video<'_>> = completed_rows
        .iter()
        .zip(completed_items.iter().copied())
        .map(|(row, item)| Video {
            row: row.as_row(),
            item,
        })
        .collect();
    let (shown_rows, shown_items) = match tab {
        "completed" => (completed_rows.clone(), completed_items.clone()),
        "active" => build_entries(|i| i["status"] != "completed"),
        _ => build_entries(|_| true),
    };
    let entries: Vec<Video<'_>> = shown_rows
        .iter()
        .zip(shown_items.iter().copied())
        .map(|(row, item)| Video {
            row: row.as_row(),
            item,
        })
        .collect();
    let mut y = 8.;
    y += download_header(ui, b.down(y), page, loading) + dp(18.4);
    y += download_tabs(
        ui,
        b.down(y),
        page,
        tab,
        done,
        active,
        &completed_videos,
        loading,
    ) + dp(18.4);
    let list_box = b.down(y);
    let mut list_h = 0.;
    crate::tabs::route_body(ui, "downloads.tab", |ui| {
        if loading {
            list_h = downloads_skeleton(ui, list_box);
        } else if entries.is_empty() {
            let msg = match tab {
                "completed" => "暂无已完成的离线缓存",
                "active" => "当前没有进行中的下载任务",
                _ => "暂无离线缓存",
            };
            list_h = empty(
                ui,
                list_box,
                msg,
                "可在视频播放页「···」菜单中选择「缓存到本地」",
                None,
            );
        } else {
            let mut h = 1.;
            let layouts: Vec<_> = entries
                .into_iter()
                .map(|entry| {
                    let layout = Download::layout(ui, list_box.inset(1., h), entry);
                    h += layout.h;
                    layout
                })
                .collect();
            panel(ui, list_box, h + 1., 16.);
            for (i, row) in layouts.iter().enumerate() {
                row.draw(ui, i == 0);
            }
            list_h = h + 1.;
        }
    });
    y + list_h + 24.
}

/// Paint one library page in the shell's content rectangle. Return the
/// consumed height, including the space after its last section.
pub fn render(ui: &mut Ui<'_>, page: &Page, x: f32, y: f32, w: f32) -> f32 {
    if w <= 0. {
        return 0.;
    }
    let b = Strip { x, y, w };
    let name = ui.route.name;
    let tab = s(&ui.route.params["tab"]).to_owned();
    // Preserve generic host blocks on error and the shared VideoTile renderer
    // when the host supplies a Grid instead of the row/action representation.
    if (!ui.loading && page.extra.is_null() && !is_gate(ui, page, false))
        || page.blocks.iter().any(|b| matches!(b, Block::Grid(_)))
    {
        let mut h = 0.;
        for block in &page.blocks {
            h += ui.block(block, x, y + h, w);
        }
        return h;
    }
    if name == "downloads" {
        return downloads(ui, b, page);
    }
    if name == "messages" {
        return messages(ui, b.limit(976.), page) + 16.;
    }
    let history_page = name == "history";
    let wide = if history_page {
        tab == "cloud"
    } else {
        name == "later" || !matches!(tab.as_str(), "" | "local")
    };
    let b = b.limit(if wide || name == "favorites" || name == "later" {
        1248.
    } else {
        976.
    });
    let pick = !s(&ui.route.params["pick"]).is_empty();
    let organize = n(&ui.route.params["srcFolderId"]) > 0;
    let picker_view = pick || organize;
    let top_key = if history_page {
        "history.top"
    } else if pick {
        "favorites.pick"
    } else {
        "favorites.top"
    };
    let start = if organize {
        0.
    } else {
        let source = routes(ui, page, history_page);
        let entries: Vec<_> = source
            .iter()
            .map(|entry| crate::tabs::Entry::new(&entry.label, entry.active, entry.action.clone()))
            .collect();
        crate::tabs::text_tabs(ui, top_key, b.x, b.y, b.w, &entries, 15.) + 16.
    };
    let body = b.down(start);
    let mut content = 0.;
    let mut draw_body = |ui: &mut Ui<'_>| {
        content = match name {
            "history" => history(ui, body, page),
            "later" => later(ui, body, page),
            _ if picker_view && !is_gate(ui, page, tab == "cloud") => {
                picker(ui, body, page, tab == "cloud")
            }
            _ => match tab.as_str() {
                "cloud" => cloud_favorites(ui, body, page),
                "pgc" | "timeline" => follows(ui, body, page, tab == "timeline"),
                _ => local_favorites(ui, body, page),
            },
        };
    };
    if organize {
        draw_body(ui);
    } else {
        crate::tabs::route_body(ui, top_key, draw_body);
    }
    start + content + 20.
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::{Days, NaiveDate};

    fn stage(params: &mut Value, action: Action) {
        let Action::Run("ui.params", Value::Object(fields)) = action else {
            panic!("a picker checkbox must only edit the current route");
        };
        for (key, value) in fields {
            if value.is_null() {
                params.as_object_mut().unwrap().remove(&key);
            } else {
                params[key] = value;
            }
        }
    }

    #[test]
    fn picker_stages_independent_taps_across_tabs_and_submits_only_changes() {
        let mut params = json!({"pick":"BV1FIXTURE001"});
        let local = Button::new(
            "收藏",
            Action::Run("favorite.addVideo", json!({"folderId":"9"})),
        );
        let old = Button::new(
            "取消收藏",
            Action::Run("favorite.removeVideo", json!({"folderId":"root"})),
        )
        .active(true);
        let cloud = Button::new(
            "取消收藏",
            Action::Run("cloudFavorites.deal", json!({"delFolderIds":[9]})),
        )
        .active(true);
        let new = Button::new(
            "收藏",
            Action::Run(
                "cloudFavorites.deal",
                json!({"addFolderIds":[3709891228_u64]}),
            ),
        );
        // Both targets were built in the same frame.
        let (first_checked, first) = picker_choice(&params, &local);
        let (second_checked, second) = picker_choice(&params, &old);
        assert!(!first_checked && second_checked);
        stage(&mut params, first);
        stage(&mut params, second);
        let Action::Replace(mut next) = picker_tab(&params, "cloud") else {
            panic!()
        };
        let (checked, remove) = picker_choice(&next.params, &cloud);
        assert!(checked);
        stage(&mut next.params, remove);
        let (_, add) = picker_choice(&next.params, &new);
        stage(&mut next.params, add);
        let Action::Replace(local_tab) = picker_tab(&next.params, "local") else {
            panic!()
        };
        let params = local_tab.params;
        assert!(picker_choice(&params, &local).0);
        assert!(!picker_choice(&params, &old).0);
        assert!(!picker_choice(&params, &cloud).0);
        assert!(picker_choice(&params, &new).0);
        let (cancel, submit) = picker_actions(&params, false, false);
        assert_eq!(cancel, Action::Back);
        assert_eq!(
            submit,
            Action::Run(
                "favorite.applySelection",
                json!({
                    "videoId":"BV1FIXTURE001",
                    "addNodeIds":["9"],"removeNodeIds":["root"],
                    "addFolderIds":[3709891228_u64],"delFolderIds":[9]
                })
            )
        );
        assert_eq!(
            picker_actions(&params, true, false),
            (Action::None, Action::None)
        );
    }

    #[test]
    fn picker_restoring_an_initial_check_leaves_no_pending_change() {
        let mut params = json!({"pick":"BV1FIXTURE001"});
        let initial = params.clone();
        let row = Button::new(
            "取消收藏",
            Action::Run("favorite.removeVideo", json!({"folderId":"root"})),
        )
        .active(true);
        for expected in [true, false] {
            let (checked, action) = picker_choice(&params, &row);
            assert_eq!(checked, expected);
            stage(&mut params, action);
        }
        assert_eq!(params, initial);
        let Action::Run("favorite.applySelection", data) = picker_submit(&params) else {
            panic!()
        };
        for key in [
            "addNodeIds",
            "removeNodeIds",
            "addFolderIds",
            "delFolderIds",
        ] {
            assert_eq!(data[key], json!([]));
        }
    }

    #[test]
    fn calendar_groups_accept_both_host_timestamp_units() {
        let today = NaiveDate::from_ymd_opt(2026, 12, 26).unwrap();
        for (days, expected) in [(0, 0), (1, 1), (2, 2), (6, 2), (7, 3)] {
            let day = today.checked_sub_days(Days::new(days)).unwrap();
            let local = day
                .and_hms_opt(12, 0, 0)
                .unwrap()
                .and_local_timezone(Local)
                .unwrap();
            for stamp in [local.timestamp(), local.timestamp_millis()] {
                assert_eq!(history_bucket(&json!(stamp), today), expected);
            }
        }
        assert_eq!(history_bucket(&json!(0), today), 3);
    }

    #[test]
    fn timeline_picks_seven_days_without_clipping_week_ends() {
        let mut days = vec![json!({}); 13];
        assert_eq!(week_window(&days[..3]), 0..3);
        for (today, start) in [(0, 0), (6, 3), (12, 6)] {
            days[today]["isToday"] = json!(true);
            assert_eq!(week_window(&days), start..start + 7);
            days[today]["isToday"] = json!(false);
        }
    }

    #[test]
    fn queue_and_folder_actions_retain_their_original_targets() {
        let item = json!({"id":"BV17","creator":"音乐现场","durationMs":95000,"partId":"p2","bvid":"BV17"});
        let open = Action::Go(Route::new("detail", json!({"videoId":"BV17"})));
        let remove = Action::Confirm(
            "移除？".into(),
            Box::new(Action::Run(
                "cloudFavorites.deal",
                json!({"aid":17,"delFolderIds":[4]}),
            )),
        );
        let organize = Action::Go(Route::new(
            "favorites",
            json!({"tab":"cloud","srcFolderId":4,"aid":17}),
        ));
        let buttons = [
            Button::new("整理", organize),
            Button::new("移除", remove.clone()),
        ];
        let row = Row {
            title: "演出",
            meta: "",
            image: "cover",
            open: &open,
            buttons: &buttons,
        };
        let video = Video { row, item: &item };
        let Action::Menu(disabled_menu) = video_menu(video, Source::Cloud, false) else {
            panic!()
        };
        assert!(
            !disabled_menu
                .iter()
                .any(|b| b.label == "加入播放队列" || b.label == "下一个播放")
        );
        let Action::Menu(menu) = video_menu(video, Source::Cloud, true) else {
            panic!()
        };
        assert_eq!(action(&menu, "移出此收藏夹"), remove);
        let Action::Go(target) = action(&menu, "复制到收藏夹") else {
            panic!()
        };
        assert_eq!(target.params["srcFolderId"], 4);
        assert_eq!(target.params["mode"], "copy");
        let Action::Run("ui.enqueueAll", payload) = action(&menu, "加入播放队列") else {
            panic!()
        };
        assert_eq!(payload["items"][0]["partId"], "p2");
        assert_eq!(payload["items"][0]["coverId"], "cover");
        assert_eq!(payload["items"][0]["authorName"], "音乐现场");
        assert_eq!(queue_action(true, &[]), Action::None);
    }

    #[test]
    fn message_opens_at_the_comment_and_preserves_large_ids() {
        let item = json!({"target":{"kind":"video","bvid":"BV23","rpid":9007199254740993u64,"rootRpid":42}});
        let row = Row {
            title: "",
            meta: "",
            image: "",
            open: &Action::None,
            buttons: &[],
        };
        let Action::Go(target) = message_target(&item, row) else {
            panic!()
        };
        assert_eq!(target.name, "detail");
        assert_eq!(target.params["tab"], "comments");
        assert_eq!(target.params["watchSide"], "comments");
        assert_eq!(target.params["watchMobile"], "comments");
        assert_eq!(target.params["focusRpid"], 9007199254740993u64);
        assert_eq!(target.params["focusRootRpid"], 42);

        // Draw dynamic (replyType 11) separates dynamicId from album oidStr.
        let draw_item = json!({"target":{
            "kind":"dynamic",
            "dynamicId":"9876543210123456789",
            "oidStr":"123456",
            "replyType":11,
            "rpid":8001,
            "rootRpid":8000
        }});
        let Action::Go(dyn_target) = message_target(&draw_item, row) else {
            panic!()
        };
        assert_eq!(dyn_target.name, "dynamic");
        assert_eq!(dyn_target.params["dynamicId"], "9876543210123456789");
        assert_eq!(dyn_target.params["oidStr"], "123456");
        assert_eq!(dyn_target.params["replyType"], 11);
        assert_eq!(dyn_target.params["focusRpid"], 8001);
        assert_eq!(dyn_target.params["focusRootRpid"], 8000);
    }

    #[test]
    fn download_display_uses_binary_sizes_and_rounds_like_the_vue_view() {
        assert_eq!(bytes(0), "0 B");
        assert_eq!(bytes(1536), "2 KB");
        assert_eq!(bytes(GB + GB / 4), "1.25 GB");
        let job = json!({"status":"downloading","downloadedBytes":1,"totalBytes":8,"quality":116,"speedBytesPerSec":1048576});
        assert_eq!(
            download_meta(&job),
            ("13% · 1.0 MB/s · 1080P60".into(), 0.13)
        );
        let audio = json!({"status":"completed","mode":"audio","downloadedBytes":1048576});
        assert_eq!(download_meta(&audio).0, "离线音频 · 1.0 MB");
        assert_eq!(
            download_meta(&json!({"status":"failed","error":"Bilibili returned API code -101"})).0,
            "请先登录 B 站账号"
        );
        assert_eq!(duration(3671000), "1:01:11");
        assert_eq!(play_count(12500, false), "1.3万播放");
        assert_eq!(play_count(10000, true), "1万播放");
    }

    fn mount_library(
        w: f32,
        h: f32,
        route: &Route,
        page: &Page,
        auth: &Value,
        loading: bool,
    ) -> (f32, lim_ui_core::UiEngine, crate::scene::Scene) {
        let runtime = tokio::runtime::Builder::new_current_thread()
            .build()
            .unwrap();
        let images = crate::images::Images::new(runtime.handle().clone()).unwrap();
        let mut engine = lim_ui_core::UiEngine::new();
        let mut scene = crate::scene::Scene::new(&mut engine, lim_ui_core::ViewportId(0)).unwrap();
        scene.reduced = true;
        let parent = scene.layer(&mut engine, scene.root, w, h);
        let settings = json!({"coarsePointer": w <= 600.});
        let mut offsets = crate::scene::Offsets::new();
        let fonts = scene.fonts.clone();
        let mut ui = Ui {
            window: None,
            images: &images,
            mouse: None,
            engine: &mut engine,
            scene: &mut scene,
            parent,
            offsets: &mut offsets,
            fonts,
            p: crate::ui::Palette::new(false),
            w,
            h,
            route,
            settings: &settings,
            following: None,
            discussion: None,
            auth,
            loading,
            pending: false,
            appending: false,
            draft: "",
            position_ms: 0,
            editing: false,
            preedit: "",
            select_all: false,
            cursor: 0,
        };
        let height = render(&mut ui, page, 16., 0., w - 32.);
        engine
            .set_viewport_size(lim_ui_core::ViewportId(0), skia_safe::Size::new(w, h), 1.)
            .unwrap();
        engine
            .prepare_frame(lim_ui_core::ViewportId(0))
            .unwrap()
            .commit_frame();
        (height, engine, scene)
    }

    #[test]
    fn messages_tabs_never_overflow_narrow_widths() {
        let auth = json!({"status":"authenticated","user":{"id":"1"}});
        let route = Route::new("messages", json!({"tab":"reply"}));
        let page = Page {
            extra: json!({"items":[],"unread":{"reply":0,"at":1,"like":2,"system":1}}),
            ..Page::default()
        };
        for w in [280., 320., 360., 390., 464., 750.] {
            let (_, mut engine, mut scene) = mount_library(w, 844., &route, &page, &auth, false);
            let tab_nodes: Vec<_> = scene
                .actions
                .iter()
                .filter_map(|(&node, action)| {
                    matches!(action, Action::Replace(r) if r.name == "messages").then_some(node)
                })
                .collect();
            for &node in &tab_nodes {
                let bounds = scene.bounds(&mut engine, node).unwrap();
                assert!(
                    bounds.left >= 15.9 && bounds.right <= w - 15.9,
                    "tab overflowed at width {w}: {bounds:?}"
                );
            }
            assert_eq!(
                tab_nodes.len(),
                3,
                "expected 3 inactive message tabs at width {w}"
            );
        }
    }

    #[test]
    fn auth_gate_activates_immediately_for_auth_required_views_only() {
        let guest = json!({"status":"anonymous"});
        let empty_page = Page::default();
        for route in [
            Route::root("later"),
            Route::new("favorites", json!({"tab":"cloud"})),
            Route::new("history", json!({"tab":"cloud"})),
            Route::new("favorites", json!({"tab":"pgc"})),
            Route::root("messages"),
        ] {
            let (_, _, scene) = mount_library(390., 844., &route, &empty_page, &guest, true);
            assert!(
                scene
                    .actions
                    .values()
                    .any(|a| matches!(a, Action::Go(r) if r.name == "login")),
                "expected immediate login gate on {} {:?}",
                route.name,
                route.params
            );
        }
        // Local views, timeline, and public cloud folders must not flash a login gate.
        for route in [
            Route::root("favorites"),
            Route::root("history"),
            Route::new("favorites", json!({"tab":"timeline"})),
            Route::new(
                "favorites",
                json!({"tab":"cloud","folderId":12345,"readOnly":true}),
            ),
        ] {
            let (_, _, scene) = mount_library(390., 844., &route, &empty_page, &guest, true);
            assert!(
                !scene
                    .actions
                    .values()
                    .any(|a| matches!(a, Action::Go(r) if r.name == "login")),
                "unexpected login gate on {} {:?}",
                route.name,
                route.params
            );
        }
    }

    #[test]
    fn later_keeps_favorites_top_tabs_and_filters_locally_without_reload() {
        let auth = json!({"status":"authenticated","user":{"id":"1"}});
        let page = Page {
            extra: json!({"items":[
                {"videoId":"BV1A","bvid":"BV1A","title":"已看视频","creator":"UP1","durationMs":60000,"watched":true},
                {"videoId":"BV1B","bvid":"BV1B","title":"未看视频","creator":"UP2","durationMs":60000,"watched":false}
            ]}),
            ..Page::default()
        };
        // Even with empty page.blocks (local filter switch), items render from page.extra["items"].
        let route_all = Route::root("later");
        let (_, _, scene_all) = mount_library(900., 800., &route_all, &page, &auth, false);
        assert!(
            scene_all
                .actions
                .values()
                .any(|a| matches!(a, Action::Replace(r) if r.name == "favorites" && r.params["tab"] == "pgc")),
            "later must keep Favorites top tabs including pgc"
        );
        let detail_count_all = scene_all
            .actions
            .values()
            .filter(|a| matches!(a, Action::Go(r) if r.name == "detail"))
            .count();
        assert_eq!(detail_count_all, 2);

        let route_unwatched = Route::new("later", json!({"filter":"unwatched"}));
        let (_, _, scene_unwatched) =
            mount_library(900., 800., &route_unwatched, &page, &auth, false);
        let detail_ids: Vec<_> = scene_unwatched
            .actions
            .values()
            .filter_map(|a| match a {
                Action::Go(r) if r.name == "detail" => r.params["videoId"].as_str(),
                _ => None,
            })
            .collect();
        assert_eq!(detail_ids, vec!["BV1B"]);
    }

    #[test]
    fn picker_skeleton_contract_and_organize_hides_top_tabs() {
        let auth = json!({"status":"authenticated","user":{"id":"1"}});
        let route = Route::new("favorites", json!({"pick":"BV1FIXTURE001"}));
        let (loading_h, _, _) = mount_library(600., 800., &route, &Page::default(), &auth, true);
        assert!(loading_h > 250., "picker loading should reserve 4 rows");

        let loaded = Page {
            blocks: vec![
                Block::Row {
                    title: "默认收藏夹".into(),
                    meta: "1 个视频".into(),
                    image: String::new(),
                    action: Action::None,
                    buttons: vec![Button::new(
                        "收藏",
                        Action::Run(
                            "favorite.addVideo",
                            json!({"folderId":"root","videoId":"BV1FIXTURE001"}),
                        ),
                    )],
                },
                Block::Row {
                    title: "TabletA".into(),
                    meta: "0 个视频".into(),
                    image: String::new(),
                    action: Action::None,
                    buttons: vec![Button::new(
                        "收藏",
                        Action::Run(
                            "favorite.addVideo",
                            json!({"folderId":"f2","videoId":"BV1FIXTURE001"}),
                        ),
                    )],
                },
            ],
            extra: json!({"favorites":{}}),
            ..Page::default()
        };
        let (_, _, scene) = mount_library(600., 800., &route, &loaded, &auth, false);
        let param_hits = scene
            .actions
            .values()
            .filter(|a| matches!(a, Action::Run("ui.params", _)))
            .count();
        assert_eq!(
            param_hits, 2,
            "flows.py:143 expects exact 1 ui.params per folder row"
        );

        // Organize mode (srcFolderId > 0) hides the Favorites top tab bar completely.
        let org_route = Route::new(
            "favorites",
            json!({"tab":"cloud","srcFolderId":100,"aid":200}),
        );
        let (_, _, org_scene) = mount_library(600., 800., &org_route, &loaded, &auth, false);
        assert!(
            !org_scene.actions.values().any(
                |a| matches!(a, Action::Replace(r) if r.name == "favorites" || r.name == "later")
            ),
            "organize mode must hide the Favorites top tab bar"
        );
    }

    #[test]
    fn downloads_supports_all_three_tabs_and_local_filtering() {
        let auth = json!({"status":"authenticated","user":{"id":"1"}});
        let page = Page {
            extra: json!({
                "totalBytes": 1024 * 1024,
                "quotaBytes": 2 * GB,
                "items": [
                    {"id":"d1","videoId":"BV1DONE","partId":"1001","title":"已完成视频","status":"completed","downloadedBytes":1024,"totalBytes":1024},
                    {"id":"d2","videoId":"BV1ACT","partId":"1002","title":"下载中视频","status":"downloading","downloadedBytes":512,"totalBytes":1024}
                ]
            }),
            ..Page::default()
        };
        let route_all = Route::root("downloads");
        let (_, _, scene_all) = mount_library(900., 800., &route_all, &page, &auth, false);
        assert!(
            scene_all
                .actions
                .values()
                .any(|a| matches!(a, Action::Replace(r) if r.name == "downloads" && r.params["tab"] == "active")),
            "flows.py:67 requires replace.downloads with tab=active"
        );
        assert!(
            scene_all
                .actions
                .values()
                .any(|a| matches!(a, Action::Play { part_id, .. } if part_id == "1001")),
            "flows.py:246 requires Action::Play on completed items"
        );
        let route_active = Route::new("downloads", json!({"tab":"active"}));
        let (_, _, scene_active) = mount_library(900., 800., &route_active, &page, &auth, false);
        assert!(
            !scene_active
                .actions
                .values()
                .any(|a| matches!(a, Action::Play { .. })),
            "active tab must exclude completed items locally"
        );
        assert!(
            scene_active
                .actions
                .values()
                .any(|a| matches!(a, Action::Run("downloads.pause", v) if v["id"] == "d2"))
        );
    }

    #[test]
    fn timeline_switches_dates_locally_and_history_filters_query_locally() {
        let auth = json!({"status":"authenticated","user":{"id":"1"}});
        let timeline_page = Page {
            extra: json!({"days":[
                {"date":"12-27","dayOfWeek":7,"isToday":false,"episodes":[
                    {"title":"昨日番剧","seasonId":11,"epId":101,"published":true,"pubTime":"12:00","pubTs":100}
                ]},
                {"date":"12-28","dayOfWeek":1,"isToday":true,"episodes":[
                    {"title":"今日番剧","seasonId":22,"epId":202,"published":true,"pubTime":"18:00","pubTs":200}
                ]}
            ]}),
            ..Page::default()
        };
        let r1 = Route::new("favorites", json!({"tab":"timeline","date":"12-27"}));
        let (_, _, s1) = mount_library(900., 800., &r1, &timeline_page, &auth, false);
        assert!(
            s1.actions
                .values()
                .any(|a| matches!(a, Action::Go(r) if r.params["videoId"] == "ep101"))
        );
        let r2 = Route::new("favorites", json!({"tab":"timeline","date":"12-28"}));
        let (_, _, s2) = mount_library(900., 800., &r2, &timeline_page, &auth, false);
        assert!(
            s2.actions
                .values()
                .any(|a| matches!(a, Action::Go(r) if r.params["videoId"] == "ep202"))
        );

        let history_page = Page {
            extra: json!({"items":[
                {"videoId":"BV1CAT","title":"猫咪日常","authorName":"A","watchedAt":1700000000,"durationMs":60000},
                {"videoId":"BV1DOG","title":"狗狗日常","authorName":"B","watchedAt":1700000001,"durationMs":60000}
            ]}),
            ..Page::default()
        };
        let hr = Route::new("history", json!({"query":"猫咪"}));
        let (_, _, hs) = mount_library(900., 800., &hr, &history_page, &auth, false);
        let vids: Vec<_> = hs
            .actions
            .values()
            .filter_map(|a| match a {
                Action::Go(r) if r.name == "detail" => r.params["videoId"].as_str(),
                _ => None,
            })
            .collect();
        assert_eq!(vids, vec!["BV1CAT"]);
    }

    #[test]
    fn cloud_split_breakpoint_matches_chrome_narrow_at_800dp() {
        let auth = json!({"status":"authenticated","user":{"id":"1"}});
        let page = Page {
            extra: json!({
                "folderId": 1001,
                "folders": [
                    {"id":1001,"title":"默认收藏夹","ownership":"created","mediaCount":1},
                    {"id":1002,"title":"音乐收藏","ownership":"created","mediaCount":2}
                ],
                "items": []
            }),
            ..Page::default()
        };
        let route = Route::new("favorites", json!({"tab":"cloud","folderId":1001}));
        let (_, _, scene) = mount_library(800., 700., &route, &page, &auth, false);
        assert!(
            !scene.actions.values().any(|a| matches!(a, Action::Back)),
            "800dp split view must not draw a duplicate back button"
        );
        assert!(
            scene
                .actions
                .values()
                .any(|a| matches!(a, Action::Replace(r) if r.name == "favorites" && r.params["folderId"] == 1002)),
            "800dp cloud rail must use Action::Replace instead of pushing onto back stack"
        );
    }
}
