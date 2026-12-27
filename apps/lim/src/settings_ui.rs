//! Account, preferences and plugin management inside the shell's PageFrame.
//! Dimensions here include borders. The caller owns the scroll offset and page padding.
use crate::model::{Action, Block, Button, Page, Route};
use crate::ui::{Palette, Ui};
use serde_json::{Value, json};
use skia_safe::{
    BlurStyle, Color, FontStyle, MaskFilter, Paint, PaintCap, PaintJoin, PaintStyle, Path, Rect,
    font_style::{Slant, Width},
    textlayout::{Paragraph, ParagraphBuilder, ParagraphStyle, TextAlign, TextStyle},
};

const BODY: f32 = 14.0;
const META: f32 = 13.0;
const MICRO: f32 = 12.0;
const HINT_LINE: f32 = 17.390625; // 12px at 1.45
const ACCORDION: f32 = rem(3.35);
const SWITCH_W: f32 = 40.0;
const SWITCH_H: f32 = 44.0;
const SPINNER_WIDTH: f32 = 16.0 + rem(0.45);
// Two borders and horizontal insets plus the gap, margins and chevron.
const SELECT_TRIM: f32 = 2.0 * (1.0 + rem(0.85) + rem(0.15)) + rem(0.65) + rem(0.42);

// Match the original layout's 16px root and fractional CSS layout units.
const fn rem(r: f32) -> f32 {
    (r * 1024.0) as i32 as f32 / 64.0
}

fn area(x: f32, y: f32, w: f32, h: f32) -> Rect {
    Rect::from_xywh(x, y, w.max(0.0), h.max(0.0))
}

fn compact(ui: &Ui<'_>) -> bool {
    ui.w <= 600.0
}

// The shared control token follows both media queries. Page layout,
// login buttons and settings action pills have width-only overrides.
fn touch_controls(width: f32, settings: &Value) -> bool {
    width <= 600.0
        || settings["coarsePointer"]
            .as_bool()
            .unwrap_or(cfg!(target_os = "android"))
}

fn control_h(ui: &Ui<'_>) -> f32 {
    if touch_controls(ui.w, ui.settings) {
        44.0
    } else {
        36.0
    }
}

fn pill_h(ui: &Ui<'_>) -> f32 {
    if compact(ui) { 40.0 } else { 36.0 }
}

fn plugin_pill_h(ui: &Ui<'_>) -> f32 {
    if compact(ui) {
        rem(2.65)
    } else {
        control_h(ui)
    }
}

fn s(value: &Value) -> &str {
    value.as_str().unwrap_or_default()
}

fn list(value: &Value) -> &[Value] {
    value.as_array().map_or(&[], Vec::as_slice)
}

fn field<'a>(data: &'a Value, key: &str, default: &'a str) -> &'a str {
    data[key].as_str().unwrap_or(default)
}

fn params(patch: Value) -> Action {
    Action::Run("ui.params", patch)
}

fn input(label: &str, initial: &str, submit: Action) -> Action {
    Action::Input {
        label: label.into(),
        initial: initial.into(),
        submit: Box::new(submit),
    }
}

fn method(action: &Action) -> Option<&'static str> {
    match action {
        Action::Run(name, _) => Some(*name),
        Action::Input { submit, .. } | Action::Confirm(_, submit) => method(submit),
        _ => None,
    }
}

fn buttons(page: &Page) -> impl Iterator<Item = &Button> {
    page.blocks.iter().flat_map(|block| match block {
        Block::Buttons(items) | Block::Row { buttons: items, .. } => items.as_slice(),
        _ => &[],
    })
}

// Take the entire action from the library, including its prompt or confirmation.
fn command(page: &Page, name: &str) -> Option<Action> {
    buttons(page)
        .find(|b| method(&b.action) == Some(name))
        .map(|b| b.action.clone())
}

fn hit(ui: &mut Ui<'_>, r: Rect, action: Action) {
    if !matches!(action, Action::None)
        && !(ui.pending && method(&action).is_some_and(|m| !m.starts_with("ui.")))
    {
        ui.hit(r.left, r.top, r.width(), r.height(), action);
    }
}

fn opacity(color: Color, alpha: f32) -> Color {
    color.with_a((color.a() as f32 * alpha).round() as u8)
}

fn danger_soft(ui: &Ui<'_>) -> Color {
    opacity(ui.p.danger, if ui.p.dark { 0.13 } else { 0.09 })
}

fn elevated(ui: &Ui<'_>) -> Color {
    if ui.p.dark {
        Color::from_rgb(0x27, 0x29, 0x32)
    } else {
        ui.p.surface
    }
}

fn fill(ui: &mut Ui<'_>, r: Rect, radius: f32, bg: Color, border: Option<Color>) {
    ui.rect(r.left, r.top, r.width(), r.height(), radius, bg);
    if let Some(line) = border {
        ui.border(r.left, r.top, r.width(), r.height(), radius, line);
    }
}

fn shadow(ui: &mut Ui<'_>, r: Rect, radius: f32, medium: bool) {
    // packages/ui/src/tokens.css --shadow-sm and --shadow-md. A CSS blur
    // radius corresponds to twice the Gaussian standard deviation.
    let layers: &[(f32, f32, f32)] = match (medium, ui.p.dark) {
        (true, true) => &[(8.0, 24.0, 0.44), (1.0, 2.0, 0.28)],
        (true, false) => &[(8.0, 24.0, 0.08), (2.0, 6.0, 0.04)],
        (false, true) => &[(1.0, 2.0, 0.28)],
        (false, false) => &[(1.0, 3.0, 0.04), (1.0, 1.0, 0.02)],
    };
    let color = if ui.p.dark {
        Color::BLACK
    } else {
        Color::from_rgb(15, 23, 42)
    };
    let pad = if medium { 44.0 } else { 6.0 };
    #[cfg(target_os = "android")]
    let ui_dark = ui.p.dark;
    ui.paint(
        r.left - pad,
        r.top - pad,
        r.width() + 2.0 * pad,
        r.height() + 2.0 * pad,
        |canvas| {
            #[cfg(target_os = "android")]
            if !medium
                && crate::ui::panel_shadow(
                    canvas,
                    area(pad, pad + 1., r.width(), r.height()),
                    radius,
                    ui_dark,
                )
            {
                return;
            }
            let mut paint = Paint::default();
            paint.set_anti_alias(true);
            for &(dy, blur, a) in layers {
                paint
                    .set_color(opacity(color, a))
                    .set_mask_filter(MaskFilter::blur(BlurStyle::Normal, blur / 2.0, true));
                canvas.draw_round_rect(
                    area(pad, pad + dy, r.width(), r.height()),
                    radius,
                    radius,
                    &paint,
                );
            }
        },
    );
}

fn card(ui: &mut Ui<'_>, r: Rect) {
    fill(ui, r, 20., ui.p.surface, None);
}

fn divider(ui: &mut Ui<'_>, x: f32, y: f32, w: f32) {
    ui.rect(x, y, w, 1.0, 0.0, ui.p.line);
}

// Use one paragraph for measurement and painting. This preserves CJK line
// breaks, fractional line heights, end alignment and the original font weights.
#[derive(Clone, Copy, PartialEq)]
pub(crate) enum TextRole {
    Line,
    Button,
    Wrap,
    Hint,
    InlineMessage,
    Intro,
    Mono,
    Title,
    Tracked,
}

pub(crate) type SettingsStyle = (f32, i32, Color, TextAlign, TextRole);

struct Label {
    paragraph: std::rc::Rc<Paragraph>,
    h: f32,
    w: f32,
}

impl Label {
    fn new(
        ui: &Ui<'_>,
        text: &str,
        w: f32,
        size: f32,
        weight: i32,
        color: Color,
        align: TextAlign,
        role: TextRole,
    ) -> Self {
        let _scope = lim_ui_core::profile::scope("SettingsText");
        let line = match role {
            TextRole::Button => size * 1.25,
            TextRole::Hint => HINT_LINE,
            TextRole::InlineMessage => rem(0.8125 * 1.6),
            TextRole::Intro => rem(0.8 * 1.7),
            _ => size * 1.5,
        };
        let w = w.max(1.);
        let paragraph =
            ui.scene
                .settings_text
                .layout(text, w, &(size, weight, color, align, role), || {
                    let mut style = TextStyle::new();
                    if matches!(role, TextRole::Mono) {
                        style.set_font_families(crate::ui::MONO_FAMILIES);
                    } else {
                        style.set_font_families(crate::ui::FONT_FAMILIES);
                    }
                    style
                        .set_locale("zh-CN")
                        .set_font_size(size)
                        .set_subpixel(true)
                        .set_font_hinting(skia_safe::FontHinting::Slight)
                        .set_font_style(FontStyle::new(
                            weight.into(),
                            Width::NORMAL,
                            Slant::Upright,
                        ))
                        .set_height(line / size)
                        .set_height_override(true)
                        .set_half_leading(true)
                        .set_color(color);
                    let tracking = match role {
                        TextRole::Title => -0.015,
                        TextRole::Tracked => 0.02,
                        _ => 0.0,
                    };
                    style.set_letter_spacing(tracking * size);
                    let mut ps = ParagraphStyle::new();
                    ps.set_text_style(&style)
                        .set_text_align(align)
                        .set_letter_spacing_by_css_spec(true)
                        .set_apply_rounding_hack(false);
                    if !matches!(
                        role,
                        TextRole::Wrap | TextRole::Hint | TextRole::Intro | TextRole::InlineMessage
                    ) {
                        ps.set_max_lines(1).set_ellipsis("…");
                    }
                    let mut builder = ParagraphBuilder::new(&ps, ui.fonts.clone());
                    builder.add_text(text).build()
                });
        let h = if text.is_empty() {
            0.0
        } else {
            line * paragraph.line_number() as f32
        };
        Self { paragraph, w, h }
    }

    fn draw(&self, ui: &mut Ui<'_>, x: f32, y: f32) {
        self.draw_offset(ui, x, y, self.w, 0.0);
    }

    fn draw_offset(&self, ui: &mut Ui<'_>, x: f32, y: f32, w: f32, dx: f32) {
        if self.h > 0.0 {
            let mut dy = (self.h - self.paragraph.height()) * 0.5;
            // CSS puts the odd pixel of leading below the baseline. Centering
            // a rounded SkParagraph shifts the 14px rows and 20px titles down.
            if let Some(first) = self.paragraph.get_line_metrics_at(0)
                && let Some((_, style)) = first.get_style_metrics(0..1).first()
            {
                let ascent = -style.font_metrics.ascent.round();
                let descent = style.font_metrics.descent.round();
                let lines = self.paragraph.line_number() as f32;
                let line = self.h / lines;
                let above = ((line - ascent - descent) * 0.5).floor();
                dy = ascent + above - first.baseline.round() as f32;
                // Split any accumulated rounding error across wrapped lines.
                dy += (lines - 1.0) * (line - first.height as f32) * 0.5;
            }
            ui.paint(x, y, w, self.h, |canvas| {
                self.paragraph.paint(canvas, (dx, dy))
            });
        }
    }
}

// LIM's normal measurement rounds every label up to whole pixels. The
// original flex layout rounds intrinsic widths in 1/64px units instead.
fn intrinsic(ui: &Ui<'_>, text: &str, size: f32, weight: i32) -> f32 {
    if text.is_empty() {
        return 0.0;
    }
    let label = Label::new(
        ui,
        text,
        1e6,
        size,
        weight,
        ui.p.ink,
        TextAlign::Left,
        TextRole::Line,
    );
    (label.paragraph.longest_line() * 64.0).ceil() / 64.0
}

fn line(
    ui: &mut Ui<'_>,
    text: &str,
    r: Rect,
    size: f32,
    weight: i32,
    color: Color,
    align: TextAlign,
) {
    styled_line(ui, text, r, size, weight, color, align, TextRole::Line);
}

fn styled_line(
    ui: &mut Ui<'_>,
    text: &str,
    r: Rect,
    size: f32,
    weight: i32,
    color: Color,
    align: TextAlign,
    role: TextRole,
) {
    if r.width() <= 0.0 || text.is_empty() {
        return;
    }
    let label = Label::new(ui, text, r.width(), size, weight, color, align, role);
    label.draw(ui, r.left, r.center_y() - label.h * 0.5);
}

