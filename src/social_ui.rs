//! FollowingPageView, DynamicFeedCard, LivePageView, SpacePageView and
//! their drawers. Dimensions below are CSS border boxes at the 16px root.
//! All view state belongs to the route. The catalog owns IO and filtering.
use crate::model::{Action, Block, Button, Card, Page, Route};
use crate::ui::Ui;
use chrono::{DateTime, Local};
use regex::Regex;
use serde_json::{Value, json};
use skia_safe::{
    Color, FontStyle, Paint, PaintCap, PaintJoin, PaintStyle, Path, Rect,
    font_style::{Slant, Width},
    textlayout::{
        Paragraph, ParagraphBuilder, ParagraphStyle, PlaceholderAlignment, PlaceholderStyle,
        RectHeightStyle, RectWidthStyle, TextAlign, TextDecoration, TextStyle,
    },
};
use std::{
    collections::{BTreeSet, HashMap},
    ops::Range,
    sync::LazyLock,
};

const RATIO: f32 = 9. / 16.;
const MOBILE: f32 = 600.;
const STREAM: f32 = 736.;
const CARD_GAP: f32 = 13.59375;

fn s(v: &Value) -> &str {
    v.as_str().unwrap_or_default().trim()
}
fn n(v: &Value) -> u64 {
    v.as_u64().or_else(|| s(v).parse().ok()).unwrap_or_default()
}
fn list(v: &Value) -> &[Value] {
    v.as_array().map_or(&[], Vec::as_slice)
}
fn first<'a>(v: &'a Value, keys: &[&str]) -> &'a str {
    keys.iter()
        .map(|k| s(&v[*k]))
        .find(|t| !t.is_empty())
        .unwrap_or_default()
}
fn fallback<'a>(value: &'a str, default: &'a str) -> &'a str {
    if value.is_empty() { default } else { value }
}
fn touch(ui: &Ui<'_>) -> bool {
    ui.w <= MOBILE
        || ui.settings["coarsePointer"]
            .as_bool()
            .unwrap_or(cfg!(target_os = "android"))
}
fn signed_in(ui: &Ui<'_>) -> bool {
    ui.auth["status"] == "authenticated"
        || (ui.auth["status"].is_null() && n(&ui.auth["user"]["id"]) != 0)
}
fn go(name: &'static str, params: Value) -> Action {
    Action::Go(Route::new(name, params))
}
fn user(mid: &Value) -> Action {
    match n(mid) {
        0 => Action::None,
        mid => go("space", json!({"mid":mid})),
    }
}
fn login() -> Action {
    Action::Go(Route::root("login"))
}
fn local(params: Value) -> Action {
    Action::Run("ui.params", params)
}
fn input(label: &str, initial: &str, submit: Action) -> Action {
    Action::Input {
        label: label.into(),
        initial: initial.into(),
        submit: Box::new(submit),
    }
}
fn patch(base: &Value, changes: Value) -> Value {
    let mut result = base.as_object().cloned().unwrap_or_default();
    if let Value::Object(map) = changes {
        for (key, value) in map {
            if value.is_null() {
                result.remove(&key);
            } else {
                result.insert(key, value);
            }
        }
    }
    Value::Object(result)
}
fn filter(route: &Route, changes: Value) -> Action {
    let base = patch(
        &route.params,
        json!({"offset":null, "next":null, "cursor":null, "page":null}),
    );
    Action::Replace(Route::new(route.name, patch(&base, changes)))
}
fn groups(page: &Page) -> impl Iterator<Item = &[Button]> {
    page.blocks.iter().filter_map(|b| match b {
        Block::Buttons(v) => Some(v.as_slice()),
        _ => None,
    })
}
fn buttons(page: &Page) -> impl Iterator<Item = &Button> {
    groups(page).flatten()
}
fn cards(page: &Page) -> impl Iterator<Item = &Card> {
    page.blocks
        .iter()
        .filter_map(|b| match b {
            Block::Grid(v) => Some(v),
            _ => None,
        })
        .flatten()
}
fn count(value: &Value, compact: bool) -> String {
    let number = n(value);
    let (div, unit) = match number {
        100_000_000.. => (100_000_000., "亿"),
        10_000.. => (10_000., "万"),
        _ => return number.to_string(),
    };
    let scaled = number as f64 / div;
    let base = (scaled * 10.).floor();
    let t = base as u64 + u64::from(scaled.mul_add(10., -base) >= 0.5);
    if compact && t % 10 == 0 {
        format!("{}{unit}", t / 10)
    } else {
        format!("{}.{:01}{unit}", t / 10, t % 10)
    }
}
fn duration(ms: u64) -> String {
    let sec = ms / 1000;
    if sec >= 3600 {
        format!("{}:{:02}:{:02}", sec / 3600, sec / 60 % 60, sec % 60)
    } else {
        format!("{:02}:{:02}", sec / 60, sec % 60)
    }
}
fn seconds(v: &Value) -> i64 {
    let ts = n(v);
    (if ts > 1_000_000_000_000 {
        ts / 1000
    } else {
        ts
    }) as i64
}
fn date(v: &Value, fmt: &str) -> String {
    if n(v) == 0 {
        return String::new();
    }
    DateTime::from_timestamp(seconds(v), 0)
        .map(|time| time.with_timezone(&Local).format(fmt).to_string())
        .unwrap_or_default()
}
fn relative_time(v: &Value) -> String {
    if n(v) == 0 {
        return String::new();
    }
    let diff = Local::now().timestamp() - seconds(v);
    match diff {
        ..60 => "刚刚".into(),
        60..3600 => format!("{}分钟前", diff / 60),
        3600..86400 => format!("{}小时前", diff / 3600),
        86400..604800 => format!("{}天前", diff / 86400),
        _ => date(v, "%Y-%m-%d"),
    }
}
fn accent_ink(ui: &Ui<'_>) -> Color {
    if ui.p.dark {
        ui.p.accent
    } else {
        Color::from_rgb(189, 51, 93)
    }
}
fn live_color(ui: &Ui<'_>) -> Color {
    if ui.p.dark {
        Color::from_rgb(251, 90, 122)
    } else {
        Color::from_rgb(220, 53, 69)
    }
}
// The shared image widget fills its empty slot with p.soft. On these
// views a cover has its own well and an avatar retains its fallback
// underneath the bound image, including when image loading fails.
fn with_image_background(ui: &mut Ui<'_>, color: Color, render: impl FnOnce(&mut Ui<'_>)) {
    let saved = std::mem::replace(&mut ui.p.soft, color);
    render(ui);
    ui.p.soft = saved;
}
fn surface3(ui: &Ui<'_>) -> Color {
    ui.p.surface_elevated
}

#[derive(Clone, Copy)]
struct Area {
    x: f32,
    y: f32,
    w: f32,
}
impl Area {
    fn at(self, dx: f32, dy: f32, w: f32) -> Self {
        Self {
            x: self.x + dx,
            y: self.y + dy,
            w: w.max(0.),
        }
    }
    fn down(self, dy: f32) -> Self {
        self.at(0., dy, self.w)
    }
    fn inset(self, px: f32, py: f32) -> Self {
        self.at(px, py, self.w - 2. * px)
    }
    fn limit(self, width: f32) -> Self {
        self.inset(((self.w - width) * 0.5).max(0.), 0.)
    }
    fn hit(self, ui: &mut Ui<'_>, height: f32, action: Action) {
        if ui.pending && matches!(&action,Action::Run(method,_) if !method.starts_with("ui.")) {
            return;
        }
        if self.w > 0. && height > 0. && !matches!(action, Action::None) {
            ui.hit(self.x, self.y, self.w, height, action);
        }
    }
    fn fill(self, ui: &mut Ui<'_>, height: f32, radius: f32, color: Color) {
        if self.w > 0. && height > 0. {
            ui.rect(self.x, self.y, self.w, height, radius, color);
        }
    }
    fn edge(self, ui: &mut Ui<'_>, height: f32, radius: f32, color: Color) {
        if self.w > 0. && height > 0. {
            ui.border(self.x, self.y, self.w, height, radius, color);
        }
    }
    fn center(self, ui: &mut Ui<'_>, text: &str, height: f32, size: f32, bold: bool, color: Color) {
        if self.w > 0. && !text.is_empty() {
            ui.center(text, self.x, self.y, self.w, height, size, bold, color);
        }
    }
    fn line(
        self,
        ui: &mut Ui<'_>,
        text: &str,
        height: f32,
        size: f32,
        bold: bool,
        color: Color,
    ) -> f32 {
        let width = self.w.min(inline_width(ui, text, size, bold));
        self.at(0., 0., width)
            .center(ui, text, height, size, bold, color);
        width
    }
    fn panel(self, ui: &mut Ui<'_>, height: f32, r: f32) {
        self.shadow(ui, height, r);
        self.fill(ui, height, r, ui.p.surface);
        self.edge(ui, height, r, ui.p.line);
    }
    fn shadow(self, ui: &mut Ui<'_>, height: f32, r: f32) {
        crate::components::panel_shadow(ui, self.x, self.y, self.w, height, r, false);
    }
    fn photo(self, ui: &mut Ui<'_>, url: &str, h: f32, r: f32) {
        self.fill(ui, h, r, ui.p.soft);
        if !url.is_empty() {
            ui.image(url, self.x, self.y, self.w, h, r);
        }
        self.edge(ui, h, r, ui.p.line.with_a(20));
    }
    fn avatar(self, ui: &mut Ui<'_>, url: &str, name: &str, font: f32) {
        crate::components::avatar(
            ui,
            self.x,
            self.y,
            self.w,
            url,
            crate::components::Avatar::Creator(name, font),
        );
    }
    fn action(self, ui: &mut Ui<'_>, label: &str, h: f32, primary: bool, action: Action) {
        let p = ui.p;
        crate::components::pill(
            ui,
            Rect::from_xywh(self.x, self.y, self.w, h),
            if primary { p.cta } else { p.soft },
            (!primary).then_some(p.line),
        );
        self.center(
            ui,
            label,
            h,
            14.,
            primary,
            if primary { p.on_cta } else { p.ink },
        );
        self.hit(ui, h, action);
    }
}

// Additional Lucide glyphs not present in icons.rs, in the same 24-unit
// coordinate system. Standard icons delegate directly to ui.icon().
fn glyph(ui: &mut Ui<'_>, name: &str, x: f32, y: f32, size: f32, color: Color) {
    let delegate = match name {
        "like" => Some("thumb-up"),
        "queue" => Some("list-plus"),
        "photo-prev" => Some("chevron-left"),
        "photo-next" => Some("chevron"),
        "user-plus" | "user-check" | "heart" | "smile" | "send" | "down" | "up" => Some(name),
        _ => None,
    };
    if let Some(icon) = delegate {
        ui.icon(icon, x, y, size, color);
        return;
    }
    let path = match name {
        "users" => {
            "M16 21v-2a4 4 0 0 0-4-4H6a4 4 0 0 0-4 4v2 M16 3.128a4 4 0 0 1 0 7.744 M22 21v-2a4 4 0 0 0-3-3.87 M13 7a4 4 0 1 1-8 0a4 4 0 1 1 8 0"
        }
        "liked" => {
            "M15 5.88 14 10h5.83a2 2 0 0 1 1.92 2.56l-2.33 8A2 2 0 0 1 17.5 22H4a2 2 0 0 1-2-2v-8a2 2 0 0 1 2-2h2.76a2 2 0 0 0 1.79-1.11L12 2a3.13 3.13 0 0 1 3 3.88Z M7 10v12"
        }
        "comment" => {
            "M22 17a2 2 0 0 1-2 2H6.828a2 2 0 0 0-1.414.586l-2.202 2.202A.71.71 0 0 1 2 21.286V5a2 2 0 0 1 2-2h16a2 2 0 0 1 2 2z"
        }
        "repost" => {
            "M2 9l3-3 3 3 M13 18H7a2 2 0 0 1-2-2V6 M22 15l-3 3-3-3 M11 6h6a2 2 0 0 1 2 2v10"
        }
        "article" => {
            "M6 22a2 2 0 0 1-2-2V4a2 2 0 0 1 2-2h8a2.4 2.4 0 0 1 1.704.706l3.588 3.588A2.4 2.4 0 0 1 20 8v12a2 2 0 0 1-2 2z M14 2v5a1 1 0 0 0 1 1h5 M10 9H8 M16 13H8 M16 17H8"
        }
        "groups" => {
            "M10.3 20H4a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2h3.98a2 2 0 0 1 1.69.9l.66 1.2A2 2 0 0 0 12 6h8a2 2 0 0 1 2 2v3.3 M14.305 19.53l.923-.382 M15.228 16.852l-.923-.383 M16.852 15.228l-.383-.923 M16.852 20.772l-.383.924 M19.148 15.228l.383-.923 M19.53 21.696l-.382-.924 M20.772 16.852l.924-.383 M20.772 19.148l.924.383 M21 18a3 3 0 1 1-6 0a3 3 0 1 1 6 0"
        }
        "lock" => {
            "M7 11V7a5 5 0 0 1 10 0v4 M5 11h14a2 2 0 0 1 2 2v7a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2v-7a2 2 0 0 1 2-2Z"
        }
        "photo-zoom" => "M21 21l-4.34-4.34 M18 10a8 8 0 1 1-16 0 8 8 0 1 1 16 0 M10 7v6 M7 10h6",
        "photo-restore" => "M21 21l-4.34-4.34 M18 10a8 8 0 1 1-16 0 8 8 0 1 1 16 0 M7 10h6",
        "arrow-down" => "M12 5v14 M19 12l-7 7-7-7",
        "send-diagonal" => {
            "M14.536 21.686a.5.5 0 0 0 .937-.024l6.5-19a.496.496 0 0 0-.635-.635l-19 6.5a.5.5 0 0 0-.024.937l7.93 3.178a2 2 0 0 1 1.114 1.114z M21.854 2.147l-10.94 10.939"
        }
        _ => {
            ui.icon(name, x, y, size, color);
            return;
        }
    };
    ui.paint(x, y, size, size, |canvas| {
        if let Some(path) = Path::from_svg(path) {
            let mut paint = Paint::default();
            paint
                .set_anti_alias(true)
                .set_color(color)
                .set_style(if name == "liked" {
                    PaintStyle::StrokeAndFill
                } else {
                    PaintStyle::Stroke
                })
                .set_stroke_width(if name.starts_with("photo-") { 2. } else { 1.5 })
                .set_stroke_cap(PaintCap::Round)
                .set_stroke_join(PaintJoin::Round);
            canvas.save();
            canvas.scale((size / 24., size / 24.));
            canvas.draw_path(&path, &paint);
            canvas.restore();
        }
    });
}

fn font(size: f32, leading: f32, weight: i32, color: Color) -> TextStyle {
    let mut style = TextStyle::new();
    style
        .set_font_families(crate::ui::FONT_FAMILIES)
        .set_locale("zh-CN")
        .set_font_style(FontStyle::new(weight.into(), Width::NORMAL, Slant::Upright))
        .set_font_size(size)
        .set_height(leading)
        .set_half_leading(true)
        .set_height_override(true)
        .set_color(color);
    style
}
fn paragraph_style(style: &TextStyle, limit: Option<usize>) -> ParagraphStyle {
    let mut p = ParagraphStyle::new();
    p.set_text_style(style)
        .set_max_lines(limit)
        .set_apply_rounding_hack(false);
    if limit.is_some() {
        p.set_ellipsis("…");
    }
    p
}
// Blink accumulates subpixel advances. Rounding every label to a whole
// pixel before adding pill padding visibly displaces the last few tabs.
fn inline_width(ui: &Ui<'_>, text: &str, size: f32, bold: bool) -> f32 {
    if text.is_empty() {
        return 0.;
    }
    let style = paragraph_style(
        &font(size, 1.45, if bold { 600 } else { 400 }, ui.p.ink),
        Some(1),
    );
    let mut para = ParagraphBuilder::new(&style, ui.fonts.clone())
        .add_text(text)
        .build();
    para.layout(1e6);
    (para.longest_line() * 64.).ceil() / 64.
}
fn css_line(size: f32, leading: f32) -> f32 {
    // Font-size and line-height are quantized separately in the original
    // layout. Use measured line boxes for repeated feed and profile rows.
    match (size, leading) {
        (14.4, 1.65) => 23.765625,
        (14.08, 1.45) => 20.40625,
        (12.16, 1.5) => 18.234375,
        (13.44, 1.55) => 20.828125,
        (12., 1.35) => 16.1875,
        _ => (size * leading * 64.).round() / 64.,
    }
}
struct CopyBlock {
    para: Paragraph,
    height: f32,
}
impl CopyBlock {
    fn new(
        ui: &Ui<'_>,
        text: &str,
        w: f32,
        size: f32,
        leading: f32,
        weight: i32,
        color: Color,
        limit: Option<usize>,
    ) -> Self {
        let style = paragraph_style(&font(size, leading, weight, color), limit);
        Self::styled(ui, text, w, size, leading, &style)
    }
    fn styled(
        ui: &Ui<'_>,
        text: &str,
        w: f32,
        size: f32,
        leading: f32,
        style: &ParagraphStyle,
    ) -> Self {
        let mut para = ParagraphBuilder::new(style, ui.fonts.clone())
            .add_text(text)
            .build();
        para.layout(w.max(1.));
        let height = if text.is_empty() {
            0.
        } else {
            para.line_number() as f32 * css_line(size, leading)
        };
        Self { para, height }
    }
    fn draw(&self, ui: &mut Ui<'_>, a: Area) {
        if self.height > 0. && a.w > 0. {
            ui.paint(a.x, a.y, a.w, self.height, |c| {
                self.para
                    .paint(c, (0., (self.height - self.para.height()) * 0.5))
            });
        }
    }
}

// The room and drawer have independent scroll frames. Initial request
// failures arrive as a single text block outside the normal page renderer.
fn initial_error(ui: &mut Ui<'_>, page: &Page, a: Area) -> Option<f32> {
    let [Block::Text(message)] = page.blocks.as_slice() else {
        return None;
    };
    if ui.loading || page.extra.is_object() {
        return None;
    }
    let b = a.limit(448.).down(12.);
    b.panel(ui, 148., 16.);
    b.down(12.).center(ui, "加载失败", 32., 16., true, ui.p.ink);
    ui.text(
        message,
        b.x + 18.,
        b.y + 44.,
        (b.w - 36.).max(1.),
        13.,
        false,
        ui.p.muted,
        2,
    );
    b.limit(88.)
        .down(94.)
        .action(ui, "重试", 38., true, Action::Refresh);
    Some(172.)
}
fn error_blocks(ui: &mut Ui<'_>, page: &Page, a: Area) -> f32 {
    let mut h = 0.;
    for b in &page.blocks {
        if matches!(
            b,
            Block::Row {
                action: Action::Refresh,
                ..
            }
        ) {
            h += ui.block(b, a.x, a.y + h, a.w);
        }
    }
    h
}
fn empty(ui: &mut Ui<'_>, a: Area, label: &str) -> f32 {
    a.center(ui, label, 224., 14., false, ui.p.muted);
    224.
}
fn login_gate(ui: &mut Ui<'_>, a: Area, live: bool) -> f32 {
    let bh = if touch(ui) { 44. } else { 36. };
    if live {
        let height = 32. + 16. + 21. + 16. + bh + 66.;
        let total = (ui.h * 0.46).max(height + 48.);
        let b = a.limit(384.).down((total - height) * 0.5);
        b.panel(ui, height, 16.);
        ui.icon("live", b.x + b.w * 0.5 - 16., b.y + 33., 32., ui.p.muted);
        b.down(81.).center(
            ui,
            "登录后查看关注的开播主播",
            21.,
            14.,
            false,
            ui.p.secondary,
        );
        b.down(118.)
            .limit(76.)
            .action(ui, "去登录", bh, true, login());
        total
    } else {
        let h = 32. + 24. + 20.640625 + bh + CARD_GAP * 3.;
        let total = (ui.h * 0.5).max(h + 64.);
        let b = a.down((total - h) * 0.5);
        glyph(ui, "users", b.x + b.w * 0.5 - 16., b.y, 32., ui.p.muted);
        b.down(32. + CARD_GAP)
            .center(ui, "登录后查看关注动态", 24., 16., true, ui.p.ink);
        b.down(56. + CARD_GAP * 2.).center(
            ui,
            "登录后查看关注 UP 主的最新投稿",
            20.64,
            13.76,
            false,
            ui.p.muted,
        );
        b.down(h - bh)
            .limit(76.)
            .action(ui, "去登录", bh, true, login());
        total
    }
}

fn rail_fades(ui: &mut Ui<'_>, a: Area, h: f32, offset: f32, total: f32, id: &str) {
    let left = offset > 1.;
    let right = total - offset - a.w > 1.;
    let fw = a.w.min(if left && right { 20. } else { 24. });
    let color = if id == "comments.packages" {
        ui.p.surface
    } else {
        ui.p.bg
    };
    if left {
        crate::components::fade_edge(ui, a.x, a.y, fw, h, color, true);
    }
    if right {
        crate::components::fade_edge(ui, a.x + a.w - fw, a.y, fw, h, color, false);
    }
}

fn pill_strip_buttons(
    ui: &mut Ui<'_>,
    a: Area,
    key: &'static str,
    h: f32,
    font_size: f32,
    items: &[Button],
) -> f32 {
    let entries: Vec<_> = items
        .iter()
        .map(|b| crate::tabs::Entry::new(&b.label, b.active, b.action.clone()))
        .collect();
    crate::tabs::pill_strip(ui, key, key, a.x, a.y, a.w, h, &entries, font_size)
}

fn skeleton_lines(ui: &mut Ui<'_>, a: Area, lines: usize) -> f32 {
    for i in 0..lines {
        a.at(
            0.,
            i as f32 * 23.2,
            if i + 1 == lines { a.w * 0.65 } else { a.w },
        )
        .fill(ui, 12.8, 6., ui.p.soft);
    }
    lines as f32 * 23.2 - 10.4
}
fn grid_layout(view: f32, w: f32, min: f32, gap: f32) -> (usize, f32) {
    if view <= MOBILE {
        return (1, w);
    }
    let cols = ((w + gap) / (min + gap)).floor().max(1.);
    (cols as usize, (w + gap) / cols - gap)
}
fn folder_skeleton(ui: &mut Ui<'_>, a: Area, count: usize) -> f32 {
    let mobile = ui.w <= MOBILE;
    let gap = 18.;
    let (columns, cell) = grid_layout(ui.w, a.w, 244., gap);
    let total = count.max(columns).div_ceil(columns) * columns;
    let cw = if mobile {
        if ui.w <= 360. { 104. } else { 120. }
    } else {
        cell
    };
    let ch = cw * RATIO;
    let row_h = if mobile { ch.max(66.) } else { ch + 74. };
    let row_gap = if mobile { 16. } else { 24. };
    let step = row_h + row_gap;
    for i in 0..total {
        let b = a.at(
            (i % columns) as f32 * (cell + gap),
            (i / columns) as f32 * step,
            cell,
        );
        b.at(0., 0., cw)
            .fill(ui, ch, if mobile { 10. } else { 12. }, ui.p.soft);
        let text = if mobile {
            b.at(cw + 12., 0., (cell - cw - 12.).max(0.))
        } else {
            b.down(ch + 9.6)
        };
        text.fill(ui, 13.5, 6., ui.p.soft);
        text.at(0., 21., text.w * 0.62).fill(ui, 12., 6., ui.p.soft);
        text.at(0., 43., text.w * 0.42)
            .fill(ui, 11., 5.5, ui.p.soft);
    }
    (total / columns) as f32 * step
}
fn live_room_skeleton(ui: &mut Ui<'_>, a: Area, count: usize) -> f32 {
    let mobile = ui.w <= MOBILE;
    let gap = 18.;
    let (columns, cell) = grid_layout(ui.w, a.w, 248., gap);
    let total = count.max(columns).div_ceil(columns) * columns;
    let (cw, cgap, radius) = if !mobile {
        (cell, 10., 12.)
    } else if ui.w <= 360. {
        (104., 10., 8.)
    } else {
        (120., 12., 8.)
    };
    let ch = cw * RATIO;
    // Match loaded room_card height: 2-line title + anchor + live status row.
    let text_h = 39.2 + 4. + (if mobile { 16.2 } else { 17.55 }) + 4. + 16.2;
    let row_h = if mobile {
        ch.max(text_h)
    } else {
        ch + cgap + text_h + 10.
    };
    let row_gap = if mobile { 14. } else { 24. };
    let step = row_h + row_gap;
    for i in 0..total {
        let b = a.at(
            (i % columns) as f32 * (cell + gap),
            (i / columns) as f32 * step,
            cell,
        );
        b.at(0., 0., cw).fill(ui, ch, radius, ui.p.soft);
        let text = if mobile {
            b.at(cw + cgap, 0., (cell - cw - cgap).max(0.))
        } else {
            b.down(ch + cgap)
        };
        text.at(0., 2., text.w).fill(ui, 13., 6., ui.p.soft);
        text.at(0., 21., text.w * 0.72).fill(ui, 13., 6., ui.p.soft);
        text.at(0., 44., text.w * 0.45)
            .fill(ui, 11.5, 5.5, ui.p.soft);
        text.at(0., 64., text.w * 0.58)
            .fill(ui, 11., 5.5, ui.p.soft);
    }
    (total / columns) as f32 * step
}

// Inline content is laid out in one SkParagraph. Links use its actual UTF-16
// glyph boxes and emoji use placeholders, so wrapping doesn't move hit regions.
enum Inline {
    Emote(String, f32),
    Jump(String, Action, f32),
}
struct Rich {
    body: CopyBlock,
    links: Vec<(Range<usize>, Action)>,
    inline: Vec<Inline>,
}
#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Dynamic,
    Original,
    Article,
    Comment,
    Reply,
}

static TOKENS: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
    r#"(?i:https?)://[^\s\x{3000}-\x{303F}\x{4E00}-\x{9FFF}\x{FF00}-\x{FFEF}<>"'“”‘’]+|\[[^\[\]\r\n]+\]|BV1[0-9A-Za-z]{9}|(?i:av)[1-9][0-9]{3,11}|@[^\s@:：,，.。!！?？;；()（）\[\]【】<>"']+|[0-9]{1,3}[:：][0-9]{2}(?:[:：][0-9]{2})?"#
).expect("rich text tokens")
});
static BILI_LINK: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
    r"(?i)^https://(?:(?:www|m)\.)?bilibili\.com/(?:video/(BV1[0-9a-z]{9}|av[1-9][0-9]{3,11})|bangumi/play/((?:ep|ss)[1-9][0-9]*))(?:[/#?]|$)"
).expect("video links")
});

// Never expose a NativeHost media capability to the clipboard. Only the
// image loader may consume its loopback URL.
fn public_link(raw: &str) -> Option<reqwest::Url> {
    if raw.contains('\\') || raw.chars().any(char::is_control) {
        return None;
    }
    let url = reqwest::Url::parse(raw).ok()?;
    let host = url.host_str()?.trim_end_matches('.');
    if !matches!(url.scheme(), "https" | "http")
        || !url.username().is_empty()
        || url.password().is_some()
        || host == "localhost"
        || host.ends_with(".localhost")
        || host
            .trim_matches(['[', ']'])
            .parse::<std::net::IpAddr>()
            .map(|ip| ip.to_canonical())
            .is_ok_and(|ip| ip.is_loopback() || ip.is_unspecified())
    {
        return None;
    }
    Some(url)
}
fn copy_link(label: &str, url: &str) -> Button {
    Button::new(label, Action::Run("ui.copy", json!({"text":url})))
}
fn external_link(raw: &str) -> Action {
    let Some(url) = public_link(raw) else {
        return Action::None;
    };
    let host = url.host_str().unwrap_or_default();
    // Keep this in sync with the desktop and Android external open handlers.
    if url.scheme() == "https"
        && url.port().is_none()
        && (matches!(host, "bilibili.com" | "b23.tv" | "www.b23.tv")
            || host.ends_with(".bilibili.com"))
    {
        Action::Run("ui.openUrl", json!({"url":url.as_str()}))
    } else {
        Action::Menu(vec![copy_link("复制链接", raw)])
    }
}

