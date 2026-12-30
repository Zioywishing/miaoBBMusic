//! Account and preferences inside the shell's PageFrame.
//! Dimensions here include borders. The caller owns the scroll offset and page padding.
use crate::bindings::view::Destination;
use crate::model::{Action, Button, Page, Route};
use crate::ui::{Palette, Ui};
use serde::Deserialize;
use serde_json::{Value, json};
use skia_safe::{
    Color, FontStyle, Paint, PaintCap, PaintJoin, PaintStyle, Path, Rect,
    font_style::{Slant, Width},
    textlayout::{Paragraph, ParagraphBuilder, ParagraphStyle, TextAlign, TextStyle},
};
use std::{sync::OnceLock, time::Instant};

const BODY: f32 = 14.0;
const META: f32 = 13.0;
const MICRO: f32 = 12.0;
const HINT_LINE: f32 = 17.390625; // 12px at 1.45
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
    Action::Run("ui.control", patch)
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

fn fill(ui: &mut Ui<'_>, r: Rect, radius: f32, bg: Color, border: Option<Color>) {
    ui.rect(r.left, r.top, r.width(), r.height(), radius, bg);
    if let Some(line) = border {
        ui.border(r.left, r.top, r.width(), r.height(), radius, line);
    }
}

fn shadow(ui: &mut Ui<'_>, r: Rect, radius: f32, medium: bool) {
    crate::components::panel_shadow(ui, r.left, r.top, r.width(), r.height(), radius, medium);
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
    Mono,
    Title,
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
                        TextRole::Wrap | TextRole::Hint | TextRole::InlineMessage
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

#[derive(Clone, Copy, PartialEq)]
enum Tone {
    Normal,
    Primary,
    Link,
}

fn button(ui: &mut Ui<'_>, label: &str, r: Rect, tone: Tone, action: Action) {
    busy_button(ui, label, r, tone, action, false);
}

fn spinner_seconds() -> f64 {
    static EPOCH: OnceLock<Instant> = OnceLock::new();
    crate::motion::elapsed(EPOCH.get_or_init(crate::motion::now)).as_secs_f64()
}

fn busy_button(ui: &mut Ui<'_>, label: &str, r: Rect, tone: Tone, action: Action, busy: bool) {
    let (bg, border, ink) = match tone {
        Tone::Normal => (ui.p.soft, Some(ui.p.line), ui.p.ink),
        Tone::Primary => (ui.p.cta, None, ui.p.on_cta),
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
        let reduced = ui.scene.reduced;
        crate::controls::indicator(ui, [left, r.center_y() - 8.0, 16.0, 16.0], move |canvas| {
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
            canvas.draw_arc(area(1.0, 1.0, 14.0, 14.0), start, 270.0, false, &paint);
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

fn text_field(ui: &mut Ui<'_>, r: Rect, value: &str, placeholder: &str, size: f32, action: Action) {
    let (label, color) = if value.is_empty() {
        (placeholder, ui.p.tertiary)
    } else {
        (value, ui.p.ink)
    };
    let pad = if size == META { rem(0.95) + 1.0 } else { 17.0 };
    crate::components::pill(ui, r, ui.p.soft, Some(ui.p.line));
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

// The image capability stays local to the ticket. Replacing a ticket or
// changing its observed status invalidates the previous image immediately.
fn login_qr(page: &Page) -> Option<&str> {
    let image = page.account.qr.as_deref()?;
    (page.extra["auth"]["status"] == "waiting" && !image.is_empty()).then_some(image)
}

#[derive(Deserialize, Debug)]
pub(crate) struct LoginLink {
    id: String,
    dest: Destination,
    tab: Option<String>,
}
#[derive(Deserialize, Debug)]
pub(crate) struct Badge {
    width: f32,
    height: f32,
    fallback: String,
    caption: String,
    dest: Destination,
}
#[derive(Deserialize, Debug)]
pub(crate) struct Logout {
    prompt: String,
    width: f32,
    height: f32,
    label: String,
    disabled: bool,
}
#[derive(Deserialize, Debug)]
pub(crate) struct QrCard {
    width: f32,
    inset: f32,
    top: f32,
    bottom: f32,
    parts: Vec<QrPart>,
}
#[derive(Deserialize, Debug)]
#[serde(rename_all = "camelCase")]
enum QrImage {
    Loading,
    Resource,
    Placeholder,
}
#[derive(Deserialize, Debug)]
#[serde(rename_all = "camelCase")]
enum QrAction {
    Poll,
    Request,
}
#[derive(Deserialize, Debug)]
#[serde(tag = "kind", rename_all = "camelCase")]
enum QrPart {
    Title {
        label: String,
        height: f32,
    },
    Hint {
        label: String,
        before: f32,
        height: f32,
    },
    Code {
        before: f32,
        size: f32,
        after: f32,
        image: QrImage,
    },
    Error {
        after: f32,
    },
    Refresh {
        before: f32,
        label: String,
        action: QrAction,
        busy: bool,
        width: f32,
        height: f32,
    },
    Later {
        before: f32,
        label: String,
        dest: Destination,
        width: f32,
        height: f32,
    },
}

fn controller_error(ui: &mut Ui<'_>, x: f32, y: f32, w: f32) -> f32 {
    unavailable_retry(ui, "控件加载失败，请重试。", x, y, w, true)
}

fn login_action(page: &Page, method: &'static str) -> Action {
    let payload = page
        .account
        .generation
        .map_or_else(|| json!({}), |n| json!({"loginGeneration":n.to_string()}));
    Action::Run(method, payload)
}
fn logout_action(page: &Page, prompt: &str) -> Action {
    Action::Confirm(
        prompt.to_owned(),
        Box::new(login_action(page, "auth.logout")),
    )
}

pub(crate) fn account_badge(
    ui: &mut Ui<'_>,
    page: &Page,
    badge: &Badge,
    [x, y, w]: [f32; 3],
) -> f32 {
    let auth = if page.extra["auth"].is_object() {
        &page.extra["auth"]
    } else {
        ui.auth
    };
    let user = &auth["user"];
    let name = {
        let display = field(user, "displayName", s(&user["name"]));
        if display.is_empty() {
            badge.fallback.as_str()
        } else {
            display
        }
    };
    let id_text = user["id"]
        .as_str()
        .map(str::to_string)
        .or_else(|| user["id"].as_u64().map(|n| n.to_string()))
        .unwrap_or_default();
    let uid = if id_text.is_empty() {
        badge.caption.clone()
    } else {
        format!("UID {id_text}")
    };
    let mid = user["id"]
        .as_u64()
        .or_else(|| id_text.parse::<u64>().ok())
        .unwrap_or(0);
    let width = w.min(badge.width);
    let left = x + (w - width) * 0.5;
    let top = y;
    let profile_h = badge.height;
    let profile_r = area(left, top, width, profile_h);
    shadow(ui, profile_r, 20.0, false);
    fill(ui, profile_r, 20.0, ui.p.surface, Some(ui.p.line));
    let [_, face_r, _, info_r, arrow_r, _] = crate::components::row(
        profile_r,
        [
            Some(16.0),
            Some(52.0),
            Some(16.0),
            None,
            Some(if mid > 0 { 20.0 } else { 0.0 }),
            Some(16.0),
        ],
    );
    crate::components::avatar(
        ui,
        face_r.left,
        face_r.center_y() - 26.0,
        52.0,
        s(&user["avatarResourceId"]),
        crate::components::Avatar::Profile(ui.p.soft),
    );
    line(
        ui,
        name,
        area(info_r.left, profile_r.top + 16.0, info_r.width(), 24.0),
        17.0,
        600,
        ui.p.ink,
        TextAlign::Left,
    );
    line(
        ui,
        &uid,
        area(info_r.left, profile_r.top + 44.0, info_r.width(), 20.0),
        META,
        400,
        ui.p.muted,
        TextAlign::Left,
    );
    if mid > 0 {
        ui.icon(
            "chevron",
            arrow_r.left,
            arrow_r.center_y() - 9.0,
            18.0,
            ui.p.muted,
        );
        hit(
            ui,
            profile_r,
            Action::Go(Route::new(badge.dest.0, json!({"mid": mid}))),
        );
    }
    profile_h
}

pub(crate) fn bind_account_links(
    ui: &mut Ui<'_>,
    plan: &crate::bindings::view::Mounted,
    links: &[LoginLink],
    [x, y, w]: [f32; 3],
    limit: f32,
    row_height: f32,
) {
    let width = w.min(limit);
    let left = x + (w - width) * 0.5;
    let Some(&slot) = plan.positions.get("accountLinks") else {
        ui.scene.error = Some(anyhow::anyhow!("missing account links"));
        return;
    };
    if let Err(e) = ui
        .engine
        .set_slot(slot, skia_safe::Matrix::translate((left, y)))
    {
        ui.scene.error = Some(e.into());
        return;
    }
    for (idx, link) in links.iter().enumerate() {
        let (Some(&target), Some(&icons)) = (
            plan.outlets.get(&link.id),
            plan.outlets.get(&format!("{}.icons", link.id)),
        ) else {
            ui.scene.error = Some(anyhow::anyhow!("missing account link"));
            return;
        };
        ui.static_widget(
            icons,
            json!([width, row_height, ui.p.dark, idx > 0, link.dest.0]),
            |ui| {
                if idx > 0 {
                    divider(ui, 16., 0., width - 32.);
                }
                ui.icon(link.dest.0, 16., row_height * 0.5 - 10., 20., ui.p.ink);
                ui.icon(
                    "chevron",
                    width - 34.,
                    row_height * 0.5 - 9.,
                    18.,
                    ui.p.muted,
                );
                0.
            },
        );
        let params = link
            .tab
            .as_ref()
            .map_or(Value::Null, |tab| json!({"tab":tab}));
        ui.scene
            .actions
            .insert(target, Action::Go(Route::new(link.dest.0, params)));
        ui.scene.order.push(target);
    }
}

pub(crate) fn account_logout(
    ui: &mut Ui<'_>,
    page: &Page,
    plan: &Logout,
    [x, y, w]: [f32; 3],
) -> f32 {
    let width = w.min(plan.width);
    let logout_r = area(x + (w - width) * 0.5, y, width, plan.height);
    let disabled = plan.disabled;
    let a = if disabled { 0.42 } else { 1.0 };
    crate::components::pill(ui, logout_r, opacity(danger_soft(ui), a), None);
    styled_line(
        ui,
        &plan.label,
        logout_r,
        META,
        550,
        opacity(ui.p.danger, a),
        TextAlign::Center,
        TextRole::Button,
    );
    if !disabled {
        hit(ui, logout_r, logout_action(page, &plan.prompt));
    }
    plan.height
}

pub(crate) fn login_facts(ui: &Ui<'_>, page: &Page) -> Value {
    if ui.route.name != "login" {
        return Value::Null;
    }
    let auth = if page.extra["auth"].is_object() {
        &page.extra["auth"]
    } else {
        ui.auth
    };
    json!({"status":s(&auth["status"]),"sessionExpired":ui.settings["sessionExpired"]==true,
    "hasQr":login_qr(page).is_some(),"error":!s(&page.extra["error"]).is_empty(),"pending":ui.pending})
}
/// The document and error string are host resources. Only the presence bits
/// enter the application VM. Measure wrapped text once before centering.
pub(crate) fn qr_card(
    ui: &mut Ui<'_>,
    page: &Page,
    plan: Option<&crate::bindings::view::Mounted>,
    card: &QrCard,
    [x, y, w]: [f32; 3],
) -> f32 {
    let width = w.min(card.width);
    let inner = width - card.inset * 2.;
    let center = x + w * 0.5;
    let message = s(&page.extra["error"]);
    let mut error = None;
    let mut height = card.top;
    let mut placed = Vec::with_capacity(card.parts.len());
    for part in &card.parts {
        let (slot, before, h) = match part {
            QrPart::Title { height, .. } => ("login.title", 0., *height),
            QrPart::Hint { before, height, .. } => ("login.hint", *before, *height),
            QrPart::Code {
                before,
                size,
                after,
                ..
            } => ("login.code", *before, size + after),
            QrPart::Error { after } => {
                let label = Label::new(
                    ui,
                    message,
                    inner - 2. * rem(0.85),
                    MICRO,
                    400,
                    ui.p.danger,
                    TextAlign::Center,
                    TextRole::Hint,
                );
                let h = label.h + 16. + after;
                error = Some(label);
                ("login.error", 0., h)
            }
            QrPart::Refresh { before, height, .. } => ("login.refresh", *before, *height),
            QrPart::Later { before, height, .. } => ("login.later", *before, *height),
        };
        height += before;
        placed.push((part, slot, height));
        height += h;
    }
    height += card.bottom;
    let bottom = ui.h * 0.06;
    let section = (ui.h - 192.).max(24. + height + bottom);
    let top = y + 24. + (section - 24. - height - bottom) * 0.5;
    let r = area(center - width * 0.5, top, width, height);
    shadow(ui, r, 20., true);
    fill(ui, r, 20., ui.p.surface, Some(ui.p.line));
    for (part, slot, offset) in placed {
        if let Some(plan) = plan {
            let Some(&parent) = plan.outlets.get(slot) else {
                ui.scene.error = Some(anyhow::anyhow!("missing QR control"));
                break;
            };
            ui.parent = ui.scene.layer(ui.engine, parent, ui.w, ui.h);
        }
        let y = top + offset;
        match part {
            QrPart::Title { label, height } => styled_line(
                ui,
                label,
                area(r.left, y, width, *height),
                20.,
                600,
                ui.p.ink,
                TextAlign::Center,
                TextRole::Title,
            ),
            QrPart::Hint { label, height, .. } => line(
                ui,
                label,
                area(r.left, y, width, *height),
                META,
                400,
                ui.p.muted,
                TextAlign::Center,
            ),
            QrPart::Code { image, size, .. } => {
                let frame = area(center - size * 0.5, y, *size, *size);
                shadow(ui, frame, 12., false);
                fill(ui, frame, 12., Color::WHITE, Some(ui.p.line));
                let side = size - 26.;
                match image {
                    QrImage::Loading => ui.rect(
                        frame.left + 13.,
                        frame.top + 13.,
                        side,
                        side,
                        8.,
                        opacity(ui.p.soft, 0.95),
                    ),
                    QrImage::Resource => {
                        if let Some(qr) = login_qr(page) {
                            let d = side.min(168.);
                            ui.image_view(crate::image_view::ImageSpec::new(
                                qr,
                                crate::image_view::ImageRole::Qr,
                                frame.left + 13. + (side - d) / 2.,
                                frame.top + 13.,
                                d,
                                d,
                                0.,
                            ));
                        }
                    }
                    QrImage::Placeholder => qr_icon(ui, center - 44., frame.center_y() - 44.),
                }
            }
            QrPart::Error { .. } => {
                if let Some(label) = &error {
                    let w = (intrinsic(ui, message, MICRO, 400) + 2. * rem(0.85)).min(inner);
                    fill(
                        ui,
                        area(center - w * 0.5, y, w, label.h + 16.),
                        10.,
                        danger_soft(ui),
                        None,
                    );
                    label.draw(ui, center - label.w * 0.5, y + 8.);
                }
            }
            QrPart::Refresh {
                action,
                label,
                busy,
                width,
                height,
                ..
            } => {
                let (name, tone) = match action {
                    QrAction::Poll => ("auth.pollQrLogin", Tone::Normal),
                    QrAction::Request => ("auth.startQrLogin", Tone::Primary),
                };
                busy_button(
                    ui,
                    label,
                    area(center - width * 0.5, y, *width, *height),
                    tone,
                    login_action(page, name),
                    *busy,
                );
            }
            QrPart::Later {
                label,
                dest,
                width,
                height,
                ..
            } => button(
                ui,
                label,
                area(center - width * 0.5, y, *width, *height),
                Tone::Link,
                Action::Replace(Route::root(dest.0)),
            ),
        }
    }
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

// Both the library command list and the native control use these bindings.

#[derive(Deserialize, Debug)]
pub(crate) struct OptionItem {
    label: String,
    active: bool,
    patch: Value,
}

#[derive(Deserialize, Debug)]
#[serde(rename_all = "camelCase")]
pub(crate) struct BackupButtons {
    import_label: String,
    export_label: String,
    import_prompt: String,
    export_prompt: String,
}
#[derive(Deserialize, Debug)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub(crate) enum Control {
    Toggle {
        key: String,
        on: bool,
        patch: Option<Value>,
    },
    Select {
        label: String,
        items: Vec<OptionItem>,
    },
    Backup(BackupButtons),
    Cache {
        prompt: String,
        value: Option<String>,
        retry: Option<String>,
        label: String,
    },
}

#[derive(Deserialize, Debug)]
pub(crate) struct Setting {
    pub(crate) title: String,
    pub(crate) hint: String,
    pub(crate) control: Control,
}
#[derive(Deserialize, Debug)]
struct Theme {
    label: String,
    active: bool,
    dark: [bool; 2],
    patch: Value,
}
#[derive(Deserialize, Debug)]
pub(crate) struct Appearance {
    themes: [Theme; 3],
    title: String,
    rows: Vec<Setting>,
}
#[derive(Deserialize, Debug)]
pub(crate) struct Link {
    id: String,
    dest: Destination,
    section: Option<String>,
    value: String,
    pending: bool,
}
#[derive(Deserialize, Debug)]
pub(crate) struct Hub {
    prompt: String,
    signed: bool,
    name: String,
    tip: String,
    account: Destination,
    logout: String,
}

pub(crate) fn update(patch: &Value) -> Action {
    Action::Run("settings.update", patch.clone())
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

fn select_trigger(ui: &mut Ui<'_>, r: Rect, label: &str) {
    crate::components::pill(ui, r, ui.p.soft, Some(ui.p.line));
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
    ui.icon("down", center - 7.0, r.center_y() - 7.0, 14.0, ui.p.muted);
}

impl OptionItem {
    pub(crate) fn button(&self) -> Button {
        Button::new(self.label.as_str(), update(&self.patch)).active(self.active)
    }
}

impl BackupButtons {
    pub(crate) fn import(&self) -> Button {
        Button::new(
            self.import_label.as_str(),
            input(
                &self.import_prompt,
                "",
                Action::Run("library.importJson", json!({"path":"$input"})),
            ),
        )
    }
    pub(crate) fn export(&self) -> Button {
        Button::new(
            self.export_label.as_str(),
            input(
                &self.export_prompt,
                "",
                Action::Run("library.exportJson", json!({"path":"$input"})),
            ),
        )
    }
}

fn select(ui: &mut Ui<'_>, r: Rect, items: &[OptionItem], label: &str) {
    select_trigger(ui, r, label);
    if !ui.pending {
        let options = items.iter().map(OptionItem::button).collect();
        hit(ui, r, Action::Menu(options));
    }
}

fn cache_control(
    ui: &mut Ui<'_>,
    r: Rect,
    value: Option<&str>,
    retry: Option<&str>,
    label: &str,
    prompt: &str,
) {
    let bw = 52.0 + 2.0 * (1.0 + rem(0.9));
    let right = r.right - bw - 8.0;

    if let Some(text) = value {
        line(
            ui,
            text,
            area(r.left, r.top, right - r.left, r.height()),
            META,
            400,
            ui.p.muted,
            TextAlign::Right,
        );
    } else if let Some(retry) = retry {
        button(
            ui,
            retry,
            area(right - bw, r.top, bw, r.height()),
            Tone::Normal,
            Action::Refresh,
        );
    } else {
        ui.rect(right - 72.0, r.center_y() - 6.8, 72.0, 13.6, 6.0, ui.p.soft);
    }
    let action = if value.is_some() {
        Action::Confirm(
            prompt.to_owned(),
            Box::new(Action::Run("cache.clear", json!({}))),
        )
    } else {
        Action::None
    };
    button(
        ui,
        label,
        area(r.right - bw, r.top, bw, r.height()),
        Tone::Normal,
        action,
    );
}

fn backup_control(ui: &mut Ui<'_>, r: Rect, buttons: &BackupButtons) {
    let [import_r, _, export_r] = crate::components::row(r, [None, Some(8.0), None]);
    let import_action = buttons.import().action;
    let export_action = buttons.export().action;
    button(
        ui,
        &buttons.import_label,
        import_r,
        Tone::Normal,
        import_action,
    );
    button(
        ui,
        &buttons.export_label,
        export_r,
        Tone::Normal,
        export_action,
    );
}

// Both passes use the same intrinsic widths and text layout. The first gives
// the clipped, rounded card its final height before creating any hit nodes.
fn setting_rows(
    mount: Option<(&[String], &crate::bindings::view::Mounted)>,
    ui: &mut Ui<'_>,
    rows: &[Setting],
    x: f32,
    y: f32,
    w: f32,

    draw: bool,
) -> f32 {
    let inset = if compact(ui) { rem(0.9) } else { 16.0 };
    let inner = w - inset * 2.0;
    let mut dy = 0.0;

    for (
        i,
        Setting {
            title,
            hint,
            control,
        },
    ) in rows.iter().enumerate()
    {
        if let Some((keys, plan)) = mount
            && draw
        {
            let name = format!("preference.{}", keys[i]);
            let Some(&parent) = plan.outlets.get(&name) else {
                ui.scene.error = Some(anyhow::anyhow!("missing control {name}"));
                return 0.;
            };
            ui.parent = ui.scene.layer(ui.engine, parent, ui.w, ui.h);
        }
        if i > 0 && draw {
            divider(ui, x + 16., y + dy, w - 16.);
        }
        let top = y + dy;
        let left = x + inset;
        let (cw, ch) = match control {
            Control::Toggle { .. } => (SWITCH_W, SWITCH_H),
            Control::Select { label, .. } => {
                (intrinsic(ui, label, META, 500) + SELECT_TRIM, control_h(ui))
            }
            Control::Backup(_) => (2.0 * (52.0 + 2.0 * (1.0 + rem(0.9))) + 8., pill_h(ui)),
            Control::Cache { .. } => (inner - intrinsic(ui, title, BODY, 450) - 16., pill_h(ui)),
        };
        let may_wrap = compact(ui) && matches!(control, Control::Backup(_));
        let gap = if may_wrap { rem(0.85) } else { 16. };
        let wrap = may_wrap
            && intrinsic(ui, title, BODY, 450).max(intrinsic(ui, hint, MICRO, 400)) + cw + gap
                > inner;
        let label_w = if wrap {
            inner
        } else {
            (inner - cw - gap).max(1.0)
        };

        let disabled = matches!(control, Control::Toggle { patch: None, .. });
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

        let pad = 12.;
        let min_h: f32 = if compact(ui) { 60. } else { 56. };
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
            Control::Toggle { key, on, patch } => {
                crate::components::switch_keyed(
                    ui,
                    &format!("settings.{key}"),
                    rect.left,
                    rect.center_y(),
                    *on,
                    alpha,
                    true,
                );
                if let Some(patch) = patch {
                    hit(ui, area(x, top, w, row_h), update(patch));
                }
            }
            Control::Cache {
                prompt,
                value,
                retry,
                label,
            } => cache_control(ui, rect, value.as_deref(), retry.as_deref(), label, prompt),
            Control::Backup(buttons) => backup_control(ui, rect, buttons),
            Control::Select { items, label } => select(ui, rect, items, label),
        }
    }
    dy
}

pub(crate) fn preference_group(
    mount: Option<(&[String], &crate::bindings::view::Mounted)>,
    ui: &mut Ui<'_>,
    rows: &[Setting],
    x: f32,
    y: f32,
    w: f32,
) -> f32 {
    let h = setting_rows(mount, ui, rows, x + 1., y + 1., w - 2., false) + 2.;
    card(ui, area(x, y, w, h));
    setting_rows(mount, ui, rows, x + 1., y + 1., w - 2., true);
    h
}

pub(crate) fn appearance(ui: &mut Ui<'_>, plan: &Appearance, x: f32, y: f32, w: f32) -> f32 {
    let cw = (w - 24.) / 3.;
    let ch = (cw * 1.26).clamp(108., 172.);
    let p = ui.p;
    for (i, item) in plan.themes.iter().enumerate() {
        let left = x + (cw + 12.) * i as f32;
        let active = item.active;
        if active {
            ui.border(left - 3., y - 3., cw + 6., ch + 6., 18., p.ink);
        }
        for side in 0..2 {
            let theme = Palette::new(item.dark[side]);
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
        ui.center(&item.label, left, y + ch + 8., cw, 28., 14., active, p.ink);
        if !ui.pending {
            ui.hit(left, y, cw, ch + 36., update(&item.patch));
        }
    }
    let mut top = y + ch + 60.;
    ui.text(&plan.title, x, top, w, 16., true, p.ink, 1);
    top += 36.;
    top += preference_group(None, ui, &plan.rows, x, top, w);
    top - y
}

// Project only scalars for the requested controls. The host snapshot may also
// contain plugins, system paths and other private state that must stay native.
#[cfg(test)]
fn control_input(keys: &[String], settings: &Value, cache: Option<u64>, loading: bool) -> Value {
    let mut fields = json!({});
    for key in keys {
        match key.as_str() {
            "preferredLiveQuality" => {
                fields[key.as_str()] = json!(
                    settings[key.as_str()]
                        .as_u64()
                        .map(|v| v.to_string())
                        .or_else(|| settings[key.as_str()].as_str().map(str::to_owned))
                )
            }
            "preferredVideoQualityWifi"
            | "preferredVideoQualityCellular"
            | "preferredAudioQuality" => {
                fields[key.as_str()] = json!(settings[key.as_str()].as_str())
            }
            "cache" | "backup" => {}
            _ => fields[key.as_str()] = json!(settings[key.as_str()].as_bool()),
        }
        match key.as_str() {
            "preferredVideoQualityWifi" => {
                fields["preferredVideoQuality"] = json!(settings["preferredVideoQuality"].as_str())
            }
            "autoPlayNext" => fields["autoNext"] = json!(settings["autoNext"].as_bool()),
            "showSubtitles" => {
                fields["subtitleEnabled"] = json!(settings["subtitleEnabled"].as_bool())
            }
            _ => {}
        }
    }
    json!({"type":"controls","keys":keys,"settings":fields,"loading":loading,"cache":cache.map(byte_label)})
}

pub(crate) fn account_facts(ui: &Ui<'_>, page: &Page) -> Value {
    if ui.route.name != "settings" {
        return Value::Null;
    }
    let user = &ui.auth["user"];
    let rules = &page.extra["blocklist"];
    let uid = user["id"]
        .as_str()
        .map(str::to_owned)
        .unwrap_or_else(|| user["id"].to_string());
    json!({"rules":rules.is_object().then(||list(&rules["keywords"]).len()+list(&rules["ups"]).len()),
        "status":s(&ui.auth["status"]),"name":s(&user["name"]),"uid":uid,
        "cache":page.extra["storage"]["mediaCacheBytes"].as_u64().map(byte_label)})
}
pub(crate) fn account_card(ui: &mut Ui<'_>, page: &Page, hub: &Hub, x: f32, y: f32, w: f32) -> f32 {
    let p = ui.p;
    let user = &ui.auth["user"];
    let signed = hub.signed;
    let name = &hub.name;
    let tip = &hub.tip;
    let account_r = area(x, y, w, 84.);
    card(ui, account_r);
    let logout_w = if signed { 64. } else { 0. };
    let [_, face_r, _, info_r, trailing_r, _] = crate::components::row(
        account_r,
        [
            Some(16.),
            Some(52.),
            Some(16.),
            None,
            Some(if signed { logout_w } else { 20. }),
            Some(16.),
        ],
    );
    crate::components::avatar(
        ui,
        face_r.left,
        face_r.center_y() - 26.,
        52.,
        user["avatarResourceId"].as_str().unwrap_or_default(),
        crate::components::Avatar::Profile(p.soft),
    );
    ui.text(
        name,
        info_r.left,
        y + 14.,
        (info_r.width() - 8.).max(1.),
        17.,
        true,
        p.ink,
        1,
    );
    ui.text(
        tip,
        info_r.left,
        y + 44.,
        (info_r.width() - 8.).max(1.),
        13.,
        false,
        p.muted,
        1,
    );
    if signed {
        let tap_w = (trailing_r.left - x - 8.).max(1.);
        ui.hit(x, y, tap_w, 84., Action::Go(Route::root(hub.account.0)));
        let bh = pill_h(ui);
        button(
            ui,
            &hub.logout,
            area(
                trailing_r.left,
                y + (84. - bh) * 0.5,
                trailing_r.width(),
                bh,
            ),
            Tone::Normal,
            logout_action(page, &hub.prompt),
        );
    } else {
        ui.icon(
            "chevron",
            trailing_r.left,
            trailing_r.center_y() - 9.,
            18.,
            p.muted,
        );
        ui.hit(x, y, w, 84., Action::Go(Route::root(hub.account.0)));
    }
    84.
}

pub(crate) fn bind_links(
    ui: &mut Ui<'_>,
    plan: &crate::bindings::view::Mounted,
    group: &str,
    items: &[Link],
    [x, y, w]: [f32; 3],
) {
    let Some(&slot) = plan.positions.get(group) else {
        ui.scene.error = Some(anyhow::anyhow!("missing preference card"));
        return;
    };
    if let Err(e) = ui
        .engine
        .set_slot(slot, skia_safe::Matrix::translate((x, y)))
    {
        ui.scene.error = Some(e.into());
        return;
    }
    for (idx, item) in items.iter().enumerate() {
        let (Some(&node), Some(&icon)) = (
            plan.outlets.get(&item.id),
            plan.outlets.get(&format!("{}.icons", item.id)),
        ) else {
            ui.scene.error = Some(anyhow::anyhow!("missing preference control"));
            return;
        };
        ui.static_widget(
            icon,
            json!([w, ui.p.dark, item.value, item.pending, idx > 0]),
            |ui| {
                if idx > 0 {
                    divider(ui, 16., 0., w - 32.);
                }
                let [_, _, val_r, chev_r, _] = crate::components::row(
                    area(0., 0., w, 56.),
                    [Some(16.), None, Some(92.), Some(18.), Some(16.)],
                );
                ui.icon(
                    "chevron",
                    chev_r.left,
                    chev_r.center_y() - 9.,
                    18.,
                    ui.p.muted,
                );
                if !item.value.is_empty() {
                    line(
                        ui,
                        &item.value,
                        val_r,
                        13.,
                        400,
                        ui.p.muted,
                        TextAlign::Right,
                    );
                } else if item.pending {
                    ui.rect(val_r.right - 56., 21., 56., 13., 6., ui.p.soft);
                }
                0.
            },
        );
        let target = Route::new(
            item.dest.0,
            item.section
                .as_ref()
                .map_or(Value::Null, |section| json!({"section":section})),
        );
        ui.scene.actions.insert(node, Action::Go(target));
        ui.scene.order.push(node);
    }
}
pub(crate) type ShortcutGroup = (String, Vec<(String, String)>);
pub(crate) fn shortcuts(
    ui: &mut Ui<'_>,
    groups: &[ShortcutGroup],
    x: f32,
    y: f32,
    w: f32,
    draw: bool,
) -> f32 {
    const KEY_H: f32 = rem(0.72 * 1.5) + 2.0 * (1.0 + rem(0.15));
    let mut h = 0.0;
    for (title, items) in groups {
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
        for (i, (keys, description)) in items.iter().enumerate() {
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

fn unavailable_retry(ui: &mut Ui<'_>, message: &str, x: f32, y: f32, w: f32, draw: bool) -> f32 {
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

fn diagnostics_skeleton(ui: &mut Ui<'_>, x: f32, y: f32, w: f32, draw: bool) -> f32 {
    let stacked = ui.w <= 480.0;
    let pad = rem(0.85);
    let row_h = if stacked { 54.0 } else { rem(2.35) };
    let card_h = 8.0 + 4.0 * row_h;
    let bh = pill_h(ui);
    if draw {
        fill(ui, area(x, y, w, card_h), 12.0, ui.p.soft, None);
        for i in 0..4 {
            let ry = y + 4.0 + i as f32 * row_h;
            if i > 0 {
                divider(ui, x + pad, ry, w - 2.0 * pad);
            }
            let lw = [76.0, 68.0, 92.0, 88.0][i];
            let vw = (w - 2.0 * pad - lw - 24.0).clamp(60.0, [140.0, 110.0, 160.0, 220.0][i]);
            if stacked {
                ui.rect(x + pad, ry + 9.0, lw, 13.0, 6.0, ui.p.surface);
                ui.rect(
                    x + pad,
                    ry + 30.0,
                    (w - 2.0 * pad).min(vw),
                    13.0,
                    6.0,
                    ui.p.surface,
                );
            } else {
                let cy = ry + (row_h - 13.0) * 0.5;
                ui.rect(x + pad, cy, lw, 13.0, 6.0, ui.p.surface);
                ui.rect(x + w - pad - vw, cy, vw, 13.0, 6.0, ui.p.surface);
            }
        }
        let by = y + card_h + rem(0.85);
        ui.rect(x, by, 118.0, bh, bh * 0.5, ui.p.soft);
        ui.rect(
            x,
            by + bh + rem(0.45),
            (w * 0.68).min(280.0),
            12.0,
            6.0,
            ui.p.soft,
        );
    }
    card_h + rem(0.85) + bh + rem(0.45) + 17.28
}

fn blocklist_skeleton(ui: &mut Ui<'_>, x: f32, y: f32, w: f32, draw: bool) -> f32 {
    let gap = rem(0.65);
    let stacked = ui.w <= 480.0;
    let form_h = if touch_controls(ui.w, ui.settings) {
        rem(2.65)
    } else {
        rem(2.35)
    };
    let form_total = if stacked { form_h * 2.0 + 8.0 } else { form_h };
    let pill_h_row = 36.0;
    let up_h = 56.0;
    let mut h = 0.0;
    // Section 1: keyword blocklist
    if draw {
        ui.rect(x, y + 3.0, 76.0, 14.0, 6.0, ui.p.soft);
        ui.rect(x + w - 48.0, y + 4.0, 48.0, 12.0, 6.0, ui.p.soft);
    }
    h += 19.5 + gap;
    if draw {
        if stacked {
            ui.rect(x, y + h, w, form_h, form_h * 0.5, ui.p.soft);
            ui.rect(
                x,
                y + h + form_h + 8.0,
                108.0,
                form_h,
                form_h * 0.5,
                ui.p.soft,
            );
            ui.rect(
                x + w - 62.0,
                y + h + form_h + 8.0,
                62.0,
                form_h,
                form_h * 0.5,
                ui.p.soft,
            );
        } else {
            let add_w = 62.0;
            let reg_w = 108.0;
            ui.rect(
                x,
                y + h,
                (w - add_w - reg_w - 16.0).max(80.0),
                form_h,
                form_h * 0.5,
                ui.p.soft,
            );
            ui.rect(
                x + w - add_w - reg_w - 8.0,
                y + h,
                reg_w,
                form_h,
                form_h * 0.5,
                ui.p.soft,
            );
            ui.rect(x + w - add_w, y + h, add_w, form_h, form_h * 0.5, ui.p.soft);
        }
    }
    h += form_total + gap;
    if draw {
        let mut px = x;
        for pw in [86.0, 112.0, 74.0] {
            if px + pw > x + w {
                break;
            }
            ui.rect(px, y + h, pw, pill_h_row, pill_h_row * 0.5, ui.p.soft);
            px += pw + 8.0;
        }
    }
    h += pill_h_row + rem(1.15);
    if draw {
        divider(ui, x, y + h, w);
    }
    h += 1.0 + rem(0.85);
    // Section 2: blocked UPs
    if draw {
        ui.rect(x, y + h + 3.0, 68.0, 14.0, 6.0, ui.p.soft);
        ui.rect(x + w - 48.0, y + h + 4.0, 48.0, 12.0, 6.0, ui.p.soft);
    }
    h += 19.5 + gap;
    if draw {
        ui.rect(x, y + h, 104.0, form_h, form_h * 0.5, ui.p.soft);
    }
    h += form_h + gap;
    for i in 0..2 {
        if i > 0 {
            h += rem(0.4);
        }
        if draw {
            ui.rect(x, y + h, w, up_h, 12.0, ui.p.soft);
        }
        h += up_h;
    }
    h
}

// Only the host's allowlisted summary is copyable. Manifest display strings,
// identifiers, account names, and file paths never enter the clipboard payload.

#[derive(Deserialize)]
struct Diagnostic {
    checking: bool,
    check: String,
    busy: String,
    copy: String,
    summary: Option<String>,
    note: String,
    rows: [(String, String); 4],
}

fn diagnostic_input(settings: &Value, data: &Value) -> Value {
    let build = &settings["buildInfo"];
    let plugins = list(&settings["installedMbx"])
        .iter()
        .map(|p| {
            json!({
                "name":s(&p["name"]),"version":s(&p["version"]),"enabled":p["enabled"]==true,
            })
        })
        .collect::<Vec<_>>();
    let counts = [
        "folders",
        "favoriteVideos",
        "watchHistory",
        "bookmarks",
        "audioScenes",
        "localLyrics",
    ]
    .map(|key| data["counts"][key].as_u64().unwrap_or_default().to_string());
    json!({"type":"diagnostics","app":s(&data["appName"]),"fallback":miaobb_native_host::app_name(false),
        "version":s(&data["appVersion"]),"platform":s(&data["platform"]),
        "build":{"version":s(&build["version"]),"commit":s(&build["commit"]),"channel":s(&build["channel"]),"android":build["isAndroid"]==true},
        "archive":{"arch":s(&data["arch"]),"plugins":list(&data["plugins"]).len(),"cache":crate::library::bytes(data["storageBytes"].as_u64().unwrap_or_default())},
        "checking":settings["updateChecking"]==true,"plugins":plugins,"counts":counts,
        "cache":byte_label(data["storageBytes"].as_u64().unwrap_or_default())})
}

pub(crate) fn diagnostics(ui: &mut Ui<'_>, page: &Page, x: f32, y: f32, w: f32, draw: bool) -> f32 {
    let data = &page.extra["diagnostics"];
    if !data.is_object() {
        if ui.loading {
            return diagnostics_skeleton(ui, x, y, w, draw);
        }
        return unavailable_retry(ui, "暂时无法读取诊断信息，请重试。", x, y, w, draw);
    }

    let Ok(plan) = ui
        .scene
        .script
        .program()
        .preferences::<Diagnostic>(&diagnostic_input(ui.settings, data))
    else {
        return controller_error(ui, x, y, w);
    };
    let checking = plan.checking;
    let check_label = if checking { &plan.busy } else { &plan.check };
    let check_w = (intrinsic(ui, &plan.check, META, 500) + 2.0 * (1.0 + rem(0.75)))
        .max(intrinsic(ui, &plan.busy, META, 500) + SPINNER_WIDTH + 2.0 * (1.0 + rem(0.7)));
    let touch = touch_controls(ui.w, ui.settings);
    let check_h = if touch { 36.0 } else { 30.0 };
    let check_min_row = if touch { 44.0 } else { check_h };
    let stacked = ui.w <= 480.0;
    let pad = rem(0.85);
    let mut h = 8.0;
    let mut rows = Vec::new();
    for (i, (title, text)) in plan.rows.iter().enumerate() {
        let width = if i == 0 {
            if stacked {
                (w - 2.0 * pad - check_w - 12.0).max(60.0)
            } else {
                (w - 2.0 * pad - intrinsic(ui, title, META, 400) - 20.0 - check_w - 10.0).max(60.0)
            }
        } else if stacked {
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
        let content_h = if i == 0 {
            (label + value.h).max(check_min_row)
        } else {
            label + value.h
        };
        let height = rem(2.35).max(2.0 * rem(0.45) + content_h + inset);
        rows.push((i, title, value, inset, label, height));
        h += height;
    }
    if draw {
        fill(ui, area(x, y, w, h), 12.0, ui.p.soft, None);
        let mut top = y + 4.0;
        for (i, title, value, inset, label, height) in rows {
            if inset > 0.0 {
                divider(ui, x + pad, top, w - 2.0 * pad);
            }
            if i == 0 {
                let btn_r = area(
                    x + w - pad - check_w,
                    top + (height - check_h) * 0.5,
                    check_w,
                    check_h,
                );
                if stacked {
                    let text_block_h = label + value.h;
                    let ty = top + (height - text_block_h) * 0.5;
                    line(
                        ui,
                        title,
                        area(x + pad, ty, value.w, 19.5),
                        META,
                        400,
                        ui.p.muted,
                        TextAlign::Left,
                    );
                    value.draw(ui, x + pad, ty + label);
                } else {
                    line(
                        ui,
                        title,
                        area(x + pad, top + (height - 19.5) * 0.5, w - pad * 2.0, 19.5),
                        META,
                        400,
                        ui.p.muted,
                        TextAlign::Left,
                    );
                    value.draw(
                        ui,
                        btn_r.left - 10.0 - value.w,
                        top + (height - value.h) * 0.5,
                    );
                }
                let a = if checking { 0.55 } else { 1.0 };
                crate::components::pill(
                    ui,
                    btn_r,
                    opacity(ui.p.surface, a),
                    Some(opacity(ui.p.line, a)),
                );
                let ink = opacity(ui.p.ink, a);
                let text_r = if checking {
                    let left = btn_r.center_x()
                        - (intrinsic(ui, check_label, META, 500) + SPINNER_WIDTH) * 0.5;
                    let reduced = ui.scene.reduced;
                    crate::controls::indicator(
                        ui,
                        [left, btn_r.center_y() - 8.0, 16.0, 16.0],
                        move |canvas| {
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
                                .set_color(ink);
                            canvas.draw_arc(
                                area(1.0, 1.0, 14.0, 14.0),
                                start,
                                270.0,
                                false,
                                &paint,
                            );
                        },
                    );
                    area(
                        btn_r.left + SPINNER_WIDTH,
                        btn_r.top,
                        btn_r.width() - SPINNER_WIDTH,
                        btn_r.height(),
                    )
                } else {
                    btn_r
                };
                styled_line(
                    ui,
                    check_label,
                    text_r,
                    META,
                    500,
                    ink,
                    TextAlign::Center,
                    TextRole::Button,
                );
                if !checking {
                    let hit_r = if touch {
                        area(
                            btn_r.left,
                            btn_r.center_y() - 22.0,
                            btn_r.width().max(44.0),
                            44.0,
                        )
                    } else {
                        btn_r
                    };
                    hit(ui, hit_r, Action::Run("ui.update.check", json!({})));
                }
            } else {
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
            }
            top += height;
        }
    }
    h += rem(0.85);
    // Both desktop and Android now expose a native clipboard. Only offer
    // the command when the library has supplied the sanitized text.
    if let Some(summary) = &plan.summary {
        let action = Action::Run("ui.copy", json!({"text":summary}));
        let bh = pill_h(ui);
        if draw {
            let label = &plan.copy;
            let bw = intrinsic(ui, label, META, 400) + 2.0 * (1.0 + rem(0.9));
            button(ui, label, area(x, y + h, bw, bh), Tone::Normal, action);
        }
        h += bh + rem(0.45);
    }
    let note = Label::new(
        ui,
        &plan.note,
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

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
enum RuleKind {
    Keywords,
    Ups,
}
#[derive(Deserialize)]
struct Rules {
    kind: RuleKind,
    label: String,
    empty: String,
    all: bool,
    count: String,
    add: bool,
    preview: usize,
    expand: Option<String>,
    patch: Value,
}
#[derive(Deserialize)]
struct Blocklist {
    error: Option<String>,
    primary: bool,
    toggle: Value,
    groups: [Rules; 2],
}

// Keep patterns, user ids and rule identifiers on the native side. The VM
// needs only the check results and counts for this draft.
fn rule_input(keywords: &[Value], ups: usize, state: &Value) -> Value {
    let pattern = s(&state["draftPattern"]).trim();
    let regex = state["draftIsRegex"] == true;
    let length = pattern.chars().count();
    let folded = pattern.to_lowercase();
    let duplicate = keywords
        .iter()
        .any(|r| r["isRegex"] == regex && s(&r["pattern"]).trim().to_lowercase() == folded);
    let error = if regex && (1..=80).contains(&length) {
        regex_error(pattern)
    } else {
        None
    };
    json!({"type":"blocklist","keywords":keywords.len(),"ups":ups,"showAllKeywords":state["showAllKeywords"]==true,
        "showAllUps":state["showAllUps"]==true,"length":length,"regexError":error,"duplicate":duplicate,"regex":regex})
}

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

fn keyword_submit(plan: &Blocklist, enabled: bool, pattern: &str, regex: bool) -> Action {
    if !enabled {
        return Action::None;
    }
    if let Some(error) = &plan.error {
        return params(json!({"kind":"keywordError","message":error}));
    }
    Action::Run(
        "blocklist.addKeyword",
        json!({"pattern":pattern.trim(),"isRegex":regex}),
    )
}

fn keyword_form(
    ui: &mut Ui<'_>,
    plan: &Blocklist,
    enabled: bool,
    x: f32,
    y: f32,
    w: f32,
    draw: bool,
) -> f32 {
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
            params(json!({"kind":"pattern","text":"$input"})),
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
        crate::components::pill(ui, r, ui.p.soft, Some(ui.p.line));
        line(
            ui,
            "正则",
            area(r.left + 1.0 + rem(0.7), cy, 25.0, h),
            MICRO,
            400,
            ui.p.muted,
            TextAlign::Left,
        );
        crate::components::switch_keyed(
            ui,
            "settings.blocklist.regex",
            r.right - 1.0 - rem(0.55) - SWITCH_W,
            r.center_y(),
            regex,
            1.0,
            true,
        );

        hit(ui, r, params(plan.toggle.clone()));
        let submit = keyword_submit(plan, enabled, pattern, regex);
        let tone = if plan.primary {
            Tone::Primary
        } else {
            Tone::Normal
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
    if items.is_empty() {
        return 0.0;
    }
    let spacing = 8.0;
    let gap = rem(0.3);
    let close = rem(1.65);
    let h = 36.0;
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
            crate::components::pill(ui, pill, ui.p.soft, Some(ui.p.line));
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
                crate::components::pill(ui, tag, ui.p.surface, Some(ui.p.line));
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
            // Keep the visual icon crisp inside the pill while guaranteeing a >= 44×44 dp touch target.
            let touch_remove = area(remove.center_x() - 22.0, pill.center_y() - 22.0, 44.0, 44.0);
            ui.icon(
                "close",
                remove.center_x() - 6.8,
                remove.center_y() - 6.8,
                13.6,
                ui.p.muted,
            );
            hit(
                ui,
                touch_remove,
                Action::Run("blocklist.removeKeyword", json!({"id":rule["id"]})),
            );
        }
        left += width + spacing;
    }
    top + h
}

fn blocked_ups(ui: &mut Ui<'_>, items: &[Value], x: f32, y: f32, w: f32, draw: bool) -> f32 {
    if items.is_empty() {
        return 0.0;
    }
    let remove_h: f32 = if touch_controls(ui.w, ui.settings) {
        44.0
    } else {
        36.0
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
            let bw = (24.0 + 2.0 * rem(0.65)).max(44.0);
            let [_, text_r, _, remove_col, _] = crate::components::row(
                r,
                [Some(1.0 + rem(0.85)), None, Some(12.0), Some(bw), Some(9.0)],
            );
            let top = r.center_y() - label_h * 0.5;
            line(
                ui,
                if name.is_empty() { &uid } else { name },
                area(text_r.left, top, text_r.width(), 13.6 * 1.35),
                13.6,
                500,
                ui.p.ink,
                TextAlign::Left,
            );
            styled_line(
                ui,
                &uid,
                area(
                    text_r.left,
                    top + 13.6 * 1.35 + rem(0.15),
                    text_r.width(),
                    11.52 * 1.25,
                ),
                11.52,
                400,
                ui.p.muted,
                TextAlign::Left,
                TextRole::Mono,
            );
            let remove = area(
                remove_col.left,
                r.center_y() - remove_h * 0.5,
                remove_col.width(),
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

pub(crate) fn blocklist(ui: &mut Ui<'_>, rules: &Value, x: f32, y: f32, w: f32, draw: bool) -> f32 {
    if !rules.is_object() {
        if ui.loading {
            return blocklist_skeleton(ui, x, y, w, draw);
        }
        return unavailable_retry(ui, "无法读取屏蔽列表，请重试。", x, y, w, draw);
    }
    let gap = rem(0.65);
    let mut h = 0.0;

    let event = rule_input(
        list(&rules["keywords"]),
        list(&rules["ups"]).len(),
        &ui.route.params,
    );
    let Ok(plan) = ui.scene.script.program().preferences::<Blocklist>(&event) else {
        return controller_error(ui, x, y, w);
    };
    for group in &plan.groups {
        let (key, disc_key, keywords) = match group.kind {
            RuleKind::Keywords => ("keywords", "blocklist.keywords.more", true),
            RuleKind::Ups => ("ups", "blocklist.ups.more", false),
        };
        let label = &group.label;
        let empty = &group.empty;
        let all = group.all;
        let entries = list(&rules[key]);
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
                &group.count,
                row,
                MICRO,
                400,
                ui.p.muted,
                TextAlign::Right,
            );
        }
        h += 19.5 + gap;
        if keywords {
            h += keyword_form(ui, &plan, group.add, x, y + h, w, draw) + gap;
        } else {
            let bh = if touch_controls(ui.w, ui.settings) {
                rem(2.65)
            } else {
                rem(2.35)
            };
            if draw {
                let bw = intrinsic(ui, "添加 UP 主", META, 500) + 2.0 * (1.0 + rem(0.95));
                let add_up = if !group.add {
                    Action::None
                } else {
                    input(
                        "输入 UP 主的 UID",
                        "",
                        Action::Run("blocklist.addUp", json!({"mid":"$input"})),
                    )
                };
                button(
                    ui,
                    "添加 UP 主",
                    area(x, y + h, bw, bh),
                    Tone::Normal,
                    add_up,
                );
            }
            h += bh + gap;
        }
        let preview_end = entries.len().min(group.preview);
        let head = &entries[..preview_end];
        let rest = &entries[preview_end..];
        if head.is_empty() {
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
            h += keyword_pills(ui, head, x, y + h, w, draw);
            if !rest.is_empty() {
                if draw {
                    let mut extra_h = 0.0;
                    crate::components::disclosure(ui, disc_key, all, |ui| {
                        extra_h = 8.0 + keyword_pills(ui, rest, x, y + h + 8.0, w, true);
                    });
                    if all {
                        h += extra_h;
                    }
                } else if all {
                    h += 8.0 + keyword_pills(ui, rest, x, y + h + 8.0, w, false);
                }
            }
        } else {
            h += blocked_ups(ui, head, x, y + h, w, draw);
            if !rest.is_empty() {
                let sep = rem(0.4);
                if draw {
                    let mut extra_h = 0.0;
                    crate::components::disclosure(ui, disc_key, all, |ui| {
                        extra_h = sep + blocked_ups(ui, rest, x, y + h + sep, w, true);
                    });
                    if all {
                        h += extra_h;
                    }
                } else if all {
                    h += sep + blocked_ups(ui, rest, x, y + h + sep, w, false);
                }
            }
        }
        if let Some(label) = group.expand.as_deref() {
            h += gap;
            let bh = if touch_controls(ui.w, ui.settings) {
                44.0
            } else {
                36.0
            };
            if draw {
                let bw = intrinsic(ui, label, MICRO, 400) + 2.0 * rem(0.7);
                let r = area(x, y + h, bw, bh);
                crate::components::pill(ui, r, ui.p.soft, None);
                line(ui, label, r, MICRO, 400, ui.p.secondary, TextAlign::Center);
                hit(ui, r, params(group.patch.clone()));
            }
            h += bh;
        }
    }
    h
}

#[cfg(test)]
pub(crate) mod tests {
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
        let vm = crate::script::Script::new().unwrap().program();
        let mut toggles = Vec::new();
        for section in ["content", "playback"] {
            let plan:crate::bindings::view::Composition=vm.composition(&json!({"route":"settings","params":{"section":section},"w":600,"loading":false})).unwrap();
            let keys = plan
                .rows
                .into_iter()
                .find_map(|row| match row {
                    crate::bindings::view::Row::SettingControls { keys, .. } => Some(keys),
                    _ => None,
                })
                .unwrap();
            let rows: Vec<Setting> = vm
                .preferences(&control_input(&keys, &Value::Null, None, false))
                .unwrap();
            for row in rows {
                if let Control::Toggle { key, on, .. } = row.control {
                    toggles.push((key, on));
                }
            }
        }
        assert_eq!(toggles.len(), 18);
        assert_eq!(
            toggles
                .iter()
                .filter(|(_, on)| *on)
                .map(|(key, _)| key.as_str())
                .collect::<Vec<_>>(),
            [
                "showSearchHistory",
                "showComments",
                "showRelated",
                "enableMiniPlayer",
                "enablePlayerGestures",
                "autoRotateFullscreen",
                "resumePlayback",
                "syncCloudHistory"
            ]
        );
        let row = |key: &str, settings: Value| {
            let mut keys = vec![key.to_owned()];
            if key == "restoreQueueOnLaunch" {
                keys.push("enablePlayQueue".into());
            }
            let mut rows: Vec<Setting> = vm
                .preferences(&control_input(&keys, &settings, None, false))
                .unwrap();
            rows.remove(0).control
        };
        let setting_on = |settings: &Value, key: &str| {
            let Control::Toggle { on, .. } = row(key, settings.clone()) else {
                panic!("missing toggle")
            };
            on
        };
        for (key, on) in toggles {
            let value = !on;
            let mut settings = json!({"enablePlayQueue":true});
            settings[&key] = json!(on);
            let Control::Toggle {
                patch: Some(patch), ..
            } = row(&key, settings.clone())
            else {
                panic!("missing patch {key}")
            };
            assert_eq!(
                update(&patch),
                Action::Run("settings.update", json!({(key.as_str()):value}))
            );
            settings[&key] = json!(value);
            assert_eq!(setting_on(&settings, &key), value);
        }
        let selected = |settings: &Value, key: &str| {
            let control = if matches!(key, "themeMode" | "glassMode") {
                let mut plan: Appearance = vm
                    .preferences(&json!({"type":"appearance","settings":settings}))
                    .unwrap();
                if key == "themeMode" {
                    return s(&plan.themes.iter().find(|v| v.active).unwrap().patch[key])
                        .to_owned();
                }
                plan.rows.remove(0).control
            } else {
                row(key, settings.clone())
            };
            let Control::Select { items, .. } = control else {
                panic!("missing selector")
            };
            s(&items.iter().find(|v| v.active).unwrap().patch[key]).to_owned()
        };
        let settings = Value::Null;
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
        assert_eq!(selected(&json!({}), "glassMode"), "auto");
        assert_eq!(selected(&settings, "preferredVideoQualityWifi"), "highest");
        assert_eq!(selected(&settings, "preferredVideoQualityCellular"), "720p");
        assert_eq!(
            selected(
                &json!({"preferredVideoQuality":"2160p"}),
                "preferredVideoQualityWifi"
            ),
            "highest"
        );
        assert_eq!(
            selected(
                &json!({"preferredVideoQuality":"1080p60"}),
                "preferredVideoQualityWifi"
            ),
            "1080p60"
        );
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
            "移除插件及其配置？".into(),
            Box::new(Action::Run(
                "extension.remove",
                json!({"id":"effect","revision":"test-version"}),
            )),
        );
        let import = input(
            "备份路径",
            "",
            Action::Run("library.importJson", json!({"path":"$input"})),
        );
        let actions = vec![
            Action::Menu(vec![Button::new("卸载", uninstall.clone())]),
            import.clone(),
        ];
        assert_eq!(command(&actions, "extension.remove"), Some(uninstall));
        assert_eq!(command(&actions, "library.importJson"), Some(import));
        assert_eq!(command(&actions, "cache.clear"), None);
    }

    #[test]
    fn stale_qr_blocks_are_ignored_when_login_expires() {
        let mut page = Page {
            account: crate::model::AccountResources {
                qr: Some("qr1".into()),
                generation: Some(42),
            },
            extra: json!({"auth":{"status":"waiting"}}),
            ..Page::default()
        };
        assert!(login_qr(&page).is_some());
        page.extra["auth"]["status"] = json!("expired");
        assert!(login_qr(&page).is_none());
        page.extra["auth"]["status"] = json!("waiting");
        page.account.qr = Some(String::new());
        assert!(login_qr(&page).is_none());
    }

    #[test]
    fn keyword_errors_stay_local_and_plain_rules_are_not_regexes() {
        let vm = crate::script::Script::new().unwrap().program();
        let keyword_submit = |rules: &[Value], pattern: &str, regex: bool| {
            let input = rule_input(
                rules,
                0,
                &json!({"draftPattern":pattern,"draftIsRegex":regex}),
            );
            let plan: Blocklist = vm.preferences(&input).unwrap();
            super::keyword_submit(&plan, plan.groups[0].add, pattern, regex)
        };
        let rules = [json!({"pattern":" Spam ","isRegex":false})];
        assert_eq!(
            keyword_submit(&rules, "spam", false),
            params(json!({"kind":"keywordError","message":"该屏蔽规则已存在"}))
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
            Some("ui.control")
        );
        assert_eq!(
            method(&keyword_submit(&rules, &"中".repeat(81), false)),
            Some("ui.control")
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
                Some("ui.control"),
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

    pub(crate) fn command(actions: &[Action], name: &str) -> Option<Action> {
        actions.iter().find_map(|action| match action {
            Action::Menu(items) => items
                .iter()
                .find(|item| method(&item.action) == Some(name))
                .map(|item| item.action.clone()),
            _ if method(action) == Some(name) => Some(action.clone()),
            _ => None,
        })
    }

    // Capture the real hit map. The fixture worker must own and drop its
    // engine outside the caller's Tokio context.
    pub(crate) fn mounted_actions(page: &Page, route: Route) -> Vec<Action> {
        std::thread::scope(|scope| {
            scope
                .spawn(move || {
                    let (_, _, scene) = mount_settings(
                        800.,
                        2400.,
                        &route,
                        page,
                        &page.extra["auth"],
                        &page.extra["settings"],
                        false,
                    );
                    scene
                        .order
                        .iter()
                        .filter_map(|node| scene.actions.get(node).cloned())
                        .collect()
                })
                .join()
                .unwrap()
        })
    }

    fn mount_settings(
        w: f32,
        h: f32,
        route: &Route,
        page: &Page,
        auth: &Value,
        settings: &Value,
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
            settings,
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
        use crate::bindings::view::{Composition, Row};
        let plan: Composition = ui
            .scene
            .script
            .program()
            .composition(&json!({
            "route":route.name,"params":route.params,"w":w,"loading":loading,"preferenceValues":settings,"snapshot":{"account":account_facts(&ui,page),"login":login_facts(&ui,page),"authenticated":auth["status"]=="authenticated"}}))
            .unwrap();
        let mut height = 0.;
        for row in plan.rows {
            height += match row {
                Row::Gap { height } => height,
                Row::SettingControls { controls, .. } => {
                    preference_group(None, &mut ui, &controls, 16., height, w - 32.)
                }
                Row::AppearanceChooser { choices } => {
                    appearance(&mut ui, &choices, 16., height, w - 32.)
                }
                Row::KeyboardHelp { shortcuts: groups } => {
                    shortcuts(&mut ui, &groups, 16., height, w - 32., true)
                }
                Row::Diagnostics => diagnostics(&mut ui, page, 16., height, w - 32., true),
                Row::Blocklist => blocklist(
                    &mut ui,
                    &page.extra["blocklist"],
                    16.,
                    height,
                    w - 32.,
                    true,
                ),
                Row::SettingsAccount { account } => {
                    account_card(&mut ui, page, &account, 16., height, w - 32.)
                }
                Row::SettingsLinks { height, .. } => height, // The Signals list is exercised by the full App fixture.
                Row::QrCard(card) => qr_card(&mut ui, page, None, &card, [16., height, w - 32.]),
                Row::AccountBadge(badge) => {
                    account_badge(&mut ui, page, &badge, [16., height, w - 32.])
                }
                Row::AccountLinks {
                    links, row_height, ..
                } => links.len() as f32 * row_height,
                Row::AccountLogout(plan) => {
                    account_logout(&mut ui, page, &plan, [16., height, w - 32.])
                }
                _ => panic!("unexpected preference component"),
            };
        }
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
    fn login_renders_signed_in_account_with_logout_instead_of_qr() {
        let auth = json!({"status":"authenticated","user":{"id":42,"name":"测试用户"}});
        let settings = json!({});
        let route = Route::root("login");
        let page = Page {
            extra: json!({"auth": auth}),
            ..Page::default()
        };
        let (_, _, signed_scene) =
            mount_settings(600., 800., &route, &page, &auth, &settings, false);
        assert!(
            signed_scene
                .actions
                .values()
                .any(|a| matches!(a, Action::Confirm(_, inner) if matches!(inner.as_ref(), Action::Run("auth.logout", _)))),
            "signed-in login page must expose confirm.auth.logout"
        );
        assert!(
            !signed_scene
                .actions
                .values()
                .any(|a| matches!(a, Action::Run("auth.startQrLogin" | "auth.pollQrLogin", _))),
            "signed-in login page must not show QR login actions"
        );

        // Unauthenticated users still see the QR login flow.
        let guest = json!({"status":"anonymous"});
        let qr_page = Page {
            account: crate::model::AccountResources {
                qr: Some("http://127.0.0.1/qr".into()),
                generation: Some(1),
            },
            extra: json!({"auth":{"status":"waiting"}}),
            ..Page::default()
        };
        let (_, _, guest_scene) =
            mount_settings(600., 800., &route, &qr_page, &guest, &settings, false);
        assert!(
            guest_scene
                .actions
                .values()
                .any(|a| matches!(a, Action::Run("auth.pollQrLogin", _)))
        );
    }

    #[test]
    fn settings_hub_and_sections_preserve_logout_touch_targets_and_new_controls() {
        let auth = json!({"status":"authenticated","user":{"id":42,"name":"测试用户"}});
        let settings = json!({"coarsePointer":true});
        // Settings hub keeps confirm.auth.logout for flows.py:195.
        let (_, _, hub_scene) = mount_settings(
            600.,
            800.,
            &Route::root("settings"),
            &Page::default(),
            &auth,
            &settings,
            true,
        );
        assert!(
            hub_scene
                .actions
                .values()
                .any(|a| matches!(a, Action::Confirm(_, inner) if matches!(inner.as_ref(), Action::Run("auth.logout", _)))),
            "flows.py:195 requires confirm.auth.logout on settings"
        );

        // Playback section surfaces preferredLiveQuality (7 options) and showResumePrompt.
        let (_, _, pb_scene) = mount_settings(
            600.,
            800.,
            &Route::new("settings", json!({"section":"playback"})),
            &Page::default(),
            &auth,
            &settings,
            false,
        );
        assert!(
            pb_scene
                .actions
                .values()
                .any(|a| matches!(a, Action::Menu(opts) if opts.len() == 7 && opts[6].action == Action::Run("settings.update",json!({"preferredLiveQuality":20000})))),
            "playback section must surface preferredLiveQuality selector"
        );
        assert!(
            pb_scene
                .actions
                .values()
                .any(|a| matches!(a, Action::Run("settings.update", v) if v.get("showResumePrompt").is_some())),
            "playback section must surface showResumePrompt toggle"
        );

        // Blocklist section surfaces 添加 UP 主 and gives keyword close buttons >= 44x44 dp hit box.
        let bl_page = Page {
            extra: json!({"blocklist":{"keywords":[{"id":"k1","pattern":"广告","isRegex":false}],"ups":[]}}),
            ..Page::default()
        };
        let (_, mut bl_engine, mut bl_scene) = mount_settings(
            600.,
            800.,
            &Route::new("settings", json!({"section":"blocklist"})),
            &bl_page,
            &auth,
            &settings,
            false,
        );
        assert!(
            bl_scene
                .actions
                .values()
                .any(|a| matches!(a, Action::Input { submit, .. } if matches!(submit.as_ref(), Action::Run("blocklist.addUp", _)))),
            "blocklist must expose 添加 UP 主 input action"
        );
        let remove_node = bl_scene
            .actions
            .iter()
            .find_map(|(&node, a)| {
                matches!(a, Action::Run("blocklist.removeKeyword", _)).then_some(node)
            })
            .expect("keyword remove hit node");
        let rect = bl_scene.bounds(&mut bl_engine, remove_node).unwrap();
        assert!(
            rect.width() >= 44.0 && rect.height() >= 44.0,
            "keyword remove hit target must be >= 44x44 dp, got {rect:?}"
        );

        // Backup section keeps import/export buttons enabled even while loading.
        let (_, _, bk_scene) = mount_settings(
            600.,
            800.,
            &Route::new("settings", json!({"section":"backup"})),
            &Page::default(),
            &auth,
            &settings,
            true,
        );
        assert!(
            bk_scene
                .actions
                .values()
                .any(|a| matches!(a, Action::Input { submit, .. } if matches!(submit.as_ref(), Action::Run("library.exportJson", _))))
        );
        assert!(
            bk_scene
                .actions
                .values()
                .any(|a| matches!(a, Action::Input { submit, .. } if matches!(submit.as_ref(), Action::Run("library.importJson", _))))
        );
    }

    #[test]
    fn diagnostics_places_check_update_button_next_to_version_with_touch_target() {
        let auth = json!({"status":"anonymous"});
        let diag_page = Page {
            extra: json!({
                "diagnostics": {
                    "appName": "bilimili",
                    "appVersion": "0.3.2",
                    "platform": "android",
                    "storageBytes": 1024,
                    "counts": {
                        "folders": 1,
                        "favoriteVideos": 2,
                        "watchHistory": 3,
                        "bookmarks": 0,
                        "audioScenes": 0,
                        "localLyrics": 0
                    }
                }
            }),
            ..Page::default()
        };
        let route = Route::new("settings", json!({"section":"diagnostics"}));

        for (w, coarse) in [(390.0, true), (900.0, false)] {
            let settings = json!({
                "coarsePointer": coarse,
                "updateChecking": false,
                "buildInfo": {
                    "channel": "beta",
                    "version": "0.3.2-beta",
                    "commit": "f33398a",
                    "isAndroid": true
                }
            });
            let (_, mut engine, mut scene) =
                mount_settings(w, 800., &route, &diag_page, &auth, &settings, false);
            let check_node = scene
                .actions
                .iter()
                .find_map(|(&node, a)| {
                    matches!(a, Action::Run("ui.update.check", _)).then_some(node)
                })
                .expect("diagnostics version row must expose ui.update.check");
            let rect = scene.bounds(&mut engine, check_node).unwrap();
            if coarse {
                assert!(
                    rect.width() >= 44.0 && rect.height() >= 44.0,
                    "touch check-update button must be >= 44x44 dp at width {w}, got {rect:?}"
                );
            }
        }

        // Busy checking state disables re-entrant clicks without removing layout.
        let busy_settings = json!({
            "coarsePointer": true,
            "updateChecking": true,
            "buildInfo": {"channel": "release", "version": "0.3.2", "commit": "f33398a"}
        });
        let (_, _, busy_scene) =
            mount_settings(390., 800., &route, &diag_page, &auth, &busy_settings, false);
        assert!(
            !busy_scene
                .actions
                .values()
                .any(|a| matches!(a, Action::Run("ui.update.check", _))),
            "check-update button must be disabled while checking"
        );
    }
}