fn heading(ui: &mut Ui<'_>, title: &str, x: f32, y: f32, w: f32) {
    let role = if ui.route.name == "settings" {
        TextRole::Tracked
    } else {
        TextRole::Line
    };
    styled_line(
        ui,
        title,
        area(x + rem(0.35), y, w - 2.0 * rem(0.35), 18.0),
        MICRO,
        500,
        ui.p.muted,
        TextAlign::Left,
        role,
    );
}

#[derive(Clone, Copy, PartialEq)]
enum Tone {
    Normal,
    Primary,
    Danger,
    Link,
}

fn button(ui: &mut Ui<'_>, label: &str, r: Rect, tone: Tone, action: Action) {
    busy_button(ui, label, r, tone, action, false);
}

fn busy_button(ui: &mut Ui<'_>, label: &str, r: Rect, tone: Tone, action: Action, busy: bool) {
    let (bg, border, ink) = match tone {
        Tone::Normal => (ui.p.soft, Some(ui.p.line), ui.p.ink),
        Tone::Primary => (ui.p.cta, None, ui.p.on_cta),
        Tone::Danger => (danger_soft(ui), None, ui.p.danger),
        Tone::Link => (Color::TRANSPARENT, None, ui.p.muted),
    };
    let disabled =
        busy || matches!(action, Action::None) || (ui.pending && method(&action).is_some());
    let a = if disabled { 0.42 } else { 1.0 };
    if tone != Tone::Link {
        crate::components::pill(ui, r, opacity(bg, a), border.map(|v| opacity(v, a)));
    }
    let weight = match tone {
        Tone::Primary => 550,
        Tone::Link => 400,
        _ => 500,
    };
    let color = if tone == Tone::Primary {
        ink
    } else {
        opacity(ink, a)
    };
    let text = if busy {
        // UiButton's spinner precedes its slot inside a centered flex row.
        let left = r.center_x() - (intrinsic(ui, label, META, weight) + SPINNER_WIDTH) / 2.0;
        ui.paint(left, r.center_y() - 8.0, 16.0, 16.0, |canvas| {
            let mut paint = Paint::default();
            paint
                .set_anti_alias(true)
                .set_style(PaintStyle::Stroke)
                .set_stroke_width(2.0)
                .set_color(color);
            canvas.draw_arc(area(1.0, 1.0, 14.0, 14.0), 135.0, 270.0, false, &paint);
        });
        area(
            r.left + SPINNER_WIDTH,
            r.top,
            r.width() - SPINNER_WIDTH,
            r.height(),
        )
    } else {
        r
    };
    let role = if tone == Tone::Link {
        TextRole::Line
    } else {
        TextRole::Button
    };
    styled_line(
        ui,
        label,
        text,
        META,
        weight,
        color,
        TextAlign::Center,
        role,
    );
    if !disabled {
        hit(ui, r, action);
    }
}

fn switch(ui: &mut Ui<'_>, x: f32, cy: f32, on: bool, alpha: f32) {
    crate::components::switch(ui, x, cy, on, alpha, true);
}

fn chevron(ui: &mut Ui<'_>, x: f32, cy: f32, size: f32, down: bool) {
    let color = ui.p.muted;
    ui.paint(x, cy - size * 0.5, size, size, |c| {
        let mut paint = Paint::default();
        paint
            .set_anti_alias(true)
            .set_color(color)
            .set_style(PaintStyle::Stroke)
            .set_stroke_width(if down { 1.0 } else { 1.5 })
            .set_stroke_cap(if down {
                PaintCap::Butt
            } else {
                PaintCap::Round
            })
            .set_stroke_join(PaintJoin::Round);
        let path = if down {
            "M1.65 4.0 6.4 8.75 11.15 4.0"
        } else {
            "M9 6 15 12 9 18"
        };
        let scale = size / if down { 12.8 } else { 24.0 };
        if let Some(path) = Path::from_svg(path) {
            c.save();
            c.scale((scale, scale)).draw_path(&path, &paint);
            c.restore();
        }
    });
}

fn trigger(ui: &mut Ui<'_>, r: Rect, label: &str, key: &str, open: bool) {
    let weight = if ui.route.name == "settings" {
        450
    } else {
        500
    };
    line(
        ui,
        label,
        area(r.left, r.top, r.width() - 26.0, r.height()),
        BODY,
        weight,
        ui.p.ink,
        TextAlign::Left,
    );
    line(
        ui,
        if open { "−" } else { "+" },
        area(r.right - 16.0, r.top, 16.0, r.height()),
        16.0,
        500,
        ui.p.muted,
        TextAlign::Right,
    );
    hit(ui, r, params(json!({(key):!open})));
}

fn text_field(ui: &mut Ui<'_>, r: Rect, value: &str, placeholder: &str, size: f32, action: Action) {
    let (label, color) = if value.is_empty() {
        (placeholder, ui.p.tertiary)
    } else {
        (value, ui.p.ink)
    };
    let pad = if size == META { rem(0.95) + 1.0 } else { 17.0 };
    fill(ui, r, r.height() / 2.0, ui.p.soft, Some(ui.p.line));
    line(
        ui,
        label,
        area(r.left + pad, r.top, r.width() - pad * 2.0, r.height()),
        size,
        400,
        color,
        TextAlign::Left,
    );
    hit(ui, r, action);
}

fn skeleton(ui: &mut Ui<'_>, x: f32, y: f32, w: f32, lines: usize) -> f32 {
    let h = rem(0.8);
    for n in 0..lines {
        let width = if n + 1 == lines && n > 0 { w * 0.65 } else { w };
        ui.rect(x, y + n as f32 * (h + rem(0.65)), width, h, 6.0, ui.p.soft);
    }
    lines as f32 * h + lines.saturating_sub(1) as f32 * rem(0.65)
}

pub fn render(ui: &mut Ui<'_>, page: &Page, x: f32, y: f32, w: f32) -> f32 {
    if ui.route.name == "login" {
        return login(ui, page, x, y, w);
    }
    let playback = ui.route.name == "plugin"
        && (ui.route.params["mode"] == "playback" || ui.route.params["playback"] == true);
    let width = if playback || ui.route.name == "settings" {
        w
    } else {
        w.min(640.0)
    };
    let x = x + (w - width) / 2.0;
    let top = if playback {
        0.0
    } else if compact(ui) {
        4.0
    } else {
        12.0
    };
    let content = match ui.route.name {
        "settings" => settings(ui, page, x, y + top, width),
        "plugins" => plugins(ui, page, x, y + top, width),
        "plugin" => plugin_detail(ui, page, x, y + top, width, playback),
        _ => return 0.0,
    };
    top + content + 24.0
}

// LoginPageView.vue. An expired ticket can remain in the previous page
// snapshot while the host dispatches its replacement.
fn login_qr(page: &Page) -> Option<&Block> {
    if page.extra["auth"]["status"] == "expired" {
        return None;
    }
    page.blocks
        .iter()
        .find(|b| matches!(b, Block::Qr(url) if !url.is_empty()))
}

fn login(ui: &mut Ui<'_>, page: &Page, x: f32, y: f32, w: f32) -> f32 {
    let qr = login_qr(page);
    let expired = page.extra["auth"]["status"] == "expired";
    let requesting =
        qr.is_none() && (ui.pending || (ui.loading && ui.auth["status"] != "authenticated"));
    let width = w.min(384.0);
    let inner = width - if compact(ui) { 42.0 } else { 58.0 };
    let center = x + w * 0.5;
    let top_pad = if compact(ui) { 29.0 } else { 33.0 };
    let bottom_pad = if compact(ui) { 25.0 } else { 29.0 };
    let cta_h = if compact(ui) { 44.0 } else { 40.0 };
    let message = if requesting {
        ""
    } else {
        s(&page.extra["error"])
    };
    let error = Label::new(
        ui,
        message,
        inner - 2.0 * rem(0.85),
        MICRO,
        400,
        ui.p.danger,
        TextAlign::Center,
        TextRole::Hint,
    );
    let error_h = if message.is_empty() {
        0.0
    } else {
        error.h + 16.0 + 12.0
    };
    let frame_top = top_pad + 30.0 + rem(0.45) + 19.5 + 24.0;
    let frame_bottom = frame_top + 194.0 + rem(1.15);
    let actions_top = frame_bottom + error_h + 4.0;
    let height = actions_top + cta_h * 2.0 + 24.0 + bottom_pad;
    let bottom = ui.h * 0.06;
    let section = (ui.h - 192.0).max(24.0 + height + bottom);
    let top = y + 24.0 + (section - 24.0 - height - bottom) * 0.5;
    let r = area(center - width * 0.5, top, width, height);
    shadow(ui, r, 20.0, true);
    fill(ui, r, 20.0, ui.p.surface, Some(ui.p.line));
    styled_line(
        ui,
        "登录",
        area(r.left, top + top_pad, width, 30.0),
        20.0,
        600,
        ui.p.ink,
        TextAlign::Center,
        TextRole::Title,
    );
    line(
        ui,
        "使用哔哩哔哩 App 扫码登录",
        area(r.left, top + top_pad + 30.0 + rem(0.45), width, 19.5),
        META,
        400,
        ui.p.muted,
        TextAlign::Center,
    );
    let frame = area(center - 97.0, top + frame_top, 194.0, 194.0);
    shadow(ui, frame, 12.0, false);
    fill(ui, frame, 12.0, Color::WHITE, Some(ui.p.line));
    if requesting {
        ui.rect(
            frame.left + 13.0,
            frame.top + 13.0,
            168.0,
            168.0,
            8.0,
            opacity(ui.p.soft, 0.95),
        );
    } else if let Some(qr) = qr {
        ui.block(qr, frame.left + 13.0, frame.top + 13.0, 168.0);
    } else {
        qr_icon(ui, center - 44.0, frame.center_y() - 44.0);
    }
    if !message.is_empty() {
        let error_w = (intrinsic(ui, message, MICRO, 400) + 2.0 * rem(0.85)).min(inner);
        fill(
            ui,
            area(
                center - error_w * 0.5,
                top + frame_bottom,
                error_w,
                error.h + 16.0,
            ),
            10.0,
            danger_soft(ui),
            None,
        );
        error.draw(ui, center - error.w * 0.5, top + frame_bottom + 8.0);
    }
    let action = if qr.is_some() {
        "auth.pollQrLogin"
    } else {
        "auth.startQrLogin"
    };
    let label = if expired {
        "重新获取二维码"
    } else if qr.is_some() {
        "刷新状态"
    } else {
        "获取二维码"
    };
    let tone = if qr.is_some() {
        Tone::Normal
    } else {
        Tone::Primary
    };
    busy_button(
        ui,
        label,
        area(center - 76.0, top + actions_top, 152.0, cta_h),
        tone,
        command(page, action).unwrap_or_else(|| Action::Run(action, json!({}))),
        requesting || ui.pending,
    );
    button(
        ui,
        "稍后登录",
        area(center - 39.6, top + actions_top + cta_h + 24.0, 79.2, cta_h),
        Tone::Link,
        Action::Replace(Route::root("search")),
    );
    section
}

fn qr_icon(ui: &mut Ui<'_>, x: f32, y: f32) {
    // Lucide QrCode. Same license as the other Lucide glyphs in icons.rs.
    ui.paint(x, y, 88.0, 88.0, |c| {
        let mut p = Paint::default();
        p.set_anti_alias(true).set_color(Color::from_rgb(209,213,219))
            .set_style(PaintStyle::Stroke).set_stroke_width(1.5)
            .set_stroke_cap(PaintCap::Round).set_stroke_join(PaintJoin::Round);
        c.save();
        c.scale((88.0/24.0,88.0/24.0));
        for (left, top) in [(3.0,3.0),(16.0,3.0),(3.0,16.0)] {
            c.draw_round_rect(area(left,top,5.0,5.0),1.0,1.0,&p);
        }
        if let Some(path) = Path::from_svg("M21 16h-3a2 2 0 0 0-2 2v3 M21 21v.01 M12 7v3a2 2 0 0 1-2 2H7 M3 12h.01 M12 3h.01 M12 16v.01 M16 12h1 M21 12v.01 M12 21v-1") {
            c.draw_path(&path,&p);
        }
        c.restore();
    });
}