fn timestamp(value: &str) -> Option<u64> {
    let mut parts = value.split([':', '：']).map(|t| t.parse::<u64>().ok());
    let a = parts.next()??;
    let b = parts.next()??;
    if b >= 60 {
        return None;
    }
    let mut sec = a * 60 + b;
    if let Some(c) = parts.next() {
        let c = c?;
        if a >= 100 || c >= 60 {
            return None;
        }
        sec = sec * 60 + c;
    }
    Some(sec * 1000)
}
fn normalized_id(value: &str) -> String {
    if value.starts_with("BV")
        || value.starts_with("bv")
        || value.starts_with("Bv")
        || value.starts_with("bV")
    {
        format!("BV{}", &value[2..])
    } else {
        value.to_ascii_lowercase()
    }
}
impl Rich {
    fn layout(ui: &mut Ui<'_>, v: &Value, kind: Kind, w: f32, limit: Option<usize>) -> Self {
        let p = ui.p;
        let comment = matches!(kind, Kind::Comment | Kind::Reply);
        let key = if comment { "message" } else { "text" };
        let text = v[key].as_str().unwrap_or_default();
        let (size, leading, color) = match kind {
            Kind::Dynamic => (14.4, 1.65, p.ink),
            Kind::Original => (13.44, 1.55, p.ink),
            Kind::Article => (if ui.w <= 360. { 14. } else { 15. }, 1.7, p.ink),
            Kind::Comment => (13.5, 1.58, p.ink),
            Kind::Reply => (13., 1.58, p.secondary),
        };
        let style = paragraph_style(&font(size, leading, 400, color), limit);
        let mut builder = ParagraphBuilder::new(&style, ui.fonts.clone());
        let mut inline = Vec::new();
        let mut links = Vec::new();
        let mut start = 0;
        let mut units = 0;
        let word = |c: char| c.is_ascii_alphanumeric() || c == '_';
        for hit in TOKENS.find_iter(text) {
            if hit.start() < start {
                continue;
            }
            let raw = hit.as_str();
            let left = text[..hit.start()].chars().next_back();
            let right = text[hit.end()..].chars().next();
            if !raw.starts_with('[') && left.is_some_and(word) {
                continue;
            }
            let is_url = raw.to_ascii_lowercase().starts_with("http");
            let mut label = if is_url {
                raw.trim_end_matches(['.', ',', ';', ':', '!', '?', ']'])
            } else {
                raw
            };
            if is_url {
                let surplus = label
                    .matches(')')
                    .count()
                    .saturating_sub(label.matches('(').count());
                let trailing = label.len() - label.trim_end_matches(')').len();
                label = &label[..label.len() - surplus.min(trailing)];
            }
            let mut end = hit.start() + label.len();
            let mut action = Action::None;
            let mut color = if kind == Kind::Article {
                p.secondary
            } else {
                accent_ink(ui)
            };
            let mut weight = 500;
            let mut jump = false;
            let mut image = None;
            let link_id;
            if raw.starts_with('[') {
                let Some(emote) = list(&v["emotes"])
                    .iter()
                    .find(|e| e["text"] == raw)
                    .or_else(|| v["emotes"].get(raw))
                else {
                    continue;
                };
                let url = s(&emote["url"]);
                if url.is_empty() || ui.image_failed(url) {
                    continue;
                }
                let side = match (comment, n(&emote["size"]) == 2) {
                    (true, true) => size * 2.35,
                    (true, false) => size * 1.35,
                    (false, true) => 40.,
                    (false, false) => size * 1.25,
                };
                image = Some((url, side));
            } else if raw.starts_with('@') {
                if let Some((name, mid)) = v["mentions"].as_object().and_then(|map| {
                    map.iter()
                        .filter(|(name, mid)| {
                            let tail = &text[hit.start() + 1..];
                            n(mid) > 0
                                && !name.is_empty()
                                && tail.starts_with(name.as_str())
                                && !(name.chars().next_back().is_some_and(word)
                                    && tail[name.len()..].chars().next().is_some_and(word))
                        })
                        .max_by_key(|(name, _)| name.len())
                }) {
                    end = hit.start() + 1 + name.len();
                    label = &text[hit.start()..end];
                    action = user(mid);
                } else if comment {
                    color = p.ink;
                }
                if comment {
                    weight = 550;
                }
            } else if raw.starts_with(|c: char| c.is_ascii_digit()) {
                if !comment
                    || left.is_some_and(|c| matches!(c, '.' | '/'))
                    || right.is_some_and(|c| word(c) || c == '.')
                {
                    continue;
                }
                if left.is_some_and(|c| matches!(c, ':' | '：'))
                    && text[..hit.start()]
                        .chars()
                        .rev()
                        .nth(1)
                        .is_some_and(|c| c.is_ascii_digit())
                {
                    continue;
                }
                if right.is_some_and(|c| matches!(c, ':' | '：'))
                    && text[hit.end()..]
                        .chars()
                        .nth(1)
                        .is_some_and(|c| c.is_ascii_digit())
                {
                    continue;
                }
                let Some(ms) = timestamp(raw) else {
                    continue;
                };
                let params = &ui.route.params;
                let vid = s(&params["videoId"]);
                let aid = n(&params["aid"]);
                let vid = if !vid.is_empty() {
                    vid.to_owned()
                } else if aid > 0 {
                    format!("av{aid}")
                } else if n(&params["replyType"]) == 1 && n(&params["oidStr"]) > 0 {
                    format!("av{}", n(&params["oidStr"]))
                } else {
                    continue;
                };
                action = go(
                    "detail",
                    json!({"videoId":vid,"startMs":ms,"partId":params["partId"]}),
                );
                jump = true;
            } else if is_url && !BILI_LINK.is_match(label) {
                action = external_link(label);
                if action == Action::None
                    || (comment && matches!(action, Action::Run("ui.openUrl", _)))
                {
                    continue;
                }
                weight = 400;
            } else {
                if !is_url && right.is_some_and(word) {
                    continue;
                }
                if let Some(caps) = BILI_LINK.captures(label)
                    && let Some(part) = caps.get(1).or_else(|| caps.get(2))
                {
                    link_id = normalized_id(part.as_str());
                    label = &link_id;
                }
                action = go("detail", json!({"videoId":normalized_id(label)}));
                jump = comment;
                if kind == Kind::Article {
                    color = p.ink;
                    weight = 550;
                } else if !comment {
                    weight = 400;
                }
            }
            let prefix = &text[start..hit.start()];
            builder.add_text(prefix);
            units += prefix.encode_utf16().count();
            if let Some((url, side)) = image {
                let pad = size
                    * if comment && side > size * 2. {
                        0.14
                    } else {
                        0.08
                    };
                builder.add_placeholder(&PlaceholderStyle {
                    width: side + 2. * pad,
                    height: side,
                    alignment: PlaceholderAlignment::Middle,
                    ..Default::default()
                });
                inline.push(Inline::Emote(url.to_string(), side));
                units += 1;
            } else if jump {
                let font = size * 0.82;
                let width = inline_width(ui, label, font, false) + 12.16;
                builder.add_placeholder(&PlaceholderStyle {
                    width: width + size * 0.2,
                    height: 22.4,
                    alignment: PlaceholderAlignment::Middle,
                    ..Default::default()
                });
                inline.push(Inline::Jump(label.into(), action, font));
                units += 1;
            } else {
                let mut span = font(size, leading, weight, color);
                if !comment && !matches!(action, Action::None) {
                    span.set_decoration_type(TextDecoration::UNDERLINE);
                    span.set_decoration_color(color);
                }
                builder.push_style(&span).add_text(label).pop();
                let next = units + label.encode_utf16().count();
                if !matches!(action, Action::None) {
                    links.push((units..next, action));
                }
                units = next;
            }
            start = end;
        }
        builder.add_text(&text[start..]);
        let mut para = builder.build();
        para.layout(w.max(1.));
        let inline_grows = inline.iter().any(|x| {
            matches!(x, Inline::Jump(..)) || matches!(x,Inline::Emote(_,d) if *d>size*leading)
        });
        let height = if text.is_empty() {
            0.
        } else if inline_grows {
            para.height()
        } else {
            para.line_number() as f32 * css_line(size, leading)
        };
        Self {
            body: CopyBlock { para, height },
            links,
            inline,
        }
    }
    fn draw(&self, ui: &mut Ui<'_>, a: Area) {
        self.body.draw(ui, a);
        let para = &self.body.para;
        let top = a.y + (self.body.height - para.height()) * 0.5;
        for (range, action) in &self.links {
            for tb in para.get_rects_for_range(
                range.clone(),
                RectHeightStyle::Tight,
                RectWidthStyle::Tight,
            ) {
                let r = tb.rect;
                ui.hit(
                    a.x + r.left,
                    top + r.top,
                    r.width(),
                    r.height(),
                    action.clone(),
                );
            }
        }
        if self.inline.is_empty() {
            return;
        }
        for (item, tb) in self.inline.iter().zip(para.get_rects_for_placeholders()) {
            let r = tb.rect;
            if r.width() <= 0. {
                continue;
            }
            match item {
                Inline::Emote(url, d) => ui.emote_image(
                    url,
                    a.x + r.center_x() - d / 2.,
                    top + r.center_y() - d / 2.,
                    *d,
                    *d,
                    0.,
                ),
                Inline::Jump(label, action, size) => {
                    let pad = size / 8.2;
                    let b = Area {
                        x: a.x + r.left + pad,
                        y: top + r.top,
                        w: r.width() - 2. * pad,
                    };
                    b.fill(ui, r.height(), 6., ui.p.soft);
                    b.center(ui, label, r.height(), *size, false, ui.p.ink);
                    b.hit(ui, r.height(), action.clone());
                }
            }
        }
    }
}

fn clip(v: &Value) -> Card {
    let id = first(v, &["bvid", "id", "videoId"]);
    let mut params = json!({"videoId":id,"authorId":v["authorId"],"tile":v});
    if !s(&v["partId"]).is_empty() {
        params["partId"] = v["partId"].clone();
    }
    Card {
        title: fallback(s(&v["title"]), id).to_owned(),
        meta: s(&v["creator"]).to_owned(),
        cover: first(v, &["coverResourceId", "coverUrl"]).to_owned(),
        badge: duration(n(&v["durationMs"])),
        action: if id.is_empty() {
            Action::None
        } else {
            go("detail", params)
        },
    }
}
fn image_url(image: &Value) -> &str {
    if image.is_string() {
        s(image)
    } else {
        s(&image["url"])
    }
}

// The watch view may pass one URL. Dynamic, article and comment thumbnails
// share the URL list contract and keep per-slide metadata in the same order.
fn image_link(images: &[Value], selected: usize, dynamic_id: &Value) -> Action {
    let Some(item) = images.get(selected) else {
        return Action::None;
    };
    let url = image_url(item);
    if url.is_empty() {
        return Action::None;
    }
    let mut urls = Vec::new();
    let mut meta = Vec::new();
    let mut index = 0;
    for (i, v) in images.iter().enumerate() {
        let src = image_url(v);
        if src.is_empty() {
            continue;
        }
        if i == selected {
            index = urls.len();
        }
        urls.push(src);
        if v.is_object() {
            meta.push(json!({"caption":v["caption"],"width":v["width"],"height":v["height"],"originalUrl":v["originalUrl"]}));
        } else {
            meta.push(Value::Null);
        }
    }
    let mut params = json!({"url":url,"caption":item["caption"],"images":urls,"index":index});
    if meta.iter().any(Value::is_object) {
        params["imageMeta"] = Value::Array(meta);
    }
    if n(dynamic_id) > 0 {
        params["dynamicId"] = dynamic_id.clone();
    }
    go("image", params)
}

#[derive(Clone, Copy)]
struct Photo<'a> {
    url: &'a str,
    caption: &'a str,
    original: &'a str,
    size: [f32; 2],
}
impl<'a> Photo<'a> {
    fn new(url: &'a str, meta: &'a Value) -> Self {
        Self {
            url,
            caption: s(&meta["caption"]),
            original: s(&meta["originalUrl"]),
            size: [n(&meta["width"]) as f32, n(&meta["height"]) as f32],
        }
    }
}

struct Lightbox<'a> {
    photos: Vec<Photo<'a>>,
    index: usize,
    zoomed: bool,
    dynamic_id: u64,
}
impl<'a> Lightbox<'a> {
    fn new(params: &'a Value) -> Option<Self> {
        let url = s(&params["url"]);
        let mut photos: Vec<_> = list(&params["images"])
            .iter()
            .enumerate()
            .filter_map(|(i, v)| {
                let src = image_url(v);
                if src.is_empty() {
                    return None;
                }
                let meta = if v.is_object() {
                    v
                } else {
                    &params["imageMeta"][i]
                };
                Some(Photo::new(src, meta))
            })
            .collect();
        if photos.is_empty() {
            if url.is_empty() {
                return None;
            }
            photos.push(Photo::new(url, params));
        }
        let index = if params["index"].is_null() {
            photos.iter().position(|p| p.url == url).unwrap_or(0)
        } else {
            n(&params["index"]).min((photos.len() - 1) as u64) as usize
        };
        let photo = &mut photos[index];
        if photo.url == url {
            photo.caption = fallback(photo.caption, s(&params["caption"]));
            photo.original = fallback(photo.original, s(&params["originalUrl"]));
        }
        Some(Self {
            photos,
            index,
            zoomed: params["zoomed"] == true,
            dynamic_id: n(&params["dynamicId"]),
        })
    }
    fn current(&self) -> Photo<'a> {
        self.photos[self.index]
    }
    fn step(&self, delta: isize) -> Action {
        let Some(index) = self.index.checked_add_signed(delta) else {
            return Action::None;
        };
        let Some(photo) = self.photos.get(index) else {
            return Action::None;
        };
        local(
            json!({"index":index,"url":photo.url,"caption":photo.caption,
            "originalUrl":photo.original,"zoomed":false}),
        )
    }
    fn links(&self) -> Vec<Button> {
        let photo = self.current();
        let mut links = Vec::new();
        if let Some(url) = [photo.original, photo.url]
            .into_iter()
            .find(|s| public_link(s).is_some())
        {
            links.push(copy_link("复制原图链接", url));
        }
        // NativeHost normally supplies only a loopback resource. A dynamic
        // can still be shared via its public permalink in that case.
        if self.dynamic_id != 0 {
            links.push(copy_link(
                "复制动态链接",
                &format!("https://t.bilibili.com/{}", self.dynamic_id),
            ));
        }
        links
    }
}

// The shell can use the same bounded actions for arrow keys or a horizontal
// swipe. Changing slides never pushes a route or re-fetches the post.
pub fn image_step(route: &Route, delta: isize) -> Action {
    if route.name != "image" || !matches!(delta, -1 | 1) {
        return Action::None;
    }
    Lightbox::new(&route.params).map_or(Action::None, |gallery| gallery.step(delta))
}
pub fn image_zoom(route: &Route) -> Action {
    if route.name != "image" {
        return Action::None;
    }
    local(json!({"zoomed":route.params["zoomed"]!=true}))
}

fn comment_link(v: &Value, article: bool) -> Action {
    let video = &v["video"];
    let id = first(video, &["bvid", "id", "videoId"]);
    let kind = s(&v["kind"]);
    let ty = n(&v["commentType"]);
    if kind == "av" && matches!(ty, 0 | 1) && !id.is_empty() {
        return go(
            "detail",
            json!({"videoId":id,"tab":"comments","tile":video,"authorId":video["authorId"]}),
        );
    }
    let auto = (article || matches!(kind, "word" | "forward")) && n(&v["id"]) > 0;
    let oid = fallback(s(&v["commentIdStr"]), if auto { s(&v["id"]) } else { "" });
    let ty = if ty == 0 && auto { 17 } else { ty };
    if !oid.is_empty() && ty > 0 {
        go(
            "comments",
            json!({"oidStr":oid,"replyType":ty,"authorMid":v["authorMid"],"commentCount":v["commentCount"]}),
        )
    } else if n(&video["aid"]) > 0 {
        go("comments", json!({"aid":video["aid"],"videoId":id}))
    } else {
        Action::None
    }
}

struct Attachment {
    card: Card,
    title: CopyBlock,
    meta: CopyBlock,
    live: Option<bool>,
    video: bool,
    nested: bool,
    stacked: bool,
    cw: f32,
    pad: f32,
    gap: f32,
    height: f32,
}
impl Attachment {
    fn new(ui: &Ui<'_>, v: &Value, key: &str, w: f32, nested: bool) -> Self {
        let video = key == "video";
        let stacked = video && ui.w <= 480.;
        let mut live = None;
        let mut meta = Vec::new();
        let card = if video {
            if n(&v["durationMs"]) > 0 {
                meta.push(duration(n(&v["durationMs"])));
            }
            if n(&v["playCount"]) > 0 {
                meta.push(format!("{}播放", count(&v["playCount"], true)));
            }
            if n(&v["danmakuCount"]) > 0 {
                meta.push(format!("{}弹幕", count(&v["danmakuCount"], true)));
            }
            clip(v)
        } else {
            let action = if key == "live" {
                let on = n(&v["liveStatus"]) == 1;
                live = Some(on);
                meta.push(if on { "直播中" } else { "已下播" }.into());
                if !s(&v["areaName"]).is_empty() {
                    meta.push(s(&v["areaName"]).into());
                }
                if on {
                    let watched = s(&v["watchedText"]);
                    if !watched.is_empty() {
                        meta.push(watched.to_owned());
                    } else if n(&v["online"]) > 0 {
                        meta.push(format!("{}人气", count(&v["online"], true)));
                    }
                }
                go("live", json!({"roomId":v["roomId"]}))
            } else {
                meta.push(fallback(s(&v["badge"]), "番剧").into());
                for k in ["playText", "durationText"] {
                    if !s(&v[k]).is_empty() {
                        meta.push(s(&v[k]).into());
                    }
                }
                let ep = n(&v["epId"]);
                let season = n(&v["seasonId"]);
                let id = if ep > 0 {
                    format!("ep{ep}")
                } else {
                    format!("ss{season}")
                };
                if ep == 0 && season == 0 {
                    Action::None
                } else {
                    go(
                        "detail",
                        json!({"videoId":id,"tile":{"title":v["title"],"creator":v["badge"],"coverResourceId":v["coverUrl"]}}),
                    )
                }
            };
            Card {
                title: s(&v["title"]).into(),
                meta: String::new(),
                cover: first(v, &["coverUrl", "coverResourceId"]).into(),
                badge: String::new(),
                action,
            }
        };
        let (pad, gap, cw) = if stacked {
            (11., 8.796875, w - 22.)
        } else if video {
            (11., 13.59375, 216.)
        } else if ui.w <= 360. {
            if nested {
                (8.2, 8., 84.)
            } else {
                (8.2, 8.8, 96.)
            }
        } else if ui.w <= 480. {
            if nested {
                (8.2, 8.8, 96.)
            } else {
                (9., 10.4, 108.)
            }
        } else {
            (10.6, 13.6, if nested { 136. } else { 160. })
        };
        let cw = cw.min(w - 2. * pad).max(1.);
        let tw =
            (w - 2. * pad - if stacked { 0. } else { cw + gap } - if video { 4. } else { 3.2 })
                .max(1.);
        let title = CopyBlock::new(
            ui,
            &card.title,
            tw,
            if video {
                14.08
            } else if ui.w <= 360. {
                13.2
            } else {
                14.
            },
            1.45,
            550,
            ui.p.ink,
            Some(2),
        );
        let meta = CopyBlock::new(
            ui,
            &meta.join(" · "),
            tw - if live.is_some() { 11.6 } else { 0. },
            if video { 12.16 } else { 12. },
            if video { 1.5 } else { 1.4 },
            400,
            ui.p.muted,
            None,
        );
        let text_h = title.height
            + if meta.height > 0. {
                5.59375 + meta.height
            } else {
                0.
            };
        let height = pad * 2.
            + if stacked {
                cw * RATIO + gap + text_h
            } else {
                (cw * RATIO).max(text_h)
            };
        Self {
            card,
            title,
            meta,
            live,
            video,
            nested,
            stacked,
            cw,
            pad,
            gap,
            height,
        }
    }
    fn draw(&self, ui: &mut Ui<'_>, a: Area) {
        let p = ui.p;
        let radius = if self.video { 12. } else { 10. };
        a.fill(
            ui,
            self.height,
            radius,
            if self.nested { p.surface } else { p.soft },
        );
        a.edge(ui, self.height, radius, p.line);
        let inner = a.inset(self.pad, self.pad);
        let ch = self.cw * RATIO;
        let cover = inner.at(
            0.,
            if self.stacked {
                0.
            } else {
                (self.height - 2. * self.pad - ch) / 2.
            },
            self.cw,
        );
        let r = if self.video { 10. } else { 6. };
        let background = surface3(ui);
        if self.card.cover.is_empty() && !self.video {
            cover.fill(ui, ch, r, background);
            ui.icon(
                if self.live.is_some() {
                    "following"
                } else {
                    "live"
                },
                cover.x + self.cw / 2. - 10.8,
                cover.y + ch / 2. - 10.8,
                21.6,
                p.tertiary,
            );
        } else {
            with_image_background(ui, background, |ui| {
                if self.live.is_some() {
                    ui.image(&self.card.cover, cover.x, cover.y, self.cw, ch, r);
                } else {
                    ui.cover(&self.card, cover.x, cover.y, self.cw, ch, r);
                }
            });
        }
        cover.edge(ui, ch, r, p.line.with_a(20));
        let text_h = self.title.height
            + if self.meta.height > 0. {
                5.59375 + self.meta.height
            } else {
                0.
            };
        let mut b = if self.stacked {
            inner.down(ch + self.gap)
        } else {
            inner.at(
                self.cw + self.gap,
                (self.height - 2. * self.pad - text_h) / 2.,
                inner.w - self.cw - self.gap,
            )
        };
        self.title.draw(ui, b);
        b = b.down(self.title.height + 5.59375);
        if let Some(on) = self.live {
            b.at(0., 5.4, 6.)
                .fill(ui, 6., 3., if on { live_color(ui) } else { p.tertiary });
            b = b.at(11.6, 0., b.w - 11.6);
        }
        self.meta.draw(ui, b);
        a.hit(ui, self.height, self.card.action.clone());
    }
}

// The catalog may supply raw DTOs in extra alongside filtered blocks. The
// action list is the authority for which posts and quoted authors may appear.
fn posts<'a>(page: &'a Page, key: &str) -> Vec<(&'a Value, bool)> {
    let mut visible = HashMap::new();
    let mut quoted = false;
    for block in &page.blocks {
        match block {
            Block::Row { title, .. } if title.starts_with("转发自 ") => quoted = true,
            Block::Buttons(items) => {
                for button in items {
                    if let Action::Run("dynamic.like", data) = &button.action {
                        visible.insert(s(&data["dynamicId"]), quoted);
                        quoted = false;
                    }
                }
            }
            _ => {}
        }
    }
    list(&page.extra[key])
        .iter()
        .filter_map(|v| {
            let orig = &v["orig"];
            if page.blocks.is_empty() {
                return Some((v, orig.is_object()));
            }
            visible
                .get(s(&v["id"]))
                .map(|&allow| (v, allow || orig["deleted"] == true))
        })
        .collect()
}

struct Gallery<'a> {
    images: &'a [Value],
    dynamic_id: &'a Value,
    cols: usize,
    cell: f32,
    height: f32,
}
impl<'a> Gallery<'a> {
    fn new(post: &'a Value, w: f32) -> Self {
        let images = list(&post["images"]);
        let (cols, max) = match images.len() {
            0 | 1 => (1, 352.),
            2 | 4 => (2, 384.),
            _ => (3, 448.),
        };
        let mut cell = ((w.min(max) + 6.4) / cols as f32 - 6.4).max(1.);
        let mut height = images.len().div_ceil(cols) as f32 * (cell + 6.4) - 6.4;
        if images.len() == 1 {
            let iw = n(&images[0]["width"]) as f32;
            let ih = n(&images[0]["height"]) as f32;
            if iw > 0. && ih > 0. {
                let scale = ((cell - 2.) / iw).min(320. / ih).clamp(0., 1.);
                cell = iw * scale + 2.;
                height = ih * scale + 2.;
            } else {
                height = cell.min(322.);
            }
        }
        Self {
            images,
            dynamic_id: &post["id"],
            cols,
            cell,
            height,
        }
    }
    fn draw(&self, ui: &mut Ui<'_>, a: Area) {
        for (i, item) in self.images.iter().enumerate() {
            let step = self.cell + 6.4;
            let b = a.at(
                (i % self.cols) as f32 * step,
                (i / self.cols) as f32 * step,
                self.cell,
            );
            let h = if self.cols == 1 {
                self.height
            } else {
                self.cell
            };
            b.photo(ui, image_url(item), h, 12.);
            b.hit(ui, h, image_link(self.images, i, self.dynamic_id));
        }
    }
}

