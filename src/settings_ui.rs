//! Account and preferences inside the shell's PageFrame.
//! Dimensions here include borders. The caller owns the scroll offset and page padding.
use crate::model::{Action, Block, Button, Page, Route};
use crate::ui::{Palette, Ui};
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

pub fn render(ui: &mut Ui<'_>, page: &Page, x: f32, y: f32, w: f32) -> f32 {
    if ui.route.name == "login" {
        return login(ui, page, x, y, w);
    }
    if ui.route.name != "settings" {
        return 0.;
    }
    let top = if compact(ui) { 4.0 } else { 12.0 };
    top + settings(ui, page, x, y + top, w) + 24.0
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

fn is_signed_in_account(ui: &Ui<'_>, page: &Page) -> bool {
    let page_auth = &page.extra["auth"];
    let renewing = matches!(s(&page_auth["status"]), "waiting" | "expired" | "anonymous")
        || login_qr(page).is_some()
        || ui.settings["sessionExpired"] == true;
    let auth = if page_auth.is_object() {
        page_auth
    } else {
        ui.auth
    };
    !renewing && auth["status"] == "authenticated"
}

fn logout_action(page: &Page) -> Action {
    command(page, "auth.logout").unwrap_or_else(|| {
        Action::Confirm(
            "确定要退出当前账号吗？".into(),
            Box::new(Action::Run("auth.logout", json!({}))),
        )
    })
}

fn signed_in_account(ui: &mut Ui<'_>, page: &Page, x: f32, y: f32, w: f32) -> f32 {
    let auth = if page.extra["auth"].is_object() {
        &page.extra["auth"]
    } else {
        ui.auth
    };
    let user = &auth["user"];
    let name = {
        let display = field(user, "displayName", s(&user["name"]));
        if display.is_empty() {
            "我的账号"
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
        "已登录 B 站账号".to_owned()
    } else {
        format!("UID {id_text}")
    };
    let mid = user["id"]
        .as_u64()
        .or_else(|| id_text.parse::<u64>().ok())
        .unwrap_or(0);
    let width = w.min(448.0);
    let left = x + (w - width) * 0.5;
    let pad = if compact(ui) { 20.0 } else { 24.0 };
    let cta_h = if compact(ui) { 44.0 } else { 40.0 };
    let mut top = y + if compact(ui) { 12.0 } else { 24.0 };

    // Profile card with avatar, name, UID, and space navigation.
    let profile_h = 84.0;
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
            Action::Go(Route::new("space", json!({"mid": mid}))),
        );
    }
    top += profile_h + 16.0;

    // Quick links group matching library/account.rs signed_in().
    let shortcuts: &[(&str, &str, Route)] = &[
        ("favorites", "我的收藏", Route::root("favorites")),
        (
            "history",
            "云端历史",
            Route::new("history", json!({"tab":"cloud"})),
        ),
        ("later", "稍后再看", Route::root("later")),
        ("messages", "我的消息", Route::root("messages")),
    ];
    let group_h = shortcuts.len() as f32 * 56.0;
    let group_r = area(left, top, width, group_h);
    fill(ui, group_r, 20.0, ui.p.surface, Some(ui.p.line));
    for (idx, (icon_name, label, route)) in shortcuts.iter().enumerate() {
        let ry = top + idx as f32 * 56.0;
        if idx > 0 {
            divider(ui, left + 16.0, ry, width - 32.0);
        }
        let row_r = area(left, ry, width, 56.0);
        let [_, ic_r, _, lbl_r, ch_r, _] = crate::components::row(
            row_r,
            [
                Some(16.0),
                Some(20.0),
                Some(12.0),
                None,
                Some(18.0),
                Some(16.0),
            ],
        );
        ui.icon(icon_name, ic_r.left, ic_r.center_y() - 10.0, 20.0, ui.p.ink);
        line(ui, label, lbl_r, 15.0, 450, ui.p.ink, TextAlign::Left);
        ui.icon(
            "chevron",
            ch_r.left,
            ch_r.center_y() - 9.0,
            18.0,
            ui.p.muted,
        );
        hit(ui, row_r, Action::Go(route.clone()));
    }
    top += group_h + pad;

    // Logout button with confirm.auth.logout contract.
    let logout_r = area(left, top, width, cta_h);
    let disabled = ui.pending;
    let a = if disabled { 0.42 } else { 1.0 };
    crate::components::pill(ui, logout_r, opacity(danger_soft(ui), a), None);
    styled_line(
        ui,
        "退出登录",
        logout_r,
        META,
        550,
        opacity(ui.p.danger, a),
        TextAlign::Center,
        TextRole::Button,
    );
    if !disabled {
        hit(ui, logout_r, logout_action(page));
    }
    (top + cta_h + 24.0) - y
}