// SettingsPageView.vue. Keep these groups in document order even while an
// optional host query is pending or the "comment badges" switch is disabled.
type Options = &'static [(&'static str, &'static str)];
const THEMES: Options = &[("system", "跟随系统"), ("light", "浅色"), ("dark", "深色")];
const GLASS: Options = &[
    ("auto", "自动"),
    ("liquid", "液态玻璃 · 质量"),
    ("liquidPerformance", "液态玻璃 · 性能"),
    ("blur", "高斯模糊"),
    ("tint", "半透明底色"),
];
const VIDEO: Options = &[
    ("auto", "自动"),
    ("2160p", "4K"),
    ("1080p60", "1080P60"),
    ("1080p", "1080P"),
    ("720p", "720P"),
    ("480p", "480P"),
];
const AUDIO: Options = &[
    ("auto", "自动最高"),
    ("flac", "Hi-Res 无损"),
    ("high", "高品质"),
    ("standard", "标准"),
];

#[derive(Clone, Copy)]
enum Control {
    Account,
    Segments(&'static str, Options),
    Toggle(&'static str),
    Select(&'static str, Options),
    Accordion(&'static str),
    Link(&'static str, &'static str),
    Backup,
    Cache,
}

type Setting = (&'static str, &'static str, Control);
use Control::*;

const ACCOUNT: &[Setting] = &[
    ("账号", "", Account),
    ("外观", "", Segments("themeMode", THEMES)),
    (
        "材质",
        "质量版以全分辨率渲染，性能版降低模糊层采样精度",
        Select("glassMode", GLASS),
    ),
    ("快捷键说明", "", Accordion("shortcutsOpen")),
];

const CONTENT: &[Setting] = &[
    (
        "首页分类栏",
        "在首页顶部显示分区切换",
        Toggle("showHomeCategories"),
    ),
    (
        "搜索历史",
        "打开搜索时列出最近的搜索记录",
        Toggle("showSearchHistory"),
    ),
    (
        "热门搜索",
        "在历史记录下方显示热门词",
        Toggle("showSearchDiscovery"),
    ),
    (
        "显示评论区",
        "在播放页下方展示评论与回复",
        Toggle("showComments"),
    ),
    (
        "评论等级与属地",
        "在评论中显示用户等级与 IP 属地",
        Toggle("showCommentBadges"),
    ),
    (
        "显示相关推荐",
        "在播放页展示相关视频推荐",
        Toggle("showRelated"),
    ),
    (
        "视频章节分段",
        "在带章节的长视频上显示进度条刻度与章节目录",
        Toggle("showVideoChapters"),
    ),
    ("屏蔽管理", "", Accordion("blocklistOpen")),
];

const PLAYBACK: &[Setting] = &[
    (
        "首选画质",
        "新视频自动匹配不高于此档位的清晰度",
        Select("preferredVideoQuality", VIDEO),
    ),
    (
        "首选音质",
        "支持设备将优先匹配 Hi-Res 无损 FLAC 音轨",
        Select("preferredAudioQuality", AUDIO),
    ),
    (
        "启动时恢复上次播放队列",
        "仅恢复列表与位置，不会自动播放声音；关闭后立即清除本地记录",
        Toggle("restoreQueueOnLaunch"),
    ),
    (
        "弹幕显示",
        "在视频画面上显示弹幕及快捷开关",
        Toggle("showDanmaku"),
    ),
    (
        "视频字幕",
        "在视频画面上显示字幕浮层与字幕列表",
        Toggle("showSubtitles"),
    ),
    (
        "自动连播",
        "当前视频结束后自动播放下一个",
        Toggle("autoPlayNext"),
    ),
    (
        "后台迷你播放条",
        "离开播放页时在底部保持迷你播放条",
        Toggle("enableMiniPlayer"),
    ),
    (
        "播放器触控手势",
        "触屏观影时支持横滑调进度，全屏支持左滑亮度与右滑音量，不影响桌面鼠标与边缘返回",
        Toggle("enablePlayerGestures"),
    ),
    (
        "断点续播",
        "打开已看视频时自动从上次播放位置继续",
        Toggle("resumePlayback"),
    ),
    (
        "同步 B 站云端播放进度",
        "已登录时定时向 B 站云端历史同步播放位置",
        Toggle("syncCloudHistory"),
    ),
];

const STORAGE: &[Setting] = &[
    #[cfg(target_os = "android")]
    ("音效与插件", "", Link("plugins", "管理内置音效与独立插件")),
    #[cfg(not(target_os = "android"))]
    ("扩展插件", "", Link("plugins", "管理插件与插件数据")),
    ("离线缓存", "", Link("downloads", "管理已缓存视频与音频")),
    // Give SkParagraph the same optional break before the leading dot as CSS.
    (
        "备份与迁移",
        "备份或合并导入本地收藏夹与片段书签 (.miaobili.json / \u{200b}.miaomusic.json)",
        Backup,
    ),
    ("本地缓存", "", Cache),
    ("关于与诊断", "", Accordion("diagnosticsOpen")),
];

fn selected<'a>(settings: &'a Value, key: &str) -> &'a str {
    let fallback = if key == "themeMode" {
        if settings["followSystem"] == true {
            "system"
        } else {
            "light"
        }
    } else {
        "auto"
    };
    field(settings, key, fallback)
}

fn setting_on(settings: &Value, key: &str) -> bool {
    settings[key].as_bool().unwrap_or_else(|| match key {
        "autoPlayNext" => settings["autoNext"] == true,
        "showSearchHistory"
        | "showComments"
        | "showRelated"
        | "enableMiniPlayer"
        | "enablePlayerGestures"
        | "resumePlayback"
        | "syncCloudHistory" => true,
        _ => false,
    })
}

fn update(key: &str, value: impl Into<Value>) -> Action {
    let value: Value = value.into();
    Action::Run("settings.update", json!({(key):value}))
}

fn byte_label(bytes: u64) -> String {
    if bytes < 1_000_000 {
        format!("{} KB", (bytes + 500) / 1000)
    } else if bytes < 1_000_000_000 {
        format!("{:.1} MB", bytes as f64 / 1e6)
    } else {
        format!("{:.2} GB", bytes as f64 / 1e9)
    }
}

fn segments(ui: &mut Ui<'_>, r: Rect, key: &str, items: Options, value: &str) {
    let gap = rem(0.2);
    fill(ui, r, r.height() / 2.0, ui.p.soft, Some(ui.p.line));
    let mut left = r.left + 1.0 + gap;
    for &(id, label) in items {
        let active = value == id;
        let w =
            intrinsic(ui, label, META, if active { 600 } else { 500 }) + 2.0 * (1.0 + rem(0.65));
        let rect = area(left, r.top + 1.0 + gap, w, 36.0);
        let cell = crate::tabs::TabItem::new(rect, active);
        if active {
            shadow(ui, rect, 18., false);
            cell.pill(
                ui,
                elevated(ui),
                Some(if ui.p.dark { ui.p.strong } else { ui.p.line }),
            );
        } else if !ui.pending {
            cell.hit(ui, || update(key, id));
        }
        line(
            ui,
            label,
            rect,
            META,
            if active { 600 } else { 500 },
            if active { ui.p.ink } else { ui.p.muted },
            TextAlign::Center,
        );
        left += w + gap;
    }
}

fn select_trigger(ui: &mut Ui<'_>, r: Rect, label: &str) {
    fill(ui, r, r.height() * 0.5, ui.p.soft, Some(ui.p.line));
    let pad = 1.0 + rem(0.85);
    let available = (r.width() - SELECT_TRIM).max(0.0);
    // At narrow panel widths only the ellipsis fits. SkParagraph drops
    // the entire line if the first glyph and the ellipsis cannot both fit.
    let text = if available < META * 2.0 && intrinsic(ui, label, META, 500) > available {
        "…"
    } else {
        label
    };
    line(
        ui,
        text,
        area(r.left + pad, r.top, available, r.height()),
        META,
        500,
        ui.p.ink,
        TextAlign::Left,
    );
    let center = r.right - pad - rem(0.15) - rem(0.42) / 2.0;
    chevron(ui, center - 6.4, r.center_y(), 12.8, true);
}

fn select(ui: &mut Ui<'_>, r: Rect, key: &str, items: Options, value: &str, label: &str) {
    select_trigger(ui, r, label);
    if !ui.pending {
        let options = items
            .iter()
            .map(|&(id, label)| Button::new(label, update(key, id)).active(id == value))
            .collect();
        hit(ui, r, Action::Menu(options));
    }
}

fn account_control(ui: &mut Ui<'_>, page: &Page, r: Rect) {
    let auth = if page.extra["auth"].is_object() {
        &page.extra["auth"]
    } else {
        ui.auth
    };
    let signed_in = auth["status"] == "authenticated";
    let user = &auth["user"];
    let name = if signed_in {
        field(user, "displayName", s(&user["name"]))
    } else {
        "未登录"
    };
    let (label, tone, action) = if signed_in {
        let action = command(page, "auth.logout").unwrap_or_else(|| {
            Action::Confirm(
                "确定要退出当前账号吗？".into(),
                Box::new(Action::Run("auth.logout", json!({}))),
            )
        });
        ("退出", Tone::Normal, action)
    } else {
        ("登录", Tone::Primary, Action::Replace(Route::root("login")))
    };
    let bw = 26.0 + 2.0 * (1.0 + rem(0.9));
    let value = area(r.left, r.top, r.width() - bw - 8.0, r.height());
    line(ui, name, value, META, 400, ui.p.muted, TextAlign::Right);
    button(
        ui,
        label,
        area(r.right - bw, r.top, bw, r.height()),
        tone,
        action,
    );
}

fn cache_control(ui: &mut Ui<'_>, page: &Page, r: Rect) {
    let bw = 52.0 + 2.0 * (1.0 + rem(0.9));
    let right = r.right - bw - 8.0;
    let bytes = page.extra["storage"]["mediaCacheBytes"].as_u64();
    if let Some(bytes) = bytes {
        line(
            ui,
            &byte_label(bytes),
            area(r.left, r.top, right - r.left, r.height()),
            META,
            400,
            ui.p.muted,
            TextAlign::Right,
        );
    } else if ui.loading {
        ui.rect(right - 72.0, r.center_y() - 6.8, 72.0, 13.6, 6.0, ui.p.soft);
    } else {
        button(
            ui,
            "重新读取",
            area(right - bw, r.top, bw, r.height()),
            Tone::Normal,
            Action::Refresh,
        );
    }
    let action = command(page, "cache.clear")
        .filter(|_| bytes.is_some())
        .unwrap_or(Action::None);
    button(
        ui,
        "清理缓存",
        area(r.right - bw, r.top, bw, r.height()),
        Tone::Normal,
        action,
    );
}

fn backup_control(ui: &mut Ui<'_>, page: &Page, r: Rect) {
    let w = (r.width() - 8.0) / 2.0;
    for (dx, name, label) in [
        (0.0, "library.importJson", "导入备份"),
        (w + 8.0, "library.exportJson", "导出备份"),
    ] {
        button(
            ui,
            label,
            area(r.left + dx, r.top, w, r.height()),
            Tone::Normal,
            command(page, name).unwrap_or(Action::None),
        );
    }
}

fn accordion(ui: &mut Ui<'_>, page: &Page, key: &str, title: &str, r: Rect, draw: bool) -> f32 {
    let state = &ui.route.params;
    let open = state[key].as_bool().unwrap_or_else(|| {
        key == "diagnosticsOpen" && matches!(s(&state["section"]), "diagnostics" | "about")
            || key == "diagnosticsOpen" && state["tab"] == "diagnostics"
            || key == "blocklistOpen" && state["tab"] == "blocklist"
    });
    if draw {
        let mut label = title.to_owned();
        if key == "blocklistOpen" {
            let rules = &page.extra["blocklist"];
            let n = list(&rules["keywords"]).len() + list(&rules["ups"]).len();
            label = format!("屏蔽管理 · 共 {n} 条规则");
        }
        trigger(ui, r, &label, key, open);
    }
    if !open {
        return ACCORDION;
    }
    let (x, y, w) = (r.left, r.bottom + 8.0, r.width());
    let h = match key {
        "shortcutsOpen" => shortcuts(ui, x, y, w, draw),
        "blocklistOpen" => blocklist(ui, &page.extra["blocklist"], x, y, w, draw),
        "diagnosticsOpen" => diagnostics(ui, page, x, y, w, draw) + 4.0,
        _ => 0.0,
    };
    ACCORDION + 8.0 + h + 16.0
}

// Both passes use the same intrinsic widths and text layout. The first gives
// the clipped, rounded card its final height before creating any hit nodes.
fn setting_rows(
    ui: &mut Ui<'_>,
    page: &Page,
    rows: &[Setting],
    x: f32,
    y: f32,
    w: f32,
    nested: bool,
    draw: bool,
) -> f32 {
    // The preferences page includes the host snapshot from this load.
    // The shell's separate snapshot arrives later and can still be stale.
    let settings = if page.extra["settings"].is_object() {
        &page.extra["settings"]
    } else {
        ui.settings
    };
    let inset = if nested {
        4.0
    } else if compact(ui) {
        rem(0.9)
    } else {
        16.0
    };
    let inner = w - inset * 2.0;
    let mut dy = 0.0;
    for (i, &(title, hint, control)) in rows.iter().enumerate() {
        if i > 0 {
            if draw {
                let skip = if nested { 0.0 } else { 16.0 };
                divider(ui, x + skip, y + dy, w - skip);
            }
            if nested {
                dy += 1.0;
            }
        }
        let top = y + dy;
        let left = x + inset;
        if let Accordion(key) = control {
            dy += accordion(
                ui,
                page,
                key,
                title,
                area(left, top, inner, ACCORDION),
                draw,
            );
            continue;
        }
        let mut selection = "";
        let (cw, ch) = match control {
            Toggle(_) => (SWITCH_W, SWITCH_H),
            Segments(key, items) => {
                // The shell can override the host's saved appearance. Its
                // active theme drives both the palette and the selected pill.
                selection = if key == "themeMode" && ui.settings[key].is_string() {
                    selected(ui.settings, key)
                } else {
                    selected(settings, key)
                };
                let gap = rem(0.2);
                let mut width = 2.0 + gap;
                for &(id, label) in items {
                    width += intrinsic(ui, label, META, if selection == id { 600 } else { 500 })
                        + 2.0 * (rem(0.65) + 1.0)
                        + gap;
                }
                (width, 36.0 + 2.0 * (1.0 + gap))
            }
            Select(key, items) => {
                selection = items
                    .iter()
                    .find(|(id, _)| *id == selected(settings, key))
                    .map_or("请选择", |(_, label)| *label);
                let width = intrinsic(ui, selection, META, 500) + SELECT_TRIM;
                (width, control_h(ui))
            }
            Link(_, label) => (
                intrinsic(ui, label, META, 400) + 2.0 * rem(0.65) + rem(0.3) + rem(0.95)
                    - rem(0.45),
                pill_h(ui),
            ),
            Backup => (2.0 * (52.0 + 2.0 * (1.0 + rem(0.9))) + 8.0, pill_h(ui)),
            Account | Cache => (inner - intrinsic(ui, title, BODY, 450) - 16.0, pill_h(ui)),
            Accordion(_) => unreachable!(),
        };
        let may_wrap = compact(ui) && matches!(control, Segments(..) | Backup);
        let gap = if may_wrap { rem(0.85) } else { 16.0 };
        let wrap = may_wrap
            && intrinsic(ui, title, BODY, 450).max(intrinsic(ui, hint, MICRO, 400)) + cw + gap
                > inner;
        let label_w = if wrap {
            inner
        } else {
            (inner - cw - gap).max(1.0)
        };
        let disabled =
            matches!(control, Toggle("showCommentBadges")) && !setting_on(settings, "showComments");
        let alpha = if disabled { 0.45 } else { 1.0 };
        let help = (!hint.is_empty()).then(|| {
            Label::new(
                ui,
                hint,
                label_w,
                MICRO,
                400,
                opacity(ui.p.muted, alpha),
                TextAlign::Left,
                TextRole::Hint,
            )
        });
        let title_text = Label::new(
            ui,
            title,
            label_w + 0.1,
            BODY,
            450,
            opacity(ui.p.ink, alpha),
            TextAlign::Left,
            TextRole::Wrap,
        );
        let label_h = title_text.h + help.as_ref().map_or(0.0, |v| rem(0.15) + v.h);
        let pad = if nested { rem(0.65) } else { 12.0 };
        let min_h: f32 = if nested {
            52.0
        } else if compact(ui) {
            60.0
        } else {
            56.0
        };
        let content = if wrap {
            label_h + rem(0.6) + ch
        } else {
            label_h.max(ch)
        };
        let row_h = min_h.max(2.0 * pad + content);
        dy += row_h;
        if !draw {
            continue;
        }
        let label_y = top + if wrap { pad } else { (row_h - label_h) * 0.5 };
        title_text.draw(ui, left, label_y);
        if let Some(help) = help {
            help.draw(ui, left, label_y + title_text.h + rem(0.15));
        }
        let rect = if wrap {
            area(left, top + row_h - pad - ch, cw, ch)
        } else {
            area(left + inner - cw, top + (row_h - ch) * 0.5, cw, ch)
        };
        match control {
            Toggle(key) => {
                let on = setting_on(settings, key);
                switch(ui, rect.left, rect.center_y(), on, alpha * alpha);
                if !disabled {
                    hit(ui, area(x, top, w, row_h), update(key, !on));
                }
            }
            Account => account_control(ui, page, rect),
            Cache => cache_control(ui, page, rect),
            Backup => backup_control(ui, page, rect),
            Segments(key, items) => segments(ui, rect, key, items, selection),
            Select(key, items) => select(ui, rect, key, items, selected(settings, key), selection),
            Link(name, label) => {
                let text_w = rect.width() + rem(0.45) - rem(0.95) - rem(0.3) - 2.0 * rem(0.65);
                let link = area(rect.left, rect.top, rect.width() + rem(0.45), rect.height());
                line(
                    ui,
                    label,
                    area(link.left + rem(0.65), link.top, text_w + 1.0, link.height()),
                    META,
                    400,
                    ui.p.muted,
                    TextAlign::Left,
                );
                chevron(
                    ui,
                    link.right - rem(0.65) - rem(0.95),
                    link.center_y(),
                    rem(0.95),
                    false,
                );
                let target = if cfg!(target_os = "android") {
                    area(x, top, w, row_h)
                } else {
                    link
                };
                hit(ui, target, Action::Go(Route::root(name)));
            }
            Accordion(_) => unreachable!(),
        }
    }
    dy
}

fn preference_group(ui: &mut Ui<'_>, page: &Page, rows: &[Setting], x: f32, y: f32, w: f32) -> f32 {
    let h = setting_rows(ui, page, rows, x + 1., y + 1., w - 2., false, false) + 2.;
    card(ui, area(x, y, w, h));
    setting_rows(ui, page, rows, x + 1., y + 1., w - 2., false, true);
    h
}

fn appearance(ui: &mut Ui<'_>, page: &Page, x: f32, y: f32, w: f32) -> f32 {
    let current = selected(ui.settings, "themeMode");
    let cw = (w - 24.) / 3.;
    let ch = (cw * 1.26).clamp(108., 172.);
    let p = ui.p;
    for (i, &(id, label)) in THEMES.iter().enumerate() {
        let left = x + (cw + 12.) * i as f32;
        let active = id == current;
        if active {
            ui.border(left - 3., y - 3., cw + 6., ch + 6., 18., p.ink);
        }
        for side in 0..2 {
            let theme = Palette::new(id == "dark" || id == "system" && side == 1);
            let rx = left + cw / 2. * side as f32;
            let tw = cw / 2.;
            ui.paint(rx, y, tw, ch, |c| {
                c.clip_rect(Rect::from_wh(tw, ch), skia_safe::ClipOp::Intersect, false);
                c.draw_round_rect(
                    area(left - rx, 0., cw, ch),
                    15.,
                    15.,
                    &crate::scene::fill(theme.surface),
                );
            });
            let bx = rx + if side == 0 { 8. } else { 3. };
            let bw = tw - 11.;
            ui.rect(
                bx,
                y + 14.,
                bw,
                ch * 0.31,
                6.,
                Color::from(if side == 0 { 0xff81a4a0 } else { 0xffd1a374 }),
            );
            ui.rect(bx, y + ch * 0.31 + 21., bw * 0.9, 4., 2., theme.ink);
            ui.rect(bx, y + ch * 0.31 + 30., bw * 0.56, 3., 1.5, theme.muted);
        }
        ui.rect(left + cw * 0.24, y + ch - 30., cw * 0.52, 20., 10., p.soft);
        for n in 0..3 {
            ui.rect(
                left + cw * (0.37 + 0.13 * n as f32) - 2.,
                y + ch - 22.,
                4.,
                4.,
                2.,
                p.secondary,
            );
        }
        ui.center(label, left, y + ch + 8., cw, 28., 14., active, p.ink);
        if !ui.pending {
            ui.hit(left, y, cw, ch + 36., update("themeMode", id));
        }
    }
    let mut top = y + ch + 60.;
    ui.text("玻璃效果", x, top, w, 16., true, p.ink, 1);
    top += 36.;
    top += preference_group(ui, page, &ACCOUNT[2..3], x, top, w);
    top - y
}

fn settings(ui: &mut Ui<'_>, page: &Page, x: f32, y: f32, w: f32) -> f32 {
    let state = &ui.route.params;
    let section = state["section"]
        .as_str()
        .or_else(|| state["tab"].as_str())
        .unwrap_or("");
    let rows = match section {
        "appearance" => return appearance(ui, page, x, y, w),
        "content" => &CONTENT[..CONTENT.len() - 1],
        "playback" => PLAYBACK,
        "storage" => &STORAGE[3..4],
        "backup" => &STORAGE[2..3],
        "diagnostics" | "about" => return diagnostics(ui, page, x, y, w, true),
        "shortcuts" => return shortcuts(ui, x, y, w, true),
        "blocklist" => return blocklist(ui, &page.extra["blocklist"], x, y, w, true),
        _ => &[],
    };
    if !rows.is_empty() {
        return preference_group(ui, page, rows, x, y, w);
    }
    let p = ui.p;
    let auth = ui.auth;
    let user = &auth["user"];
    let signed = auth["status"] == "authenticated";
    let name = if signed { s(&user["name"]) } else { "登录" };
    let tip = if signed {
        format!(
            "UID {}",
            user["id"]
                .as_str()
                .map(str::to_string)
                .unwrap_or_else(|| user["id"].to_string())
        )
    } else {
        "登录后同步账号数据".into()
    };
    card(ui, area(x, y, w, 84.));
    crate::components::avatar(
        ui,
        x + 16.,
        y + 16.,
        52.,
        user["avatarResourceId"].as_str().unwrap_or_default(),
        crate::components::Avatar::Profile(p.soft),
    );
    ui.text(name, x + 84., y + 14., w - 122., 17., true, p.ink, 1);
    ui.text(&tip, x + 84., y + 44., w - 122., 13., false, p.muted, 1);
    ui.icon("chevron", x + w - 36., y + 33., 18., p.muted);
    ui.hit(x, y, w, 84., Action::Go(Route::root("login")));
    let groups: &[&[(&str, &str)]] = &[
        &[
            ("appearance", "外观"),
            ("content", "界面与内容"),
            ("shortcuts", "快捷键说明"),
        ],
        &[
            ("playback", "播放体验"),
            ("blocklist", "屏蔽管理"),
            ("plugins", "插件管理"),
        ],
        &[
            ("storage", "存储空间"),
            ("downloads", "离线缓存"),
            ("backup", "备份与迁移"),
        ],
        &[("diagnostics", "关于与诊断")],
    ];
    let mut top = y + 84.;
    let gap = if ui.w >= 1280. { 32. } else { 24. };
    for items in groups {
        top += gap;
        card(ui, area(x, top, w, items.len() as f32 * 56.));
        for (idx, &(key, label)) in items.iter().enumerate() {
            if idx > 0 {
                divider(ui, x + 16., top, w - 32.);
            }
            ui.text(label, x + 16., top + 16., w - 66., 15., false, p.ink, 1);
            ui.icon("chevron", x + w - 34., top + 19., 18., p.muted);
            let value = match key {
                "appearance" => THEMES
                    .iter()
                    .find(|(k, _)| *k == selected(ui.settings, "themeMode"))
                    .map_or("", |v| v.1)
                    .to_owned(),
                "blocklist" => {
                    let rules = &page.extra["blocklist"];
                    format!(
                        "{} 条规则",
                        list(&rules["keywords"]).len() + list(&rules["ups"]).len()
                    )
                }
                _ => String::new(),
            };
            if !value.is_empty() {
                ui.center(&value, x + w - 122., top, 84., 56., 13., false, p.muted);
            }
            let target = match key {
                "plugins" => Route::root("plugins"),
                "downloads" => Route::root("downloads"),
                _ => Route::new("settings", json!({"section":key})),
            };
            ui.hit(x, top, w, 56., Action::Go(target));
            top += 56.;
        }
    }
    top - y
}

type ShortcutGroup = (&'static str, &'static [(&'static str, &'static str)]);
const SHORTCUTS: &[ShortcutGroup] = &[
    (
        "播放控制",
        &[
            ("Space / K", "播放 / 暂停"),
            ("← / →", "快退 / 快进 5 秒"),
            ("J / L", "快退 / 快进 10 秒"),
            ("0–9", "跳转至 0%–90% 进度"),
            ("[ / ]", "降低 / 提高播放速度"),
            ("长按 →", "2.0× 倍速快进（松手恢复）"),
        ],
    ),
    (
        "声音与画面",
        &[
            ("↑ / ↓", "增大 / 减小音量"),
            ("M", "静音 / 取消静音"),
            ("F", "切换全屏"),
            ("D", "开关弹幕（开启弹幕后可用）"),
            ("C", "开关字幕（开启字幕后可用）"),
            ("S", "截取当前画面（PNG）"),
            ("Esc", "关闭面板 / 退出全屏"),
        ],
    ),
    (
        "播放与队列",
        &[
            ("A", "设定 A-B 循环起点"),
            ("B", "设定 A-B 循环终点"),
            ("X", "清除 A-B 循环"),
            ("N / P", "下一个 / 上一个"),
            ("Alt + ↑ / ↓", "调整队列顺序（聚焦队列时）"),
        ],
    ),
    (
        "导航与效率",
        &[
            ("Ctrl / Cmd + K", "打开快捷命令"),
            ("Ctrl / Cmd + Shift + M", "桌面端小窗置顶"),
            ("R", "刷新当前列表"),
            ("?", "快捷键说明（播放页）"),
        ],
    ),
];

fn shortcuts(ui: &mut Ui<'_>, x: f32, y: f32, w: f32, draw: bool) -> f32 {
    const KEY_H: f32 = rem(0.72 * 1.5) + 2.0 * (1.0 + rem(0.15));
    let mut h = 0.0;
    for &(title, items) in SHORTCUTS {
        if h > 0.0 {
            h += 16.0;
        }
        if draw {
            line(
                ui,
                title,
                area(x, y + h, w, 18.0),
                MICRO,
                500,
                ui.p.muted,
                TextAlign::Left,
            );
        }
        h += 18.0 + rem(0.35);
        let mut height = 8.0;
        let mut rows = Vec::with_capacity(items.len());
        for (i, &(keys, description)) in items.iter().enumerate() {
            let key = Label::new(
                ui,
                keys,
                w,
                11.52,
                400,
                ui.p.ink,
                TextAlign::Left,
                TextRole::Mono,
            );
            let key_w = key.paragraph.max_intrinsic_width() + 2.0 * (rem(0.45) + 1.0);
            let detail = Label::new(
                ui,
                description,
                w - 40.0 - key_w,
                META,
                400,
                ui.p.muted,
                TextAlign::Right,
                TextRole::Wrap,
            );
            let row_h = rem(2.35)
                .max(2.0 * rem(0.35) + detail.h.max(KEY_H) + if i > 0 { 1.0 } else { 0.0 });
            height += row_h;
            rows.push((keys, key, key_w, detail, row_h));
        }
        if draw {
            fill(ui, area(x, y + h, w, height), 12.0, ui.p.soft, None);
            let mut top = y + h + 4.0;
            for (i, (keys, measured, key_w, desc, row_h)) in rows.into_iter().enumerate() {
                if i > 0 {
                    divider(ui, x + 12.0, top, w - 24.0);
                }
                let cy = top + (row_h + if i > 0 { 1.0 } else { 0.0 }) * 0.5;
                let key = area(x + 12.0, cy - KEY_H * 0.5, key_w, KEY_H);
                fill(ui, key, 6.0, ui.p.surface, Some(ui.p.line));
                // A complete, single-line key can be centered inside the same picture
                // without shaping it again. Keep the original fallback for truncation.
                if !measured.paragraph.did_exceed_max_lines()
                    && measured.paragraph.line_number() == 1
                    && measured.paragraph.max_intrinsic_width() <= measured.w
                {
                    let dx = (key.width() - measured.paragraph.longest_line()) * 0.5;
                    measured.draw_offset(
                        ui,
                        key.left,
                        key.center_y() - measured.h * 0.5,
                        key.width(),
                        dx,
                    );
                } else {
                    styled_line(
                        ui,
                        keys,
                        key,
                        11.52,
                        400,
                        ui.p.ink,
                        TextAlign::Center,
                        TextRole::Mono,
                    );
                }
                desc.draw(ui, x + w - 12.0 - desc.w, cy - desc.h * 0.5);
                top += row_h;
            }
        }
        h += height;
    }
    h
}

fn unavailable(ui: &mut Ui<'_>, message: &str, x: f32, y: f32, w: f32, draw: bool) -> f32 {
    if ui.loading {
        return if draw {
            skeleton(ui, x, y, w, 4)
        } else {
            4.0 * rem(0.8) + 3.0 * rem(0.65)
        };
    }
    let h = pill_h(ui);
    let bw = 26.0 + 2.0 * (1.0 + rem(0.9));
    let info = Label::new(
        ui,
        message,
        w - bw - 12.0,
        META,
        400,
        ui.p.danger,
        TextAlign::Left,
        TextRole::Wrap,
    );
    let height = h.max(info.h);
    if draw {
        info.draw(ui, x, y + (height - info.h) * 0.5);
        button(
            ui,
            "重试",
            area(x + w - bw, y + (height - h) * 0.5, bw, h),
            Tone::Normal,
            Action::Refresh,
        );
    }
    height
}

// Only the host's allowlisted summary is copyable. Manifest display strings,
// identifiers, account names, and file paths never enter the clipboard payload.
fn diagnostics(ui: &mut Ui<'_>, page: &Page, x: f32, y: f32, w: f32, draw: bool) -> f32 {
    let data = &page.extra["diagnostics"];
    if !data.is_object() {
        return unavailable(ui, "暂时无法读取诊断信息，请重试。", x, y, w, draw);
    }
    let app = match s(&data["appName"]).trim() {
        "" | "MiaoMusic" => "MiaoBili",
        name => name,
    };
    let version = format!("{app} v{}", s(&data["appVersion"]));
    let platform = match s(&data["platform"]).trim().to_ascii_lowercase().as_str() {
        "desktop" | "electron" | "linux" | "macos" | "windows" => "Desktop · LIM",
        "mobile" | "android" => "Android",
        _ => s(&data["platform"]),
    };
    let plugins = list(&data["plugins"]);
    let (plugin_title, plugin_names) = if plugins.is_empty() {
        ("已安装插件".to_owned(), "未安装扩展插件".to_owned())
    } else {
        let names = plugins
            .iter()
            .map(|v| {
                let mut text = s(&v["name"]).to_owned();
                let version = s(&v["version"]).trim_start_matches(['v', 'V']);
                if !version.is_empty() {
                    text.push_str(" v");
                    text.push_str(version);
                }
                if v["enabled"] != true {
                    text.push_str("（已停用）");
                }
                text
            })
            .collect::<Vec<_>>()
            .join(" · ");
        (format!("已安装插件（{}）", plugins.len()), names)
    };
    let counts = &data["counts"];
    let local = format!(
        "收藏夹 {} · 书签 {} · 缓存 {}",
        counts["folders"].as_u64().unwrap_or(0),
        counts["bookmarks"].as_u64().unwrap_or(0),
        byte_label(data["storageBytes"].as_u64().unwrap_or(0))
    );
    let stacked = ui.w <= 480.0;
    let pad = rem(0.85);
    let mut h = 8.0;
    let mut rows = Vec::new();
    for (i, (title, text)) in [
        ("应用版本", version.as_str()),
        ("运行平台", platform),
        (plugin_title.as_str(), plugin_names.as_str()),
        ("本地数据概览", local.as_str()),
    ]
    .into_iter()
    .enumerate()
    {
        let width = if stacked {
            w - 2.0 * pad
        } else {
            w - 2.0 * pad - intrinsic(ui, title, META, 400) - 20.0
        };
        let value = Label::new(
            ui,
            text,
            width,
            META,
            400,
            ui.p.ink,
            if stacked {
                TextAlign::Left
            } else {
                TextAlign::Right
            },
            TextRole::Wrap,
        );
        let inset = if i == 0 { 0.0 } else { 1.0 };
        let label = if stacked { 19.5 + rem(0.2) } else { 0.0 };
        let height = rem(2.35).max(2.0 * rem(0.45) + label + value.h + inset);
        rows.push((title, value, inset, label, height));
        h += height;
    }
    if draw {
        fill(ui, area(x, y, w, h), 12.0, ui.p.soft, None);
        let mut top = y + 4.0;
        for (title, value, inset, label, height) in rows {
            if inset > 0.0 {
                divider(ui, x + pad, top, w - 2.0 * pad);
            }
            let ty = top + rem(0.45) + inset;
            line(
                ui,
                title,
                area(x + pad, ty, w - pad * 2.0, 19.5),
                META,
                400,
                ui.p.muted,
                TextAlign::Left,
            );
            value.draw(ui, x + w - pad - value.w, ty + label);
            top += height;
        }
    }
    h += rem(0.85);
    // Both desktop and Android now expose a native clipboard. Only offer
    // the command when the library has supplied the sanitized text.
    if let Some(action) = command(page, "ui.copy") {
        let bh = pill_h(ui);
        if draw {
            let label = "复制诊断摘要";
            let bw = intrinsic(ui, label, META, 400) + 2.0 * (1.0 + rem(0.9));
            button(ui, label, area(x, y + h, bw, bh), Tone::Normal, action);
        }
        h += bh + rem(0.45);
    }
    let note = Label::new(
        ui,
        "仅包含版本与本地统计，不含账号、Cookie 或私密路径",
        w,
        11.52,
        400,
        ui.p.muted,
        TextAlign::Left,
        TextRole::Wrap,
    );
    if draw {
        note.draw(ui, x, y + h);
    }
    h + note.h
}

// BlocklistSettingsSection.vue
const PREVIEW: usize = 6;
const RULE_LIMIT: usize = 200;

// Match the inline errors in utils/blocklist.ts before sending a rule to
// NativeHost, which validates it again at the storage boundary.
fn regex_error(pattern: &str) -> Option<&'static str> {
    const STACKED: &str = "正则表达式包含嵌套或连续量词";
    const NO_TARGET: &str = "正则表达式量词缺少作用目标";
    let mut groups = Vec::new();
    let mut repeat = false;
    let mut alternate = false;
    let mut in_class = false;
    let mut after_repeat = false;
    let mut after_open = false;
    let bytes = pattern.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        let ch = bytes[i];
        i += 1;
        match ch {
            b'\\' => {
                let Some(next) = bytes.get(i) else {
                    return Some("正则表达式结尾缺少转义字符");
                };
                if !in_class && matches!(*next, b'1'..=b'9') {
                    return Some("正则表达式不支持反向引用");
                }
                i += 1;
            }
            _ if in_class => in_class = ch != b']',
            b'[' => in_class = true,
            b'(' => {
                match &bytes[i..] {
                    [b'?', b'=' | b'!', ..] | [b'?', b'<', b'=' | b'!', ..] => {
                        return Some("正则表达式不支持环视断言（lookaround）");
                    }
                    [b'?', b':', ..] => i += 2,
                    _ => {}
                }
                groups.push((repeat, alternate));
                (repeat, alternate) = (false, false);
                after_open = true;
                after_repeat = false;
                continue;
            }
            b')' => {
                let Some((parent_repeat, parent_alternate)) = groups.pop() else {
                    return Some("正则表达式括号不匹配");
                };
                let repeating = matches!(bytes.get(i), Some(b'+' | b'*' | b'{'));
                if repeating && (repeat || alternate) {
                    return Some("正则表达式包含存在回溯风险的嵌套量词");
                }
                (repeat, alternate) = (parent_repeat || repeat || repeating, parent_alternate);
            }
            b'|' => alternate = true,
            b'*' | b'+' | b'?' => {
                if after_open {
                    return Some(NO_TARGET);
                }
                if after_repeat
                    && (ch != b'?'
                        || bytes[i - 2] == b'?'
                        || matches!(bytes.get(i), Some(b'+' | b'*' | b'?' | b'{')))
                {
                    return Some(STACKED);
                }
                repeat |= ch != b'?';
                after_repeat = true;
                continue;
            }
            b'{' if bytes.get(i).is_some_and(u8::is_ascii_digit) => {
                if let Some(end) = bytes[i..].iter().position(|v| *v == b'}') {
                    let range = &bytes[i..i + end];
                    if range.iter().all(|&v| v == b',' || v.is_ascii_digit()) {
                        if after_open {
                            return Some(NO_TARGET);
                        }
                        if after_repeat {
                            return Some(STACKED);
                        }
                        for number in range.split(|&v| v == b',') {
                            let mut count = 0;
                            for &digit in number {
                                count = count * 10 + u32::from(digit - b'0');
                                if count > 100 {
                                    return Some("正则重复次数不能超过 100");
                                }
                            }
                        }
                        i += end + 1;
                        repeat = true;
                        after_repeat = true;
                        continue;
                    }
                }
            }
            _ => {}
        }
        after_open = false;
        after_repeat = false;
    }
    regex::Regex::new(pattern)
        .is_err()
        .then_some("正则表达式语法无效")
}