enum Piece<'a> {
    Paragraph(CopyBlock),
    Body(Rich, bool),
    Link(&'static str, Action),
    Media(Attachment),
    Pictures(Gallery<'a>),
    Quote(Vec<(f32, Piece<'a>)>, f32),
    Author(&'a Value),
    Deleted(&'a str),
}
struct Body<'a> {
    parts: Vec<(f32, Piece<'a>)>,
    h: f32,
    gap: f32,
    expanded: bool,
}
impl<'a> Body<'a> {
    fn push(&mut self, piece: Piece<'a>, height: f32) {
        if self.h > 0. {
            self.h += self.gap;
        }
        self.parts.push((self.h, piece));
        self.h += height;
    }
    fn new(ui: &mut Ui<'_>, v: &'a Value, w: f32, nested: bool, show_orig: bool) -> Self {
        let mut result = Self {
            parts: Vec::new(),
            h: 0.,
            gap: if nested { 8.796875 } else { 11.1875 },
            expanded: false,
        };
        if nested && v["deleted"] == true {
            result.push(
                Piece::Deleted(fallback(s(&v["deletedReason"]), "原动态已失效")),
                28.16,
            );
            return result;
        }
        if nested && !s(&v["authorName"]).is_empty() {
            result.push(Piece::Author(v), 40.);
        }
        let title = s(&v["title"]);
        if !nested && !title.is_empty() && title != s(&v["video"]["title"]) {
            let title = CopyBlock::new(ui, title, w, 15.2, 1.45, 600, ui.p.ink, None);
            let h = title.height;
            result.push(Piece::Paragraph(title), h);
        }
        let full = v["hasFullArticle"] == true;
        if !s(&v["text"]).is_empty() {
            let key = format!("_expanded_{}", s(&v["id"]));
            let expanded = !full && ui.route.params[&key] == true;
            if !nested && expanded {
                result.expanded = true;
            }
            let kind = if nested {
                Kind::Original
            } else {
                Kind::Dynamic
            };
            let body = Rich::layout(ui, v, kind, w, (!nested && !expanded).then_some(6));
            let toggle = body.body.para.did_exceed_max_lines()
                || (expanded && body.body.para.line_number() > 6);
            let h = body.body.height;
            result.push(Piece::Body(body, !nested && expanded), h);
            if !nested && !full && toggle {
                result.push(
                    Piece::Link(
                        if expanded { "收起" } else { "展开全文" },
                        local(json!({(key):!expanded})),
                    ),
                    if touch(ui) { 44. } else { 36. },
                );
            }
        }
        if !nested && full {
            result.push(Piece::Link("阅读全文",go("dynamic",json!({"dynamicId":v["id"],"title":title,"authorName":v["authorName"],"authorMid":v["authorMid"],"commentCount":v["commentCount"],
                "commentIdStr":v["commentIdStr"],"commentType":v["commentType"],"pubTimeLabel":v["pubTimeLabel"],"kind":v["kind"]}))),if touch(ui) { 44. } else { 40. });
        }
        for key in ["video", "live", "pgc"] {
            if v[key].is_object() {
                if key == "live" && n(&v[key]["roomId"]) == 0 {
                    continue;
                }
                if key == "pgc" && n(&v[key]["epId"]) == 0 && n(&v[key]["seasonId"]) == 0 {
                    continue;
                }
                let media = Attachment::new(ui, &v[key], key, w, nested);
                let h = media.height;
                result.push(Piece::Media(media), h);
            }
        }
        if !list(&v["images"]).is_empty() {
            let photos = Gallery::new(v, w);
            let h = photos.height;
            result.push(Piece::Pictures(photos), h);
        }
        if show_orig && v["kind"] == "forward" && v["orig"].is_object() {
            let orig = Self::new(ui, &v["orig"], w - 34., true, false);
            let h = orig.h + 29.2;
            result.push(Piece::Quote(orig.parts, h), h + 1.6);
        }
        result
    }
    fn draw(ui: &mut Ui<'_>, a: Area, parts: &[(f32, Piece<'_>)]) {
        for (y, part) in parts {
            let b = a.down(*y);
            match part {
                Piece::Paragraph(text) => text.draw(ui, b),
                Piece::Body(body, true) => {
                    crate::components::disclosure(ui, "dynamic.expand", true, |ui| {
                        body.draw(ui, b);
                    });
                }
                Piece::Body(body, false) => body.draw(ui, b),
                Piece::Media(card) => card.draw(ui, b),
                Piece::Pictures(images) => images.draw(ui, b),
                Piece::Link(label, action) => {
                    let full = *label == "阅读全文";
                    let h = if touch(ui) {
                        44.
                    } else if full {
                        40.
                    } else {
                        36.
                    };
                    let dx = if full { 19.12 } else { 0. };
                    if full {
                        glyph(
                            ui,
                            "article",
                            b.x,
                            b.y + (h - 14.) * 0.5,
                            14.,
                            ui.p.secondary,
                        );
                    }
                    let width = b.at(dx, 0., b.w - dx).line(
                        ui,
                        label,
                        h,
                        if full { 13. } else { 13.12 },
                        false,
                        if full { ui.p.secondary } else { ui.p.muted },
                    );
                    b.at(
                        0.,
                        0.,
                        (width + dx + 10.4).max(if touch(ui) { 44. } else { 0. }),
                    )
                    .hit(ui, h, action.clone());
                }
                Piece::Author(v) => {
                    let width = b.line(
                        ui,
                        &format!("@{}", s(&v["authorName"])),
                        40.,
                        13.12,
                        true,
                        ui.p.ink,
                    );
                    let hh = if touch(ui) { 44. } else { 40. };
                    b.at(
                        0.,
                        (40. - hh) * 0.5,
                        width.max(if touch(ui) { 44. } else { 0. }),
                    )
                    .hit(ui, hh, user(&v["authorMid"]));
                }
                Piece::Deleted(text) => {
                    b.line(ui, text, 28.16, 13.44, false, ui.p.muted);
                }
                Piece::Quote(content, h) => {
                    let q = b.down(1.6);
                    q.fill(ui, *h, 12., ui.p.soft);
                    q.edge(ui, *h, 12., ui.p.line);
                    Self::draw(ui, q.inset(17., 14.6), content);
                }
            }
        }
    }
}

fn byline(ui: &mut Ui<'_>, a: Area, v: &Value, article: bool) {
    let p = ui.p;
    let mut time = s(&v["pubTimeLabel"]).to_owned();
    if !article && time.is_empty() {
        time = relative_time(&v["pubTs"]);
    }
    let name = s(&v["authorName"]);
    let (aw, gap, size, ts) = if article {
        (24., 7.2, 12.48, 12.48)
    } else {
        (if ui.w <= MOBILE { 34. } else { 38. }, 11.2, 14.4, 12.16)
    };
    let dx = if article && name.is_empty() {
        0.
    } else {
        aw + gap
    };
    if dx > 0. {
        // Keep a true circle centered vertically inside the 40 dp row instead
        // of stretching the avatar to 34x40 / 38x40.
        let av = a.at(0., (40. - aw) * 0.5, aw);
        let image = s(&v["authorAvatarUrl"]);
        av.avatar(ui, image, name, if article { 11.2 } else { 13.44 });
    }
    let wt = if time.is_empty() {
        0.
    } else {
        inline_width(ui, &format!("· {time}"), ts, false) + 7.2
    };
    let nw = a.at(dx, 0., a.w - dx - wt).line(
        ui,
        name,
        40.,
        size,
        true,
        if article { p.secondary } else { p.ink },
    );
    let hit_h = if touch(ui) { 44. } else { 40. };
    a.at(
        0.,
        (40. - hit_h) * 0.5,
        (dx + nw).max(if touch(ui) { 44. } else { 0. }),
    )
    .hit(ui, hit_h, user(&v["authorMid"]));
    if !time.is_empty() {
        let x = dx + nw + 7.2;
        a.at(x, if article { 0. } else { 1. }, a.w - x).line(
            ui,
            &format!("· {time}"),
            40.,
            ts,
            false,
            p.muted,
        );
    }
}
fn footer(ui: &mut Ui<'_>, v: &Value, a: Area, h: f32) {
    let liked = v["liked"] == true;
    let comments = comment_link(v, false);
    let inactive = matches!(comments, Action::None);
    let mut left = 0.;
    let actions = [
        (
            "likeCount",
            if liked { "liked" } else { "like" },
            "赞",
            Action::Run("dynamic.like", json!({"dynamicId":v["id"],"like":!liked})),
        ),
        (
            "commentCount",
            "comment",
            if inactive { "0" } else { "评论" },
            comments,
        ),
        ("forwardCount", "repost", "0", Action::None),
    ];
    for (key, icon, empty, action) in actions {
        let active = icon == "liked";
        let label = if n(&v[key]) == 0 {
            empty.into()
        } else {
            count(&v[key], true)
        };
        let width = (24.4 + 14.72 + 5.6 + inline_width(ui, &label, 12.8, active)).min(a.w - left);
        if width <= 0. {
            break;
        }
        let b = a.at(left, 0., width);
        if active {
            b.fill(
                ui,
                h,
                h * 0.5,
                ui.p.accent.with_a(if ui.p.dark { 33 } else { 26 }),
            );
        }
        glyph(
            ui,
            icon,
            b.x + 12.2,
            b.y + (h - 14.72) * 0.5,
            14.72,
            if active { ui.p.accent } else { ui.p.muted },
        );
        b.at(32.52, 0., width - 32.52).line(
            ui,
            &label,
            h,
            12.8,
            active,
            if active { ui.p.ink } else { ui.p.muted },
        );
        b.hit(ui, h, action);
        left += width + 5.6;
    }
}
fn stream(ui: &mut Ui<'_>, page: &Page, a: Area, entries: &[(&Value, bool)], no_data: &str) -> f32 {
    let a = a.limit(STREAM);
    let mobile = ui.w <= MOBILE;
    if entries.is_empty() {
        crate::components::disclosure(ui, "dynamic.expand", false, |_| {});
        if !ui.loading {
            return empty(ui, a, no_data);
        }
        let pad_x = if mobile { 17. } else { 21. };
        let pad_y = if mobile { 15.390625 } else { 17. };
        let radius = if mobile { 12. } else { 16. };
        let av = if mobile { 34. } else { 38. };
        let indent = if mobile { 0. } else { 49.1875 };
        let button_h = if mobile { 40. } else { 32. };
        let card_h = pad_y * 2. + 50.390625 + 36. + 11.1875 + 128. + 13.578125 + button_h;
        let mut h = 0.;
        for _ in 0..3 {
            let b = a.down(h);
            b.panel(ui, card_h, radius);
            let inside = b.inset(pad_x, pad_y);
            inside
                .at(0., (40. - av) * 0.5, av)
                .fill(ui, av, av * 0.5, ui.p.soft);
            inside
                .at(av + 11.2, 12., 136_f32.min((inside.w - av - 11.2).max(0.)))
                .fill(ui, 15., 6., ui.p.soft);
            let content = inside.at(indent, 50.390625, (inside.w - indent).max(0.));
            skeleton_lines(ui, content, 2);
            content.down(47.2).fill(ui, 128., 12., ui.p.soft);
            let footer_y = 47.2 + 128. + 13.578125;
            for j in 0..3 {
                content
                    .at(j as f32 * 70., footer_y + (button_h - 16.) * 0.5, 52.)
                    .fill(ui, 16., 8., ui.p.soft);
            }
            h += card_h + CARD_GAP;
        }
        return h;
    }
    let mut h = 0.;
    let pad = if mobile { 15.390625 } else { 17. };
    let button = if touch(ui) { 44. } else { 32. };
    let mut any_expanded = false;
    for &(post, orig) in entries {
        let b = a.down(h);
        let inside = b.inset(if mobile { 17. } else { 21. }, pad);
        let indent = if mobile { 0. } else { 49.1875 };
        let content = inside.at(indent, 50.390625, inside.w - indent);
        let body = Body::new(ui, post, content.w, false, orig);
        any_expanded |= body.expanded;
        let fy = body.h + if body.h > 0. { 11.1875 } else { 0. } + 2.390625;
        let card_h = pad * 2. + 50.390625 + fy + button;
        b.panel(ui, card_h, if mobile { 12. } else { 16. });
        byline(ui, inside, post, false);
        Body::draw(ui, content, &body.parts);
        footer(ui, post, content.down(fy), button);
        h += card_h + CARD_GAP;
    }
    if !any_expanded {
        crate::components::disclosure(ui, "dynamic.expand", false, |_| {});
    }
    if page.next.is_none() {
        a.down(h + 1. + CARD_GAP + 5.6 + 10.4).center(
            ui,
            "已经到底了",
            18.,
            12.,
            false,
            ui.p.tertiary,
        );
        h += 1. + CARD_GAP + 5.6 + 20.8 + 18.;
    }
    h
}

fn up_strip(ui: &mut Ui<'_>, a: Area) -> f32 {
    let Some(state) = ui.following else { return 0. };
    let portal = &state.portal;
    let loading = state.loading && portal.is_null();
    let mut seen = std::collections::HashSet::new();
    let creators: Vec<_> = list(&portal["liveUsers"])
        .iter()
        .filter(|v| n(&v["roomId"]) > 0)
        .map(|v| (v, true))
        .chain(list(&portal["items"]).iter().map(|v| (v, false)))
        .filter(|(v, _)| n(&v["mid"]) > 0 && seen.insert(n(&v["mid"])))
        .collect();
    let account = ui.auth["user"]["id"].clone();
    let mobile = ui.w <= MOBILE;
    let gap = if mobile { 9.59375 } else { 13.59375 };
    let side = if mobile { 44. } else { 48. };
    let name_y = 8.78125 + side + 6.390625;
    let height = name_y + 24.;
    let mut total = 0.;
    ui.hscroll("following.ups", a.x, a.y, a.w, height, |ui| {
        let p = ui.p;
        let mut left = 0.;
        let w = if mobile { 64. } else { 72. };
        let all_action = go(
            "space",
            json!({"mid":account,"tab":"followings","standalone":true}),
        );
        for (v, on) in std::iter::once((&Value::Null, false)).chain(creators) {
            let all = v.is_null();
            let name = if all { "全部" } else { s(&v["name"]) };
            let action = if all {
                all_action.clone()
            } else {
                go("space", json!({"mid":v["mid"]}))
            };
            let b = Area {
                x: left,
                y: 5.59375,
                w,
            };
            let av = b.at((w - side) / 2., 3.1875, side);
            if all {
                av.fill(ui, side, side / 2., p.soft);
                for k in 0..4 {
                    ui.rect(
                        av.x + side / 2. - 10. + (k % 2) as f32 * 12.,
                        av.y + side / 2. - 10. + (k / 2) as f32 * 12.,
                        8.,
                        8.,
                        2.,
                        p.ink,
                    );
                }
            } else {
                av.avatar(
                    ui,
                    first(v, &["avatarResourceId", "avatarUrl"]),
                    name,
                    14.72,
                );
                if on {
                    av.inset(-2., -2.)
                        .edge(ui, side + 4., side / 2. + 2., p.accent);
                    av.inset(-1., -1.)
                        .edge(ui, side + 2., side / 2. + 1., p.accent);
                    av.edge(ui, side, side / 2., p.bg);
                    av.inset(1., 1.).edge(ui, side - 2., side / 2. - 1., p.bg);
                    let dot = av.at(side - 11., side - 11., 10.);
                    dot.fill(ui, 10., 5., p.bg);
                    dot.inset(2., 2.).fill(ui, 6., 3., live_color(ui));
                } else if v["hasUpdate"] == true {
                    let dot = av.at(side - 9., 1., 8.);
                    dot.fill(ui, 8., 4., p.bg);
                    dot.inset(2., 2.).fill(ui, 4., 2., p.accent);
                }
            }
            b.at(0., name_y - 5.6, w).center(
                ui,
                name,
                15.392,
                11.84,
                false,
                if all || on { p.ink } else { p.muted },
            );
            b.hit(ui, height - 6., action);
            left += w + gap;
        }
        if loading {
            while left < a.w {
                ui.rect(
                    left + (w - side) * 0.5,
                    8.78125,
                    side,
                    side,
                    side * 0.5,
                    p.soft,
                );
                ui.rect(left + (w - 36.) * 0.5, name_y + 4., 36., 8., 4., p.soft);
                left += w + gap;
            }
        }
        total = left - gap + 4.;
        total
    });
    let offset = ui.rail_offset("following.ups", 0., total, a.w);
    rail_fades(ui, a, height, offset, total, "following.ups");
    height
}
const FEED_TABS: [(&str, &str, f32, f32); 3] = [
    ("video", "视频", 64., 24.),
    ("all", "全部动态", 88., 52.),
    ("draw", "图文", 64., 24.),
];

pub(crate) fn indicator(kind: &str) -> [f32; 2] {
    let mut x = 4.;
    for (key, _, step, width) in FEED_TABS {
        if kind == key {
            return [x, width];
        }
        x += step;
    }
    [4., 24.]
}

pub fn following_header_height(ui: &Ui<'_>, page: &Page) -> f32 {
    if !signed_in(ui)
        && (ui.auth["status"].is_string()
            || buttons(page).any(|b| matches!(&b.action, Action::Go(r) if r.name == "login")))
    {
        return 0.;
    }
    let mobile = ui.w <= MOBILE;
    let gap = if mobile { 16. } else { 18.390625 };
    let up_h = if ui.following.is_some() {
        let side = if mobile { 44. } else { 48. };
        8.78125 + side + 6.390625 + 24.
    } else {
        0.
    };
    up_h + gap + 44.
}

pub fn following_header(ui: &mut Ui<'_>, x: f32, y: f32, w: f32) -> f32 {
    let a = Area { x, y, w };
    let gap = if ui.w <= MOBILE { 16. } else { 18.390625 };
    let h = up_strip(ui, a) + gap;
    let extent = FEED_TABS.iter().map(|t| t.2).sum::<f32>();
    let slots = crate::components::row(
        Rect::from_xywh(a.x, a.y + h, extent, 44.),
        FEED_TABS.map(|t| Some(t.2)),
    );
    for ((key, label, _, _), r) in FEED_TABS.into_iter().zip(slots) {
        let active = fallback(s(&ui.route.params["feedType"]), "video") == key;
        let item = crate::tabs::TabItem::new(r, active);
        item.label(ui, label, 16., 6., 0.);
        if active {
            crate::tabs::underline(
                ui,
                a.x,
                a.y + h + 36.,
                extent,
                indicator(key),
                ui.following.map(|v| &v.transition),
            );
        } else {
            let action = filter(ui.route, json!({"feedType":key}));
            item.hit(ui, || action);
        }
    }
    h + 44.
}

pub fn following_content(ui: &mut Ui<'_>, page: &Page, x: f32, y: f32, w: f32) -> f32 {
    let gap = if ui.w <= MOBILE { 16. } else { 18.390625 };
    let mut h = 0.;
    crate::tabs::body(ui, ui.following.map(|v| &v.transition), |ui| {
        h += following_body(ui, page, Area { x, y, w }, gap);
    });
    h
}

fn following(ui: &mut Ui<'_>, page: &Page, a: Area) -> f32 {
    if !signed_in(ui)
        && (ui.auth["status"].is_string()
            || buttons(page).any(|b| matches!(&b.action,Action::Go(r) if r.name=="login")))
    {
        return login_gate(ui, a, false);
    }
    let gap = if ui.w <= MOBILE { 16. } else { 18.390625 };
    let mut h = following_header(ui, a.x, a.y, a.w) + gap;
    h += following_content(ui, page, a.x, a.y + h, a.w);
    h
}

fn following_body(ui: &mut Ui<'_>, page: &Page, a: Area, gap: f32) -> f32 {
    let mut h = 0.;
    h += error_blocks(ui, page, a.down(h));
    if !page.extra["dynamics"].is_array()
        && page
            .blocks
            .iter()
            .any(|b| matches!(b,Block::Row{title,..} if title=="关注动态加载失败"))
    {
        if let Some(b) =
            buttons(page).find(|b| matches!(&b.action,Action::Go(r) if r.name=="login"))
        {
            h += ui.buttons(std::slice::from_ref(b), a.x, a.y + h, a.w);
        }
        return h;
    }
    let entries = posts(page, "dynamics");
    if fallback(s(&ui.route.params["feedType"]), "video") != "video"
        && (page.extra["dynamics"].is_array() || cards(page).next().is_none())
    {
        return h + stream(ui, page, a.down(h), &entries, "关注动态暂时为空");
    }
    let clips: Vec<_> = if page.extra["dynamics"].is_array() {
        entries
            .iter()
            .filter(|(v, _)| v["video"].is_object())
            .map(|(v, _)| {
                let mut item = v["video"].clone();
                item["pubTimeLabel"] = v["pubTimeLabel"].clone();
                item["dynamicId"] = v["id"].clone();
                clip(&item)
            })
            .collect()
    } else {
        cards(page).cloned().collect()
    };
    let row_gap = if ui.w <= crate::chrome::NARROW {
        20.
    } else {
        24.
    };
    if clips.is_empty() {
        if ui.loading {
            return h
                + (crate::tiles::placeholders(ui, a.x, a.y + h, a.w, 8) - row_gap).max(0.)
                + gap;
        }
        return h + empty(ui, a.down(h), "关注列表暂时没有新的视频投稿");
    }
    h += (crate::tiles::grid(ui, &clips, a.x, a.y + h, a.w) - row_gap).max(0.);
    if page.next.is_none() {
        h += gap * 2. + 1. + 24.;
        a.down(h)
            .center(ui, "已浏览全部内容", 18., 12., false, ui.p.muted);
        h += 26.;
    }
    h + gap
}

// SpacePageView keeps the profile and primary tab strip in place when a
// collection is opened. Carry the small profile and folder DTOs in that route.
fn is_self(ui: &Ui<'_>) -> bool {
    let mid = n(&ui.route.params["mid"]);
    mid != 0 && n(&ui.auth["user"]["id"]) == mid
}
fn row_actions(page: &Page) -> &[Button] {
    page.blocks
        .iter()
        .find_map(|b| match b {
            Block::Row {
                buttons, action, ..
            } if !matches!(action, Action::Refresh) => Some(buttons.as_slice()),
            _ => None,
        })
        .unwrap_or_default()
}
fn group_link(buttons: &[Button], v: &Value) -> Action {
    buttons
        .iter()
        .find(|b| b.label == "设置分组")
        .map(|b| b.action.clone())
        .unwrap_or_else(|| go("groups", json!({"mid":n(&v["mid"]),"name":v["name"]})))
}
fn follow_action(ui: &Ui<'_>, buttons: &[Button], mid: &Value, following: bool) -> Action {
    if !signed_in(ui) {
        return login();
    }
    if let Some(b) = buttons
        .iter()
        .find(|b| matches!(b.label.as_str(), "关注" | "已关注"))
    {
        return b.action.clone();
    }
    let run = Action::Run(
        "video.interact",
        json!({"targetMid":mid,"action":if following {"unfollow"} else {"follow"}}),
    );
    if following {
        Action::Confirm("确定取消关注这位 UP 主？".into(), Box::new(run))
    } else {
        run
    }
}
fn icon_button(
    ui: &mut Ui<'_>,
    b: Area,
    h: f32,
    label: &str,
    icon: &str,
    primary: bool,
    action: Action,
) {
    let p = ui.p;
    let color = if primary {
        p.on_cta
    } else if icon == "groups" {
        p.secondary
    } else {
        p.ink
    };
    b.fill(ui, h, h / 2., if primary { p.cta } else { p.soft });
    if !primary {
        b.edge(ui, h, h / 2., p.line);
    }
    let size = if icon == "groups" || icon == "queue" {
        15.2
    } else {
        17.6
    };
    let font = if icon == "queue" { 13.12 } else { 14. };
    let width = inline_width(ui, label, font, primary).min((b.w - size - 7.2).max(0.));
    let left = (b.w - size - 7.2 - width) / 2.;
    glyph(ui, icon, b.x + left, b.y + (h - size) / 2., size, color);
    b.at(left + size + 7.2, 0., width)
        .center(ui, label, h, font, primary, color);
    b.hit(ui, h, action);
}
fn follow_button(ui: &mut Ui<'_>, a: Area, h: f32, active: bool, action: Action) {
    icon_button(
        ui,
        a,
        h,
        if active { "已关注" } else { "关注" },
        if active { "user-check" } else { "user-plus" },
        !active,
        action,
    );
}
fn toggle(ui: &mut Ui<'_>, a: Area, key: &str, expanded: bool) {
    a.line(
        ui,
        if expanded { "收起" } else { "展开" },
        28.,
        12.,
        false,
        ui.p.muted,
    );
    glyph(
        ui,
        if expanded { "up" } else { "down" },
        a.x + 26.88,
        a.y + 7.2,
        13.6,
        ui.p.muted,
    );
    let hit_h = if touch(ui) { 44. } else { 28. };
    a.at(-6.4, (28. - hit_h) * 0.5, 53.28_f32.max(44.)).hit(
        ui,
        hit_h,
        local(json!({(key):!expanded})),
    );
}
fn profile(ui: &mut Ui<'_>, page: &Page, a: Area, v: &Value) -> f32 {
    let narrow = ui.w <= 680.;
    let small = ui.w <= MOBILE;
    let coarse = touch(ui);
    let p = ui.p;
    let (px, py, gap) = if narrow {
        (19.390625, 18.59375, 13.59375)
    } else {
        (25., 21., 20.)
    };
    let b = a.inset(px, py);
    if !v.is_object() {
        crate::components::disclosure(ui, "space.bio", false, |_| {});
        if !ui.loading {
            return 0.;
        }
        let side = if small { 52. } else { 64. };
        let own = is_self(ui);
        let actions_h = if narrow { 44. } else { 38. };
        let info_h = 106.;
        let main_h = info_h + if narrow && !own { gap + actions_h } else { 0. };
        let h = py * 2. + main_h;
        a.panel(ui, h, 16.);
        b.at(0., 0., side).fill(ui, side, side * 0.5, p.soft);
        let text_w = (b.w - side - gap - if narrow || own { 0. } else { 116. }).max(0.);
        let tx = side + gap;
        b.at(tx, 2., 160_f32.min(text_w)).fill(ui, 20., 6., p.soft);
        skeleton_lines(ui, b.at(tx, 32., text_w), 2);
        b.at(tx, 84., 188_f32.min(text_w)).fill(ui, 13., 6., p.soft);
        if !own {
            if narrow {
                b.at(0., info_h + gap, b.w)
                    .fill(ui, actions_h, actions_h * 0.5, p.soft);
            } else {
                b.at(b.w - 96., 0., 96.)
                    .fill(ui, actions_h, actions_h * 0.5, p.soft);
            }
        }
        return h;
    }
    let actions = row_actions(page);
    let active = v["following"] == true;
    let group = signed_in(ui) && active;
    let own = is_self(ui);
    let unblock = actions.iter().find(|b| b.label == "取消屏蔽");
    let side = if small { 52. } else { 64. };
    let follow_w = if active { 102.375 } else { 88.375 };
    let group_w = if group { 76.4 + 8. } else { 0. };
    let actions_w = if own {
        0.
    } else if narrow {
        b.w
    } else {
        follow_w + group_w
    };
    let text_w = b.w - side - gap - if narrow || own { 0. } else { actions_w + gap };
    let text = b.at(side + gap, 0., text_w);
    let name = CopyBlock::new(ui, s(&v["name"]), text.w, 20., 1.3, 650, p.ink, None);
    let expanded = ui.route.params["_bio"] == true;
    let sign = CopyBlock::new(
        ui,
        s(&v["sign"]),
        text.w,
        13.44,
        1.55,
        400,
        p.muted,
        (!expanded).then_some(3),
    );
    let show_toggle = expanded || sign.para.did_exceed_max_lines();
    let off = name.height
        + if sign.height > 0. {
            4.796875 + sign.height + if show_toggle { 32. } else { 0. }
        } else {
            0.
        };
    let stat_y = off + 6.390625;
    let stat_h = if coarse { 28. } else { 19.1875 };
    let col_gap = if ui.w <= 420. {
        10.390625
    } else if ui.w <= 480. {
        8.
    } else {
        7.1875
    };
    let row_gap = if ui.w <= 480. {
        4.
    } else if coarse {
        12.
    } else {
        7.1875
    };
    let dot = if ui.w <= 420. {
        0.
    } else {
        inline_width(ui, "·", 12.8, false) + col_gap
    };
    let mut stats = Vec::new();
    let (mut left, mut top) = (0., stat_y);
    for (label, key, tab) in [
        ("粉丝", "fans", "followers"),
        ("关注", "followingCount", "followings"),
        ("获赞", "likeNum", ""),
    ] {
        let val = count(&v[key], false);
        let lw = inline_width(ui, label, 12.8, false);
        let vx = lw
            + if !coarse && tab.is_empty() {
                inline_width(ui, " ", 12.8, false)
            } else {
                4.
            };
        let val_w = inline_width(ui, &val, 12.8, true);
        let width = vx + val_w;
        if left > 0. && left + dot + width > text.w + 0.1 {
            left = 0.;
            top += stat_h + row_gap;
        }
        let separator = left > 0. && dot > 0.;
        if separator {
            left += dot;
        }
        stats.push((text.at(left, top, width), separator, label, vx, val, tab));
        left += width + col_gap;
    }
    let info_h = (top + stat_h).max(side);
    let actions_h = if narrow { 44. } else { 38. };
    let main_h = info_h + if narrow && !own { gap + actions_h } else { 0. };
    let blocked_h = if unblock.is_some() {
        15.2 + 14.6 + if small { 76. } else { 36. }
    } else {
        0.
    };
    let h = py * 2. + main_h + blocked_h;
    a.panel(ui, h, 16.);
    let av = b.at(0., 0., side);
    av.avatar(ui, first(v, &["avatarResourceId", "avatarUrl"]), "", 14.);
    if let Some(block) = actions.iter().find(|b| b.label == "屏蔽") {
        av.hit(ui, side, Action::Menu(vec![block.clone()]));
    }
    name.draw(ui, text);
    let sign_area = text.down(name.height + 4.796875);
    if expanded {
        crate::components::disclosure(ui, "space.bio", true, |ui| {
            sign.draw(ui, sign_area);
        });
    } else {
        crate::components::disclosure(ui, "space.bio", false, |_| {});
        sign.draw(ui, sign_area);
    }
    if show_toggle {
        toggle(ui, text.down(off - 28.), "_bio", expanded);
    }
    for (b, sep, label, vx, value, tab) in stats {
        if sep {
            b.at(-dot, 0., dot - col_gap)
                .center(ui, "·", stat_h, 12.8, false, p.muted);
        }
        b.line(ui, label, stat_h, 12.8, false, p.muted);
        b.at(vx, 0., b.w - vx).center(
            ui,
            &value,
            stat_h,
            12.8,
            true,
            if tab.is_empty() { p.secondary } else { p.ink },
        );
        if !tab.is_empty() {
            let hit_w = if coarse { b.w.max(44.) } else { b.w + 11.2 };
            let hit_h = if coarse { 44. } else { stat_h + 4. };
            b.at((b.w - hit_w) * 0.5, (stat_h - hit_h) * 0.5, hit_w)
                .hit(ui, hit_h, go("space", json!({"mid":v["mid"],"tab":tab})));
        }
    }
    if !own {
        let row = b.at(
            b.w - actions_w,
            if narrow { info_h + gap } else { 0. },
            actions_w,
        );
        follow_button(
            ui,
            row.at(0., 0., row.w - group_w),
            actions_h,
            active,
            follow_action(ui, actions, &v["mid"], active),
        );
        if group {
            icon_button(
                ui,
                row.at(row.w - 76.4, 0., 76.4),
                actions_h,
                "分组",
                "groups",
                false,
                group_link(actions, v),
            );
        }
    }
    if let Some(unblock) = unblock {
        let banner = b.down(main_h + 15.2);
        banner.fill(ui, 1., 0., p.line);
        banner.down(14.6).line(
            ui,
            "已屏蔽此 UP 主（推荐与搜索中将隐藏其内容）",
            if small { 20. } else { 36. },
            13.12,
            false,
            p.muted,
        );
        banner
            .at(
                if small { 0. } else { b.w - 76. },
                if small { 46.6 } else { 14.6 },
                76.,
            )
            .action(
                ui,
                "取消屏蔽",
                if small { 44. } else { 36. },
                false,
                unblock.action.clone(),
            );
    }
    h
}
fn space_head(ui: &mut Ui<'_>, page: &Page, a: Area, tab: &str) -> f32 {
    let mut h = 0.;
    let data = if page.extra["profile"].is_object() {
        &page.extra["profile"]
    } else {
        &ui.route.params["_profile"]
    };
    let ph = profile(ui, page, a.down(h), data);
    if ph > 0. {
        h += ph + 20.;
    }
    for block in &page.blocks {
        if matches!(block,Block::Row{title,action:Action::Refresh,..} if title=="个人资料加载失败")
        {
            h += ui.block(block, a.x, a.y + h, a.w);
        }
    }
    let opts = [
        ("videos", "投稿"),
        ("collections", "合集"),
        ("favorites", "收藏"),
        ("dynamics", "动态"),
        ("coins", "投币"),
        ("likes", "点赞"),
    ];
    let items: Vec<_> = opts
        .iter()
        .map(|&(k, t)| {
            Button::new(
                t,
                Action::Replace(Route::new(
                    "space",
                    json!({"mid":ui.route.params["mid"],"tab":k}),
                )),
            )
            .active(tab == k)
        })
        .collect();
    let tab_h = if touch(ui) { 44. } else { 36. };
    h + pill_strip_buttons(ui, a.down(h), "space.tabs", tab_h, 13., &items) + 20.
}
fn search_field(ui: &mut Ui<'_>, a: Area, relation: bool) -> f32 {
    let p = ui.p;
    let coarse = touch(ui);
    let h = if coarse { 44. } else { 38. };
    let radius = if relation { 10. } else { h * 0.5 };
    let keyword = s(&ui.route.params["keyword"]);
    let hint = if relation {
        "搜索已关注的 UP 主…"
    } else if is_self(ui) {
        "搜索我的投稿"
    } else {
        "搜索 TA 的投稿"
    };
    let label = if relation {
        "搜索关注"
    } else {
        "搜索投稿"
    };
    a.fill(ui, h, radius, p.soft);
    a.edge(ui, h, radius, p.line);
    ui.icon(
        "search",
        a.x + if relation { 13. } else { 14.59375 },
        a.y + (h - 14.72) / 2.,
        14.72,
        p.muted,
    );
    let x = if relation { 35.4 } else { 39.703125 };
    a.at(x, 0., a.w - x - 44.).line(
        ui,
        fallback(keyword, hint),
        h,
        13.12,
        false,
        if keyword.is_empty() {
            p.tertiary
        } else {
            p.ink
        },
    );
    a.hit(
        ui,
        h,
        input(
            label,
            keyword,
            filter(ui.route, json!({"keyword":"$input"})),
        ),
    );
    if !keyword.is_empty() {
        let clear = if coarse { 44. } else { 32. };
        ui.icon(
            "close",
            a.x + a.w - clear * 0.5 - 8.,
            a.y + h / 2. - 8.,
            16.,
            p.muted,
        );
        a.at(a.w - clear, (h - clear) * 0.5, clear).hit(
            ui,
            clear,
            filter(ui.route, json!({"keyword":null})),
        );
    }
    h
}
fn hidden(page: &Page) -> bool {
    page.extra["privacyHidden"] == true
        || page
            .blocks
            .iter()
            .any(|b| matches!(b,Block::Empty(t) if t.contains("没有公开")))
}
fn privacy(ui: &mut Ui<'_>, a: Area, tab: &str) -> f32 {
    let (label, hint) = match tab {
        "favorites" => ("该 UP 主未公开收藏夹", "该用户已隐藏收藏夹，受隐私设置保护"),
        "likes" => ("该用户已隐藏最近点赞的视频", "受对方空间隐私设置保护"),
        "coins" => ("该用户已隐藏最近投币的视频", "受对方空间隐私设置保护"),
        "followings" => ("该用户已隐藏关注列表", "受对方空间隐私设置保护"),
        _ => ("该用户已隐藏粉丝列表", "受对方空间隐私设置保护"),
    };
    let b = a.down(24.).limit(384.);
    b.panel(ui, 144., 16.);
    glyph(ui, "lock", b.x + b.w / 2. - 11., b.y + 33., 22., ui.p.muted);
    b.down(64.6)
        .center(ui, label, 21., 14., false, ui.p.secondary);
    b.down(92.8)
        .center(ui, hint, 18.1, 12.48, false, ui.p.muted);
    192.
}
fn space_end(ui: &mut Ui<'_>, a: Area, label: &str, gap: f32) -> f32 {
    let offset = 2. * gap + 1. + 20.;
    a.down(offset)
        .center(ui, label, 18., 12., false, ui.p.muted);
    offset + 26.
}
fn folders(ui: &mut Ui<'_>, page: &Page, a: Area, fav: bool) -> f32 {
    let items = list(&page.extra["items"]);
    if items.is_empty() {
        if ui.loading {
            return folder_skeleton(ui, a, 4);
        }
        return empty(
            ui,
            a,
            match (fav, is_self(ui)) {
                (true, true) => "暂无公开收藏夹",
                (true, false) => "该 UP 主暂无公开收藏夹",
                (false, true) => "暂无合集或视频列表",
                _ => "该 UP 主暂无合集或视频列表",
            },
        );
    }
    let p = ui.p;
    let mobile = ui.w <= MOBILE;
    let (cols, cell) = grid_layout(ui.w, a.w, 244., 18.);
    let mut h = 0.;
    for row in items.chunks(cols) {
        let mut row_h = 0_f32;
        for (i, folder) in row.iter().enumerate() {
            let b = a.at(i as f32 * (cell + 18.), h, cell);
            let tiny = fav && ui.w <= 360.;
            let cw = if mobile {
                if tiny { 104. } else { 120. }
            } else {
                cell
            };
            let ch = cw * RATIO;
            let photo = b.at(0., 0., cw);
            let url = first(folder, &["coverResourceId", "coverUrl"]);
            photo.photo(ui, url, ch, if mobile && fav { 10. } else { 12. });
            if fav && url.is_empty() {
                ui.icon(
                    "favorites",
                    b.x + (cw - 24.) / 2.,
                    b.y + (ch - 24.) / 2.,
                    24.,
                    p.tertiary,
                );
            } else if !fav {
                let badge = format!("共 {} 集", n(&folder["total"]));
                let bw = inline_width(ui, &badge, 11.2, false) + 14.4;
                let tag = photo.at(cw - 7.2 - bw, ch - 7.2 - 19.36, bw);
                tag.fill(ui, 19.36, 6., Color::from_argb(199, 14, 15, 18));
                tag.center(ui, &badge, 19.36, 11.2, false, Color::WHITE);
            }
            let dx = cw + if tiny { 10.4 } else { 12. };
            let copy = if mobile {
                b.at(dx, 0., cell - dx)
            } else {
                b.down(ch + 9.6)
            };
            let title = CopyBlock::new(
                ui,
                s(&folder["title"]),
                copy.w,
                if fav { 14. } else { 14.08 },
                1.45,
                550,
                p.ink,
                Some(2),
            );
            title.draw(ui, copy);
            let sub = if fav {
                format!("共 {} 个视频", n(&folder["mediaCount"]))
            } else if n(&folder["updatedAt"]) > 0 {
                date(&folder["updatedAt"], "更新于 %Y-%m")
            } else if folder["kind"] == "season" {
                "合集".into()
            } else {
                "视频列表".into()
            };
            let fs = if fav { 12.48 } else { 12.16 };
            copy.down(title.height + 3.52)
                .line(ui, &sub, fs * 1.5, fs, false, p.muted);
            let height = ch.max(copy.y - b.y + title.height + 3.52 + fs * 1.5);
            let action = if fav {
                go(
                    "favorites",
                    json!({"tab":"cloud","folderId":folder["id"],"readOnly":true}),
                )
            } else {
                go(
                    "collection",
                    json!({"id":folder["id"],"kind":folder["kind"],"mid":ui.route.params["mid"],"_profile":page.extra["profile"],"_folder":folder}),
                )
            };
            b.hit(ui, height, action);
            row_h = row_h.max(height);
        }
        h += row_h + if mobile { 16. } else { 24. };
    }
    h -= if mobile { 16. } else { 24. };
    if page.next.is_none() {
        h += space_end(
            ui,
            a.down(h),
            &format!(
                "共 {} 个{}",
                items.len(),
                if fav { "公开收藏夹" } else { "合集" }
            ),
            if fav { 16. } else { 18. },
        );
    }
    h + 16.
}
fn space(ui: &mut Ui<'_>, page: &Page, a: Area) -> f32 {
    let tab = fallback(s(&ui.route.params["tab"]), "videos");
    if matches!(tab, "followings" | "followers") {
        return relations(ui, page, a);
    }
    let mut h = space_head(ui, page, a, tab);
    crate::tabs::route_body(ui, "space.tabs", |ui| {
        if tab == "videos" {
            let mobile = ui.w <= MOBILE;
            let selected = fallback(s(&ui.route.params["order"]), "pubdate");
            let orders: Vec<_> = [
                ("pubdate", "最新发布"),
                ("click", "最多播放"),
                ("stow", "最多收藏"),
            ]
            .into_iter()
            .map(|(val, label)| {
                Button::new(label, filter(ui.route, json!({"order":val}))).active(selected == val)
            })
            .collect();
            let th = if touch(ui) { 44. } else { 36. };
            pill_strip_buttons(
                ui,
                a.at(
                    0.,
                    h,
                    if mobile {
                        a.w
                    } else {
                        (a.w - 292.).max(257.25)
                    },
                ),
                "space.order",
                th,
                13.,
                &orders,
            );
            if mobile {
                h += th + 9.59375;
                h += search_field(ui, a.down(h), false);
            } else {
                let fh = if touch(ui) { 44. } else { 38. };
                search_field(ui, a.at(a.w - 280., h + (th - fh) / 2., 280.), false);
                h += th.max(fh);
            }
            h += 18.;
        }
        if let Some(b) = page.blocks.iter().find(
            |b| matches!(b,Block::Row{title,action:Action::Refresh,..} if title!="个人资料加载失败"),
        ) {
            h += ui.block(b, a.x, a.y + h, a.w);
            if !signed_in(ui) {
                a.down(h)
                    .limit(76.)
                    .action(ui, "去登录", 44., true, login());
                h += 56.;
            }
            return;
        }
        if hidden(page) {
            h += privacy(ui, a.down(h), tab);
            return;
        }
        if tab == "dynamics" {
            let entries = posts(page, "items");
            h += stream(
                ui,
                page,
                a.down(h),
                &entries,
                if is_self(ui) {
                    "暂无公开动态"
                } else {
                    "该 UP 主暂无公开动态"
                },
            );
            return;
        }
        if matches!(tab, "collections" | "favorites") {
            h += folders(ui, page, a.down(h), tab == "favorites");
            return;
        }
        let draw_videos = |ui: &mut Ui<'_>, h: &mut f32| {
            let clips: Vec<_> = cards(page)
                .cloned()
                .map(|mut c| {
                    if tab == "videos"
                        && let Action::Go(r) = &mut c.action
                        && r.params["tile"].is_object()
                    {
                        let label = date(&r.params["tile"]["pubdate"], "%Y-%m-%d");
                        r.params["tile"]["pubdateLabel"] = json!(label);
                    }
                    c
                })
                .collect();
            let row_gap = if ui.w <= crate::chrome::NARROW {
                20.
            } else {
                24.
            };
            if clips.is_empty() {
                if ui.loading {
                    *h += (crate::tiles::placeholders(
                        ui,
                        a.x,
                        a.y + *h,
                        a.w,
                        if tab == "videos" { 8 } else { 6 },
                    ) - row_gap)
                        .max(0.)
                        + 18.;
                    return;
                }
                let msg = match (tab, is_self(ui)) {
                    ("coins", true) => "你近期还没有投币记录",
                    ("likes", true) => "你近期还没有点赞记录",
                    ("coins", false) => "暂无公开的最近投币视频",
                    ("likes", false) => "暂无公开的最近点赞视频",
                    _ if !s(&ui.route.params["keyword"]).is_empty() => "没有找到匹配的投稿",
                    (_, true) => "暂无公开投稿",
                    _ => "该 UP 主暂无公开投稿",
                };
                *h += empty(ui, a.down(*h), msg);
                return;
            }
            *h += (crate::tiles::grid(ui, &clips, a.x, a.y + *h, a.w) - row_gap).max(0.);
            if page.next.is_none() {
                let total = n(&page.extra["total"]).max(clips.len() as u64);
                let label = match tab {
                    "coins" => format!("共 {total} 个最近投币视频"),
                    "likes" => format!("共 {total} 个最近点赞视频"),
                    _ => format!("共 {total} 条投稿"),
                };
                *h += space_end(
                    ui,
                    a.down(*h),
                    &label,
                    if tab == "videos" { 18. } else { 8.5 },
                );
            }
            *h += 18.;
        };
        if tab == "videos" {
            crate::tabs::route_body(ui, "space.order", |ui| draw_videos(ui, &mut h));
        } else {
            draw_videos(ui, &mut h);
        }
    });
    h
}

fn relations(ui: &mut Ui<'_>, page: &Page, a: Area) -> f32 {
    let tab = s(&ui.route.params["tab"]);
    let following = tab == "followings";
    let profile = &page.extra["profile"];
    let p = ui.p;
    let coarse = touch(ui);
    let label_with = |label: &str, counter: &str| {
        if profile[counter].is_null() {
            label.to_owned()
        } else {
            format!("{label} {}", count(&profile[counter], false))
        }
    };
    let followings_label = label_with("关注", "followingCount");
    let followers_label = label_with("粉丝", "fans");
    let seg_entries = [
        crate::tabs::Entry::new(
            &followings_label,
            tab == "followings",
            filter(ui.route, json!({"tab":"followings","keyword":null})),
        ),
        crate::tabs::Entry::new(
            &followers_label,
            tab == "followers",
            filter(ui.route, json!({"tab":"followers","keyword":null})),
        ),
    ];
    let seg_h = if coarse { 44. } else { 38. };
    let mut h = crate::tabs::segmented(
        ui,
        "space.relations",
        a.x,
        a.y,
        a.w,
        seg_h,
        &seg_entries,
        13.,
    );
    if following {
        h += 10.;
        h += search_field(ui, a.down(h), true);
        let manage = buttons(page)
            .find(|b| b.label == "管理分组")
            .map(|b| b.action.clone());
        // Always reserve the "管理分组" toolbar for the owner even while loading
        // so the list below never jumps vertically on load.
        if manage.is_some() || is_self(ui) {
            let size = 44.;
            h += 10.;
            let action = manage.unwrap_or_else(|| Action::Go(Route::root("groups")));
            let label = "管理分组";
            let bw = (inline_width(ui, label, 13., false) + 14.4 + 28.).max(96.);
            let b = a.at(a.w - bw, h, bw);
            crate::components::pill(
                ui,
                Rect::from_xywh(b.x, b.y, bw, size),
                p.soft,
                Some(p.line),
            );
            glyph(
                ui,
                "groups",
                b.x + 12.,
                b.y + (size - 14.4) * 0.5,
                14.4,
                p.secondary,
            );
            b.at(32., 0., bw - 42.)
                .center(ui, label, size, 13., false, p.ink);
            b.hit(ui, size, action);
            h += size;
        }
    }
    a.down(h + 12.).fill(ui, 1., 0., p.line);
    h += 17.;
    crate::tabs::route_body(ui, "space.relations", |ui| {
        h += error_blocks(ui, page, a.down(h));
        if hidden(page) {
            h += privacy(ui, a.down(h), tab);
            return;
        }
        let tiny = ui.w <= 420.;
        let (px, py, side, gap): (f32, f32, f32, f32) = if tiny {
            (3.2, 9.6, 36., 8.)
        } else {
            (6.4, 10.4, 40., 11.2)
        };
        let bh = if coarse { 44. } else { 34. };
        let gs = if coarse { 44. } else { 34. };
        let row_h = side.max(bh).max(37.34);
        let users = list(&page.extra["items"]);
        if users.is_empty() {
            if !ui.loading {
                if !page.extra["items"].is_array() {
                    return;
                }
                let keyword = s(&ui.route.params["keyword"]);
                let msg = if !keyword.is_empty() {
                    format!("未找到名称含“{keyword}”的已关注 UP 主")
                } else if following {
                    "暂无关注".into()
                } else {
                    "暂无粉丝".into()
                };
                h += empty(ui, a.down(h), &msg);
                return;
            }
            let own_followings = following && is_self(ui);
            let btn_w = if tiny { 64. } else { 72. };
            let actions_w = btn_w + if own_followings { gs + 6. } else { 0. };
            for i in 0..5 {
                let b = a.inset(px, h + py);
                b.at(0., (row_h - side) * 0.5, side)
                    .fill(ui, side, side * 0.5, p.soft);
                let text_w = (b.w - side - gap - actions_w - 10.).max(0.);
                let copy_y = (row_h - 34.) * 0.5;
                b.at(side + gap, copy_y, text_w * 0.52)
                    .fill(ui, 13.5, 6., p.soft);
                b.at(side + gap, copy_y + 20., text_w * 0.84)
                    .fill(ui, 11.5, 5.5, p.soft);
                b.at(b.w - actions_w, (row_h - bh) * 0.5, btn_w)
                    .fill(ui, bh, bh * 0.5, p.soft);
                if own_followings {
                    b.at(b.w - gs, (row_h - gs) * 0.5, gs)
                        .fill(ui, gs, gs * 0.5, p.soft);
                }
                h += py * 2. + row_h + 1.;
                if i < 4 {
                    a.down(h - 1.).fill(ui, 1., 0., p.line);
                }
            }
            return;
        }
        let rows: HashMap<_, _> = page
            .blocks
            .iter()
            .filter_map(|b| match b {
                Block::Row {
                    action: Action::Go(route),
                    buttons,
                    ..
                } if route.name == "space" => Some((n(&route.params["mid"]), buttons.as_slice())),
                _ => None,
            })
            .collect();
        for (i, u) in users.iter().enumerate() {
            let mid = n(&u["mid"]);
            let active = u["following"] == true || u["isFollowing"] == true;
            let label = if !active {
                "关注"
            } else if u["mutual"] == true {
                "互相关注"
            } else {
                "已关注"
            };
            let show = mid != n(&ui.auth["user"]["id"]);
            let group = show && active && following && is_self(ui);
            let bw = (inline_width(ui, label, 12., true) + if tiny { 19.6 } else { 26. })
                .max(if coarse { 52. } else { 0. });
            let group_slot = if group { gs + 4.8 } else { 0. };
            let b = a.inset(px, h + py);
            let identity = b.at(
                0.,
                0.,
                (b.w - if show { bw + 10.4 + group_slot } else { 0. }).max(0.),
            );
            identity.at(0., (row_h - side) * 0.5, side).avatar(
                ui,
                first(u, &["avatarResourceId", "avatarUrl"]),
                s(&u["name"]),
                14.,
            );
            let sign = s(&u["sign"]);
            let copy = identity.at(
                side + gap,
                (row_h - if sign.is_empty() { 18.9 } else { 37.34 }) / 2.,
                (identity.w - side - gap).max(0.),
            );
            copy.line(ui, s(&u["name"]), 18.9, 14., true, p.ink);
            copy.down(21.14).line(ui, sign, 16.2, 12., false, p.muted);
            identity.hit(ui, row_h, user(&u["mid"]));
            if show {
                let buttons = rows.get(&mid).copied().unwrap_or_default();
                let right = b.at(b.w - bw - group_slot, (row_h - bh) / 2., bw);
                right.fill(ui, bh, bh / 2., if active { p.soft } else { p.cta });
                if active {
                    right.edge(ui, bh, bh / 2., p.line);
                }
                right.center(
                    ui,
                    label,
                    bh,
                    12.,
                    true,
                    if active { p.secondary } else { p.on_cta },
                );
                right.hit(ui, bh, follow_action(ui, buttons, &u["mid"], active));
                if group {
                    let btn = b.at(b.w - gs, (row_h - gs) / 2., gs);
                    btn.fill(ui, gs, gs * 0.5, p.soft);
                    btn.edge(ui, gs, gs * 0.5, p.line);
                    glyph(
                        ui,
                        "groups",
                        btn.x + (gs - 14.4) * 0.5,
                        btn.y + (gs - 14.4) * 0.5,
                        14.4,
                        p.secondary,
                    );
                    btn.hit(ui, gs, group_link(buttons, u));
                }
            }
            h += py * 2. + row_h + 1.;
            if i + 1 < users.len() {
                a.down(h - 1.).fill(ui, 1., 0., p.line);
            }
        }
        let limited = page.extra["limitedByPrivacy"] == true
            || page
                .blocks
                .iter()
                .any(|b| matches!(b,Block::Text(t) if t.starts_with("受隐私设置限制")));
        if limited || page.next.is_none() {
            a.down(h + 15.4).center(
                ui,
                if limited {
                    "受 B 站隐私限制，仅可查看前 5 页"
                } else {
                    "已经到底了"
                },
                17.4,
                12.,
                false,
                p.tertiary,
            );
            h += 39.2;
        }
    });
    h
}

fn queue_item(card: &Card) -> Option<Value> {
    let Action::Go(route) = &card.action else {
        return None;
    };
    let v = &route.params["tile"];
    Some(
        json!({"videoId":route.params["videoId"],"partId":s(&route.params["partId"]),"title":card.title,"coverId":card.cover,
        "authorName":v["creator"],"authorId":v["authorId"],"durationMs":n(&v["durationMs"])}),
    )
}
fn collection(ui: &mut Ui<'_>, page: &Page, a: Area) -> f32 {
    let mut h = space_head(ui, page, a, "collections");
    let small = ui.w <= MOBILE;
    let p = ui.p;
    let back = a.at(0., h, 122.32);
    let bh = if small { 44. } else { 36. };
    back.fill(ui, bh, bh / 2., p.surface);
    back.edge(ui, bh, bh / 2., p.line);
    ui.icon(
        "back",
        back.x + 9.,
        back.y + (bh - 15.2) / 2.,
        15.2,
        p.muted,
    );
    back.at(30.6, 0., 82.)
        .line(ui, "返回合集列表", bh, 13.12, false, p.muted);
    back.hit(ui, bh, Action::Back);
    h += bh + 16.;
    let folder = if page.extra["folder"].is_object() {
        &page.extra["folder"]
    } else {
        &ui.route.params["_folder"]
    };
    let episodes: Vec<_> = cards(page).collect();
    let total = n(&page.extra["total"])
        .max(n(&folder["total"]))
        .max(episodes.len() as u64);
    let caption = format!("共 {total} 集");
    let title = fallback(s(&folder["title"]), &page.title);
    let desc = s(&folder["description"]);
    let queue_enabled = ui.settings["enablePlayQueue"] == true;
    let action_h = if small { 44. } else { 38. };
    let button_w = 114.8;
    let actions_w = if queue_enabled {
        button_w + 8.8 + 103.6
    } else {
        button_w
    };
    let stacked = small || a.w < 42. + 224. + 20. + actions_w;
    let tw = a.w - 42. - if stacked { 0. } else { actions_w + 20. };
    let heading = CopyBlock::new(ui, title, tw, 16.8, 1.35, 600, p.ink, None);
    let copy = CopyBlock::new(ui, desc, tw, 13.12, 1.5, 400, p.muted, None);
    let meta_h = heading.height
        + 4.8
        + 18.72
        + if desc.is_empty() {
            0.
        } else {
            copy.height + 4.8
        };
    let head_h = 38.8
        + if stacked {
            meta_h + 13.6 + action_h
        } else {
            meta_h.max(action_h)
        };
    a.down(h).panel(ui, head_h, 16.);
    let b = a.inset(21., h + 19.4);
    heading.draw(ui, b);
    b.down(heading.height + 4.8)
        .line(ui, &caption, 18.72, 12.48, false, p.muted);
    copy.draw(ui, b.down(heading.height + 28.32));
    let actions = if stacked {
        b.down(meta_h + 13.6)
    } else {
        b.at(b.w - actions_w, (meta_h - action_h) * 0.5, actions_w)
    };
    let queue: Vec<_> = episodes
        .iter()
        .filter_map(|card| queue_item(card))
        .collect();
    let payload = json!({"items":queue});
    let queue_action = |name| {
        if queue.is_empty() {
            Action::None
        } else {
            Action::Run(name, payload.clone())
        }
    };
    icon_button(
        ui,
        actions.at(0., 0., button_w),
        action_h,
        "播放全部",
        "play",
        true,
        queue_action("ui.playAll"),
    );
    if queue_enabled {
        icon_button(
            ui,
            actions.at(button_w + 8.8, 0., 103.6),
            action_h,
            "加入队列",
            "queue",
            false,
            queue_action("ui.enqueueAll"),
        );
    }
    h += head_h + 16.;
    if episodes.is_empty() {
        if ui.loading {
            let (pad_x, _pad_y) = if small { (12., 9.6) } else { (16., 10.4) };
            let (num, cw, ch, gap): (f32, f32, f32, f32) = if ui.w <= 420. {
                (22.4, 72., 40., 8.)
            } else {
                (28., 88., 50., 12.)
            };
            let row_h = 68.;
            let count = 5;
            let list_h = 1. + count as f32 * (row_h + 1.);
            let body = a.down(h);
            body.panel(ui, list_h, 16.);
            for i in 0..count {
                let top = 1. + i as f32 * (row_h + 1.);
                if i != 0 {
                    body.inset(1., top - 1.).fill(ui, 1., 0., p.line);
                }
                let row = body.inset(pad_x + 1., top);
                row.at(0., (row_h - 12.) * 0.5, num)
                    .fill(ui, 12., 4., p.soft);
                row.at(num + gap, (row_h - ch) * 0.5, cw)
                    .fill(ui, ch, 10., p.soft);
                let tw = (row.w - num - cw - 3. * gap - 44.).max(0.);
                let tx = num + cw + 2. * gap;
                row.at(tx, (row_h - 32.) * 0.5, tw * 0.85)
                    .fill(ui, 13., 6., p.soft);
                row.at(tx, (row_h - 32.) * 0.5 + 20., tw * 0.45)
                    .fill(ui, 11.5, 5.5, p.soft);
                row.at(row.w - 38., (row_h - 12.) * 0.5, 38.)
                    .fill(ui, 12., 6., p.soft);
            }
            return h + list_h + 16.;
        }
        return h + empty(ui, a.down(h), "该合集暂无公开剧集");
    }
    let (pad_x, pad_y) = if small { (12., 9.6) } else { (16., 10.4) };
    let (num, cw, ch, gap): (f32, f32, f32, f32) = if ui.w <= 420. {
        (22.4, 72., 40., 8.)
    } else {
        (28., 88., 50., 12.)
    };
    let mut layout = Vec::with_capacity(episodes.len());
    let mut list_h = 1.;
    for card in &episodes {
        let dw = inline_width(ui, &card.badge, 12.16, false);
        let tw = a.w - 2. * (1. + pad_x) - num - cw - 3. * gap - dw;
        let title = CopyBlock::new(ui, &card.title, tw, 13.76, 1.4, 550, p.ink, Some(2));
        let play = match &card.action {
            Action::Go(r) if !r.params["tile"]["playCount"].is_null() => {
                format!("{}播放", count(&r.params["tile"]["playCount"], false))
            }
            _ => String::new(),
        };
        let copy_h = title.height + if play.is_empty() { 0. } else { 20.96 };
        let height = (2. * pad_y + ch.max(copy_h)).max(64.);
        layout.push((list_h, height, copy_h, dw, title, play));
        list_h += height + 1.;
    }
    let body = a.down(h);
    body.panel(ui, list_h, 16.);
    for (i, (top, rh, copy_h, dw, title, play)) in layout.into_iter().enumerate() {
        let card = episodes[i];
        let row = body.inset(pad_x + 1., top);
        if i != 0 {
            body.inset(1., top - 1.).fill(ui, 1., 0., p.line);
        }
        row.at(0., 0., num)
            .center(ui, &format!("{:02}", i + 1), rh, 12.48, false, p.muted);
        let cover = row.at(num + gap, (rh - ch) / 2., cw);
        cover.fill(ui, ch, 10., p.soft);
        ui.cover(card, cover.x, cover.y, cw, ch, 10.);
        cover.edge(ui, ch, 10., p.line.with_a(20));
        let text = row.at(
            num + cw + 2. * gap,
            (rh - copy_h) / 2.,
            row.w - num - cw - 3. * gap - dw,
        );
        title.draw(ui, text);
        text.down(title.height + 3.2)
            .line(ui, &play, 17.76, 11.84, false, p.muted);
        row.at(row.w - dw, 0., dw)
            .center(ui, &card.badge, rh, 12.16, false, p.muted);
        body.down(top).hit(ui, rh, card.action.clone());
    }
    h += list_h;
    if page.next.is_none() {
        h += space_end(ui, a.down(h), &caption, 16.);
    }
    h + 16.
}

fn areas(ui: &mut Ui<'_>, page: &Page, a: Area) -> f32 {
    let choices = list(&page.extra["areas"]);
    let h_parent = if touch(ui) { 44. } else { 34. };
    if choices.is_empty() {
        if !ui.loading {
            return 0.;
        }
        // Reserve area rail height while loading so rooms below never jump.
        let mut x = 0.;
        for w in [56., 72., 68., 80., 64., 74.] {
            if x + w > a.w {
                break;
            }
            a.at(x, 0., w).fill(ui, h_parent, h_parent * 0.5, ui.p.soft);
            x += w + 6.;
        }
        return h_parent.max(40.) + 16.;
    }
    let parent = n(&ui.route.params["parentAreaId"]);
    let sub = n(&ui.route.params["areaId"]);
    let mut parents = vec![
        Button::new(
            "全部",
            filter(ui.route, json!({"parentAreaId":null,"areaId":null})),
        )
        .active(parent == 0),
    ];
    for v in choices {
        if n(&v["id"]) > 0 && !s(&v["name"]).is_empty() {
            parents.push(
                Button::new(
                    s(&v["name"]),
                    filter(ui.route, json!({"parentAreaId":v["id"],"areaId":null})),
                )
                .active(n(&v["id"]) == parent),
            );
        }
    }
    let mut h = pill_strip_buttons(ui, a, "live.areas", h_parent, 13., &parents);
    if parent > 0
        && let Some(v) = choices.iter().find(|v| n(&v["id"]) == parent)
    {
        let mut children =
            vec![Button::new("全部", filter(ui.route, json!({"areaId":null}))).active(sub == 0)];
        for child in list(&v["subAreas"]) {
            if n(&child["id"]) > 0 && !s(&child["name"]).is_empty() {
                children.push(
                    Button::new(
                        s(&child["name"]),
                        filter(ui.route, json!({"areaId":child["id"]})),
                    )
                    .active(n(&child["id"]) == sub),
                );
            }
        }
        if children.len() > 1 {
            let h_sub = if touch(ui) { 44. } else { 32. };
            h += 7.1875
                + pill_strip_buttons(
                    ui,
                    a.down(h + 7.1875),
                    "live.subAreas",
                    h_sub,
                    12.48,
                    &children,
                );
        }
    }
    h + 16.
}
fn room_card(ui: &mut Ui<'_>, v: &Value, a: Area) -> f32 {
    let p = ui.p;
    let mobile = ui.w <= MOBILE;
    let (cw, gap, radius) = if !mobile {
        (a.w, 10., 12.)
    } else if ui.w <= 360. {
        (104., 10., 8.)
    } else {
        (120., 12., 8.)
    };
    let ch = cw * RATIO;
    a.at(0., 0., cw)
        .photo(ui, first(v, &["coverUrl", "coverResourceId"]), ch, radius);
    let b = if mobile {
        a.at(cw + gap, 0., a.w - cw - gap)
    } else {
        a.down(ch + gap)
    };
    let title = CopyBlock::new(ui, s(&v["title"]), b.w, 14., 1.4, 500, p.ink, Some(2));
    title.draw(ui, b);
    let anchor = b.down(title.height + 4.);
    let size = if mobile { 12. } else { 13. };
    let aw = anchor.line(ui, s(&v["uname"]), size * 1.35, size, false, p.muted);
    let row = anchor.down(size * 1.35 + 4.);
    row.at(0., 5.1, 6.).fill(ui, 6., 3., live_color(ui));
    let online = format!("{}人气", count(&v["online"], false));
    let width = row
        .at(11.6, 0., row.w - 11.6)
        .line(ui, &online, 16.2, 12., false, p.muted);
    let area = first(v, &["areaName", "cateName"]);
    if !area.is_empty() {
        let dot = inline_width(ui, "·", 12., false);
        let dx = 11.6 + width + 5.6;
        row.at(dx, 0., dot)
            .center(ui, "·", 16.2, 12., false, p.tertiary);
        let dx = dx + dot + 5.6;
        row.at(dx, 0., row.w - dx)
            .line(ui, area, 16.2, 12., false, p.muted);
    }
    let height = ch.max(row.y - a.y + 16.2);
    a.hit(ui, height, go("live", json!({"roomId":v["roomId"]})));
    anchor.at(0., 0., aw).hit(ui, size * 1.35, user(&v["uid"]));
    height
}
fn live(ui: &mut Ui<'_>, page: &Page, a: Area) -> f32 {
    let followed = ui.route.params["tab"] == "followed";
    let tab_entries = [
        crate::tabs::Entry::new(
            "关注主播",
            followed,
            filter(
                ui.route,
                json!({"tab":"followed","parentAreaId":null,"areaId":null}),
            ),
        ),
        crate::tabs::Entry::new(
            "热门直播",
            !followed,
            filter(ui.route, json!({"tab":"popular"})),
        ),
    ];
    let mut h = crate::tabs::text_tabs(ui, "live.tabs", a.x, a.y, a.w, &tab_entries, 15.) + 12.;
    crate::tabs::route_body(ui, "live.tabs", |ui| {
        if followed && !signed_in(ui) {
            h += login_gate(ui, a.down(h), true);
            return;
        }
        if !followed {
            h += areas(ui, page, a.down(h));
        }
        crate::tabs::route_body(ui, "live.areas", |ui| {
            h += error_blocks(ui, page, a.down(h));
            let rooms = list(&page.extra["items"]);
            if rooms.is_empty() {
                if ui.loading {
                    h += live_room_skeleton(ui, a.down(h), 8);
                    return;
                }
                let label = if followed {
                    "关注的主播当前均未开播"
                } else if n(&ui.route.params["parentAreaId"]) > 0 {
                    "当前分区暂时没有直播"
                } else {
                    "暂时没有推荐直播"
                };
                let height = (ui.h * 0.45).max(103.);
                a.down(h).fill(ui, height, 16., ui.p.surface);
                a.down(h).edge(ui, height, 16., ui.p.line);
                a.down(h).center(ui, label, height, 14., false, ui.p.muted);
                h += height + 16.;
                return;
            }
            let (cols, cell) = grid_layout(ui.w, a.w, 248., 18.);
            for (i, row) in rooms.chunks(cols).enumerate() {
                if i > 0 {
                    h += if ui.w <= MOBILE { 14. } else { 24. };
                }
                let mut max_h = 0_f32;
                for (j, v) in row.iter().enumerate() {
                    max_h = max_h.max(room_card(ui, v, a.at(j as f32 * (cell + 18.), h, cell)));
                }
                h += max_h;
            }
            if page.next.is_none() {
                a.down(h + 49.)
                    .center(ui, "已浏览全部直播", 18., 12., false, ui.p.muted);
                h += 75.;
            }
            h += 16.;
        });
    });
    h
}

fn live_info(ui: &mut Ui<'_>, page: &Page, a: Area, v: &Value) -> f32 {
    let p = ui.p;
    let narrow = ui.w <= 420.;
    let follow = v["following"] == true;
    let fw = if follow { 98.4 } else { 84.4 };
    let fh = if touch(ui) { 44. } else { 36. };
    let mut sub = format!("{} · {}人气", s(&v["uname"]), count(&v["online"], false));
    if !s(&v["areaName"]).is_empty() {
        sub.push_str(&format!(" · {}", s(&v["areaName"])));
    }
    if n(&v["liveStatus"]) == 1 && n(&v["liveStartTs"]) > 0 {
        let min = (Local::now().timestamp() - seconds(&v["liveStartTs"])).max(0) / 60;
        let age = match min {
            0 => "不足 1 分".to_owned(),
            1..60 => format!("{min} 分"),
            _ if min % 60 == 0 => format!("{} 小时", min / 60),
            _ => format!("{} 小时 {} 分", min / 60, min % 60),
        };
        sub.push_str(&format!(" · 已播 {age}"));
    }
    let b = a.inset(if narrow { 14.6 } else { 17. }, 13.);
    let dx = if narrow { 52. } else { 54. };
    let text = b.at(dx, 0., b.w - dx - if narrow { 0. } else { fw + 14. });
    let meta = CopyBlock::new(ui, &sub, text.w, 13., 1.5, 400, p.muted, None);
    let row_h = (22.08 + 3.2 + meta.height).max(40.);
    let head_h = 26. + row_h + if narrow { 10. + fh } else { 0. };
    a.panel(ui, head_h, 12.);
    let avatar = b.at(0., (row_h - 40.) / 2., 40.);
    avatar.avatar(ui, first(v, &["avatarUrl", "avatarResourceId"]), "", 14.);
    avatar.hit(ui, 40., user(&v["uid"]));
    text.line(ui, s(&v["title"]), 22.08, 16., true, p.ink);
    meta.draw(ui, text.down(25.28));
    let aw = inline_width(ui, s(&v["uname"]), 13., false).min(text.w);
    text.at(0., 25.28, aw).hit(ui, 19.5, user(&v["uid"]));
    let btn = if narrow {
        b.down(row_h + 10.)
    } else {
        b.at(b.w - fw, (row_h - fh) / 2., fw)
    };
    follow_button(
        ui,
        btn,
        fh,
        follow,
        follow_action(ui, row_actions(page), &v["uid"], follow),
    );
    let desc = s(&v["description"]);
    if desc.is_empty() {
        crate::components::disclosure(ui, "live.desc", false, |_| {});
        return head_h;
    }
    let pos = head_h
        + if ui.w <= crate::chrome::NARROW {
            12.
        } else {
            14.
        };
    let expanded = ui.route.params["_description"] == true;
    let width = a.w - 30.8;
    let mut description = CopyBlock::new(ui, desc, width, 13., 1.5, 400, p.muted, Some(1));
    let button = description.para.did_exceed_max_lines() || expanded;
    if button {
        description = CopyBlock::new(
            ui,
            desc,
            width - 65.,
            13.,
            if expanded { 1.6 } else { 1.5 },
            400,
            if expanded { p.secondary } else { p.muted },
            (!expanded).then_some(1),
        );
    }
    let h = 22. + description.height.max(if button { 28. } else { 0. });
    a.down(pos).panel(ui, h, 12.);
    let b = a.inset(15.4, pos + 11.);
    if expanded {
        crate::components::disclosure(ui, "live.desc", true, |ui| {
            description.draw(ui, b);
        });
    } else {
        crate::components::disclosure(ui, "live.desc", false, |_| {});
        description.draw(ui, b);
    }
    if button {
        toggle(ui, b.at(b.w - 48., 0., 48.), "_description", expanded);
    }
    pos + h
}

// ChatList is independently scrollable. Retain only the last extent and the
// toggle used by 回到底部, never message text or user data between screens.
thread_local! {
    static CHAT_SCROLL:std::cell::Cell<(u64,f32,bool)>=const {std::cell::Cell::new((0,0.,false))};
}
struct ChatLine<'a> {
    text: CopyBlock,
    special: Option<(&'a str, String)>,
    height: f32,
}
impl<'a> ChatLine<'a> {
    fn layout(ui: &Ui<'_>, v: &'a Value, w: f32) -> Self {
        let user = s(&v["uname"]);
        let text = s(&v["text"]);
        if v["kind"] == "superchat" {
            let body = CopyBlock::new(ui, text, w - 24.375, 13., 1.5, 400, ui.p.secondary, None);
            let height = 8. + 19.59375 + 18.71875 + 4.796875 + body.height;
            return Self {
                text: body,
                special: Some((user, format!("¥{}", n(&v["price"])))),
                height,
            };
        }
        let normal = font(14., 1.55, 400, ui.p.ink);
        let style = paragraph_style(&normal, None);
        let mut builder = ParagraphBuilder::new(&style, ui.fonts.clone());
        builder
            .push_style(&font(14., 1.55, 500, ui.p.muted))
            .add_text(user)
            .pop();
        builder.add_placeholder(&PlaceholderStyle {
            width: 6.390625,
            height: 0.,
            alignment: PlaceholderAlignment::Middle,
            ..Default::default()
        });
        builder.push_style(&normal).add_text(text).pop();
        let mut para = builder.build();
        para.layout(w.max(1.));
        let height = para.line_number() as f32 * css_line(14., 1.55);
        Self {
            text: CopyBlock { para, height },
            special: None,
            height: height + 8.,
        }
    }
    fn draw(&self, ui: &mut Ui<'_>, b: Area) {
        let Some((author, price)) = &self.special else {
            self.text.draw(ui, b.down(4.));
            return;
        };
        let card = b.down(4.);
        let h = self.height - 8.;
        card.fill(ui, h, 10., ui.p.soft);
        card.edge(ui, h, 10., ui.p.line);
        let accent = ui.p.accent;
        ui.paint(card.x, card.y, card.w, h, |canvas| {
            let rect = Rect::from_wh(card.w, h);
            let mut paint = Paint::default();
            paint.set_color(accent);
            canvas.save();
            canvas.clip_rrect(
                skia_safe::RRect::new_rect_xy(rect, 10., 10.),
                skia_safe::ClipOp::Intersect,
                true,
            );
            canvas.draw_rect(Rect::from_xywh(1., 0., 2., h), &paint);
            canvas.restore();
        });
        let inner = card.inset(12.1875, 9.796875);
        let tag = inline_width(ui, price, 12., true).min(inner.w);
        inner
            .at(0., 0., inner.w - tag - 8.)
            .line(ui, author, 18.71875, 12.48, true, ui.p.ink);
        inner
            .at(inner.w - tag, 0., tag)
            .center(ui, price, 18.71875, 12., true, accent_ink(ui));
        self.text.draw(ui, inner.down(23.515625));
    }
}

fn chat(ui: &mut Ui<'_>, page: &Page, a: Area, online: bool) -> f32 {
    let p = ui.p;
    let signed = signed_in(ui);
    let coarse = touch(ui);
    let mobile = ui.w <= crate::chrome::NARROW;
    let bottom = ui.settings["safeAreaInsetBottom"].as_f64().unwrap_or(0.) as f32;
    let pad_bottom = if mobile { bottom.max(10.) } else { 10. };
    let bh = if coarse { 44. } else { 32. };
    let form_h = if signed {
        8.375 + f32::max(34., bh)
    } else {
        bh + 10.
    };
    let room = n(&page.extra["room"]["roomId"]);
    let messages = list(&page.extra["messages"]);
    let rows: Vec<_> = messages
        .iter()
        .map(|v| ChatLine::layout(ui, v, a.w - 34.))
        .collect();
    let content_h =
        24. + rows.iter().map(|r| r.height).sum::<f32>() + rows.len().saturating_sub(1) as f32 * 4.;
    let chrome = 47. + 1. + 10. + form_h + pad_bottom + 1.;
    let height = if mobile {
        let max = (ui.h * 0.42).min(ui.h - 320.).max(160.);
        (chrome + content_h.min(max)).max(256.)
    } else {
        let (top, _) = crate::chrome::metrics(ui.w, ui.h, ui.route, ui.settings);
        (ui.h - top + 1. - 104.).min(600.).max(chrome + 24.)
    };
    a.panel(ui, height, 16.);
    a.inset(17., 1.).line(ui, "实时聊天", 45., 15., true, p.ink);
    let state = if !online {
        "未开播"
    } else {
        match s(&page.extra["danmakuStatus"]) {
            "connected" => "已连接",
            "connecting" => "连接中…",
            _ => "离线",
        }
    };
    let sw = inline_width(ui, state, 12., false) + 32.;
    let tag = a.at(a.w - sw - 17., 11.5, sw);
    tag.fill(ui, 24., 12., p.soft);
    if state == "连接中…" && ui.settings["reducedMotion"] != true {
        static PULSE_START: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();
        let dot_color = p.muted;
        crate::controls::indicator(ui, [tag.x + 10., tag.y + 9., 6., 6.], move |canvas| {
            let t = (crate::motion::elapsed(PULSE_START.get_or_init(crate::motion::now))
                .as_secs_f32()
                % 1.2)
                / 1.2;
            let alpha = (255. * (0.45 + 0.55 * (0.5 + 0.5 * (t * std::f32::consts::TAU).cos())))
                .round() as u8;
            let mut paint = Paint::default();
            paint
                .set_anti_alias(true)
                .set_color(dot_color.with_a(alpha));
            canvas.draw_circle((3., 3.), 3., &paint);
        });
    } else {
        let color = match state {
            "已连接" => Color::from_rgb(56, 178, 122),
            "连接中…" => p.muted,
            _ => p.tertiary,
        };
        tag.at(10., 9., 6.).fill(ui, 6., 3., color);
    }
    tag.at(22., 0., sw - 32.)
        .center(ui, state, 24., 12., false, p.muted);
    a.inset(1., 46.).fill(ui, 1., 0., p.line);
    let body_h = height - chrome;
    let body = a.inset(1., 47.);
    if rows.is_empty() {
        body.center(
            ui,
            if online {
                "等待新的弹幕消息…"
            } else {
                "开播后实时弹幕将在此显示"
            },
            body_h,
            13.,
            false,
            p.muted,
        );
    } else {
        let key = "live.chat";
        let scroll = ui.offsets.get(key).map(|p| p[1]);
        let reset = ui.route.params["_chatBottom"] == true;
        let (prev_room, prev_max, prev_reset) = CHAT_SCROLL.with(|c| c.get());
        let max = (content_h - body_h).max(0.);
        let pinned = room != prev_room
            || reset != prev_reset
            || scroll.is_none_or(|v| prev_max - v <= 36.)
            || max <= 0.;
        let full = content_h + if pinned { 0. } else { 32. };
        let upper = (full - body_h).max(0.);
        let y = if pinned {
            max
        } else {
            scroll.unwrap_or_default().clamp(0., upper)
        };
        CHAT_SCROLL.with(|c| c.set((room, upper, reset)));
        let draw = |ui: &mut Ui<'_>, list: Area| {
            let mut y = 12.;
            for row in &rows {
                row.draw(ui, list.inset(16., y));
                y += row.height + 4.;
            }
        };
        if full > body_h {
            ui.offsets.insert(key, [0., y]);
            ui.scroll(key, body.x, body.y, body.w, body_h, |ui| {
                draw(
                    ui,
                    Area {
                        x: 0.,
                        y: 0.,
                        w: body.w,
                    },
                );
                full
            });
        } else {
            draw(ui, body);
        }
        if !pinned {
            let pad = if coarse { 12. } else { 11.1875 };
            let w = (pad * 2. + 20. + inline_width(ui, "回到底部", 12., false)).max(44.);
            let h = if coarse { 36. } else { 32. };
            let jump = body.at(body.w - 10. - w, body_h - h - 10., w);
            jump.shadow(ui, h, h / 2.);
            jump.fill(ui, h, h / 2., p.surface.with_a(224));
            jump.edge(ui, h, h / 2., p.strong);
            glyph(
                ui,
                "arrow-down",
                jump.x + pad + 1.,
                jump.y + (h - 14.) / 2.,
                14.,
                p.ink,
            );
            jump.at(pad + 19., 0., w - pad * 2. - 20.)
                .center(ui, "回到底部", h, 12., false, p.ink);
            let hit_h = if coarse { 44. } else { h };
            jump.at(0., (h - hit_h) * 0.5, w)
                .hit(ui, hit_h, local(json!({"_chatBottom":!reset})));
        }
    }
    a.inset(1., 47. + body_h).fill(ui, 1., 0., p.line);
    let form = a.inset(13., 58. + body_h);
    form.fill(
        ui,
        form_h,
        form_h / 2.,
        if online || !signed {
            p.soft
        } else {
            p.soft.with_a(184)
        },
    );
    form.edge(ui, form_h, form_h / 2., p.line);
    if signed {
        form.at(16.1875, 0., form.w - 99.).line(
            ui,
            if online {
                "发一条弹幕…"
            } else {
                "主播未开播，开播后可发送弹幕"
            },
            form_h,
            14.,
            false,
            p.tertiary,
        );
        let send = form.at(form.w - 76.59, (form_h - bh) / 2., 71.59);
        let disabled = p.muted.with_a(if online { 128 } else { 92 });
        glyph(
            ui,
            "send-diagonal",
            send.x + 13.59375,
            send.y + (bh - 13.6) / 2.,
            13.6,
            disabled,
        );
        send.at(32., 0., 26.)
            .center(ui, "发送", bh, 13., true, disabled);
        if online && !ui.pending {
            form.hit(
                ui,
                form_h,
                input(
                    "发送直播弹幕",
                    "",
                    Action::Run("live.sendDanmaku", json!({"roomId":room,"msg":"$input"})),
                ),
            );
        }
    } else {
        form.at(15., 0., form.w - 98.)
            .line(ui, "登录后参与直播聊天", form_h, 13., false, p.muted);
        let link = form.at(form.w - 72., 5., 67.);
        link.fill(ui, bh, bh / 2., p.cta);
        link.center(ui, "去登录", bh, 13., true, p.on_cta);
        link.hit(ui, bh, login());
    }
    height
}
// The underlay and controls always use the exact same media rectangle.
pub fn live_stage(ui: &Ui<'_>, x: f32, y: f32, w: f32) -> [f32; 4] {
    let safe_top = ui.settings["safeAreaInsetTop"]
        .as_f64()
        .unwrap_or(0.)
        .max(0.) as f32;
    let top = y.max(safe_top);
    let avail_h = (ui.h - top).max(1.);
    if ui.w <= crate::chrome::NARROW {
        [x, top, w, (w * RATIO).min(avail_h * 0.52)]
    } else {
        [
            x,
            top,
            (w - crate::chrome::rail_width(ui.w)).max(1.),
            avail_h,
        ]
    }
}
fn live_room(ui: &mut Ui<'_>, page: &Page, a: Area) -> f32 {
    let p = ui.p;
    let v = &page.extra["room"];
    let mobile = ui.w <= crate::chrome::NARROW;
    let [x, y, w, h] = live_stage(ui, a.x, a.y, a.w);
    if mobile && y > 0. {
        ui.rect(0., 0., ui.w, y, 0., Color::BLACK);
    }
    let stage = Area { x, y, w };
    let top = if mobile { y + h } else { y };
    let side = if mobile { x } else { x + w };
    let info_w = if mobile { w } else { a.w - w };
    let safe = ui.settings["safeAreaInsetBottom"].as_f64().unwrap_or(0.) as f32;
    let viewport = (ui.h - top - safe).max(0.);
    let r = 0.;
    let white = Color::from_rgb(242, 243, 245);
    if !v.is_object() {
        // Use the dark stage background immediately to avoid a grey-to-black flash.
        stage.fill(ui, h, r, Color::BLACK);
        let row = crate::components::video_row(ui, [x, y, w, h]);
        crate::components::TopBar::layout(row, 0., 0.).back(ui, white);
        if ui.loading {
            let mut content_h = 0.;
            ui.scroll("live.info", side, top, info_w, viewport, |ui| {
                let b = Area {
                    x: 16.,
                    y: 16.,
                    w: (info_w - 32.).max(1.),
                };
                let narrow = ui.w <= 420.;
                let fh = if touch(ui) { 44. } else { 36. };
                let info_h = 26. + 48. + if narrow { 10. + fh } else { 0. };
                b.panel(ui, info_h, 12.);
                let inner = b.inset(if narrow { 14.6 } else { 17. }, 13.);
                inner.at(0., 4., 40.).fill(ui, 40., 20., p.soft);
                let dx = if narrow { 52. } else { 54. };
                let tw = (inner.w - dx - if narrow { 0. } else { 98. }).max(0.);
                inner.at(dx, 2., tw * 0.72).fill(ui, 16., 6., p.soft);
                inner.at(dx, 26., tw * 0.92).fill(ui, 12., 6., p.soft);
                if narrow {
                    inner.down(58.).fill(ui, fh, fh * 0.5, p.soft);
                } else {
                    inner
                        .at(inner.w - 84., 6., 84.)
                        .fill(ui, fh, fh * 0.5, p.soft);
                }
                let chat_top = info_h + 16.;
                let chat_h = (viewport - chat_top - 32.).max(264.);
                let cb = b.down(chat_top);
                cb.panel(ui, chat_h, 16.);
                cb.at(17., 15., 76.).fill(ui, 16., 6., p.soft);
                cb.at(cb.w - 84., 11.5, 67.).fill(ui, 24., 12., p.soft);
                cb.inset(1., 46.).fill(ui, 1., 0., p.line);
                skeleton_lines(ui, cb.inset(17., 64.), 4);
                cb.inset(13., chat_h - 54.).fill(ui, 42., 21., p.soft);
                content_h = 32. + chat_top + chat_h + 16.;
                content_h
            });
            return top - a.y + content_h;
        }
        let b = Area {
            x: side + 16.,
            y: top + 16.,
            w: (info_w - 32.).max(1.),
        };
        return top + initial_error(ui, page, b).unwrap_or_else(|| error_blocks(ui, page, b));
    }
    stage.fill(ui, h, r, Color::BLACK);
    let online = n(&v["liveStatus"]) == 1;
    let has_stage = online && ui.route.params["playerUi"]["danmakuEnabled"].is_boolean();
    if online {
        if let Some(Block::Hero(card)) = page.blocks.iter().find(|b| matches!(b, Block::Hero(_))) {
            with_image_background(ui, Color::TRANSPARENT, |ui| ui.cover(card, x, y, w, h, r));
            stage.hit(ui, h, card.action.clone());
        }
    } else {
        stage.fill(ui, h, r, Color::from_argb(230, 14, 15, 18));
        let gap = if ui.w <= 480. { 10. } else { 14.4 };
        let off = (h - 24. - gap - 38.) / 2.;
        stage
            .down(off)
            .center(ui, "当前主播未开播", 24., 16., true, white);
        let row = stage.limit(210.).down(off + 24. + gap);
        let retry = row.at(0., 0., 88.);
        retry.fill(ui, 38., 19., Color::from_rgb(237, 238, 240));
        retry.center(ui, "刷新状态", 38., 13., true, Color::from_rgb(14, 15, 18));
        retry.hit(ui, 38., Action::Refresh);
        let link = row.at(98., 0., 112.);
        link.fill(ui, 38., 19., Color::WHITE.with_a(20));
        link.edge(ui, 38., 19., Color::WHITE.with_a(41));
        link.center(ui, "前往主播空间", 38., 13., false, white);
        link.hit(ui, 38., user(&v["uid"]));
    }
    // Avoid duplicating the back button once controls::Stage::header owns the live stage chrome.
    if !has_stage {
        let row = crate::components::video_row(ui, [x, y, w, h]);
        crate::components::TopBar::layout(row, 0., 0.).back(ui, white);
    }
    let mut content_h = 0.;
    ui.scroll("live.info", side, top, info_w, viewport, |ui| {
        let b = Area {
            x: 16.,
            y: 16.,
            w: info_w - 32.,
        };
        let info = live_info(ui, page, b, v);
        content_h = 32. + info + chat(ui, page, b.down(info + 16.), online) + 16.;
        content_h
    });
    top - a.y + content_h
}

// DynamicArticleDrawer. A full-text request can return fewer byline or
// comment fields than the feed entry. Preserve its original target verbatim.
fn article_info(page: &Page, route: &Route) -> Value {
    let article = &page.extra["article"];
    let mut info = json!({});
    for k in [
        "id",
        "title",
        "authorName",
        "authorMid",
        "authorAvatarUrl",
        "pubTimeLabel",
        "commentCount",
        "commentIdStr",
        "commentType",
    ] {
        let value = &article[k];
        info[k] = if value.is_null() || value == "" {
            route.params[k].clone()
        } else {
            value.clone()
        };
    }
    if s(&info["id"]).is_empty() {
        info["id"] = route.params["dynamicId"].clone();
    }
    info
}

fn article_code(ui: &mut Ui<'_>, a: Area, text: &str, idx: usize) -> f32 {
    // A scroll surface needs a stable ID. Bound the number of independent
    // code scrollers and wrap later blocks rather than interning remote text.
    const IDS: [&str; 16] = [
        "code.0", "code.1", "code.2", "code.3", "code.4", "code.5", "code.6", "code.7", "code.8",
        "code.9", "code.10", "code.11", "code.12", "code.13", "code.14", "code.15",
    ];
    let b = a.inset(15.4, 13.);
    let mut style = font(12.8, 1.55, 400, ui.p.ink);
    style.set_font_families(crate::ui::MONO_FAMILIES);
    let id = IDS.get(idx).copied();
    let mut code = CopyBlock::styled(
        ui,
        text,
        if id.is_some() { 100000. } else { b.w },
        12.8,
        1.55,
        &paragraph_style(&style, None),
    );
    let width = code.para.max_intrinsic_width().ceil().max(b.w);
    code.para.layout(width.max(1.));
    let h = code.height + 26.;
    a.fill(ui, h, 10., ui.p.soft);
    a.edge(ui, h, 10., ui.p.line);
    if let Some(id) = id
        && width > b.w
        && b.w > 0.
    {
        ui.hscroll(id, b.x, b.y, b.w, code.height, |ui| {
            code.draw(
                ui,
                Area {
                    x: 0.,
                    y: 0.,
                    w: width,
                },
            );
            width
        });
    } else {
        code.draw(ui, b);
    }
    h
}

fn article(ui: &mut Ui<'_>, page: &Page, a: Area) -> f32 {
    let p = ui.p;
    let article = &page.extra["article"];
    if !article.is_object() {
        if !ui.loading {
            return error_blocks(ui, page, a);
        }
        a.at(0., 4., a.w * 0.78).fill(ui, 21.6, 6., p.soft);
        a.at(0., 40., 28.).fill(ui, 28., 14., p.soft);
        a.at(36., 47.2, 128.).fill(ui, 13.6, 6., p.soft);
        let mut h = 82.4 + skeleton_lines(ui, a.down(82.4), 4) + 14.4;
        a.down(h).fill(ui, 160., 6., p.soft);
        h += 174.4;
        return h + skeleton_lines(ui, a.down(h), 3);
    }
    let info = article_info(page, ui.route);
    let mut h = 0.;
    if !s(&info["title"]).is_empty() {
        let title = CopyBlock::new(ui, s(&info["title"]), a.w, 17., 1.45, 600, p.ink, None);
        title.draw(ui, a);
        h += title.height + 10.4;
    }
    if !s(&info["authorName"]).is_empty() || !s(&info["pubTimeLabel"]).is_empty() {
        byline(ui, a.down(h), &info, true);
        h += 40. + 13.6;
        a.down(h).fill(ui, 1., 0., p.line);
        h += 17.;
    }
    let blocks = list(&article["blocks"]);
    let pictures: Vec<_> = blocks
        .iter()
        .filter(|v| v["kind"] == "image" && !s(&v["url"]).is_empty())
        .cloned()
        .collect();
    let mut photo = 0;
    let mut code = 0;
    for (i, block) in blocks.iter().enumerate() {
        let text = block["text"].as_str().unwrap_or_default();
        match s(&block["kind"]) {
            "heading" => {
                if i != 0 {
                    h += 17.6;
                }
                let heading = CopyBlock::new(ui, text, a.w, 15.36, 1.45, 600, p.ink, None);
                heading.draw(ui, a.down(h));
                h += heading.height + 8.8;
            }
            "quote" => {
                h += 13.6;
                let b = a.at(16.4, h + 10.4, a.w - 30.8);
                let quote = CopyBlock::new(ui, text, b.w, 14., 1.65, 400, p.secondary, None);
                let height = quote.height + 20.8;
                a.down(h).fill(ui, height, 6., p.soft);
                a.at(0., h, 6.).fill(ui, height, 0., p.soft);
                a.at(0., h, 2.).fill(ui, height, 0., p.strong);
                quote.draw(ui, b);
                h += height + 13.6;
            }
            "list" => {
                h += 9.6;
                for (j, item) in list(&block["items"]).iter().enumerate() {
                    if j != 0 {
                        h += 7.2;
                    }
                    let marker = if block["ordered"] == true {
                        format!("{}.", j + 1)
                    } else {
                        "•".into()
                    };
                    let left = inline_width(ui, &marker, 14.4, false);
                    a.at(16. - left, h, left)
                        .center(ui, &marker, 24.192, 14.4, false, p.ink);
                    let b = a.at(20., h, a.w - 20.);
                    let row = CopyBlock::new(ui, s(item), b.w, 14.4, 1.68, 400, p.ink, None);
                    row.draw(ui, b);
                    h += row.height.max(24.192);
                }
                h += 14.4;
            }
            "image" if !s(&block["url"]).is_empty() => {
                h += 12.;
                let b = a.inset(1., h + 1.);
                let ratio = match (n(&block["width"]), n(&block["height"])) {
                    (w, h) if w > 0 && h > 0 => h as f32 / w as f32,
                    _ => RATIO,
                };
                let height = (b.w * ratio).min(448.);
                let frame = b.limit(height / ratio);
                a.down(h).fill(ui, height + 2., 10., p.soft);
                ui.image(
                    s(&block["url"]),
                    frame.x,
                    frame.y,
                    frame.w,
                    height,
                    if frame.w >= b.w - 0.5 { 9. } else { 0. },
                );
                a.down(h).edge(ui, height + 2., 10., p.line);
                a.down(h)
                    .hit(ui, height + 2., image_link(&pictures, photo, &info["id"]));
                photo += 1;
                h += height + 2.;
                let caption = s(&block["caption"]);
                if !caption.is_empty() {
                    let mut style = paragraph_style(&font(12., 1.45, 400, p.muted), None);
                    style.set_text_align(TextAlign::Center);
                    let caption = CopyBlock::styled(ui, caption, a.w, 12., 1.45, &style);
                    caption.draw(ui, a.down(h + 5.6));
                    h += 5.6 + caption.height;
                }
                h += 12.;
            }
            "code" => {
                h += 12.;
                h += article_code(
                    ui,
                    a.down(h),
                    block["content"].as_str().unwrap_or_default(),
                    code,
                ) + 14.4;
                code += 1;
            }
            "divider" => {
                a.down(h + 18.4).fill(ui, 1., 0., p.line);
                h += 37.8;
            }
            _ if !text.is_empty() => {
                let rich = Rich::layout(ui, block, Kind::Article, a.w, None);
                rich.draw(ui, a.down(h));
                h += rich.body.height + 14.4;
            }
            _ => {}
        }
    }
    h
}
fn article_footer(ui: &mut Ui<'_>, info: &Value, b: Area, px: f32, action: Action) {
    let p = ui.p;
    let label = if n(&info["commentCount"]) > 0 {
        format!("查看评论 ({})", count(&info["commentCount"], true))
    } else {
        "查看评论".into()
    };
    b.fill(ui, 1., 0., p.line);
    let a = b.inset(px, 13.);
    a.fill(ui, 40., 20., p.soft);
    a.edge(ui, 40., 20., p.line);
    let width = inline_width(ui, &label, 13., true);
    let content = a.limit(width + 22.4);
    glyph(ui, "comment", content.x, content.y + 12.4, 15.2, p.ink);
    content
        .at(22.4, 0., width)
        .center(ui, &label, 40., 13., true, p.ink);
    a.hit(ui, 40., action);
}

// CommentSection and CommentItem use the canonical comment target supplied by
// the host. Reply trees carry a different root and parent for nested replies.
struct Comments<'a> {
    page: &'a Page,
    data: &'a Value,
    target: Value,
    account: u64,
    badges: bool,
    root: u64,
}
impl<'a> Comments<'a> {
    fn new(ui: &Ui<'_>, page: &'a Page) -> Self {
        let data = &page.extra["comments"];
        let p = &ui.route.params;
        let account = if page.extra["auth"].is_object() {
            n(&page.extra["auth"]["user"]["id"])
        } else if signed_in(ui) {
            n(&ui.auth["user"]["id"])
        } else {
            0
        };
        let badges = page.extra["settings"]["showCommentBadges"]
            .as_bool()
            .unwrap_or(ui.settings["showCommentBadges"] == true);
        let mut target = json!({});
        for k in ["oidStr", "replyType"] {
            target[k] = if data[k].is_null() {
                p[k].clone()
            } else {
                data[k].clone()
            };
        }
        if s(&target["oidStr"]).is_empty() {
            if n(&p["aid"]) != 0 {
                target["aid"] = p["aid"].clone();
            }
            if !s(&p["videoId"]).is_empty() {
                target["videoId"] = p["videoId"].clone();
            }
        }
        Self {
            page,
            data,
            target,
            account,
            badges,
            root: n(&p["root"]),
        }
    }
    fn compose(&self, root: u64, parent: u64, name: &str) -> Action {
        let prefix = if root != parent && !name.is_empty() {
            format!("回复 @{name}：")
        } else {
            String::new()
        };
        self.compose_with(root, parent, name, &prefix)
    }
    fn compose_with(&self, root: u64, parent: u64, name: &str, prefix: &str) -> Action {
        if self.account == 0 {
            return login();
        }
        let mut payload = patch(&self.target, json!({"message":"$input"}));
        if parent != 0 {
            payload["root"] = json!(root);
            payload["parent"] = json!(parent);
        }
        let label = if !name.is_empty() {
            format!("回复 {name}")
        } else if parent != 0 {
            "回复楼主".into()
        } else {
            "写评论".into()
        };
        input(&label, prefix, Action::Run("comments.post", payload))
    }
    fn header(&self, ui: &mut Ui<'_>, a: Area) -> f32 {
        if self.root > 0 {
            return 0.;
        }
        let by_time = ui.route.params["sort"] == "time";
        let entries = [
            crate::tabs::Entry::new(
                "按热度",
                !by_time,
                filter(ui.route, json!({"sort":"hot","_delete":null,"emotes":null})),
            ),
            crate::tabs::Entry::new(
                "按时间",
                by_time,
                filter(
                    ui.route,
                    json!({"sort":"time","_delete":null,"emotes":null}),
                ),
            ),
        ];
        crate::tabs::text_tabs(ui, "comments.sort", a.x, a.y, a.w, &entries, 13.5) + 4.
    }
    fn composer(&self, ui: &mut Ui<'_>, a: Area) -> f32 {
        let p = ui.p;
        let coarse = touch(ui);
        if self.account == 0 {
            let prompt = "登录后即可发表评论、点赞和回复";
            let lh = if coarse { 44. } else { 34. };
            let width = inline_width(ui, "去登录", 14., true) + 25.6;
            let inner = a.inset(14.6, 9.8);
            let wrap = inner.w < inline_width(ui, prompt, 13., false) + 10.4 + width;
            let offset = if wrap { 29.9 } else { 0. };
            let h = 19.6 + lh + offset;
            a.fill(ui, h, 12., p.soft);
            a.edge(ui, h, 12., p.line);
            inner.line(
                ui,
                prompt,
                if wrap { 19.5 } else { lh },
                13.,
                false,
                p.muted,
            );
            let link = inner.at(if wrap { 0. } else { inner.w - width }, offset, width);
            link.center(ui, "去登录", lh, 14., true, p.ink);
            link.hit(ui, lh, login());
            return h;
        }
        let (start, end) = if ui.w <= 420. { (13., 5.) } else { (16.2, 6.6) };
        let slot = if coarse { 44. } else { 32. };
        let mut h = if coarse { 48.4 } else { 44.4 };
        let emoji = a.w - end - slot * 2. - 4.;
        a.fill(ui, h, h / 2., p.soft);
        a.edge(ui, h, h / 2., p.line);
        let label = if self.root > 0 {
            "回复楼主"
        } else {
            "发一条友善的评论..."
        };
        a.at(start, 0., emoji - start - 3.2)
            .line(ui, label, h, 14., false, p.tertiary);
        let selected = ui.route.params["emotes"] == true;
        let smile = a.at(emoji, (h - slot) * 0.5, slot);
        if selected {
            smile.fill(ui, slot, slot / 2., p.hover);
        }
        glyph(
            ui,
            "smile",
            smile.x + slot / 2. - 8.,
            smile.y + slot / 2. - 8.,
            16.,
            p.muted,
        );
        glyph(
            ui,
            "send",
            a.x + a.w - end - slot * 0.5 - 7.6,
            a.y + h * 0.5 - 7.6,
            15.2,
            p.muted.with_a(107),
        );
        if !ui.pending {
            let write = buttons(self.page)
                .find(|b| matches!(b.label.as_str(), "写评论" | "回复楼主"))
                .map(|b| b.action.clone())
                .unwrap_or_else(|| self.compose(self.root, self.root, ""));
            // Toggle emotes locally via ui.params without reloading or wiping comments.
            let emote = local(json!({"emotes":!selected}));
            a.hit(ui, h, write);
            smile.hit(ui, slot, emote);
        }
        crate::components::disclosure(ui, "comments.emotes", selected, |ui| {
            h += self.emotes(ui, a.down(h));
        });
        h
    }
    fn emotes(&self, ui: &mut Ui<'_>, a: Area) -> f32 {
        // Prefer cached emotePackages in page.extra so opening the picker is
        // instantaneous without wiping comments; fall back to block buttons.
        let mut owned_packages: Vec<(String, Vec<Button>)> = Vec::new();
        for package in list(&self.page.extra["emotePackages"]) {
            let name = s(&package["name"]);
            let choices: Vec<_> = list(&package["emotes"])
                .iter()
                .filter_map(|item| {
                    let text = s(&item["text"]);
                    (!text.is_empty()).then(|| {
                        Button::new(text, self.compose_with(self.root, self.root, "", text))
                    })
                })
                .collect();
            if !choices.is_empty() {
                owned_packages.push((name.to_owned(), choices));
            }
        }
        if owned_packages.is_empty() {
            for pair in self.page.blocks.windows(2) {
                if let [Block::Section(name), Block::Buttons(items)] = pair
                    && !items.is_empty()
                {
                    owned_packages.push((name.clone(), items.clone()));
                }
            }
        }
        let b = a.inset(8., 6.);
        let tab_h = if touch(ui) { 44. } else { 32. };
        if owned_packages.is_empty() {
            if !ui.loading {
                return 0.;
            }
            let mut x = 0.;
            for w in [58., 64., 54., 66.] {
                if x + w > b.w {
                    break;
                }
                b.at(x, 0., w).fill(ui, tab_h, tab_h * 0.5, ui.p.soft);
                x += w + 6.;
            }
            let grid_y = tab_h + 10.;
            let cell = 44.;
            let cols = (((b.w + 8.) / (cell + 8.)).floor() as usize).max(1);
            for r in 0..2 {
                for c in 0..cols.min(7) {
                    b.at(
                        c as f32 * (cell + 8.),
                        grid_y + r as f32 * (cell + 8.),
                        cell,
                    )
                    .fill(ui, cell, 10., ui.p.soft);
                }
            }
            return 6. + grid_y + 2. * (cell + 8.);
        }
        let selected = (n(&ui.route.params["_emotes"]) as usize).min(owned_packages.len() - 1);
        let tabs: Vec<_> = owned_packages
            .iter()
            .enumerate()
            .map(|(i, (name, _))| {
                Button::new(name.as_str(), local(json!({"_emotes":i}))).active(i == selected)
            })
            .collect();
        let mut h = 6. + pill_strip_buttons(ui, b, "comments.packages", tab_h, 12.48, &tabs) + 8.;
        h += ui.buttons(&owned_packages[selected].1, b.x, a.y + h, b.w);
        h
    }
    fn author(&self, ui: &mut Ui<'_>, a: Area, item: &Value) -> f32 {
        let p = ui.p;
        let name = fallback(s(&item["memberName"]), "用户");
        let mut dx = a.line(ui, name, 21.6, 13., true, p.ink);
        a.at(0., 0., dx).hit(ui, 21.6, user(&item["memberMid"]));
        let mut h = 21.6;
        let level = n(&item["memberLevel"]);
        for (show, label, height, pad) in [
            (item["isUp"] == true, "UP", 16.77, 12.6),
            (item["isPinned"] == true, "置顶", 18.77, 14.16),
            (
                self.badges && level != 0,
                &format!("LV{level}"),
                16.45,
                10.24,
            ),
        ] {
            if !show {
                continue;
            }
            let bold = !label.starts_with("LV");
            let w = inline_width(ui, label, 11., bold) + pad;
            if dx + 5.6 + w > a.w {
                h += 27.2;
                dx = 0.;
            } else {
                dx += 5.6;
            }
            let tag = a.at(dx, h - 10.8 - height / 2., w);
            tag.fill(ui, height, 6., p.soft);
            if label == "置顶" {
                tag.edge(ui, height, 6., p.line);
            }
            tag.center(
                ui,
                label,
                height,
                11.,
                bold,
                if bold { p.secondary } else { p.muted },
            );
            dx += w;
        }
        h
    }
    fn meta(&self, ui: &mut Ui<'_>, a: Area, item: &Value, root: u64, sub: bool) -> f32 {
        let p = ui.p;
        let rpid = n(&item["rpid"]);
        let liked = item["liked"] == true;
        let like_label = if n(&item["likeCount"]) > 0 {
            count(&item["likeCount"], true)
        } else {
            "赞".into()
        };
        let payload = patch(&self.target, json!({"rpid":rpid}));
        let like = if self.account == 0 {
            login()
        } else {
            Action::Run("comments.like", patch(&payload, json!({"liked":!liked})))
        };
        let reply = self.compose(root, rpid, s(&item["memberName"]));
        let copy = Action::Run("ui.copy", json!({"text":item["message"]}));
        let compact = ui.w <= 420.;
        let mut actions = vec![
            (
                like_label.as_str(),
                if liked { "liked" } else { "like" },
                like,
            ),
            ("回复", if compact || sub { "" } else { "comment" }, reply),
            ("复制", "", copy),
        ];
        if self.account != 0 && self.account == n(&item["memberMid"]) {
            if n(&ui.route.params["_delete"]) == rpid {
                actions.push(("确认删除", "", Action::Run("comments.delete", payload)));
                actions.push(("取消", "", local(json!({"_delete":null}))));
            } else {
                actions.push(("删除", "", local(json!({"_delete":rpid}))));
            }
        }
        let height = if touch(ui) { 44. } else { 32. };
        let font = if compact { 11.52 } else { 12. };
        let icon = if compact { 12.48 } else { 13.12 };
        let pad = if compact || sub {
            4.
        } else if touch(ui) {
            5.12
        } else {
            6.4
        };
        let gap = if sub {
            3.2
        } else if compact {
            1.6
        } else {
            2.4
        };
        let stride = icon + if compact || sub { 3.2 } else { 4. };
        let min_touch_w = if touch(ui) { 44. } else { 0. };
        let widths: Vec<_> = actions
            .iter()
            .map(|(label, glyph, _)| {
                let width = inline_width(ui, label, font, *glyph == "liked")
                    + 2. * pad
                    + if glyph.is_empty() { 0. } else { stride };
                let width = if *label == "复制" {
                    width.max(2.6 * font)
                } else {
                    width
                };
                width.max(min_touch_w)
            })
            .collect();
        let total = widths.iter().sum::<f32>() + gap * widths.len().saturating_sub(1) as f32;
        let mut stamp = relative_time(&item["ctime"]);
        let location = s(&item["location"]);
        if self.badges && !location.is_empty() {
            if !stamp.is_empty() {
                stamp.push_str(" · ");
            }
            if !location.starts_with("IP属地") {
                stamp.push_str("IP属地：");
            }
            stamp.push_str(location);
        }
        let ts = if sub { 11.52 } else { 12. };
        let mut x = if stamp.is_empty() {
            0.
        } else {
            inline_width(ui, &stamp, ts, false)
                + if sub {
                    4.8
                } else if compact {
                    4.
                } else {
                    5.6
                }
        };
        let wrap = x > 0. && x + total > a.w;
        let mut h = if wrap {
            ts * 1.5 + if compact && !sub { 4. } else { 2.4 }
        } else {
            0.
        };
        if wrap {
            x = 0.;
        }
        a.line(
            ui,
            &stamp,
            if wrap { ts * 1.5 } else { height },
            ts,
            false,
            p.muted,
        );
        for ((label, name, action), width) in actions.into_iter().zip(widths) {
            if x > 0. && x + width > a.w + 0.01 {
                h += height + 2.4;
                x = 0.;
            }
            let b = a.at(x, h, width);
            let color = if name == "liked" {
                accent_ink(ui)
            } else if label == "确认删除" {
                p.danger
            } else {
                p.muted
            };
            let draw_btn = |ui: &mut Ui<'_>| {
                if name.is_empty() {
                    b.center(ui, label, height, font, false, color);
                } else {
                    glyph(
                        ui,
                        name,
                        b.x + pad,
                        b.y + (height - icon) / 2.,
                        icon,
                        if name == "liked" { p.accent } else { color },
                    );
                    b.at(pad + stride, 0., width - 2. * pad - stride).center(
                        ui,
                        label,
                        height,
                        font,
                        name == "liked",
                        color,
                    );
                }
                b.hit(ui, height, action);
            };
            if label == "确认删除" || label == "取消" {
                crate::components::disclosure(ui, "comments.delete", true, draw_btn);
            } else {
                draw_btn(ui);
            }
            x += width + gap;
        }
        h + height
    }

    fn item(
        &self,
        ui: &mut Ui<'_>,
        a: Area,
        item: &Value,
        root: u64,
        sub: bool,
        last: bool,
    ) -> f32 {
        let rpid = n(&item["rpid"]);
        if rpid == 0 {
            return 0.;
        }
        let p = ui.p;
        let (side, gap, px, py) = if !sub {
            (32., 10.4, 2.4, 13.6)
        } else if ui.w <= 420. {
            (24., 7.2, 0., 8.8)
        } else {
            (26.4, 8., 0., 8.8)
        };
        let av = a.at(px, py, side);
        av.avatar(
            ui,
            s(&item["memberAvatar"]),
            fallback(s(&item["memberName"]), "?"),
            11.84,
        );
        av.hit(ui, side, user(&item["memberMid"]));
        let b = a.at(px + side + gap, py, a.w - 2. * px - side - gap);
        let mut h = self.author(ui, b, item) + 4.8;
        let rich = Rich::layout(
            ui,
            item,
            if sub { Kind::Reply } else { Kind::Comment },
            b.w,
            None,
        );
        rich.draw(ui, b.down(h));
        h += rich.body.height;
        let pics = list(&item["pictures"]);
        if !pics.is_empty() {
            let width = b.w.min(84.);
            let per_row = ((b.w + 7.2) / (width + 7.2)).floor().max(1.) as usize;
            for (i, pic) in pics.iter().enumerate() {
                if i % per_row == 0 {
                    h += 7.2 + width;
                }
                let rect = b.at((i % per_row) as f32 * (width + 7.2), h - width, width);
                rect.photo(ui, image_url(pic), width, 8.);
                rect.hit(ui, width, image_link(pics, i, &Value::Null));
            }
        }
        if item["upLiked"] == true {
            let label = "UP 觉得很赞";
            let size = inline_width(ui, label, 11.52, false);
            let tag = b.at(0., h + 5.6, size + 32.);
            tag.fill(ui, 19.392, 9.696, p.soft);
            glyph(ui, "heart", tag.x + 8., tag.y + 3.936, 11.52, p.accent);
            tag.at(24., 0., size)
                .center(ui, label, 19.392, 11.52, false, p.muted);
            h += 24.992;
        }
        h += 6.4;
        h += self.meta(ui, b.down(h), item, if sub { root } else { rpid }, sub);
        if !sub {
            let full = self.root == rpid;
            let previews = if full {
                list(&self.data["items"])
            } else {
                list(&item["repliesPreview"])
            };
            let total = n(&item["replyCount"]).max(previews.len() as u64);
            if full || total > 0 {
                h += 12.;
                let (margin, pad) = if ui.w <= 420. { (0., 10.4) } else { (1.6, 12.) };
                let start = h;
                let dx = margin + 2. + pad;
                let inner = b.at(dx, h, b.w - dx);
                let mut y = 1.6;
                let mut replies = previews
                    .iter()
                    .filter(|v| n(&v["rpid"]) != rpid && n(&v["rpid"]) > 0)
                    .peekable();
                while let Some(reply) = replies.next() {
                    y += self.item(
                        ui,
                        inner.down(y),
                        reply,
                        rpid,
                        true,
                        replies.peek().is_none(),
                    );
                }
                y += 2.4;
                let bh = if touch(ui) { 44. } else { 34. };
                let mut left = 0.;
                let mut controls = Vec::new();
                if full {
                    if self.page.next.is_some() {
                        controls.push((
                            "加载更多回复".to_owned(),
                            "down",
                            Action::Run("ui.append", Value::Null),
                        ));
                    }
                    controls.push(("收起".to_owned(), "up", Action::Back));
                } else {
                    let mut target = patch(&self.target, json!({"root":rpid,"commentCount":total}));
                    for key in ["videoId", "partId", "authorMid"] {
                        if !ui.route.params[key].is_null() {
                            target[key] = ui.route.params[key].clone();
                        }
                    }
                    controls.push((
                        format!("查看全部 {total} 条回复"),
                        "down",
                        go("comments", target),
                    ));
                }
                for (label, icon, action) in controls {
                    let width = inline_width(ui, &label, 12., false);
                    if left > 0. && left + width + 17.6 > inner.w {
                        left = 0.;
                        y += bh + 9.6;
                    }
                    let b = inner.at(left, y, width);
                    b.center(ui, &label, bh, 12., false, p.muted);
                    glyph(
                        ui,
                        icon,
                        b.x + width + 4.,
                        b.y + (bh - 13.6) * 0.5,
                        13.6,
                        p.muted,
                    );
                    b.at(-8., 0., width + 33.6).hit(ui, bh, action);
                    left += width + 35.2;
                }
                y += bh + 2.4;
                b.at(margin, start, 2.).fill(ui, y, 0., p.strong);
                h += y;
            }
        }
        h += py * 2.;
        if !sub || !last {
            a.down(h).fill(ui, 1., 0., p.line);
            h += 1.;
        }
        h
    }
    fn draw(&self, ui: &mut Ui<'_>, a: Area) -> f32 {
        let mut h = self.header(ui, a);
        h += self.composer(ui, a.down(h)) + 12.;
        if n(&ui.route.params["_delete"]) == 0 {
            crate::components::disclosure(ui, "comments.delete", false, |_| {});
        }
        crate::tabs::route_body(ui, "comments.sort", |ui| {
            h += error_blocks(ui, self.page, a.down(h));
            let top = &self.data[if self.root == 0 { "pinned" } else { "root" }];
            let mut any = false;
            if n(&top["rpid"]) > 0 {
                any = true;
                h += self.item(ui, a.down(h), top, self.root, false, false);
            }
            // Replies normally live in their root's indented column. The host
            // can omit a hidden or deleted root while keeping its replies.
            if self.root == 0 || !any {
                for item in list(&self.data["items"]) {
                    if n(&item["rpid"]) == 0 || item["rpid"] == top["rpid"] {
                        continue;
                    }
                    any = true;
                    h += self.item(ui, a.down(h), item, self.root, self.root != 0, false);
                }
            } else {
                return;
            }
            if ui.loading && !any {
                // Match loaded 32x32 avatar at x=2.4 and text column offset 44.8.
                for _ in 0..4 {
                    a.at(2.4, h + 13.6, 32.).fill(ui, 32., 16., ui.p.soft);
                    h += 28.2 + skeleton_lines(ui, a.at(44.8, h + 13.6, (a.w - 47.2).max(1.)), 3);
                    a.down(h - 1.).fill(ui, 1., 0., ui.p.line);
                }
            } else if self.page.next.is_some() {
                let height = if touch(ui) { 44. } else { 38. };
                let button = a.limit(120.).down(h + 12.);
                button.center(
                    ui,
                    if self.root == 0 {
                        "加载更多评论"
                    } else {
                        "加载更多回复"
                    },
                    height,
                    14.,
                    false,
                    ui.p.secondary,
                );
                button.hit(ui, height, Action::Run("ui.append", Value::Null));
                h += 12. + height;
            } else if !any && self.data.is_object() {
                h += empty(
                    ui,
                    a.down(h),
                    if self.root == 0 {
                        "暂无评论，来抢个沙发吧"
                    } else {
                        "暂无可显示的回复"
                    },
                );
            } else if any && self.data["isEnd"] == true {
                a.down(h + 13.6)
                    .center(ui, "没有更多评论了", 18., 12., false, ui.p.tertiary);
                h += 31.6;
            }
        });
        h
    }
}