fn login(ui: &mut Ui<'_>, page: &Page, x: f32, y: f32, w: f32) -> f32 {
    if is_signed_in_account(ui, page) {
        return signed_in_account(ui, page, x, y, w);
    }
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
    ("highest", "最高画质"),
    ("1080p60", "1080P60"),
    ("1080p+", "1080P 高码率"),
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
type IntOptions = &'static [(u64, &'static str)];
const LIVE_QUALITY: IntOptions = &[
    (0, "自动"),
    (80, "流畅"),
    (150, "高清"),
    (250, "超清"),
    (400, "蓝光"),
    (10000, "原画"),
    (20000, "4K"),
];

#[derive(Clone, Copy)]
enum Control {
    Account,
    Segments(&'static str, Options),
    Toggle(&'static str),
    Select(&'static str, Options),
    SelectInt(&'static str, IntOptions),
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
        "Wi-Fi 默认画质",
        "Wi-Fi 或宽带下自动匹配不高于此档位的清晰度（最高画质封顶 4K）",
        Select("preferredVideoQualityWifi", VIDEO),
    ),
    (
        "流量默认画质",
        "移动数据及按流量计费网络下自动匹配不高于此档位的清晰度",
        Select("preferredVideoQualityCellular", VIDEO),
    ),
    (
        "首选音质",
        "支持设备将优先匹配 Hi-Res 无损 FLAC 音轨",
        Select("preferredAudioQuality", AUDIO),
    ),
    (
        "默认直播画质",
        "进入直播间时自动匹配不高于此档位的清晰度",
        SelectInt("preferredLiveQuality", LIVE_QUALITY),
    ),
    (
        "本地播放队列",
        "启用会话内播放队列与加入队列入口；关闭后仅按当前视频的分 P、合集或推荐播放",
        Toggle("enablePlayQueue"),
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
        "旋转屏幕自动全屏",
        "横屏视频随手机旋转自动切换全屏，竖屏视频保持竖屏",
        Toggle("autoRotateFullscreen"),
    ),
    (
        "断点续播",
        "打开已看视频时自动从上次播放位置继续",
        Toggle("resumePlayback"),
    ),
    (
        "显示续播提示",
        "自动续播后在播放器底部显示提示和从头播放按钮",
        Toggle("showResumePrompt"),
    ),
    (
        "同步 B 站云端播放进度",
        "已登录时定时向 B 站云端历史同步播放位置",
        Toggle("syncCloudHistory"),
    ),
];

const STORAGE: &[Setting] = &[
    (
        "音效与插件",
        "",
        Link("plugins", "导入与管理音效、视频及其他插件"),
    ),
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
    let normalize_video = |v: &'a str| if v == "2160p" { "highest" } else { v };
    if key == "preferredVideoQualityWifi" {
        if let Some(v) = settings[key].as_str() {
            return normalize_video(v);
        }
        if let Some(legacy) = settings["preferredVideoQuality"]
            .as_str()
            .filter(|v| *v != "auto")
        {
            return normalize_video(legacy);
        }
        return "highest";
    }
    if key == "preferredVideoQualityCellular" {
        return settings[key]
            .as_str()
            .map(normalize_video)
            .unwrap_or("720p");
    }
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
        | "autoRotateFullscreen"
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

fn segments(ui: &mut Ui<'_>, r: Rect, key: &'static str, items: Options, value: &str) {
    let entries: Vec<_> = items
        .iter()
        .map(|&(id, label)| {
            crate::tabs::Entry::new(
                label,
                value == id,
                if ui.pending {
                    Action::None
                } else {
                    update(key, id)
                },
            )
        })
        .collect();
    crate::tabs::segmented(
        ui,
        key,
        r.left,
        r.top,
        r.width(),
        r.height(),
        &entries,
        META,
    );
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

fn select_int(ui: &mut Ui<'_>, r: Rect, key: &str, items: IntOptions, value: u64, label: &str) {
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
        ("退出", Tone::Normal, logout_action(page))
    } else {
        ("登录", Tone::Primary, Action::Replace(Route::root("login")))
    };
    let bw = 26.0 + 2.0 * (1.0 + rem(0.9));
    let [value, _, btn_r] = crate::components::row(r, [None, Some(8.0), Some(bw)]);
    line(ui, name, value, META, 400, ui.p.muted, TextAlign::Right);
    button(ui, label, btn_r, tone, action);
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
    let [import_r, _, export_r] = crate::components::row(r, [None, Some(8.0), None]);
    let import_action = command(page, "library.importJson").unwrap_or_else(|| {
        input(
            "输入要合并的 .json 备份文件完整路径",
            "",
            Action::Run("library.importJson", json!({"path":"$input"})),
        )
    });
    let export_action = command(page, "library.exportJson").unwrap_or_else(|| {
        input(
            "保存到新的 .json 文件，输入完整路径",
            "",
            Action::Run("library.exportJson", json!({"path":"$input"})),
        )
    });
    button(ui, "导入备份", import_r, Tone::Normal, import_action);
    button(ui, "导出备份", export_r, Tone::Normal, export_action);
}

fn accordion(
    ui: &mut Ui<'_>,
    page: &Page,
    key: &'static str,
    title: &str,
    r: Rect,
    draw: bool,
) -> f32 {
    let state = &ui.route.params;
    let open = state[key].as_bool().unwrap_or_else(|| {
        key == "diagnosticsOpen" && matches!(s(&state["section"]), "diagnostics" | "about")
            || key == "diagnosticsOpen" && state["tab"] == "diagnostics"
            || key == "blocklistOpen" && state["tab"] == "blocklist"
    });
    if draw {
        let mut label = title.to_owned();
        if key == "blocklistOpen" && page.extra["blocklist"].is_object() {
            let rules = &page.extra["blocklist"];
            let n = list(&rules["keywords"]).len() + list(&rules["ups"]).len();
            label = format!("屏蔽管理 · 共 {n} 条规则");
        }
        trigger(ui, r, &label, key, open);
    }
    let (x, y, w) = (r.left, r.bottom + 8.0, r.width());
    if !draw {
        if !open {
            return ACCORDION;
        }
        let h = match key {
            "shortcutsOpen" => shortcuts(ui, x, y, w, false),
            "blocklistOpen" => blocklist(ui, &page.extra["blocklist"], x, y, w, false),
            "diagnosticsOpen" => diagnostics(ui, page, x, y, w, false) + 4.0,
            _ => 0.0,
        };
        return ACCORDION + 8.0 + h + 16.0;
    }
    let mut h = 0.0;
    crate::components::disclosure(ui, key, open, |ui| {
        h = match key {
            "shortcutsOpen" => shortcuts(ui, x, y, w, true),
            "blocklistOpen" => blocklist(ui, &page.extra["blocklist"], x, y, w, true),
            "diagnosticsOpen" => diagnostics(ui, page, x, y, w, true) + 4.0,
            _ => 0.0,
        };
    });
    if !open {
        ACCORDION
    } else {
        ACCORDION + 8.0 + h + 16.0
    }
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
        let mut int_selection = 0u64;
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
                let max_cell = items
                    .iter()
                    .map(|&(_, label)| intrinsic(ui, label, META, 600) + 2.0 * (rem(0.65) + 1.0))
                    .fold(52.0f32, f32::max);
                let width = (max_cell * items.len() as f32 + 6.0).min(inner);
                (width, 40.0)
            }
            Select(key, items) => {
                selection = items
                    .iter()
                    .find(|(id, _)| *id == selected(settings, key))
                    .map_or("请选择", |(_, label)| *label);
                let width = intrinsic(ui, selection, META, 500) + SELECT_TRIM;
                (width, control_h(ui))
            }
            SelectInt(key, items) => {
                int_selection = settings[key]
                    .as_u64()
                    .or_else(|| settings[key].as_str()?.parse().ok())
                    .unwrap_or(0);
                selection = items
                    .iter()
                    .find(|(id, _)| *id == int_selection)
                    .map_or("自动", |(_, label)| *label);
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
        let disabled = (matches!(control, Toggle("showCommentBadges"))
            && !setting_on(settings, "showComments"))
            || (matches!(control, Toggle("restoreQueueOnLaunch"))
                && !setting_on(settings, "enablePlayQueue"));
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
                crate::components::switch_keyed(
                    ui,
                    &format!("settings.{key}"),
                    rect.left,
                    rect.center_y(),
                    on,
                    alpha,
                    true,
                );
                if !disabled {
                    hit(ui, area(x, top, w, row_h), update(key, !on));
                }
            }
            Account => account_control(ui, page, rect),
            Cache => cache_control(ui, page, rect),
            Backup => backup_control(ui, page, rect),
            Segments(key, items) => segments(ui, rect, key, items, selection),
            Select(key, items) => select(ui, rect, key, items, selected(settings, key), selection),
            SelectInt(key, items) => select_int(ui, rect, key, items, int_selection, selection),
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
                let icon_s = rem(0.95);
                ui.icon(
                    "chevron",
                    link.right - rem(0.65) - icon_s,
                    link.center_y() - icon_s * 0.5,
                    icon_s,
                    ui.p.muted,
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
        &tip,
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
        ui.hit(x, y, tap_w, 84., Action::Go(Route::root("login")));
        let bh = pill_h(ui);
        button(
            ui,
            "退出",
            area(
                trailing_r.left,
                y + (84. - bh) * 0.5,
                trailing_r.width(),
                bh,
            ),
            Tone::Normal,
            logout_action(page),
        );
    } else {
        ui.icon(
            "chevron",
            trailing_r.left,
            trailing_r.center_y() - 9.,
            18.,
            p.muted,
        );
        ui.hit(x, y, w, 84., Action::Go(Route::root("login")));
    }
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
            let row_r = area(x, top, w, 56.);
            let [_, label_r, val_r, chev_r, _] =
                crate::components::row(row_r, [Some(16.), None, Some(92.), Some(18.), Some(16.)]);
            ui.text(
                label,
                label_r.left,
                top + 16.,
                label_r.width(),
                15.,
                false,
                p.ink,
                1,
            );
            ui.icon("chevron", chev_r.left, chev_r.center_y() - 9., 18., p.muted);
            let value = match key {
                "appearance" => THEMES
                    .iter()
                    .find(|(k, _)| *k == selected(ui.settings, "themeMode"))
                    .map_or("", |v| v.1)
                    .to_owned(),
                "blocklist" if page.extra["blocklist"].is_object() => {
                    let rules = &page.extra["blocklist"];
                    format!(
                        "{} 条规则",
                        list(&rules["keywords"]).len() + list(&rules["ups"]).len()
                    )
                }
                _ => String::new(),
            };
            if !value.is_empty() {
                line(ui, &value, val_r, 13., 400, p.muted, TextAlign::Right);
            } else if key == "blocklist" && ui.loading {
                ui.rect(val_r.right - 56., top + 21., 56., 13., 6., p.soft);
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
fn diagnostics(ui: &mut Ui<'_>, page: &Page, x: f32, y: f32, w: f32, draw: bool) -> f32 {
    let data = &page.extra["diagnostics"];
    if !data.is_object() {
        if ui.loading {
            return diagnostics_skeleton(ui, x, y, w, draw);
        }
        return unavailable_retry(ui, "暂时无法读取诊断信息，请重试。", x, y, w, draw);
    }
    let app = match s(&data["appName"]).trim() {
        "" | "MiaoMusic" => miaobb_native_host::app_name(false),
        name => name,
    };
    let build = &ui.settings["buildInfo"];
    let raw_version = build["version"]
        .as_str()
        .filter(|v| !v.is_empty())
        .unwrap_or_else(|| s(&data["appVersion"]));
    let commit = s(&build["commit"]);
    let channel = s(&build["channel"]);
    let mut version = format!("{app} v{raw_version}");
    if !commit.is_empty() {
        version.push_str(" · ");
        version.push_str(commit);
    }
    if build["isAndroid"] == true && channel == "debug" {
        version.push_str(" (debug)");
    }
    let checking = ui.settings["updateChecking"] == true;
    let check_label = if checking { "检查中…" } else { "检查更新" };
    let check_w = (intrinsic(ui, "检查更新", META, 500) + 2.0 * (1.0 + rem(0.75)))
        .max(intrinsic(ui, "检查中…", META, 500) + SPINNER_WIDTH + 2.0 * (1.0 + rem(0.7)));
    let touch = touch_controls(ui.w, ui.settings);
    let check_h = if touch { 36.0 } else { 30.0 };
    let check_min_row = if touch { 44.0 } else { check_h };
    let platform = match s(&data["platform"]).trim().to_ascii_lowercase().as_str() {
        "desktop" | "electron" | "linux" | "macos" | "windows" => "Desktop · LIM",
        "mobile" | "android" => "Android",
        _ => s(&data["platform"]),
    };
    let plugins = list(&ui.settings["installedMbx"]);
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
        "收藏夹 {} · 收藏视频 {} · 历史记录 {} · 片段书签 {} · 音频场景 {} · 本地歌词 {} · 缓存 {}",
        counts["folders"].as_u64().unwrap_or(0),
        counts["favoriteVideos"].as_u64().unwrap_or(0),
        counts["watchHistory"].as_u64().unwrap_or(0),
        counts["bookmarks"].as_u64().unwrap_or(0),
        counts["audioScenes"].as_u64().unwrap_or(0),
        counts["localLyrics"].as_u64().unwrap_or(0),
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

fn blocklist(ui: &mut Ui<'_>, rules: &Value, x: f32, y: f32, w: f32, draw: bool) -> f32 {
    if !rules.is_object() {
        if ui.loading {
            return blocklist_skeleton(ui, x, y, w, draw);
        }
        return unavailable_retry(ui, "无法读取屏蔽列表，请重试。", x, y, w, draw);
    }
    let gap = rem(0.65);
    let mut h = 0.0;
    for (key, label, more, disc_key, empty) in [
        (
            "keywords",
            "关键词屏蔽",
            "showAllKeywords",
            "blocklist.keywords.more",
            "暂无关键词屏蔽规则，添加后将静默过滤推荐、搜索、弹幕与评论",
        ),
        (
            "ups",
            "UP 主屏蔽",
            "showAllUps",
            "blocklist.ups.more",
            "暂无已屏蔽的 UP 主，可在上方添加 UID 或在视频卡片「⋯」菜单中屏蔽",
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
        } else {
            let bh = if touch_controls(ui.w, ui.settings) {
                rem(2.65)
            } else {
                rem(2.35)
            };
            if draw {
                let bw = intrinsic(ui, "添加 UP 主", META, 500) + 2.0 * (1.0 + rem(0.95));
                let add_up = if entries.len() >= RULE_LIMIT {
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
        let preview_end = entries.len().min(PREVIEW);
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
        if entries.len() > PREVIEW {
            h += gap;
            let bh = if touch_controls(ui.w, ui.settings) {
                44.0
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
                crate::components::pill(ui, r, ui.p.soft, None);
                line(ui, &label, r, MICRO, 400, ui.p.secondary, TextAlign::Center);
                hit(ui, r, params(json!({(more):!all})));
            }
            h += bh;
        }
    }
    h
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
        assert_eq!(toggles.len(), 18);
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
                "autoRotateFullscreen",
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
        assert_eq!(selected(&settings, "preferredVideoQualityWifi"), "highest");
        assert_eq!(selected(&settings, "preferredVideoQualityCellular"), "720p");
        assert_eq!(
            selected(&json!({"preferredVideoQuality":"2160p"}), "preferredVideoQualityWifi"),
            "highest"
        );
        assert_eq!(
            selected(&json!({"preferredVideoQuality":"1080p60"}), "preferredVideoQualityWifi"),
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
        assert_eq!(command(&page, "extension.remove"), Some(uninstall));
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
            blocks: vec![Block::Qr("http://127.0.0.1/qr".into())],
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
                .any(|a| matches!(a, Action::Menu(opts) if opts.len() == LIVE_QUALITY.len())),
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