fn keyword_submit(keywords: &[Value], pattern: &str, regex: bool) -> Action {
    let pattern = pattern.trim();
    let folded = pattern.to_lowercase();
    let invalid = if pattern.is_empty() {
        Some("请输入屏蔽词")
    } else if pattern.chars().count() > 80 {
        Some("屏蔽词长度不能超过 80 个字符")
    } else if regex && let Some(error) = regex_error(pattern) {
        Some(error)
    } else if keywords
        .iter()
        .any(|r| r["isRegex"] == regex && s(&r["pattern"]).trim().to_lowercase() == folded)
    {
        Some("该屏蔽规则已存在")
    } else {
        None
    };
    if let Some(error) = invalid {
        return params(json!({"keywordError":error}));
    }
    Action::Run(
        "blocklist.addKeyword",
        json!({"pattern":pattern,"isRegex":regex}),
    )
}

fn keyword_form(ui: &mut Ui<'_>, keywords: &[Value], x: f32, y: f32, w: f32, draw: bool) -> f32 {
    let state = &ui.route.params;
    let stacked = ui.w <= 480.0;
    let h = if touch_controls(ui.w, ui.settings) {
        rem(2.65)
    } else {
        rem(2.35)
    };
    let cy = if stacked { y + h + 8.0 } else { y };
    let regex = state["draftIsRegex"] == true;
    let pattern = s(&state["draftPattern"]);
    let error = s(&state["keywordError"]);
    if draw {
        let add_w = 26.0 + 2.0 * (1.0 + rem(0.95));
        let regex_w = 24.0 + rem(0.35) + SWITCH_W + rem(0.7) + rem(0.55) + 2.0;
        let field_w = if stacked {
            w
        } else {
            w - add_w - regex_w - 16.0
        };
        let edit = input(
            "添加屏蔽关键词",
            pattern,
            params(json!({"draftPattern":"$input","keywordError":""})),
        );
        text_field(
            ui,
            area(x, y, field_w, h),
            pattern,
            "输入关键词或正则表达式…",
            META,
            edit,
        );
        let r = area(if stacked { x } else { x + field_w + 8.0 }, cy, regex_w, h);
        fill(ui, r, h * 0.5, ui.p.soft, Some(ui.p.line));
        line(
            ui,
            "正则",
            area(r.left + 1.0 + rem(0.7), cy, 25.0, h),
            MICRO,
            400,
            ui.p.muted,
            TextAlign::Left,
        );
        switch(
            ui,
            r.right - 1.0 - rem(0.55) - SWITCH_W,
            r.center_y(),
            regex,
            1.0,
        );
        hit(
            ui,
            r,
            params(json!({"draftIsRegex":!regex,"keywordError":""})),
        );
        let submit = if keywords.len() >= RULE_LIMIT {
            Action::None
        } else {
            keyword_submit(keywords, pattern, regex)
        };
        let tone = if pattern.trim().is_empty() {
            Tone::Normal
        } else {
            Tone::Primary
        };
        button(ui, "添加", area(x + w - add_w, cy, add_w, h), tone, submit);
    }
    let mut height = cy - y + h;
    if !error.is_empty() {
        height += rem(0.65);
        let message = Label::new(
            ui,
            error,
            w,
            META,
            400,
            ui.p.danger,
            TextAlign::Left,
            TextRole::InlineMessage,
        );
        if draw {
            message.draw(ui, x, y + height);
        }
        height += message.h;
    }
    height
}