// ImageGalleryLightbox.vue. Keep the intrinsic aspect ratio when the
// gateway completes a request after this retained scene has been built.
#[derive(Clone, Copy)]
struct PhotoFrame {
    w: f32,
    h: f32,
    stage_h: f32,
    bottom: f32,
    intrinsic: [f32; 2],
    zoomed: bool,
}
impl PhotoFrame {
    const PAN: f32 = 320.;
    fn pan(self) -> f32 {
        if self.zoomed { Self::PAN } else { 0. }
    }
    fn bounds(self, decoded: [f32; 2]) -> Rect {
        // Original dimensions survive the image cache's edge-size cap.
        let [iw, ih] = if decoded.iter().all(|v| *v > 0.) {
            // Use the loaded raster's aspect ratio even if its metadata was stale.
            let original_edge = self.intrinsic[0].max(self.intrinsic[1]);
            let factor = (original_edge / decoded[0].max(decoded[1])).max(1.);
            [decoded[0] * factor, decoded[1] * factor]
        } else {
            self.intrinsic
        };
        if iw <= 0. || ih <= 0. {
            return Rect::from_wh(0., 0.);
        }
        let max_w = (self.w * 0.94).min(1088.);
        let max_h = (self.h - 88.).max(1.);
        let scale = (max_w / iw).min(max_h / ih).min(1.) * if self.zoomed { 2. } else { 1. };
        let (w, h) = (iw * scale, ih * scale);
        Rect::from_xywh(
            self.pan() + (self.w - w) / 2.,
            self.pan() + (self.stage_h + 8. - self.bottom - h) / 2.,
            w,
            h,
        )
    }
    fn image_bounds(self, image: &Option<skia_safe::Image>) -> Rect {
        let decoded = image
            .as_ref()
            .map_or([0., 0.], |i| [i.width() as f32, i.height() as f32]);
        self.bounds(decoded)
    }
    #[cfg(test)]
    fn bind(
        self,
        engine: &mut lim_ui_core::UiEngine,
        scene: &mut crate::scene::Scene,
        parent: lim_ui_core::NodeId,
        url: &str,
    ) {
        self.bind_animated(engine, scene, parent, url, 0, None, None, None);
    }

    #[allow(clippy::too_many_arguments)]
    fn bind_animated(
        self,
        engine: &mut lim_ui_core::UiEngine,
        scene: &mut crate::scene::Scene,
        parent: lim_ui_core::NodeId,
        url: &str,
        index: usize,
        zoom_slot: Option<lim_ui_core::Slot<[f32; 2]>>,
        slide_slot: Option<lim_ui_core::Slot<[f32; 2]>>,
        loaded: Option<std::rc::Rc<std::cell::Cell<bool>>>,
    ) {
        use crate::image_view::{ImageFade, ImageRole, ImageStage};
        use lim_ui_core::{
            BoundsPolicy, ClipScope, DrawOp, ImageSource, NodeShape, Reactive, VisualSpec,
        };
        let (w, h) = (self.w + 2. * self.pan(), self.stage_h + 2. * self.pan());
        let slot = engine.create_slot(None::<skia_safe::Image>);
        let alpha = engine.create_slot(1.0_f32);
        let mut deps = vec![slot.into()];
        if let Some(zs) = zoom_slot {
            deps.push(zs.into());
        }
        if let Some(ss) = slide_slot {
            deps.push(ss.into());
        }
        let animated_rect =
            move |base: Rect, zoom_val: Option<f32>, slide_val: Option<f32>| -> Rect {
                if base.is_empty() {
                    return base;
                }
                let mut rect = base;
                if let Some(scale) = zoom_val {
                    let target = if self.zoomed { 2. } else { 1. };
                    let ratio = (scale / target).clamp(0.5, 2.0);
                    let cx = rect.center_x();
                    let cy = rect.center_y();
                    let nw = rect.width() * ratio;
                    let nh = rect.height() * ratio;
                    rect = Rect::from_xywh(cx - nw * 0.5, cy - nh * 0.5, nw, nh);
                }
                if let Some(cur) = slide_val {
                    let dx = (index as f32 - cur).clamp(-1., 1.) * self.w.min(120.);
                    rect = rect.with_offset((dx, 0.));
                }
                rect
            };
        let loaded_flag = loaded.clone();
        let shape = Reactive::dynamic(deps.clone(), move |ctx| {
            let img = ctx.read(slot)?;
            if let Some(flag) = &loaded_flag {
                flag.set(img.is_some());
            }
            let zoom_val = zoom_slot.and_then(|s| ctx.read(s).ok().map(|v| v[0]));
            let slide_val = slide_slot.and_then(|s| ctx.read(s).ok().map(|v| v[0]));
            let dst = animated_rect(self.image_bounds(img), zoom_val, slide_val);
            let r = if self.zoomed { 20. } else { 10. };
            Ok(NodeShape::RRect(skia_safe::RRect::new_rect_xy(dst, r, r)))
        });
        let dst = Reactive::dynamic(deps, move |ctx| {
            let img = ctx.read(slot)?;
            if let Some(flag) = &loaded {
                flag.set(img.is_some());
            }
            let zoom_val = zoom_slot.and_then(|s| ctx.read(s).ok().map(|v| v[0]));
            let slide_val = slide_slot.and_then(|s| ctx.read(s).ok().map(|v| v[0]));
            Ok(animated_rect(self.image_bounds(img), zoom_val, slide_val))
        });
        let paint = match slide_slot {
            Some(ss) => Some(Reactive::dynamic([alpha.into(), ss.into()], move |ctx| {
                let fade_a = (*ctx.read(alpha)?).clamp(0.0, 1.0);
                let cur = ctx.read(ss)?[0];
                let dist = (index as f32 - cur).abs().min(1.);
                let mut p = Paint::default();
                p.set_alpha_f(fade_a * (0.25 + 0.75 * (1. - dist)));
                Ok(p)
            })),
            None => Some(Reactive::dynamic([alpha.into()], move |ctx| {
                let fade_a = (*ctx.read(alpha)?).clamp(0.0, 1.0);
                let mut p = Paint::default();
                p.set_alpha_f(fade_a);
                Ok(p)
            })),
        };
        let visual = VisualSpec {
            shape,
            clip: ClipScope::Content,
            content: vec![DrawOp::Image {
                image: ImageSource::Slot(slot),
                src: None,
                dst: Some(dst),
                sampling: skia_safe::SamplingOptions::new(
                    skia_safe::FilterMode::Linear,
                    skia_safe::MipmapMode::None,
                ),
                paint,
                bounds: BoundsPolicy::Auto,
            }],
            ..Default::default()
        };
        let node = scene.add(engine, parent, Rect::from_wh(w, h), visual);
        // A tap on the photo is inert. Only the surrounding backdrop closes.
        scene.actions.insert(node, Action::None);
        scene.images.push(crate::scene::ImageRef {
            node,
            slot,
            alpha,
            fade: ImageFade::default(),
            url: url.into(),
            role: ImageRole::Viewer,
            card: None,
            w,
            h,
            stage: ImageStage::Empty,
            awaiting: false,
            preview: None,
        });
    }
    fn draw(
        self,
        ui: &mut Ui<'_>,
        a: Area,
        url: &str,
        index: usize,
        zoom_slot: Option<lim_ui_core::Slot<[f32; 2]>>,
        slide_slot: Option<lim_ui_core::Slot<[f32; 2]>>,
        loaded: Option<std::rc::Rc<std::cell::Cell<bool>>>,
    ) {
        if self.stage_h <= 0. {
            return;
        }
        if self.zoomed {
            let pan = self.pan();
            ui.offsets.entry("image.pan-y").or_insert([0., pan]);
            ui.offsets.entry("image.pan-x").or_insert([pan, 0.]);
            ui.scroll("image.pan-y", a.x, a.y, self.w, self.stage_h, |ui| {
                let h = self.stage_h + 2. * pan;
                ui.hscroll("image.pan-x", 0., 0., self.w, h, |ui| {
                    self.bind_animated(
                        ui.engine, ui.scene, ui.parent, url, index, zoom_slot, slide_slot, loaded,
                    );
                    self.w + 2. * pan
                });
                h
            });
        } else {
            // This fixed stage also keeps wheel and drag events off the feed.
            ui.scroll("image.stage", a.x, a.y, self.w, self.stage_h, |ui| {
                self.bind_animated(
                    ui.engine, ui.scene, ui.parent, url, index, zoom_slot, slide_slot, loaded,
                );
                self.stage_h
            });
        }
    }
}