fn keyword_pills(ui: &mut Ui<'_>, items: &[Value], x: f32, y: f32, w: f32, draw: bool) -> f32 {
    let spacing = rem(0.45);
    let gap = rem(0.3);
    let close = rem(1.65);
    let h = 2.0 * (1.0 + rem(0.2)) + close;
    let mut left = 0.0;
    let mut top = 0.0;
    for rule in items {
        let text = s(&rule["pattern"]);
        let regex = rule["isRegex"] == true;
        let tag_w = if regex {
            2.0 * 10.88 + 2.0 * (1.0 + rem(0.4))
        } else {
            0.0
        };
        let pad = rem(0.7) + rem(0.35) + 2.0 + close + gap + if regex { tag_w + gap } else { 0.0 };
        let width = (intrinsic(ui, text, 12.8, 400) + pad).min(w);
        if left > 0.0 && left + width > w {
            top += h + spacing;
            left = 0.0;
        }
        if draw {
            let pill = area(x + left, y + top, width, h);
            fill(ui, pill, h * 0.5, ui.p.soft, Some(ui.p.line));
            line(
                ui,
                text,
                area(pill.left + 1.0 + rem(0.7), pill.top, width - pad + 0.2, h),
                12.8,
                400,
                ui.p.ink,
                TextAlign::Left,
            );
            let remove = area(
                pill.right - 1.0 - rem(0.35) - close,
                pill.center_y() - close * 0.5,
                close,
                close,
            );
            if regex {
                let tag = area(
                    remove.left - gap - tag_w,
                    pill.center_y() - 9.1,
                    tag_w,
                    18.2,
                );
                fill(ui, tag, 9.1, ui.p.surface, Some(ui.p.line));
                styled_line(
                    ui,
                    "正则",
                    tag,
                    10.88,
                    400,
                    ui.p.muted,
                    TextAlign::Center,
                    TextRole::Mono,
                );
            }
            ui.icon(
                "close",
                remove.center_x() - 6.8,
                remove.center_y() - 6.8,
                13.6,
                ui.p.muted,
            );
            hit(
                ui,
                remove,
                Action::Run("blocklist.removeKeyword", json!({"id":rule["id"]})),
            );
        }
        left += width + spacing;
    }
    top + h
}