fn photo_button(ui: &mut Ui<'_>, a: Area, icon: &str, action: Action) {
    let nav = matches!(icon, "photo-prev" | "photo-next");
    let enabled = action != Action::None;
    let hover = enabled && !touch(ui) && ui.hovered(a.x, a.y, a.w, a.w);
    let (fill, edge, ink) = match (nav, hover) {
        (true, true) => (56, 61, 255),
        (true, false) => (31, 31, 230),
        (false, true) => (46, 56, 255),
        (false, false) => (26, 31, 235),
    };
    let alpha = |v: u8| {
        if enabled {
            v
        } else {
            (v as f32 * 0.24).round() as u8
        }
    };
    a.fill(ui, a.w, a.w / 2., Color::WHITE.with_a(alpha(fill)));
    a.edge(ui, a.w, a.w / 2., Color::WHITE.with_a(alpha(edge)));
    let d = if nav { 20. } else { 18. };
    let off = (a.w - d) / 2.;
    let color = if hover {
        Color::WHITE
    } else {
        Color::from_rgb(242, 243, 245)
    };
    glyph(ui, icon, a.x + off, a.y + off, d, color.with_a(alpha(ink)));
    // Even disabled arrows must intercept the dismissible backdrop.
    ui.hit(a.x, a.y, a.w, a.w, action);
}

fn lightbox(ui: &mut Ui<'_>, a: Area) -> f32 {
    let h = (ui.h - a.y).max(0.);
    let ink = Color::from_rgb(242, 243, 245);
    let top = (ui.settings["safeAreaInsetTop"].as_f64().unwrap_or(0.) as f32).max(13.59375);
    let bottom = (ui.settings["safeAreaInsetBottom"].as_f64().unwrap_or(0.) as f32).max(16.);
    let size = if touch(ui) { 44. } else { 40. };
    let toolbar_h = top + size + 8.;
    let stage = a.down(toolbar_h);
    let stage_h = (h - toolbar_h).max(0.);
    a.fill(ui, h, 0., Color::from_argb(235, 8, 9, 12));
    ui.hit(a.x, a.y, a.w, h, Action::Back);
    ui.hit(a.x, a.y, a.w, toolbar_h, Action::None);
    // Keep Tab navigation inside the modal while retaining the route below.
    ui.scene.order.clear();
    let close = a.at(a.w - 16. - size, top, size);
    let route = ui.route;
    let Some(gallery) = Lightbox::new(&route.params) else {
        photo_button(ui, close, "close", Action::Back);
        stage.center(ui, "图片不可用", stage_h, 14., false, ink);
        return h;
    };
    let photo = gallery.current();
    let failed = ui.image_failed(photo.url);
    let multi = gallery.photos.len() > 1;
    let nav = multi && ui.w > 639. && !touch(ui);
    let previous = gallery.step(-1);
    let next = gallery.step(1);
    let mut menu = gallery.links();
    if multi && !nav {
        // The Vue touch layout omits the side arrows. Also expose both
        // steps in the overflow menu for devices without swipe input.
        if previous != Action::None {
            menu.push(Button::new("上一张图片", previous.clone()));
        }
        if next != Action::None {
            menu.push(Button::new("下一张图片", next.clone()));
        }
    }
    let zoom = close.at(-size - 8., 0., size);
    let more = zoom.at(-size - 8., 0., size);
    if multi {
        let label = format!("{} / {}", gallery.index + 1, gallery.photos.len());
        let right = if menu.is_empty() { zoom.x } else { more.x };
        let width = (inline_width(ui, &label, 13., false) + 26.).min((right - a.x - 28.).max(0.));
        let badge = a.at(16., top + (size - 29.5) / 2., width);
        badge.fill(ui, 29.5, 14.75, Color::WHITE.with_a(26));
        badge.edge(ui, 29.5, 14.75, Color::WHITE.with_a(31));
        let counter = CopyBlock::new(
            ui,
            &label,
            (width - 24.).max(1.),
            13.,
            1.5,
            500,
            ink,
            Some(1),
        );
        counter.draw(ui, badge.inset(12., 5.));
        if !nav {
            badge.hit(ui, 29.5, Action::Menu(menu.clone()));
        }
    }
    if !menu.is_empty() {
        photo_button(ui, more, "more", Action::Menu(menu));
    }
    let toggle = if failed {
        Action::None
    } else {
        image_zoom(ui.route)
    };
    photo_button(
        ui,
        zoom,
        if gallery.zoomed {
            "photo-restore"
        } else {
            "photo-zoom"
        },
        toggle,
    );
    photo_button(ui, close, "close", Action::Back);

    if failed {
        let retry = photo.url.starts_with("http://127.0.0.1:");
        let y = (stage_h - if retry { 76. } else { 24. }) / 2.;
        stage
            .down(y)
            .center(ui, "图片加载失败", 24., 14., false, ink);
        if retry {
            let button = stage.down(y + 36.).limit(88.);
            button.fill(ui, 40., 20., Color::WHITE.with_a(26));
            button.edge(ui, 40., 20., Color::WHITE.with_a(31));
            button.center(ui, "重试", 40., 14., false, ink);
            button.hit(ui, 40., Action::Refresh);
        }
    } else {
        let target_scale = if gallery.zoomed { 2.0 } else { 1.0 };
        let zoom_slot = ui.scene.tab_line.select(
            ui.engine,
            "image.zoom",
            a.w,
            [target_scale, 0.],
            ui.scene.reduced,
        );
        let slide_slot = ui.scene.tab_line.select(
            ui.engine,
            "image.slide",
            a.w,
            [gallery.index as f32, 0.],
            ui.scene.reduced,
        );
        let loaded = std::rc::Rc::new(std::cell::Cell::new(false));
        if ui.images.pending() {
            static LIGHTBOX_SPIN: std::sync::OnceLock<std::time::Instant> =
                std::sync::OnceLock::new();
            let flag = std::rc::Rc::clone(&loaded);
            let reduced = ui.scene.reduced;
            let spin = move |canvas: &skia_safe::Canvas| {
                if flag.get() {
                    return;
                }
                let deg = if reduced {
                    0.
                } else {
                    let t = crate::motion::elapsed(LIGHTBOX_SPIN.get_or_init(crate::motion::now))
                        .as_secs_f64();
                    (t % 0.96 / 0.96 * 360.) as f32
                };
                let mut paint = Paint::default();
                paint
                    .set_anti_alias(true)
                    .set_style(PaintStyle::Stroke)
                    .set_stroke_cap(PaintCap::Round)
                    .set_stroke_width(2.)
                    .set_color(ink.with_a(180));
                canvas.draw_arc(Rect::from_xywh(2., 2., 24., 24.), deg, 240., false, &paint);
            };
            let sx = stage.x + (a.w - 28.) * 0.5;
            let sy = stage.y + (stage_h - 28.) * 0.5;
            if reduced {
                ui.paint(sx, sy, 28., 28., spin);
            } else {
                crate::controls::indicator(ui, [sx, sy, 28., 28.], spin);
            }
        }
        PhotoFrame {
            w: a.w,
            h,
            stage_h,
            bottom,
            intrinsic: photo.size,
            zoomed: gallery.zoomed,
        }
        .draw(
            ui,
            stage,
            photo.url,
            gallery.index,
            zoom_slot,
            slide_slot,
            Some(loaded),
        );
    }
    if nav {
        let mid = (stage_h - 44.) / 2.;
        photo_button(ui, stage.at(16., mid, 44.), "photo-prev", previous);
        photo_button(ui, stage.at(a.w - 60., mid, 44.), "photo-next", next);
    }
    h
}

pub fn is_drawer(route: &Route) -> bool {
    matches!(route.name, "dynamic" | "comments" | "image")
        || route.name == "space"
            && route.params["standalone"] != true
            && matches!(s(&route.params["tab"]), "followers" | "followings")
}
fn drawer_title(ui: &Ui<'_>, page: &Page) -> String {
    match ui.route.name {
        "space" if is_self(ui) => "我的关注与粉丝".into(),
        "space" => format!(
            "{}的社交关系",
            fallback(s(&page.extra["profile"]["name"]), "UP 主")
        ),
        "dynamic" => {
            if s(&page.extra["article"]["title"]).is_empty()
                && s(&ui.route.params["title"]).is_empty()
            {
                "动态全文".into()
            } else {
                "专栏全文".into()
            }
        }
        _ => {
            let what = if n(&ui.route.params["root"]) == 0 {
                "评论"
            } else {
                "回复"
            };
            let total = &page.extra["comments"]["total"];
            let total = if total.is_null() {
                &ui.route.params["commentCount"]
            } else {
                total
            };
            if n(total) == 0 {
                what.into()
            } else {
                format!("{what} · {}", count(total, true))
            }
        }
    }
}
fn drawer(ui: &mut Ui<'_>, page: &Page, a: Area, viewport: f32, backdrop: bool) -> f32 {
    let p = ui.p;
    let mobile = ui.w <= MOBILE;
    let width = if mobile {
        a.w
    } else {
        (ui.w * 0.9).min(416.).min(a.w)
    };
    let height = if mobile {
        (ui.h * 0.82).min(viewport)
    } else {
        viewport
    };
    let sheet = a.at(a.w - width, viewport - height, width);
    let px = if mobile { 20. } else { 24. };
    let inner = if mobile {
        sheet.down(1.)
    } else {
        sheet.at(1., 0., width - 1.)
    };
    if backdrop {
        a.fill(ui, viewport, 0., p.scrim);
        a.hit(ui, viewport, Action::Back);
    }
    ui.hit(sheet.x, sheet.y, width, height, Action::None);
    sheet.shadow(ui, height, 16.);
    sheet.fill(ui, height, 16., p.line);
    inner.fill(
        ui,
        if mobile { height - 1. } else { height },
        15.,
        p.surface,
    );
    // The straight edges of the drawer meet the viewport edge.
    if mobile {
        sheet.down(16.).fill(ui, height - 16., 0., p.surface);
        inner.limit(36.).down(11.2).fill(ui, 4., 2., p.strong);
    } else {
        sheet
            .at(16., 0., width - 16.)
            .fill(ui, height, 0., p.surface);
    }
    let size = if touch(ui) { 44. } else { 36. };
    let header_y = if mobile { 22.4 + 3.2 } else { 20. };
    let header_h = size - 11.2;
    let close = inner.at(inner.w - px + 7.2 - size, header_y - 5.6, size);
    let title = drawer_title(ui, page);
    let header = inner.at(px, header_y, close.x - inner.x - px - 16.);
    header.line(ui, &title, header_h, 15., true, p.ink);
    ui.icon(
        "close",
        close.x + size / 2. - 8.8,
        close.y + size / 2. - 8.8,
        17.6,
        p.secondary,
    );
    close.hit(ui, size, Action::Back);
    let head = header_y + header_h + if mobile { 12. } else { 14.4 };
    let info = article_info(page, ui.route);
    let footer = if ui.route.name == "dynamic"
        && (page.extra["article"].is_object() || !s(&ui.route.params["commentIdStr"]).is_empty())
    {
        comment_link(&info, true)
    } else {
        Action::None
    };
    let has_footer = footer != Action::None;
    let pad = if mobile { 16. } else { 20. };
    let safe = if mobile {
        ui.settings["safeAreaInsetBottom"].as_f64().unwrap_or(0.) as f32
    } else {
        0.
    };
    let body_height =
        (height - safe - (inner.y - sheet.y) - head - if has_footer { 53. + pad } else { 0. })
            .max(0.);
    let id = match ui.route.name {
        "space" => "space.relations",
        "dynamic" => "dynamic.article",
        _ if n(&ui.route.params["root"]) != 0 => "comments.thread",
        _ => "comments.list",
    };
    let mut content_h = 0.;
    ui.scroll(id, inner.x, inner.y + head, inner.w, body_height, |ui| {
        let b = Area {
            x: px,
            y: 0.,
            w: (inner.w - 2. * px).max(1.),
        };
        if let Some(h) = initial_error(ui, page, b) {
            content_h = h;
            return h;
        }
        content_h = match ui.route.name {
            "space" => {
                let mut h = relations(ui, page, b);
                // A drawer can have a separate scroll owner from the page.
                if page.next.is_some() {
                    let more = b.limit(120.).down(h + 12.);
                    more.center(ui, "加载更多", 40., 14., false, p.secondary);
                    more.hit(ui, 40., Action::Run("ui.append", Value::Null));
                    h += 52.;
                }
                h
            }
            "dynamic" => article(ui, page, b),
            _ => Comments::new(ui, page).draw(ui, b),
        } + if has_footer { pad } else { px };
        content_h
    });
    if has_footer {
        article_footer(
            ui,
            &info,
            inner.down(head + content_h.min(body_height)),
            px,
            footer,
        );
    }
    viewport
}

fn read_tag_ids(value: &Value) -> BTreeSet<i64> {
    list(value)
        .iter()
        .filter_map(Value::as_i64)
        .filter(|&id| id != 0)
        .collect()
}