fn blocked_ups(ui: &mut Ui<'_>, items: &[Value], x: f32, y: f32, w: f32, draw: bool) -> f32 {
    let remove_h = if touch_controls(ui.w, ui.settings) {
        rem(2.65)
    } else {
        32.0
    };
    let label_h = 13.6 * 1.35 + rem(0.15) + 11.52 * 1.25;
    let row_h = 2.0 * (1.0 + rem(0.35)) + remove_h.max(label_h);
    let mut h = 0.0;
    for user in items {
        if h > 0.0 {
            h += rem(0.4);
        }
        if draw {
            let r = area(x, y + h, w, row_h);
            fill(ui, r, 12.0, ui.p.soft, Some(ui.p.line));
            let name = s(&user["name"]);
            let uid = format!("UID {}", s(&user["mid"]));
            let left = x + 1.0 + rem(0.85);
            let top = r.center_y() - label_h * 0.5;
            let bw = 24.0 + 2.0 * rem(0.65);
            let label_w = r.right - 9.0 - bw - 12.0 - left;
            line(
                ui,
                if name.is_empty() { &uid } else { name },
                area(left, top, label_w, 13.6 * 1.35),
                13.6,
                500,
                ui.p.ink,
                TextAlign::Left,
            );
            styled_line(
                ui,
                &uid,
                area(left, top + 13.6 * 1.35 + rem(0.15), label_w, 11.52 * 1.25),
                11.52,
                400,
                ui.p.muted,
                TextAlign::Left,
                TextRole::Mono,
            );
            let remove = area(
                r.right - 9.0 - bw,
                r.center_y() - remove_h * 0.5,
                bw,
                remove_h,
            );
            line(
                ui,
                "移除",
                remove,
                MICRO,
                400,
                ui.p.muted,
                TextAlign::Center,
            );
            hit(
                ui,
                remove,
                Action::Run("blocklist.removeUp", json!({"mid":user["mid"]})),
            );
        }
        h += row_h;
    }
    h
}

fn blocklist(ui: &mut Ui<'_>, rules: &Value, x: f32, y: f32, w: f32, draw: bool) -> f32 {
    if !rules.is_object() {
        return unavailable(ui, "无法读取屏蔽列表，请重试。", x, y, w, draw);
    }
    let gap = rem(0.65);
    let mut h = 0.0;
    for (key, label, more, empty) in [
        (
            "keywords",
            "关键词屏蔽",
            "showAllKeywords",
            "暂无关键词屏蔽规则，添加后将静默过滤推荐、搜索、弹幕与评论",
        ),
        (
            "ups",
            "UP 主屏蔽",
            "showAllUps",
            "暂无已屏蔽的 UP 主，可在视频卡片「⋯」菜单中屏蔽",
        ),
    ] {
        let keywords = key == "keywords";
        let entries = list(&rules[key]);
        let all = ui.route.params[more] == true;
        if !keywords {
            h += rem(1.15);
            if draw {
                divider(ui, x, y + h, w);
            }
            h += 1.0 + rem(0.85);
        }
        if draw {
            let row = area(x, y + h, w, 19.5);
            line(ui, label, row, META, 500, ui.p.secondary, TextAlign::Left);
            line(
                ui,
                &format!("{} / {RULE_LIMIT}", entries.len()),
                row,
                MICRO,
                400,
                ui.p.muted,
                TextAlign::Right,
            );
        }
        h += 19.5 + gap;
        if keywords {
            h += keyword_form(ui, entries, x, y + h, w, draw) + gap;
        }
        let visible = if all {
            entries
        } else {
            &entries[..entries.len().min(PREVIEW)]
        };
        if visible.is_empty() {
            let info = Label::new(
                ui,
                empty,
                w,
                MICRO,
                400,
                ui.p.muted,
                TextAlign::Left,
                TextRole::Wrap,
            );
            if draw {
                info.draw(ui, x, y + h);
            }
            h += info.h;
        } else if keywords {
            h += keyword_pills(ui, visible, x, y + h, w, draw);
        } else {
            h += blocked_ups(ui, visible, x, y + h, w, draw);
        }
        if entries.len() > PREVIEW {
            h += gap;
            let bh = if touch_controls(ui.w, ui.settings) {
                rem(2.65)
            } else {
                36.0
            };
            if draw {
                let label = match (keywords, all) {
                    (true, true) => "收起关键词列表".to_owned(),
                    (false, true) => "收起 UP 主列表".to_owned(),
                    (true, false) => format!("展开全部 {} 条", entries.len()),
                    (false, false) => format!("展开全部 {} 位", entries.len()),
                };
                let bw = intrinsic(ui, &label, MICRO, 400) + 2.0 * rem(0.7);
                let r = area(x, y + h, bw, bh);
                fill(ui, r, bh * 0.5, ui.p.soft, None);
                line(ui, &label, r, MICRO, 400, ui.p.secondary, TextAlign::Center);
                hit(ui, r, params(json!({(more):!all})));
            }
            h += bh;
        }
    }
    h
}

// plugins/index.vue and plugin-detail/index.vue
mod effects;

fn plugin_header(
    ui: &mut Ui<'_>,
    title: &str,
    x: f32,
    y: f32,
    w: f32,
    detail: bool,
    playback: bool,
) -> f32 {
    let h = if detail { 44.0 } else { control_h(ui) };
    let back = area(
        x - rem(0.4),
        y + (h - control_h(ui)) * 0.5,
        40.0,
        control_h(ui),
    );
    ui.icon(
        "back",
        back.center_x() - 8.8,
        back.center_y() - 8.8,
        17.6,
        ui.p.ink,
    );
    hit(ui, back, Action::Back);
    if detail || ui.w > 750.0 {
        let reserve = if playback {
            40.0
        } else if detail {
            0.0
        } else {
            96.4
        };
        styled_line(
            ui,
            title,
            area(x + 44.0, y, w - 44.0 - reserve, h),
            if playback { 15.0 } else { 20.0 },
            600,
            ui.p.ink,
            TextAlign::Left,
            TextRole::Title,
        );
    }
    h
}

fn plugin_loading(ui: &mut Ui<'_>, x: f32, y: f32, w: f32) -> f32 {
    let h = 42.0 + 6.0 * rem(0.8) + 5.0 * rem(0.65);
    card(ui, area(x, y, w, h));
    skeleton(ui, x + 17.0, y + 21.0, w - 34.0, 6);
    h
}

fn plugin_message(ui: &mut Ui<'_>, text: &str, x: f32, y: f32, w: f32) -> f32 {
    let message = Label::new(
        ui,
        text,
        w - 34.0,
        META,
        400,
        ui.p.muted,
        TextAlign::Left,
        TextRole::Wrap,
    );
    let pad = rem(0.65) + 1.0;
    let r = area(x, y, w, message.h + pad * 2.0);
    shadow(ui, r, 12.0, false);
    fill(ui, r, 12.0, ui.p.surface, Some(ui.p.line));
    message.draw(ui, x + 17.0, y + pad);
    r.height()
}

fn plugin_list(ui: &mut Ui<'_>, items: &[Value], x: f32, y: f32, w: f32) -> f32 {
    if items.is_empty() {
        let text = Label::new(
            ui,
            "还没有安装插件。导入插件包或订阅 GitHub 仓库。",
            w - 42.0,
            BODY,
            400,
            ui.p.muted,
            TextAlign::Center,
            TextRole::Wrap,
        );
        let h = 74.0 + text.h;
        card(ui, area(x, y, w, h));
        text.draw(ui, x + 21.0, y + 37.0);
        return h;
    }
    heading(ui, &format!("已安装插件 · {}", items.len()), x, y, w);
    let pad = rem(0.85);
    let gap = rem(0.35);
    let pill_h = 2.0 * (1.0 + rem(0.1)) + rem(1.05);
    let info_w = w - 66.0;
    let mut rows = Vec::with_capacity(items.len());
    let mut height = 2.0;
    for item in items {
        let manifest = &item["manifest"];
        let version = format!("v{}", s(&manifest["version"]));
        let status = if item["enabled"] != true {
            "已停用"
        } else if item["pendingVersion"].is_string() {
            "有更新"
        } else {
            ""
        };
        let vw = (intrinsic(ui, &version, 11.2, 400) + 18.0).min(info_w);
        let sw = intrinsic(ui, status, 11.2, if status == "有更新" { 550 } else { 400 }) + 18.0;
        let wrap = !status.is_empty() && vw + gap + sw > info_w;
        let h = (pad * 2.0 + 21.0 + gap + pill_h + if wrap { gap + pill_h } else { 0.0 }).max(68.0);
        height += h;
        rows.push((manifest, version, status, vw, sw, wrap, h));
    }
    card(ui, area(x, y + 26.0, w, height));
    let mut top = y + 27.0;
    for (i, (manifest, version, status, vw, sw, wrap, h)) in rows.into_iter().enumerate() {
        if i > 0 {
            divider(ui, x + 17.0, top, w - 18.0);
        }
        line(
            ui,
            s(&manifest["name"]),
            area(x + 17.0, top + pad, info_w, 21.0),
            BODY,
            550,
            ui.p.ink,
            TextAlign::Left,
        );
        let pill = area(x + 17.0, top + pad + 21.0 + gap, vw, pill_h);
        fill(ui, pill, pill_h * 0.5, ui.p.soft, Some(ui.p.line));
        line(ui, &version, pill, 11.2, 400, ui.p.muted, TextAlign::Center);
        if !status.is_empty() {
            let r = if wrap {
                area(pill.left, pill.bottom + gap, sw, pill_h)
            } else {
                area(pill.right + gap, pill.top, sw, pill_h)
            };
            let update = status == "有更新";
            fill(
                ui,
                r,
                pill_h * 0.5,
                ui.p.soft,
                Some(if update { ui.p.strong } else { ui.p.line }),
            );
            line(
                ui,
                status,
                r,
                11.2,
                if update { 550 } else { 400 },
                if update { ui.p.ink } else { ui.p.muted },
                TextAlign::Center,
            );
        }
        chevron(ui, x + w - 33.0, top + h * 0.5, 16.0, false);
        hit(
            ui,
            area(x + 1.0, top, w - 2.0, h),
            Action::Go(Route::new("plugin", json!({"id":manifest["id"]}))),
        );
        top += h;
    }
    26.0 + height
}

fn repository_submit(input: &str) -> Action {
    let repo = input.trim();
    let path = repo.strip_prefix("https://github.com/").unwrap_or(repo);
    let path = path.strip_suffix('/').unwrap_or(path);
    let part = |v: &str| {
        !matches!(v, "" | "." | "..")
            && v.bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))
    };
    if path
        .split_once('/')
        .is_some_and(|(user, name)| part(user) && part(name))
    {
        Action::Run("plugins.addRepository", json!({"repository":repo}))
    } else {
        params(json!({"repositoryError":"请输入 owner/repository 或 GitHub 仓库地址。"}))
    }
}

fn plugins(ui: &mut Ui<'_>, page: &Page, x: f32, y: f32, w: f32) -> f32 {
    let gap = rem(1.35);
    let bh = plugin_pill_h(ui);
    let mut h = plugin_header(ui, "插件", x, y, w, false, false);
    let import = command(page, "plugins.import").unwrap_or(Action::None);
    let spinner = if ui.pending { SPINNER_WIDTH } else { 0.0 };
    let import_w = 86.0 + spinner;
    busy_button(
        ui,
        "导入插件",
        area(x + w - import_w, y + (h - bh) * 0.5, import_w, bh),
        Tone::Primary,
        import,
        ui.pending,
    );
    h += gap;
    let state = &ui.route.params;
    let message = s(&state["repositoryError"]);
    if !message.is_empty() {
        h += plugin_message(ui, message, x, y + h, w) + gap;
    }
    if ui.loading && !page.extra["items"].is_array() {
        h += plugin_loading(ui, x, y + h, w);
    } else {
        h += plugin_list(ui, list(&page.extra["items"]), x, y + h, w);
    }
    h += gap;
    heading(ui, "扩展来源", x, y + h, w);
    h += 26.0;
    let open = state["subscriptionOpen"] == true;
    let form_h = control_h(ui).max(21.0 + 2.0 * (1.0 + rem(0.65)));
    let height = 2.0 + ACCORDION + if open { 4.0 + form_h + 16.0 } else { 0.0 };
    card(ui, area(x, y + h, w, height));
    let trigger_r = area(x + 17.0, y + h + 1.0, w - 34.0, ACCORDION);
    trigger(ui, trigger_r, "订阅 GitHub 仓库", "subscriptionOpen", open);
    if open {
        let repo = s(&state["repository"]);
        let submit_w = 60.0 + spinner;
        let field = area(
            trigger_r.left,
            trigger_r.bottom + 4.0,
            trigger_r.width() - submit_w - rem(0.55),
            form_h,
        );
        let edit = input(
            "GitHub 插件仓库",
            repo,
            params(json!({"repository":"$input","repositoryError":""})),
        );
        text_field(ui, field, repo, "owner/repository", BODY, edit);
        let subscribe = repository_submit(repo);
        let tone = if repo.trim().is_empty() {
            Tone::Normal
        } else {
            Tone::Primary
        };
        busy_button(
            ui,
            "订阅",
            area(
                trigger_r.right - submit_w,
                field.center_y() - bh * 0.5,
                submit_w,
                bh,
            ),
            tone,
            subscribe,
            ui.pending,
        );
    }
    h + height
}

fn state_card(ui: &mut Ui<'_>, text: &str, x: f32, y: f32, w: f32, enable: Option<Action>) -> f32 {
    let pad = 1.0 + rem(1.15);
    let message = Label::new(
        ui,
        text,
        w - 2.0 * pad,
        BODY,
        400,
        ui.p.muted,
        TextAlign::Left,
        TextRole::Wrap,
    );
    let h = message.h
        + 42.0
        + if enable.is_some() {
            12.0 + control_h(ui)
        } else {
            0.0
        };
    card(ui, area(x, y, w, h));
    message.draw(ui, x + pad, y + 21.0);
    if let Some(enable) = enable {
        button(
            ui,
            "启用插件",
            area(x + pad, y + 33.0 + message.h, 90.0, control_h(ui)),
            Tone::Primary,
            enable,
        );
    }
    h
}

fn management_card(ui: &mut Ui<'_>, page: &Page, x: f32, y: f32, w: f32) -> f32 {
    let entry = &page.extra;
    let source = &entry["source"];
    let version = s(&entry["manifest"]["version"]);
    let repo = format!("{}/{}", s(&source["owner"]), s(&source["repository"]));
    let value_w = w - 34.0 - 28.0 - 16.0;
    let version = Label::new(
        ui,
        version,
        value_w,
        META,
        400,
        ui.p.muted,
        TextAlign::Right,
        TextRole::Wrap,
    );
    let repo = Label::new(
        ui,
        &repo,
        value_w,
        META,
        400,
        ui.p.muted,
        TextAlign::Right,
        TextRole::Wrap,
    );
    let pad = rem(0.85);
    let ver_h = (2.0 * pad + version.h).max(56.0);
    let switch_h = 2.0 * pad + SWITCH_H;
    let source_h = if source.is_object() {
        (2.0 * pad + repo.h).max(56.0)
    } else {
        0.0
    };
    let height = ver_h + switch_h + source_h + 2.0;
    card(ui, area(x, y, w, height));
    let left = x + 17.0;
    let right = x + w - 17.0;
    let row_y = y + 1.0;
    line(
        ui,
        "版本",
        area(left, row_y, 36.0, ver_h),
        BODY,
        450,
        ui.p.ink,
        TextAlign::Left,
    );
    version.draw(ui, right - value_w, row_y + (ver_h - version.h) * 0.5);
    let top = row_y + ver_h;
    divider(ui, left, top, w - 18.0);
    line(
        ui,
        "启用插件",
        area(left, top, w - 90.0, switch_h),
        BODY,
        450,
        ui.p.ink,
        TextAlign::Left,
    );
    switch(
        ui,
        right - SWITCH_W,
        top + switch_h * 0.5,
        entry["enabled"] == true,
        1.0,
    );
    if let Some(action) = command(page, "plugins.setEnabled") {
        hit(
            ui,
            area(right - SWITCH_W, top + pad, SWITCH_W, SWITCH_H),
            action,
        );
    }
    if source_h > 0.0 {
        let top = top + switch_h;
        divider(ui, left, top, w - 18.0);
        line(
            ui,
            "来源",
            area(left, top, 36.0, source_h),
            BODY,
            450,
            ui.p.ink,
            TextAlign::Left,
        );
        repo.draw(ui, right - value_w, top + (source_h - repo.h) * 0.5);
        if let Some(action @ Action::Input { .. }) = command(page, "plugins.subscribe") {
            hit(ui, area(right - value_w, top, value_w, source_h), action);
        }
    }
    height
}