fn groups_create_action() -> Action {
    input(
        "分组名称（1 至 16 个字）",
        "",
        Action::Run("relation.createTag", json!({"name":"$input"})),
    )
}

fn groups_page(ui: &mut Ui<'_>, page: &Page, a: Area) -> f32 {
    let p = ui.p;
    let coarse = touch(ui);
    let a = a.limit(760.);
    let params = &ui.route.params;
    let mid = n(&params["mid"]);
    let tag_id = params["tagId"].as_i64();
    let bh = if coarse { 44. } else { 38. };
    let mut h = 0.;
    h += error_blocks(ui, page, a.down(h));
    let tags = list(&page.extra["groups"]);

    if mid != 0 {
        let name = fallback(s(&params["name"]), s(&page.extra["name"]));
        let heading = if name.is_empty() {
            "设置分组".to_owned()
        } else {
            format!("设置分组 · {name}")
        };
        a.down(h).line(ui, &heading, 28., 17., true, p.ink);
        h += 30.;
        a.down(h).line(
            ui,
            "选择要加入的分组，默认分组与其他分组互斥",
            20.,
            12.5,
            false,
            p.muted,
        );
        h += 28.;
        if tags.is_empty() {
            if ui.loading {
                let row_h = 56.;
                let card_h = 1. + 4. * (row_h + 1.);
                let card = a.down(h);
                card.panel(ui, card_h, 16.);
                for i in 0..4 {
                    let top = 1. + i as f32 * (row_h + 1.);
                    if i > 0 {
                        card.inset(1., top - 1.).fill(ui, 1., 0., p.line);
                    }
                    let row = card.inset(18., top);
                    row.at(0., (row_h - 14.) * 0.5, 112.)
                        .fill(ui, 14., 6., p.soft);
                    row.at(row.w - 40., (row_h - 22.) * 0.5, 40.)
                        .fill(ui, 22., 11., p.soft);
                }
                h += card_h + 18.;
                a.at(0., h, 96.).fill(ui, bh, bh * 0.5, p.soft);
                a.at(106., h, 84.).fill(ui, bh, bh * 0.5, p.soft);
                return h + bh + 16.;
            }
            return h + empty(ui, a.down(h), "暂无可用分组");
        }
        let stored = read_tag_ids(&page.extra["tagIds"]);
        let selected = if params["selectedTagIds"].is_array() {
            read_tag_ids(&params["selectedTagIds"])
        } else {
            stored.clone()
        };
        let row_h = if coarse { 56. } else { 52. };
        let card_h = 1. + tags.len() as f32 * (row_h + 1.);
        let card = a.down(h);
        card.panel(ui, card_h, 16.);
        for (i, tag) in tags.iter().enumerate() {
            let Some(id) = tag["tagId"].as_i64() else {
                continue;
            };
            let top = 1. + i as f32 * (row_h + 1.);
            if i > 0 {
                card.inset(1., top - 1.).fill(ui, 1., 0., p.line);
            }
            let mut toggled = selected.clone();
            let active = if id == 0 {
                toggled.clear();
                selected.is_empty()
            } else if toggled.remove(&id) {
                true
            } else {
                toggled.insert(id);
                false
            };
            let row = card.inset(18., top);
            let title = s(&tag["name"]);
            let meta = format!("{} 人", count(&tag["count"], true));
            row.at(0., 8., (row.w - 60.).max(0.))
                .line(ui, title, 20., 14., true, p.ink);
            row.at(0., 30., (row.w - 60.).max(0.))
                .line(ui, &meta, 16., 12., false, p.muted);
            crate::components::switch_keyed(
                ui,
                &format!("groups.tag.{id}"),
                row.x + row.w - 40.,
                row.y + row_h * 0.5,
                active,
                1.,
                true,
            );
            card.down(top)
                .hit(ui, row_h, local(json!({"selectedTagIds":toggled})));
        }
        h += card_h + 16.;
        let create_w = (inline_width(ui, "新建分组", 13., false) + 32.).max(92.);
        a.at(0., h, create_w)
            .action(ui, "新建分组", bh, false, groups_create_action());
        let mut cursor = create_w + 10.;
        if selected != stored {
            let ids = if selected.is_empty() {
                json!([0])
            } else {
                json!(selected)
            };
            let save_w = 88.;
            a.at(cursor, h, save_w).action(
                ui,
                "保存",
                bh,
                true,
                Action::Run("relation.setUserTags", json!({"fid":mid,"tagIds":ids})),
            );
            cursor += save_w + 10.;
            a.at(cursor, h, 80.).action(
                ui,
                "取消",
                bh,
                false,
                local(json!({"selectedTagIds":null})),
            );
        } else {
            a.at(cursor, h, 84.)
                .action(ui, "完成", bh, false, Action::Back);
        }
        return h + bh + 20.;
    }

    if let Some(_id) = tag_id {
        let group = &page.extra["group"];
        let members = list(&page.extra["items"]);
        let title = if group.is_object() {
            format!(
                "{} · {} 人",
                s(&group["name"]),
                count(&page.extra["total"], true)
            )
        } else if !page.title.is_empty() {
            page.title.clone()
        } else {
            "分组成员".to_owned()
        };
        a.down(h).line(ui, &title, 28., 17., true, p.ink);
        h += 38.;
        let tiny = ui.w <= 420.;
        let side: f32 = if tiny { 36. } else { 40. };
        let gap: f32 = if tiny { 8. } else { 12. };
        let row_bh: f32 = if coarse { 44. } else { 34. };
        let row_h = (side.max(row_bh) + 20.).max(64.);
        if members.is_empty() {
            if ui.loading {
                let card_h = 1. + 5. * (row_h + 1.);
                let card = a.down(h);
                card.panel(ui, card_h, 16.);
                for i in 0..5 {
                    let top = 1. + i as f32 * (row_h + 1.);
                    if i > 0 {
                        card.inset(1., top - 1.).fill(ui, 1., 0., p.line);
                    }
                    let row = card.inset(16., top);
                    row.at(0., (row_h - side) * 0.5, side)
                        .fill(ui, side, side * 0.5, p.soft);
                    let tw = (row.w - side - gap - 156.).max(0.);
                    row.at(side + gap, (row_h - 34.) * 0.5, tw * 0.52)
                        .fill(ui, 13.5, 6., p.soft);
                    row.at(side + gap, (row_h - 34.) * 0.5 + 20., tw * 0.8)
                        .fill(ui, 11.5, 5.5, p.soft);
                    row.at(row.w - 148., (row_h - row_bh) * 0.5, 68.).fill(
                        ui,
                        row_bh,
                        row_bh * 0.5,
                        p.soft,
                    );
                    row.at(row.w - 72., (row_h - row_bh) * 0.5, 72.).fill(
                        ui,
                        row_bh,
                        row_bh * 0.5,
                        p.soft,
                    );
                }
                return h + card_h + 16.;
            }
            return h + empty(ui, a.down(h), "这个分组还没有成员");
        }
        let card_h = 1. + members.len() as f32 * (row_h + 1.);
        let card = a.down(h);
        card.panel(ui, card_h, 16.);
        for (i, u) in members.iter().enumerate() {
            let top = 1. + i as f32 * (row_h + 1.);
            if i > 0 {
                card.inset(1., top - 1.).fill(ui, 1., 0., p.line);
            }
            let row = card.inset(16., top);
            let active = u["following"] == true || u["isFollowing"] == true;
            let follow_label = if active { "已关注" } else { "关注" };
            let follow_w = (inline_width(ui, follow_label, 12., true) + 22.).max(if coarse {
                56.
            } else {
                52.
            });
            let assign_w = (inline_width(ui, "设置分组", 12., false) + 22.).max(if coarse {
                72.
            } else {
                68.
            });
            let actions_w = follow_w + 8. + assign_w;
            let id_w = (row.w - actions_w - 10.).max(0.);
            let identity = row.at(0., 0., id_w);
            identity.at(0., (row_h - side) * 0.5, side).avatar(
                ui,
                first(u, &["avatarResourceId", "avatarUrl"]),
                s(&u["name"]),
                14.,
            );
            let sign = s(&u["sign"]);
            let copy = identity.at(
                side + gap,
                (row_h - if sign.is_empty() { 19. } else { 38. }) * 0.5,
                (id_w - side - gap).max(0.),
            );
            copy.line(ui, s(&u["name"]), 19., 14., true, p.ink);
            if !sign.is_empty() {
                copy.down(21.).line(ui, sign, 17., 12., false, p.muted);
            }
            identity.hit(ui, row_h, user(&u["mid"]));
            let follow_box = row.at(row.w - actions_w, (row_h - row_bh) * 0.5, follow_w);
            crate::components::pill(
                ui,
                Rect::from_xywh(follow_box.x, follow_box.y, follow_w, row_bh),
                if active { p.soft } else { p.cta },
                active.then_some(p.line),
            );
            follow_box.center(
                ui,
                follow_label,
                row_bh,
                12.,
                true,
                if active { p.secondary } else { p.on_cta },
            );
            follow_box.hit(ui, row_bh, follow_action(ui, &[], &u["mid"], active));
            let assign_box = row.at(row.w - assign_w, (row_h - row_bh) * 0.5, assign_w);
            crate::components::pill(
                ui,
                Rect::from_xywh(assign_box.x, assign_box.y, assign_w, row_bh),
                p.soft,
                Some(p.line),
            );
            assign_box.center(ui, "设置分组", row_bh, 12., false, p.ink);
            assign_box.hit(ui, row_bh, group_link(&[], u));
        }
        h += card_h + 16.;
        if page.next.is_some() {
            let more = a.limit(128.).down(h);
            more.action(
                ui,
                "加载更多",
                bh,
                false,
                Action::Run("ui.append", Value::Null),
            );
            h += bh + 16.;
        }
        return h;
    }

    // Group list view
    let create_w = (inline_width(ui, "新建分组", 14., true) + 36.).max(108.);
    a.at(0., h, create_w)
        .action(ui, "新建分组", bh, true, groups_create_action());
    h += bh + 16.;
    let row_h = if coarse { 68. } else { 62. };
    if tags.is_empty() {
        if ui.loading {
            let card_h = 1. + 4. * (row_h + 1.);
            let card = a.down(h);
            card.panel(ui, card_h, 16.);
            for i in 0..4 {
                let top = 1. + i as f32 * (row_h + 1.);
                if i > 0 {
                    card.inset(1., top - 1.).fill(ui, 1., 0., p.line);
                }
                let row = card.inset(16., top);
                row.at(0., (row_h - 36.) * 0.5, 36.)
                    .fill(ui, 36., 18., p.soft);
                row.at(48., (row_h - 34.) * 0.5, 112.)
                    .fill(ui, 14., 6., p.soft);
                row.at(48., (row_h - 34.) * 0.5 + 20., 68.)
                    .fill(ui, 11.5, 5.5, p.soft);
            }
            return h + card_h + 16.;
        }
        return h + empty(ui, a.down(h), "暂无关注分组");
    }
    let card_h = 1. + tags.len() as f32 * (row_h + 1.);
    let card = a.down(h);
    card.panel(ui, card_h, 16.);
    let btn_h = if coarse { 44. } else { 32. };
    for (i, tag) in tags.iter().enumerate() {
        let Some(id) = tag["tagId"].as_i64() else {
            continue;
        };
        let top = 1. + i as f32 * (row_h + 1.);
        if i > 0 {
            card.inset(1., top - 1.).fill(ui, 1., 0., p.line);
        }
        let row = card.inset(16., top);
        let name = s(&tag["name"]);
        let tip = s(&tag["tip"]);
        let meta = if tip.is_empty() {
            format!("{} 人", count(&tag["count"], true))
        } else {
            format!("{} 人 · {tip}", count(&tag["count"], true))
        };
        let custom = id > 0;
        let rename_w =
            (inline_width(ui, "重命名", 12., false) + 22.).max(if coarse { 58. } else { 54. });
        let delete_w =
            (inline_width(ui, "删除", 12., false) + 22.).max(if coarse { 50. } else { 46. });
        let trailing_w = if custom {
            rename_w + 8. + delete_w
        } else {
            24.
        };
        let body_w = (row.w - trailing_w - 8.).max(0.);
        let badge = row.at(0., (row_h - 36.) * 0.5, 36.);
        badge.fill(ui, 36., 18., p.soft);
        glyph(ui, "groups", badge.x + 10., badge.y + 10., 16., p.secondary);
        let copy = row.at(48., (row_h - 38.) * 0.5, (body_w - 48.).max(0.));
        copy.line(ui, name, 20., 14.5, true, p.ink);
        copy.down(21.).line(ui, &meta, 17., 12., false, p.muted);
        row.at(0., 0., body_w)
            .hit(ui, row_h, go("groups", json!({"tagId":id})));
        if custom {
            let ren = row.at(row.w - trailing_w, (row_h - btn_h) * 0.5, rename_w);
            crate::components::pill(
                ui,
                Rect::from_xywh(ren.x, ren.y, rename_w, btn_h),
                p.soft,
                Some(p.line),
            );
            ren.center(ui, "重命名", btn_h, 12., false, p.ink);
            ren.hit(
                ui,
                btn_h,
                input(
                    "重命名分组",
                    name,
                    Action::Run("relation.renameTag", json!({"tagId":id,"name":"$input"})),
                ),
            );
            let del = row.at(row.w - delete_w, (row_h - btn_h) * 0.5, delete_w);
            crate::components::pill(
                ui,
                Rect::from_xywh(del.x, del.y, delete_w, btn_h),
                p.soft,
                Some(p.line),
            );
            del.center(ui, "删除", btn_h, 12., false, p.danger);
            del.hit(
                ui,
                btn_h,
                Action::Confirm(
                    format!("删除分组「{name}」？组内的 UP 主仍会保留关注。"),
                    Box::new(Action::Run("relation.deleteTag", json!({"tagId":id}))),
                ),
            );
        } else {
            ui.icon(
                "chevron",
                row.x + row.w - 16.,
                row.y + (row_h - 16.) * 0.5,
                16.,
                p.muted,
            );
        }
    }
    h + card_h + 20.
}

/// The host supplies the independently fading backdrop during route motion.
pub(crate) fn drawer_content(ui: &mut Ui<'_>, page: &Page) {
    let a = Area {
        x: 0.,
        y: 0.,
        w: ui.w,
    };
    drawer(ui, page, a, ui.h, false);
}
/// Place the requested page in its parent scroll frame. Article, relation and
/// comment drawers also accept a full-screen parent at (0, 0) for overlays.
pub fn render(ui: &mut Ui<'_>, page: &Page, x: f32, y: f32, w: f32) -> f32 {
    if w <= 0. {
        return 0.;
    }
    let a = Area { x, y, w };
    if ui.route.name == "image" {
        return lightbox(ui, a);
    }
    if is_drawer(ui.route) {
        if x == 0. && y == 0. && (w - ui.w).abs() < 0.5 {
            return drawer(ui, page, a, ui.h, true);
        }
        let (top, bottom) = crate::chrome::metrics(ui.w, ui.h, ui.route, ui.settings);
        let viewport = (ui.h - top - bottom).max(0.);
        return drawer(
            ui,
            page,
            Area {
                x: 0.,
                y: 0.,
                w: ui.w,
            },
            viewport,
            true,
        ) - y;
    }
    match ui.route.name {
        "following" => following(ui, page, a),
        "space" => space(ui, page, a),
        "collection" => collection(ui, page, a),
        "groups" => groups_page(ui, page, a),
        "live" if n(&ui.route.params["roomId"]) > 0 || page.extra["room"].is_object() => {
            live_room(ui, page, a)
        }
        "live" => live(ui, page, a),
        _ => {
            let mut h = 0.;
            for block in &page.blocks {
                h += ui.block(block, x, y + h, w);
            }
            h
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn apply_image_action(route: &mut Route, action: Action) {
        let Action::Run("ui.params", updates) = action else {
            panic!("expected a local gallery update")
        };
        route.params = patch(&route.params, updates);
    }

    #[test]
    fn image_routes_start_on_the_clicked_thumbnail_and_stop_at_the_edges() {
        let urls = json!([
            {"url":"a","caption":"开场","width":1600,"height":900},
            "  ",
            {"url":"b","caption":"中场","width":900,"height":1600},
            {"url":"b","caption":"返场"}
        ]);
        let images = list(&urls);
        assert_eq!(image_link(images, 1, &Value::Null), Action::None);
        assert_eq!(image_link(images, 4, &Value::Null), Action::None);
        let Action::Go(mut route) = image_link(images, 2, &json!("9876543210123456789")) else {
            panic!()
        };
        assert!(is_drawer(&route));
        assert_eq!(route.params["images"], json!(["a", "b", "b"]));
        let gallery = Lightbox::new(&route.params).unwrap();
        assert_eq!(gallery.index, 1);
        assert_eq!(gallery.current().caption, "中场");
        assert_eq!(gallery.current().size, [900., 1600.]);
        assert_eq!(gallery.dynamic_id, 9876543210123456789u64);
        let zoom = image_zoom(&route);
        apply_image_action(&mut route, zoom);
        assert!(Lightbox::new(&route.params).unwrap().zoomed);
        let next = image_step(&route, 1);
        apply_image_action(&mut route, next);
        assert_eq!(route.params["index"], 2);
        assert_eq!(route.params["caption"], "返场");
        assert_eq!(route.params["zoomed"], false);
        assert_eq!(image_step(&route, 1), Action::None);
        for _ in 0..2 {
            let previous = image_step(&route, -1);
            apply_image_action(&mut route, previous);
        }
        assert_eq!(route.params["url"], "a");
        assert_eq!(route.params["caption"], "开场");
        assert_eq!(image_step(&route, -1), Action::None);
        assert_eq!(image_step(&route, 2), Action::None);
    }

    #[test]
    fn legacy_and_single_picture_routes_are_safe_and_keep_their_selection() {
        let single = Route::new("image", json!({"url":"a","caption":"单图"}));
        assert_eq!(
            Lightbox::new(&single.params).unwrap().current().caption,
            "单图"
        );
        assert_eq!(image_step(&single, -1), Action::None);
        assert_eq!(image_step(&single, 1), Action::None);
        assert_eq!(image_step(&Route::root("following"), 1), Action::None);
        assert!(Lightbox::new(&json!({"images":[null,{}, " "]})).is_none());
        let no_index = json!({"images":["a","b"],"url":"b"});
        assert_eq!(Lightbox::new(&no_index).unwrap().index, 1);
        let out_of_bounds = json!({"images":["a",{"url":"b","caption":"第二幅"}],"index":u64::MAX});
        assert_eq!(
            Lightbox::new(&out_of_bounds).unwrap().current().caption,
            "第二幅"
        );
        let negative = json!({"images":["a","b"],"index":-1});
        assert_eq!(Lightbox::new(&negative).unwrap().index, 0);
    }

    #[test]
    fn copy_targets_the_current_public_original_or_the_source_post_never_the_proxy() {
        let media = "http://127.0.0.1:2345/media/aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
        let source = "https://i0.hdslb.com/bfs/example.jpg";
        let pictures = json!([{"url":media,"originalUrl":source}, {"url":media}]);
        let Action::Go(mut route) = image_link(list(&pictures), 0, &json!("378")) else {
            panic!()
        };
        let post = copy_link("复制动态链接", "https://t.bilibili.com/378");
        assert_eq!(
            Lightbox::new(&route.params).unwrap().links(),
            vec![copy_link("复制原图链接", source), post.clone()]
        );
        let next = image_step(&route, 1);
        apply_image_action(&mut route, next);
        assert_eq!(Lightbox::new(&route.params).unwrap().links(), vec![post]);
        assert!(
            Lightbox::new(&json!({"url":media}))
                .unwrap()
                .links()
                .is_empty()
        );
        assert_eq!(
            Lightbox::new(&json!({"url":source})).unwrap().links(),
            vec![copy_link("复制原图链接", source)]
        );
    }

    #[test]
    fn only_trusted_https_destinations_are_offered_to_the_external_opener() {
        for url in [
            "https://bilibili.com/",
            "https://space.bilibili.com/123",
            "https://b23.tv/abc",
            "https://www.b23.tv/a",
        ] {
            assert_eq!(
                external_link(url),
                Action::Run("ui.openUrl", json!({"url":url}))
            );
        }
        for url in [
            "http://bilibili.com/",
            "http://www.bilibili.com/video/BV1abcdefgh9",
            "https://bilibili.com.invalid/",
            "https://bilibili.com:8443/a",
            "https://foo.b23.tv/a",
            "https://other.example/path?q=1#section",
        ] {
            assert_eq!(
                external_link(url),
                Action::Menu(vec![copy_link("复制链接", url)])
            );
            assert!(!BILI_LINK.is_match(url));
        }
        for url in [
            "https://name:secret@www.bilibili.com/",
            "https://bilibili.com@invalid.test/",
            "http://127.0.0.1:8000/media/private",
            "http://[::1]:8000/media/private",
            "http://localhost:8000/media/private",
            "file:///tmp/test",
            "javascript:alert(0)",
        ] {
            assert_eq!(external_link(url), Action::None);
        }
        assert!(BILI_LINK.is_match("https://www.bilibili.com/video/BV1abcdefgh9"));
    }

    #[test]
    fn loaded_raster_updates_the_retained_hit_shape_and_leaves_the_backdrop_tappable()
    -> anyhow::Result<()> {
        use crate::scene::Scene;
        use lim_ui_core::{UiEngine, ViewportId};
        use skia_safe::{Size, surfaces};
        let vp = ViewportId(0);
        let mut engine = UiEngine::new();
        let mut scene = Scene::new(&mut engine, vp)?;
        engine.set_viewport_size(vp, Size::new(800., 600.), 1.)?;
        let layer = scene.layer(&mut engine, scene.root, 800., 600.);
        let backdrop = scene.add(
            &mut engine,
            layer,
            Rect::from_wh(800., 600.),
            Default::default(),
        );
        scene.actions.insert(backdrop, Action::Back);
        let frame = PhotoFrame {
            w: 800.,
            h: 600.,
            stage_h: 540.,
            bottom: 16.,
            intrinsic: [0., 0.],
            zoomed: false,
        };
        frame.bind(&mut engine, &mut scene, layer, "fixture");
        let slot = scene.images[0].slot;
        let mut wide = surfaces::raster_n32_premul((320, 180)).unwrap();
        engine.set_slot(slot, Some(wide.image_snapshot()))?;
        assert_eq!(
            scene.hit(&mut engine, 400., 266.).unwrap().action,
            Action::None
        );
        assert_eq!(
            scene.hit(&mut engine, 530., 266.).unwrap().action,
            Action::None
        );
        assert_eq!(
            scene.hit(&mut engine, 400., 136.).unwrap().action,
            Action::Back
        );
        let mut tall = surfaces::raster_n32_premul((180, 320)).unwrap();
        engine.set_slot(slot, Some(tall.image_snapshot()))?;
        assert_eq!(
            scene.hit(&mut engine, 530., 266.).unwrap().action,
            Action::Back
        );
        assert_eq!(
            scene.hit(&mut engine, 400., 136.).unwrap().action,
            Action::None
        );
        scene.teardown(&mut engine)?;
        Ok(())
    }

    #[test]
    fn gallery_contains_both_orientations_and_zoom_keeps_the_center() {
        let frame = PhotoFrame {
            w: 1280.,
            h: 800.,
            stage_h: 738.40625,
            bottom: 16.,
            intrinsic: [1600., 800.],
            zoomed: false,
        };
        let wide = frame.bounds([960., 480.]);
        assert_eq!(wide.width(), 1088.);
        assert_eq!(wide.height(), 544.);
        let portrait = PhotoFrame {
            intrinsic: [0., 0.],
            ..frame
        }
        .bounds([480., 960.]);
        assert_eq!(portrait.width(), 356.);
        assert_eq!(portrait.height(), 712.);
        let zoom = PhotoFrame {
            zoomed: true,
            ..frame
        }
        .bounds([960., 480.]);
        assert_eq!(zoom.width(), wide.width() * 2.);
        assert_eq!(zoom.center_x() - PhotoFrame::PAN, wide.center_x());
        assert_eq!(zoom.center_y() - PhotoFrame::PAN, wide.center_y());
        let phone = PhotoFrame {
            w: 390.,
            h: 844.,
            stage_h: 778.40625,
            ..frame
        };
        assert!((phone.bounds([960., 480.]).width() - 366.6).abs() < 0.01);
    }

    #[test]
    fn filters_keep_the_subject_and_drop_pagination() {
        let route = Route::new(
            "space",
            json!({"mid":"378","tab":"followings","keyword":"旧","offset":"cursor","next":9,"cursor":4,"page":2}),
        );
        let result = filter(&route, json!({"tab":"followers","keyword":null}));
        assert_eq!(
            result,
            Action::Replace(Route::new("space", json!({"mid":"378","tab":"followers"})))
        );
        assert!(is_drawer(&route));
        assert!(!is_drawer(&Route::new("space", json!({"tab":"videos"}))));
    }

    #[test]
    fn article_comments_preserve_the_feed_target_as_a_string() {
        let route = Route::new(
            "dynamic",
            json!({"dynamicId":"1789727054029837231","commentIdStr":"1789727054029837232","commentType":17,"authorMid":"398","commentCount":31}),
        );
        let page = Page {
            extra: json!({"article":{"title":"正文"}}),
            ..Default::default()
        };
        let action = comment_link(&article_info(&page, &route), true);
        assert_eq!(
            action,
            go(
                "comments",
                json!({"oidStr":"1789727054029837232","replyType":17,"authorMid":"398","commentCount":31})
            )
        );
        let video = json!({"kind":"av","commentType":1,"video":{"bvid":"BV1a","authorId":"398"}});
        let action = comment_link(&video, false);
        assert_eq!(
            action,
            go(
                "detail",
                json!({"videoId":"BV1a","tab":"comments","tile":video["video"],"authorId":"398"})
            )
        );
    }

    #[test]
    fn visible_posts_and_reposts_follow_the_catalog_blocklist() {
        let like = |id: &str| {
            Block::Buttons(vec![Button::new(
                "点赞",
                Action::Run("dynamic.like", json!({"dynamicId":id})),
            )])
        };
        let page = Page {
            blocks: vec![
                like("1"),
                Block::Row {
                    title: "转发自 UP".into(),
                    meta: String::new(),
                    image: String::new(),
                    action: Action::None,
                    buttons: vec![],
                },
                like("3"),
            ],
            extra: json!({"dynamics":[{"id":"1","orig":{"id":"4"}},{"id":"2"},{"id":"3","orig":{"id":"5"}}]}),
            ..Default::default()
        };
        let visible: Vec<_> = posts(&page, "dynamics")
            .into_iter()
            .map(|(v, show_quote)| (s(&v["id"]), show_quote))
            .collect();
        assert_eq!(visible, vec![("1", false), ("3", true)]);
    }

    #[test]
    fn nested_reply_keeps_root_parent_and_canonical_comment_id() {
        let page = Page::default();
        let comments = Comments {
            page: &page,
            data: &page.extra,
            target: json!({"oidStr":"1789727054029837232","replyType":17}),
            account: 42,
            badges: false,
            root: 50,
        };
        let action = comments.compose(50, 51, "楼中楼");
        assert_eq!(
            action,
            input(
                "回复 楼中楼",
                "回复 @楼中楼：",
                Action::Run(
                    "comments.post",
                    json!({"oidStr":"1789727054029837232","replyType":17,"message":"$input","root":50,"parent":51})
                )
            )
        );
    }
}