fn update_actions(page: &Page) -> Vec<Button> {
    let mut result = Vec::new();
    if let Some(version) = page.extra["pendingVersion"].as_str()
        && let Some(action) = command(page, "plugins.activatePending")
    {
        result.push(Button::new(format!("更新至 {version}"), action).active(true));
    }
    if page.extra["source"].is_object() {
        if let Some(check) = buttons(page).find(|b| b.label == "检查更新") {
            result.push(check.clone());
        }
        if let Some(lock) = buttons(page).find(
            |b| matches!(&b.action,Action::Run("plugins.subscribe",p) if p["source"].is_object()),
        ) {
            // Both lock states use the same secondary pill in plugin-detail.
            result.push(Button::new(&lock.label, lock.action.clone()));
        }
    }
    result
}

fn action_bar(ui: &mut Ui<'_>, items: Vec<Button>, x: f32, y: f32, w: f32) -> f32 {
    let h = plugin_pill_h(ui);
    let mut dx = 0.0;
    let mut dy = 0.0;
    let spinner = if ui.pending { SPINNER_WIDTH } else { 0.0 };
    for item in items {
        let bw = (spinner
            + intrinsic(ui, &item.label, META, if item.active { 550 } else { 500 })
            + 2.0 * (1.0 + rem(0.95)))
        .min(w);
        if dx > 0.0 && dx + bw > w {
            dx = 0.0;
            dy += h + 8.0;
        }
        let tone = if item.active {
            Tone::Primary
        } else {
            Tone::Normal
        };
        busy_button(
            ui,
            &item.label,
            area(x + dx, y + dy, bw, h),
            tone,
            item.action,
            ui.pending,
        );
        dx += bw + 8.0;
    }
    dy + h
}

fn uninstall(ui: &mut Ui<'_>, page: &Page, x: f32, y: f32, w: f32) -> f32 {
    let hint = "保留插件数据，重新安装后可继续使用。";
    let bh = plugin_pill_h(ui);
    let bw = 52.0 + 2.0 * (1.0 + rem(0.95)) + if ui.pending { SPINNER_WIDTH } else { 0.0 };
    let inner = w - 34.0;
    let wrap = intrinsic(ui, hint, MICRO, 400) + 16.0 + bw > inner;
    let info = Label::new(
        ui,
        hint,
        if wrap { inner } else { inner - bw - 16.0 },
        MICRO,
        400,
        ui.p.muted,
        TextAlign::Left,
        TextRole::Hint,
    );
    let label_h = 21.0 + rem(0.2) + info.h;
    let content_h = if wrap {
        label_h + 12.0 + bh
    } else {
        label_h.max(bh)
    };
    let height = 2.0 * (rem(0.9) + 1.0) + content_h;
    card(ui, area(x, y, w, height));
    let top = y + rem(0.9) + 1.0;
    let left = x + 17.0;
    let label_y = top
        + if wrap {
            0.0
        } else {
            (content_h - label_h) * 0.5
        };
    line(
        ui,
        "卸载插件",
        area(left, label_y, info.w, 21.0),
        BODY,
        500,
        ui.p.ink,
        TextAlign::Left,
    );
    info.draw(ui, left, label_y + 21.0 + rem(0.2));
    let r = if wrap {
        area(left, top + label_h + 12.0, bw, bh)
    } else {
        area(left + inner - bw, top + (content_h - bh) * 0.5, bw, bh)
    };
    let action = command(page, "plugins.uninstall").unwrap_or(Action::None);
    busy_button(ui, "卸载插件", r, Tone::Danger, action, ui.pending);
    height
}

fn plugin_detail(ui: &mut Ui<'_>, page: &Page, x: f32, y: f32, w: f32, playback: bool) -> f32 {
    let entry = &page.extra;
    let manifest = &entry["manifest"];
    let title = field(manifest, "name", "插件");
    let mut h = plugin_header(ui, title, x, y, w, true, playback) + 20.0;
    let end_pad = if playback { 0.0 } else { 24.0 };
    if !manifest.is_object() {
        h += if ui.loading {
            plugin_loading(ui, x, y + h, w)
        } else {
            state_card(ui, "找不到此插件，请返回插件列表。", x, y + h, w, None)
        };
        return h + end_pad;
    }
    if entry["enabled"] != true {
        let enable = if playback {
            command(page, "plugins.setEnabled")
        } else {
            None
        };
        h += state_card(ui, "此插件已停用。", x, y + h, w, enable);
    } else if let Some(reason) = crate::plugin_support::capabilities(entry).reason {
        h += state_card(ui, reason, x, y + h, w, None);
    } else if let Some(panel_h) = effects::render(ui, entry, x, y + h, w, playback) {
        h += panel_h;
    } else {
        let label = if !s(&manifest["ui"]).is_empty() {
            "此插件提供的是网页面板，当前原生界面仅支持管理插件包。"
        } else {
            "此插件没有额外设置。"
        };
        h += state_card(ui, label, x, y + h, w, None);
    }
    if playback || entry["builtin"] == true {
        return h + end_pad;
    }
    let gap = rem(0.85);
    h += 24.0;
    heading(ui, "插件管理", x, y + h, w);
    h += 18.0 + gap;
    h += management_card(ui, page, x, y + h, w);
    let actions = update_actions(page);
    if !actions.is_empty() {
        h += gap;
        h += action_bar(ui, actions, x, y + h, w);
    }
    if ui.route.params["check"] == true {
        for block in &page.blocks {
            match block {
                Block::Row {
                    title,
                    meta,
                    buttons,
                    ..
                } if buttons.iter().any(|b| {
                    method(&b.action) == Some("plugins.downloadUpdate")
                        || matches!(b.action, Action::Refresh)
                }) =>
                {
                    h += gap;
                    h += plugin_message(ui, &format!("{title} · {meta}"), x, y + h, w) + 8.0;
                    h += action_bar(ui, buttons.clone(), x, y + h, w);
                }
                Block::Text(msg) if msg == "暂无可下载的更新。" => {
                    h += gap;
                    h += plugin_message(ui, msg, x, y + h, w);
                }
                _ => {}
            }
        }
    }
    h += gap;
    h += uninstall(ui, page, x, y + h, w);
    h + end_pad
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shared_controls_follow_both_width_and_pointer_type() {
        let fine = json!({"coarsePointer":false});
        let coarse = json!({"coarsePointer":true});
        assert!(!touch_controls(1280.0, &fine));
        assert!(touch_controls(1138.0, &coarse));
        assert!(!touch_controls(1138.0, &fine));
        assert!(touch_controls(390.0, &coarse));
        assert!(touch_controls(600.0, &fine));
    }

    #[test]
    fn all_switches_send_native_settings_keys_and_match_vue_fallbacks() {
        let settings = Value::Null;
        let toggles: Vec<_> = CONTENT
            .iter()
            .chain(PLAYBACK)
            .filter_map(|(_, _, control)| {
                if let Toggle(key) = control {
                    Some(*key)
                } else {
                    None
                }
            })
            .collect();
        assert_eq!(toggles.len(), 15);
        assert_eq!(
            toggles
                .iter()
                .copied()
                .filter(|key| setting_on(&settings, key))
                .collect::<Vec<_>>(),
            [
                "showSearchHistory",
                "showComments",
                "showRelated",
                "enableMiniPlayer",
                "enablePlayerGestures",
                "resumePlayback",
                "syncCloudHistory"
            ]
        );
        for key in toggles {
            let value = !setting_on(&settings, key);
            assert_eq!(
                update(key, value),
                Action::Run("settings.update", json!({(key):value}))
            );
            assert_eq!(setting_on(&json!({ (key):value }), key), value);
        }
        assert_eq!(
            selected(&json!({"followSystem":true}), "themeMode"),
            "system"
        );
        assert_eq!(
            selected(
                &json!({"themeMode":"dark","followSystem":true}),
                "themeMode"
            ),
            "dark"
        );
        assert_eq!(selected(&settings, "glassMode"), "auto");
        assert_eq!(selected(&settings, "preferredVideoQuality"), "auto");
        assert_eq!(selected(&settings, "preferredAudioQuality"), "auto");
        assert!(setting_on(&json!({"autoNext":true}), "autoPlayNext"));
        assert!(!setting_on(
            &json!({"autoNext":true,"autoPlayNext":false}),
            "autoPlayNext"
        ));
    }

    #[test]
    fn button_lookup_preserves_prompts_and_destructive_confirmation() {
        let uninstall = Action::Confirm(
            "保留数据并卸载？".into(),
            Box::new(Action::Run(
                "plugins.uninstall",
                json!({"id":"effect","deleteData":false}),
            )),
        );
        let import = input(
            "备份路径",
            "",
            Action::Run("library.importJson", json!({"path":"$input"})),
        );
        let page = Page {
            blocks: vec![
                Block::Buttons(vec![Button::new("卸载", uninstall.clone())]),
                Block::Row {
                    title: "备份".into(),
                    meta: String::new(),
                    image: String::new(),
                    action: Action::None,
                    buttons: vec![Button::new("导入", import.clone())],
                },
            ],
            ..Page::default()
        };
        assert_eq!(command(&page, "plugins.uninstall"), Some(uninstall));
        assert_eq!(command(&page, "library.importJson"), Some(import));
        assert_eq!(command(&page, "cache.clear"), None);
    }

    #[test]
    fn stale_qr_blocks_are_ignored_when_login_expires() {
        let mut page = Page {
            blocks: vec![Block::Qr("qr1".into())],
            extra: json!({"auth":{"status":"waiting"}}),
            ..Page::default()
        };
        assert!(login_qr(&page).is_some());
        page.extra["auth"]["status"] = json!("expired");
        assert!(login_qr(&page).is_none());
        page.extra["auth"]["status"] = json!("waiting");
        page.blocks = vec![Block::Qr(String::new())];
        assert!(login_qr(&page).is_none());
    }

    #[test]
    fn keyword_errors_stay_local_and_plain_rules_are_not_regexes() {
        let rules = [json!({"pattern":" Spam ","isRegex":false})];
        assert_eq!(
            keyword_submit(&rules, "spam", false),
            params(json!({"keywordError":"该屏蔽规则已存在"}))
        );
        assert_eq!(
            keyword_submit(&rules, " spam ", true),
            Action::Run(
                "blocklist.addKeyword",
                json!({"pattern":"spam","isRegex":true})
            )
        );
        assert_eq!(
            keyword_submit(&rules, "(a+)+", false),
            Action::Run(
                "blocklist.addKeyword",
                json!({"pattern":"(a+)+","isRegex":false})
            )
        );
        assert_eq!(
            method(&keyword_submit(&rules, "  ", false)),
            Some("ui.params")
        );
        assert_eq!(
            method(&keyword_submit(&rules, &"中".repeat(81), false)),
            Some("ui.params")
        );
        assert_eq!(
            method(&keyword_submit(&rules, &"中".repeat(80), false)),
            Some("blocklist.addKeyword")
        );
        for pattern in [
            r"(a)\1",
            "(?<=a)b",
            "(a+)+",
            "((a+)b)+",
            "(a|aa)+",
            "a**",
            "a+*",
            "a{1,5}+",
            "a{1,200}",
            "[unclosed",
            "(+abc)",
        ] {
            assert_eq!(
                method(&keyword_submit(&rules, pattern, true)),
                Some("ui.params"),
                "{pattern}"
            );
        }
        for pattern in [
            "剧透|标题党",
            "BV1[0-9A-Za-z]{9}",
            "^广告.*推广$",
            "测试+?",
            r"\\1",
            "(?:抽奖|转发)",
            "第[0-9]{1,3}期",
        ] {
            assert_eq!(
                method(&keyword_submit(&rules, pattern, true)),
                Some("blocklist.addKeyword"),
                "{pattern}"
            );
        }
    }

    #[test]
    fn subscription_checks_the_same_repository_shape_as_the_plugin_page() {
        for input in [
            "owner/repo",
            "https://github.com/owner/plugin-name/",
            " author/v1.0_dev ",
        ] {
            assert_eq!(
                repository_submit(input),
                Action::Run("plugins.addRepository", json!({"repository":input.trim()}))
            );
        }
        for input in [
            "",
            "owner/",
            "../plugin",
            "a/b/c",
            "https://example.com/a/b",
            "owner/repo?tag=v1",
        ] {
            assert_eq!(method(&repository_submit(input)), Some("ui.params"));
        }
    }
}
