//! Retained AppShell navigation. The page, mini player and popover are siblings,
//! so the inset calculation and the trigger's anchor must agree across passes.
use crate::model::{Action, Route};
use crate::ui::Ui;
use lim_ui_core::{HitMode, Prop, SaveLayerSpec, Slot, VisualSpec};
use serde_json::{Value, json};
use skia_safe::{
    BlurStyle, Canvas, Color, FontStyle, MaskFilter, Paint, PaintStyle, Rect, TileMode,
    font_style::{Slant, Width},
    gradient,
    textlayout::{Paragraph, ParagraphBuilder, ParagraphStyle, TextStyle},
};

const NAV_ID: &str = "chrome.top";
const BAR_BORDER: f32 = 1.0;
const BOTTOM_H: f32 = 56.0;
const EXPIRY_H: f32 = 44.0;
const ICON: f32 = rem(1.1);
const TAB_ICON: f32 = rem(1.15);
const TAB_FONT: f32 = 10.56;
const COUNT_FONT: f32 = 10.88;
const MENU_W: f32 = 168.0;
const MENU_PAD: f32 = rem(0.35);
const MENU_GAP: f32 = rem(0.15);
const MENU_ROW: f32 = 44.0;

// AppShell uses a 16px root. Blink stores box lengths in 1/64 CSS px units.
// Font sizes are kept at their full precision.
const fn rem(value: f32) -> f32 {
    (value * 1024.0) as i32 as f32 / 64.0
}

type Link = (&'static str, &'static str);

fn tabs(settings: &Value) -> impl Iterator<Item = Link> + Clone + use<> {
    let following = settings["showFollowingNav"] == true;
    [
        ("home", "首页"),
        ("following", "动态"),
        ("search", "搜索"),
        ("history", "历史"),
        ("favorites", "收藏"),
    ]
    .into_iter()
    .filter(move |(name, _)| following || *name != "following")
}

fn optins(settings: &Value) -> impl Iterator<Item = Link> + Clone + use<> {
    [
        (settings["showRankingNav"] == true, ("ranking", "排行榜")),
        (settings["showLiveNav"] == true, ("live", "直播")),
        (
            settings["showDownloadsNav"] == true,
            ("downloads", "离线缓存"),
        ),
        (
            settings["showMessagesNav"] == true,
            ("messages", "消息中心"),
        ),
    ]
    .into_iter()
    .filter_map(|(shown, link)| shown.then_some(link))
}

fn id(value: &Value) -> Option<u64> {
    value
        .as_u64()
        .or_else(|| value.as_str()?.trim().parse().ok())
        .filter(|v| *v > 0)
}

// Some nested views have a dedicated native route but share a URL in Vue.
fn section(route: &Route) -> &'static str {
    match route.name {
        "live" if id(&route.params["roomId"]).is_some() => "live-room",
        "later" => "favorites",
        "dynamic" => "following",
        "collection" => "space",
        "comments" if route.params["videoId"].is_string() => "detail",
        name => name,
    }
}

fn mobile_title(route: &Route) -> &'static str {
    match section(route) {
        "following" => "动态",
        "search" => "搜索",
        "history" => "历史",
        "favorites" => "收藏",
        "messages" => "消息",
        "ranking" => "排行榜",
        "live" => "直播",
        "live-room" => "直播间",
        "downloads" => "离线缓存",
        "settings" => "设置",
        "plugin" | "plugins" => "扩展插件",
        "space" => "UP 主空间",
        "detail" | "video" => "视频",
        _ => "Miao",
    }
}

fn auth_target(auth: &Value) -> Route {
    if auth["status"] != "authenticated" {
        Route::root("login")
    } else if let Some(mid) = id(&auth["user"]["id"]) {
        Route::new("space", json!({"mid": mid}))
    } else {
        Route::root("settings")
    }
}

fn bottom_visible(route: &Route) -> bool {
    !matches!(
        section(route),
        "detail" | "video" | "player" | "live-room" | "login"
    )
}

fn bottom_height(settings: &Value) -> f32 {
    let safe = settings["safeAreaInsetBottom"].as_f64().unwrap_or(0.0) as f32;
    BOTTOM_H + safe.max(0.0)
}

#[derive(Clone, Copy)]
struct Shell {
    bar: f32,
    bottom: f32,
    expired: bool,
    title: bool,
    left: f32,
    right: f32,
    gap: f32,
    button_w: f32,
    button_h: f32,
    button_gap: f32,
    extra: Option<&'static str>,
}

impl Shell {
    fn new(w: f32, h: f32, route: &Route, settings: &Value) -> Self {
        let position = settings["mobileNavPosition"].as_str();
        let title = match position {
            Some("top") => false,
            Some("bottom") => w <= 750.0,
            _ => w <= 600.0,
        };
        let bar = if title {
            50.0
        } else if w <= 750.0 || (w >= 751.0 && h <= 760.0) {
            56.0
        } else {
            60.0
        };
        let bottom = if title && bottom_visible(route) {
            bottom_height(settings)
        } else {
            0.0
        };

        // .topbar-inner and .utilities. Folding only changes *visible* links in
        // the mobile media queries, even when all the switches are on.
        let (padding, gap, button_gap) = if title && w <= 360.0 {
            (rem(0.85), rem(0.4), rem(0.15))
        } else if title {
            (16.0, 8.0, rem(0.15))
        } else if w <= 350.0 {
            (rem(0.3), rem(0.2), 0.0)
        } else if w <= 380.0 {
            (rem(0.35), 4.0, 1.0)
        } else if w <= 420.0 {
            (rem(0.65), rem(0.35), rem(0.1))
        } else if w <= 600.0 {
            (12.0, rem(0.4), rem(0.15))
        } else if w <= 750.0 {
            (20.0, 12.0, rem(0.15))
        } else if w <= 960.0 {
            (16.0, 8.0, rem(0.2))
        } else {
            (40.0, 20.0, rem(0.35))
        };
        let left = (w - rem(78.0)).max(0.0) / 2.0 + padding;
        let button_h = if w <= 750.0 { 44.0 } else { 36.0 };
        let button_w = if !title && w <= 380.0 { 36.0 } else { button_h };
        let mut extras = optins(settings);
        let extra = if title {
            extras.next().map(|(name, _)| {
                if extras.next().is_some() {
                    "more"
                } else {
                    name
                }
            })
        } else if w <= 600.0 && extras.next().is_some() {
            Some("more")
        } else if settings["showMessagesNav"] == true {
            Some("messages")
        } else {
            None
        };
        Self {
            bar,
            bottom,
            expired: settings["sessionExpired"] == true,
            title,
            left,
            right: w - left,
            gap,
            button_w,
            button_h,
            button_gap,
            extra,
        }
    }

    fn heights(self) -> (f32, f32) {
        let expiry = if self.expired {
            EXPIRY_H + BAR_BORDER
        } else {
            0.0
        };
        (self.bar + BAR_BORDER + expiry, self.bottom)
    }

    // Index from the right so the popover never depends on player visibility.
    fn utility(self, index: usize) -> Rect {
        Rect::from_xywh(
            self.right - self.button_w - index as f32 * (self.button_w + self.button_gap),
            (self.bar - self.button_h) / 2.0,
            self.button_w,
            self.button_h,
        )
    }

    fn menu(self, rows: usize) -> Rect {
        let trigger = self.utility(2);
        Rect::from_xywh(
            trigger.right + 16.0 - MENU_W,
            trigger.bottom + MENU_PAD,
            MENU_W,
            2.0 * (1.0 + MENU_PAD)
                + MENU_ROW * rows as f32
                + MENU_GAP * rows.saturating_sub(1) as f32,
        )
    }
}

pub fn metrics(w: f32, h: f32, route: &Route, settings: &Value) -> (f32, f32) {
    if settings["immersive"] == true {
        (0.0, 0.0)
    } else {
        Shell::new(w, h, route, settings).heights()
    }
}

// App.vue overrides the two inherited dark typography tokens after tokens.css.
fn ink(ui: &Ui<'_>) -> Color {
    if ui.p.dark {
        Color::from_rgb(238, 238, 238)
    } else {
        ui.p.ink
    }
}

fn muted(ui: &Ui<'_>) -> Color {
    if ui.p.dark {
        Color::from_rgb(154, 154, 154)
    } else {
        ui.p.muted
    }
}

fn live_color(dark: bool) -> Color {
    if dark {
        Color::from_rgb(251, 90, 122)
    } else {
        Color::from_rgb(220, 53, 69)
    }
}

fn go(name: &'static str) -> Action {
    Action::Go(Route::root(name))
}

fn hit(ui: &mut Ui<'_>, bounds: Rect, action: Action) {
    ui.hit(
        bounds.left,
        bounds.top,
        bounds.width(),
        bounds.height(),
        action,
    );
}

// Sampling the route transition is pure. No window-global previous route or
// clock can survive a cancelled animation, a shell resize or an account swap.
#[derive(Clone, Copy)]
struct Motion<'a> {
    from: &'a Route,
    to: &'a Route,
    t: f32,
}

impl Motion<'_> {
    fn amount(self, selected: impl Fn(&Route) -> bool) -> f32 {
        match (selected(self.from), selected(self.to)) {
            (true, true) => 1.0,
            (false, false) => 0.0,
            (true, false) => 1.0 - self.t,
            (false, true) => self.t,
        }
    }

    fn active(self, name: &str) -> f32 {
        self.amount(|route| section(route) == name)
    }

    fn fade(self, ui: &Ui<'_>, selected: impl Fn(&Route) -> bool) -> Option<Slot<f32>> {
        if self.t >= 1. || selected(self.from) == selected(self.to) {
            return None;
        }
        Some(ui.scene.nav_fade[usize::from(selected(self.to))])
    }
}

// packages/ui/src/tokens.css: 160ms cubic-bezier(.2,.8,.2,1).
pub(crate) fn ease(ms: f32) -> f32 {
    if ms <= 0.0 {
        return 0.0;
    }
    if ms >= 160.0 {
        return 1.0;
    }
    let (mut low, mut high) = (0.0, 1.0);
    for _ in 0..16 {
        let u = (low + high) * 0.5;
        let x = 0.6 * u * (1.0 - u) + u * u * u;
        if x < ms / 160.0 {
            low = u;
        } else {
            high = u;
        }
    }
    let u = (low + high) * 0.5;
    3.0 * u * (1.0 - u) * (0.8 + 0.2 * u) + u * u * u
}

fn opacity(color: Color, t: f32) -> Color {
    color.with_a((color.a() as f32 * t).round() as u8)
}

fn nav_color(ui: &Ui<'_>, amount: f32) -> Color {
    let (a, b) = (muted(ui), ink(ui));
    let mix = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * amount).round() as u8;
    Color::from_rgb(mix(a.r(), b.r()), mix(a.g(), b.g()), mix(a.b(), b.b()))
}

pub fn render(ui: &mut Ui<'_>, has_player: bool, unread: u64) {
    render_transition(ui, has_player, unread, ui.route, 160.0);
}

/// For frames during a route change. The host supplies the same time source
/// as the page transition. Hit testing always targets the new route.
pub fn render_transition(
    ui: &mut Ui<'_>,
    has_player: bool,
    unread: u64,
    from: &Route,
    elapsed_ms: f32,
) {
    let _scope = lim_ui_core::profile::scope("Chrome");
    if ui.settings["immersive"] == true {
        return;
    }
    let motion = Motion {
        from,
        to: ui.route,
        t: if ui.settings["reducedMotion"] == true {
            1.0
        } else {
            ease(elapsed_ms)
        },
    };
    let shell = Shell::new(ui.w, ui.h, ui.route, ui.settings);
    ui.rect(0.0, 0.0, ui.w, shell.bar + BAR_BORDER, 0.0, ui.p.bg);
    ui.rect(0.0, shell.bar, ui.w, BAR_BORDER, 0.0, ui.p.line);

    let last = 1 + usize::from(shell.extra.is_some()) + usize::from(has_player);
    let end = shell.utility(last).left - shell.gap;
    if shell.title {
        let title = mobile_title(ui.route);
        if title == "Miao" {
            wordmark(ui, title, shell.left, shell.bar, 16.0);
        } else {
            left_text(
                ui,
                title,
                shell.left,
                shell.bar / 2.0,
                end - shell.left,
                15.2,
                600,
            );
        }
    } else {
        let start = if ui.w > 750.0 {
            shell.left + brand(ui, shell.left, shell.bar) + shell.gap
        } else {
            shell.left
        };
        top_nav(ui, start, end, shell.bar, motion);
    }
    utilities(ui, shell, has_player, unread, motion);
    if shell.expired {
        expiry(ui, shell.bar + BAR_BORDER);
    }
    if shell.title {
        bottom_nav(ui, motion);
    }
}

struct Label {
    paragraph: Paragraph,
    width: f32,
    offset_y: f32,
}

// The two marks use 650 with -.025em tracking. The nav needs 500/600, and
// the counter uses tabular figures. Shape each run once for layout and paint.
fn line(ui: &Ui<'_>, text: &str, size: f32, weight: i32, color: Color, width: f32) -> Label {
    let _scope = lim_ui_core::profile::scope("ChromeText");
    let leading = if size == TAB_FONT {
        1.15
    } else if weight == 650 && size == 15.2 {
        1.0
    } else {
        1.5
    };
    let mut run = TextStyle::new();
    run.set_font_families(crate::ui::FONT_FAMILIES)
        .set_locale("zh-CN")
        .set_font_size(size)
        .set_font_style(FontStyle::new(weight.into(), Width::NORMAL, Slant::Upright))
        .set_height_override(true)
        .set_half_leading(true)
        .set_height(leading)
        .set_color(color);
    if weight == 650 {
        run.set_letter_spacing(-0.025 * size);
    }
    if size == COUNT_FONT {
        run.add_font_feature("tnum", 1);
    }
    let mut style = ParagraphStyle::new();
    style
        .set_text_style(&run)
        .set_max_lines(1)
        .set_ellipsis("…")
        .set_letter_spacing_by_css_spec(true)
        .set_apply_rounding_hack(false);
    let mut result = ParagraphBuilder::new(&style, ui.fonts.clone())
        .add_text(text)
        .build();
    result.layout(width.max(1.0));
    // In a CSS line box the leading above the rounded font metrics is
    // floored. This matters for the 1.15 bottom labels and 1.0 wordmark.
    let mut offset_y = -result.height() / 2.0;
    if let Some(metrics) = result.get_line_metrics().first()
        && let Some((_, style)) = metrics.get_style_metrics(0..1).first()
    {
        let ascent = -style.font_metrics.ascent.round();
        let descent = style.font_metrics.descent.round();
        let half = size * leading / 2.0;
        let above = (half - (ascent + descent) / 2.0).floor();
        offset_y = above + ascent - half - metrics.baseline.round() as f32;
    }
    let width = (result.longest_line() * 64.0).ceil() / 64.0;
    Label {
        paragraph: result,
        width,
        offset_y,
    }
}

fn paint_line(ui: &mut Ui<'_>, text: &Label, x: f32, cy: f32) {
    ui.paint(
        x,
        cy + text.offset_y,
        text.width + 1.0,
        text.paragraph.height(),
        |canvas| {
            text.paragraph.paint(canvas, (0.0, 0.0));
        },
    );
}

fn left_text(ui: &mut Ui<'_>, text: &str, x: f32, cy: f32, width: f32, size: f32, weight: i32) {
    if width > 0.0 {
        let label = line(ui, text, size, weight, ink(ui), width);
        paint_line(ui, &label, x, cy);
    }
}

fn wordmark(ui: &mut Ui<'_>, text: &str, x: f32, bar: f32, size: f32) -> f32 {
    let mark = line(ui, text, size, 650, ink(ui), ui.w);
    paint_line(ui, &mark, x, bar / 2.0);
    mark.width
}

// SVG origins snap to the pixel grid, while their viewport size stays
// fractional. Keep the surrounding hit boxes at their layout positions.
fn icon(ui: &mut Ui<'_>, name: &str, x: f32, y: f32, size: f32, color: Color) {
    ui.icon(name, x.round(), y.round(), size, color);
}

fn brand(ui: &mut Ui<'_>, x: f32, bar: f32) -> f32 {
    let y = (bar - 28.0) / 2.0;
    ui.rect(x, y, 28.0, 28.0, 10.0, ui.p.soft);
    ui.border(x, y, 28.0, 28.0, 10.0, ui.p.line);
    let size = rem(1.05);
    icon(
        ui,
        "brand",
        x + (28.0 - size) / 2.0,
        (bar - size) / 2.0,
        size,
        ink(ui),
    );
    let width = if ui.w <= 860.0 {
        28.0
    } else {
        28.0 + 8.0 + wordmark(ui, "MiaoBili", x + 36.0, bar, 15.2) + 4.0
    };
    ui.hit(x, (bar - 36.0) / 2.0, width, 36.0, go("home"));
    width
}

struct NavStyle {
    inset: f32,
    gap: f32,
    font: f32,
    padding: f32,
    min_width: f32,
}

impl NavStyle {
    fn new(w: f32) -> Self {
        // .top-nav padding, gap, link font-size, inline padding and min-width.
        let (pad, gap, font, inline, min_width) = if w <= 350.0 {
            (0.125, 0.05, 0.75, 0.34, 0.0)
        } else if w <= 380.0 {
            (0.15, 0.0625, 0.78, 0.42, 0.0)
        } else if w <= 420.0 {
            (0.2, 0.08, 0.78, 0.46, 32.0)
        } else if w <= 600.0 {
            (0.2, 0.1, 0.78, 0.5, 32.0)
        } else if w <= 750.0 {
            (0.2, 0.1, 0.82, 0.6, 32.0)
        } else if w <= 860.0 {
            (0.2, 0.1, 0.8, 0.52, 32.0)
        } else if w <= 960.0 {
            (0.2, 0.1, 0.82, 0.65, 36.0)
        } else {
            (0.25, 0.15, 0.84, 0.875, 40.0)
        };
        Self {
            inset: 1.0 + rem(pad),
            gap: rem(gap),
            font: 16.0 * font,
            padding: rem(inline),
            min_width,
        }
    }
}

// The inactive face stays underneath. Only the selected face (including
// shadow and ink) changes opacity. Keep its layer small and non-interactive.
fn fading_face(
    ui: &mut Ui<'_>,
    rect: Rect,
    slot: Slot<f32>,
    paint: impl FnOnce(&mut Ui<'_>, Rect),
) {
    let parent = ui.parent;
    let pad = 6.;
    ui.parent = ui.scene.add(
        parent,
        rect.with_outset((pad, pad)),
        VisualSpec {
            hit: HitMode::IgnoreSubtree,
            layer: Some(SaveLayerSpec {
                opacity: Prop::Slot(slot),
                ..Default::default()
            }),
            ..Default::default()
        },
    );
    paint(ui, Rect::from_xywh(pad, pad, rect.width(), rect.height()));
    ui.parent = parent;
}

fn top_nav(ui: &mut Ui<'_>, start: f32, end: f32, bar: f32, motion: Motion<'_>) {
    let style = NavStyle::new(ui.w);
    let active = section(ui.route);
    let extras = optins(ui.settings).filter(|(name, _)| ui.w > 600.0 && *name != "messages");
    let mut links = Vec::with_capacity(8);
    let mut cursor = style.inset;
    for (name, label) in tabs(ui.settings).chain(extras) {
        let label = if name == "downloads" { "缓存" } else { label };
        let fade = motion.fade(ui, |route| section(route) == name);
        let amount = if fade.is_some() {
            1.
        } else {
            motion.active(name)
        };
        let weight = if active == name { 600 } else { 500 };
        let inactive =
            fade.map(|slot| (slot, line(ui, label, style.font, weight, muted(ui), ui.w)));
        let label = line(ui, label, style.font, weight, nav_color(ui, amount), ui.w);
        let width = (label.width + 2.0 * style.padding).max(style.min_width);
        links.push((name, label, cursor, width, amount, inactive));
        cursor += width + style.gap;
    }
    let content = cursor - style.gap + style.inset;
    let width = content.min(end - start);
    if width <= 0.0 {
        return;
    }
    let height = 32.0 + 2.0 * style.inset;
    let radius = height / 2.0;
    let x = if ui.w <= 750.0 {
        start
    } else {
        (start + end - width) / 2.0
    };
    let y = (bar - height) / 2.0;
    let bg = if ui.p.dark { ui.p.surface } else { ui.p.soft };
    ui.rect(x, y, width, height, radius, bg);

    let draw = |ui: &mut Ui<'_>, dx: f32, dy: f32| {
        for &(name, ref label, offset, w, amount, ref inactive) in &links {
            let left = dx + offset;
            let top = dy + style.inset;
            let paint = |ui: &mut Ui<'_>, face: Rect| {
                let (left, top) = (face.left, face.top);
                if amount > 0.0 {
                    if ui.p.dark {
                        ui.rect(left, top, w, 32.0, 16.0, opacity(ui.p.soft, amount));
                        ui.border(left, top, w, 32.0, 16.0, opacity(ui.p.line, amount));
                    } else {
                        shadow(ui, Rect::from_xywh(left, top, w, 32.0), 16.0, false, amount);
                        ui.rect(left, top, w, 32.0, 16.0, opacity(ui.p.surface, amount));
                    }
                }
                paint_line(ui, label, left + (w - label.width) / 2.0, top + 16.0);
            };
            let bounds = Rect::from_xywh(left, top, w, 32.);
            if let Some((slot, plain)) = inactive {
                paint_line(ui, plain, left + (w - plain.width) / 2., top + 16.);
                fading_face(ui, bounds, *slot, paint);
            } else {
                paint(ui, bounds);
            }
            ui.hit(left, top, w, 32.0, go(name));
        }
    };
    if content > width {
        ui.hscroll(NAV_ID, x, y, width, height, |ui| {
            draw(ui, 0.0, 0.0);
            content
        });
    } else {
        draw(ui, x, y);
    }
    ui.border(x, y, width, height, radius, ui.p.line);
    if content > width {
        let scroll = ui.scroll_x(NAV_ID);
        let left = scroll > 2.0;
        let right = scroll < content - width - 2.0;
        let canvas_color = ui.p.bg;
        // The horizontal viewport is rectangular. Restore the capsule corners
        // and apply the same single/double edge masks as .top-nav.
        ui.paint(x, y, width, height, |canvas| {
            let bounds = Rect::from_wh(width, height);
            let mut paint = Paint::default();
            paint.set_color(canvas_color).set_anti_alias(true);
            canvas.save();
            canvas.clip_rrect(
                skia_safe::RRect::new_rect_xy(bounds, radius, radius),
                skia_safe::ClipOp::Difference,
                true,
            );
            canvas.draw_rect(bounds, &paint);
            canvas.restore();
            let fade = if left && right { 20.0 } else { 24.0 };
            let stops = [canvas_color.into(), canvas_color.with_a(0).into()];
            let colors = gradient::Colors::new_evenly_spaced(&stops, TileMode::Clamp, None);
            let gradient = gradient::Gradient::new(colors, gradient::Interpolation::default());
            for (show, edge, inner) in [(left, 0.0, fade), (right, width, width - fade)] {
                if show
                    && let Some(shader) = gradient::shaders::linear_gradient(
                        ((edge, 0.0), (inner, 0.0)),
                        &gradient,
                        None,
                    )
                {
                    paint.set_shader(shader);
                    canvas.draw_rect(bounds, &paint);
                }
            }
        });
    }
}

fn shadow(ui: &mut Ui<'_>, bounds: Rect, radius: f32, menu: bool, amount: f32) {
    // --shadow-sm / --shadow-md. CSS blur radius is twice Skia's sigma.
    let (rgb, layers) = match (menu, ui.p.dark) {
        (true, true) => (Color::BLACK, [(8.0, 24.0, 0.44), (1.0, 2.0, 0.28)]),
        (true, false) => (
            Color::from_rgb(15, 23, 42),
            [(8.0, 24.0, 0.08), (2.0, 6.0, 0.04)],
        ),
        (false, _) => (
            Color::from_rgb(15, 23, 42),
            [(1.0, 3.0, 0.04), (1.0, 1.0, 0.02)],
        ),
    };
    let pad = layers[0].1 * 1.5;
    let w = bounds.width();
    let h = bounds.height();
    ui.paint(
        bounds.left - pad,
        bounds.top - pad,
        w + pad * 2.0,
        h + pad * 2.0 + layers[0].0,
        |canvas| {
            let mut paint = Paint::default();
            paint.set_color(rgb).set_anti_alias(true);
            canvas.save();
            let shape = Rect::from_xywh(pad, pad, w, h);
            canvas.clip_rrect(
                skia_safe::RRect::new_rect_xy(shape, radius, radius),
                skia_safe::ClipOp::Difference,
                true,
            );
            for (dy, blur, alpha) in layers {
                paint
                    .set_alpha_f(alpha * amount)
                    .set_mask_filter(MaskFilter::blur(BlurStyle::Normal, blur / 2.0, true));
                canvas.draw_round_rect(
                    Rect::from_xywh(pad, pad + dy, w, h),
                    radius,
                    radius,
                    &paint,
                );
            }
            canvas.restore();
        },
    );
}

fn utilities(ui: &mut Ui<'_>, shell: Shell, has_player: bool, unread: u64, motion: Motion<'_>) {
    let target = auth_target(ui.auth);
    let own_page = |route: &Route| {
        target.name == section(route)
            && (target.name != "space" || id(&target.params["mid"]) == id(&route.params["mid"]))
    };
    let auth = shell.utility(1);
    let signed = ui.auth["status"] == "authenticated";
    utility_face(
        ui,
        auth,
        motion,
        own_page,
        if signed { None } else { Some("login") },
    );
    if signed {
        avatar(ui, auth.center_x(), auth.center_y());
    }
    hit(ui, auth, Action::Go(target));

    let settings = shell.utility(0);
    utility_face(
        ui,
        settings,
        motion,
        |r| section(r) == "settings",
        Some("settings"),
    );
    hit(ui, settings, go("settings"));

    if let Some(name) = shell.extra {
        let button = shell.utility(2);
        let open = ui.settings["moreMenuOpen"] == true;
        utility_face(
            ui,
            button,
            motion,
            |route| {
                if name == "more" {
                    open || matches!(
                        section(route),
                        "ranking" | "live" | "live-room" | "downloads" | "messages"
                    )
                } else {
                    section(route) == name
                }
            },
            Some(name),
        );
        hit(
            ui,
            button,
            if name == "more" {
                Action::Run("ui.more", json!(null))
            } else {
                go(name)
            },
        );
        if matches!(name, "more" | "messages")
            && ui.settings["showMessagesNav"] == true
            && unread > 0
        {
            let x = button.center_x() + ICON / 2.0 - 5.0;
            let y = button.center_y() - ICON / 2.0 - 1.0;
            ui.rect(x, y, 6.0, 6.0, 3.0, ui.p.bg);
            ui.rect(x + 1.5, y + 1.5, 3.0, 3.0, 1.5, live_color(ui.p.dark));
        }
    }
    if has_player {
        let button = shell.utility(2 + usize::from(shell.extra.is_some()));
        utility_face(ui, button, motion, |r| section(r) == "player", Some("play"));
        hit(ui, button, go("player"));
    }
}

fn utility_face(
    ui: &mut Ui<'_>,
    bounds: Rect,
    motion: Motion<'_>,
    selected: impl Fn(&Route) -> bool,
    name: Option<&str>,
) {
    let paint = |ui: &mut Ui<'_>, r: Rect, amount: f32| {
        let color = icon_button(ui, r, amount);
        match name {
            None => (),
            Some("more") => layout_grid(ui, r, color),
            Some(icon) => utility_icon(ui, r, icon, color),
        }
    };
    if let Some(slot) = motion.fade(ui, &selected) {
        paint(ui, bounds, 0.);
        fading_face(ui, bounds, slot, |ui, r| paint(ui, r, 1.));
    } else {
        paint(ui, bounds, motion.amount(selected));
    }
}

fn icon_button(ui: &mut Ui<'_>, r: Rect, amount: f32) -> Color {
    if amount > 0.0 {
        ui.rect(
            r.center_x() - 16.0,
            r.center_y() - 16.0,
            32.0,
            32.0,
            16.0,
            opacity(ui.p.soft, amount),
        );
    }
    nav_color(ui, amount)
}

fn utility_icon(ui: &mut Ui<'_>, r: Rect, name: &str, color: Color) {
    icon(
        ui,
        name,
        r.center_x() - ICON / 2.0,
        r.center_y() - ICON / 2.0,
        ICON,
        color,
    );
}

// The mobile trigger uses LayoutGrid, distinct from the shared ellipsis icon.
fn layout_grid(ui: &mut Ui<'_>, r: Rect, color: Color) {
    ui.paint(
        (r.center_x() - ICON / 2.0).round(),
        (r.center_y() - ICON / 2.0).round(),
        ICON,
        ICON,
        |canvas| {
            let unit = ICON / 24.0;
            let mut paint = Paint::default();
            paint
                .set_anti_alias(true)
                .set_color(color)
                .set_style(PaintStyle::Stroke)
                .set_stroke_width(1.5 * unit);
            for x in [3.0, 14.0] {
                for y in [3.0, 14.0] {
                    canvas.draw_round_rect(
                        Rect::from_xywh(x * unit, y * unit, 7.0 * unit, 7.0 * unit),
                        unit,
                        unit,
                        &paint,
                    );
                }
            }
        },
    );
}

fn avatar(ui: &mut Ui<'_>, cx: f32, cy: f32) {
    let user = &ui.auth["user"];
    let x = cx - 14.0;
    let y = cy - 14.0;
    ui.rect(x, y, 28.0, 28.0, 14.0, ui.p.soft);
    // Keep the fallback under the asynchronous crop, including failed URLs.
    if let Some(ch) = user["name"].as_str().and_then(|s| s.trim().chars().next()) {
        ui.center(
            &ch.to_uppercase().to_string(),
            x,
            y,
            28.0,
            28.0,
            11.52,
            true,
            ink(ui),
        );
    } else {
        icon(ui, "login", cx - ICON / 2.0, cy - ICON / 2.0, ICON, ink(ui));
    }
    if let Some(url) = user["avatarResourceId"]
        .as_str()
        .filter(|s| !s.trim().is_empty())
    {
        ui.image(url, x + 1.0, y + 1.0, 26.0, 26.0, 13.0);
    }
    ui.border(x, y, 28.0, 28.0, 14.0, ui.p.strong);
}

pub(crate) fn bottom_offset(from: &Route, to: &Route, settings: &Value, t: f32) -> f32 {
    let shown = Motion { from, to, t }.amount(bottom_visible);
    (1. - shown) * bottom_height(settings)
}

fn bottom_nav(ui: &mut Ui<'_>, motion: Motion<'_>) {
    let from = bottom_visible(motion.from);
    let to = bottom_visible(motion.to);
    if motion.t < 1. && from != to {
        // Move the hit coordinates with the same slot as the entire bar.
        let page = if to { motion.to } else { motion.from };
        let opacity = ui.scene.nav_fade[usize::from(to)];
        crate::controls::layer(ui, Some(ui.scene.bottom_shift), Some(opacity), to, |ui| {
            bottom_face(
                ui,
                Motion {
                    from: page,
                    to: page,
                    t: 1.,
                },
                to,
            );
        });
    } else if to && motion.t < 1. && section(motion.from) != section(motion.to) {
        // Two small pre-recorded faces. The opaque base stays underneath.
        bottom_face(
            ui,
            Motion {
                from: motion.from,
                to: motion.from,
                t: 1.,
            },
            false,
        );
        let incoming = ui.scene.nav_fade[1];
        crate::controls::layer(ui, None, Some(incoming), true, |ui| {
            bottom_face(
                ui,
                Motion {
                    from: motion.to,
                    to: motion.to,
                    t: 1.,
                },
                true,
            );
        });
    } else if to {
        bottom_face(ui, motion, true);
    }
}
fn bottom_face(ui: &mut Ui<'_>, motion: Motion<'_>, interactive: bool) {
    let shown = motion.amount(bottom_visible);
    if shown <= 0.0 {
        return;
    }
    let height = bottom_height(ui.settings);
    let y = ui.h - shown * height;
    let width = ui.w;
    let p = ui.p;
    let links = tabs(ui.settings);
    let w = width / links.clone().count() as f32;
    let active = section(motion.to);
    let label_h = rem(0.66 * 1.15);
    let gap = rem(0.15);
    // Grid tracks have a 3.5rem minimum *inside* the 1px border.
    let pill_y = BAR_BORDER + (BOTTOM_H - 26.0 - gap - label_h) / 2.0;
    let label_cy = pill_y + 26.0 + gap + label_h / 2.0;
    let mut items = Vec::with_capacity(5);
    for (index, (name, label)) in links.enumerate() {
        let cx = (index as f32 + 0.5) * w;
        let amount = motion.active(name);
        let color = nav_color(ui, amount);
        let weight = if active == name { 600 } else { 500 };
        let text = line(ui, label, TAB_FONT, weight, color, w);
        items.push((name, cx, amount, color, text));
    }
    // Fade the group after compositing its children, as CSS opacity does.
    ui.paint(0.0, y, width, height, |canvas| {
        if shown < 1.0 {
            canvas.save_layer_alpha_f(Rect::from_wh(width, height), shown);
        }
        let mut paint = Paint::default();
        canvas.draw_rect(Rect::from_wh(width, height), paint.set_color(p.surface));
        canvas.draw_rect(Rect::from_wh(width, BAR_BORDER), paint.set_color(p.line));
        paint.set_anti_alias(true);
        for &(name, cx, amount, color, ref label) in &items {
            if amount > 0.0 {
                paint.set_color(opacity(p.soft, amount));
                canvas.draw_round_rect(
                    Rect::from_xywh(cx - 22.0, pill_y, 44.0, 26.0),
                    13.0,
                    13.0,
                    &paint,
                );
            }
            tab_icon(canvas, name, cx, pill_y + 13.0, color);
            label
                .paragraph
                .paint(canvas, (cx - label.width / 2.0, label_cy + label.offset_y));
        }
        if shown < 1.0 {
            canvas.restore();
        }
    });
    if interactive {
        for (name, cx, ..) in items {
            ui.hit(cx - w / 2.0, y + BAR_BORDER, w, BOTTOM_H, go(name));
        }
    }
}

// AppShell's bottom SVGs use 1.75 units rather than the global 1.5.
// Lucide 1.41.0 paths, ISC and Feather MIT notices in icons.rs.
fn tab_icon(canvas: &Canvas, name: &str, cx: f32, cy: f32, color: Color) {
    use skia_safe::{PaintCap, PaintJoin, Path};
    let mut paint = Paint::default();
    paint
        .set_color(color)
        .set_anti_alias(true)
        .set_style(PaintStyle::Stroke)
        .set_stroke_cap(PaintCap::Round)
        .set_stroke_join(PaintJoin::Round)
        .set_stroke_width(1.75);
    macro_rules! path {
        ($svg:literal) => {{
            thread_local! {
                static PATH: Path = Path::from_svg($svg).expect("valid tab icon path");
            }
            PATH.with(|path| {
                canvas.draw_path(path, &paint);
            });
        }};
    }
    canvas.save();
    canvas.translate(((cx - TAB_ICON / 2.0).round(), (cy - TAB_ICON / 2.0).round()));
    canvas.scale((TAB_ICON / 24.0, TAB_ICON / 24.0));
    match name {
        "home" => path!(
            "M15 21v-8a1 1 0 0 0-1-1h-4a1 1 0 0 0-1 1v8 \
                M3 10a2 2 0 0 1 .709-1.528l7-6a2 2 0 0 1 2.582 0l7 6A2 2 0 0 1 21 10v9a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2z"
        ),
        "following" => {
            path!(
                "M16.247 7.761a6 6 0 0 1 0 8.478 M19.075 4.933a10 10 0 0 1 0 14.134 \
                    M4.925 19.067a10 10 0 0 1 0-14.134 M7.753 16.239a6 6 0 0 1 0-8.478"
            );
            canvas.draw_circle((12.0, 12.0), 2.0, &paint);
        }
        "search" => {
            path!("M21 21 16.66 16.66");
            canvas.draw_circle((11.0, 11.0), 8.0, &paint);
        }
        "history" => {
            canvas.draw_circle((12.0, 12.0), 10.0, &paint);
            path!("M12 6v6l4 2");
        }
        "favorites" => path!(
            "M17 3a2 2 0 0 1 2 2v15a1 1 0 0 1-1.496.868l-4.512-2.578a2 2 0 0 0-1.984 0\
                l-4.512 2.578A1 1 0 0 1 5 20V5a2 2 0 0 1 2-2z"
        ),
        _ => {}
    }
    canvas.restore();
}

fn expiry(ui: &mut Ui<'_>, y: f32) {
    let short = ui.w <= 600.0;
    let phone = ui.w <= 750.0;
    let padding = if short {
        16.0
    } else if phone {
        20.0
    } else {
        40.0
    };
    let left = (ui.w - rem(78.0)).max(0.0) / 2.0 + padding;
    let cy = y + EXPIRY_H / 2.0;
    let dismiss = if phone { 40.0 } else { 36.0 };
    let dismiss_x = ui.w - left - dismiss;
    let login_h = if phone { 36.0 } else { 32.0 };
    let login = line(ui, "重新扫码登录", 12.48, 550, ink(ui), ui.w);
    let login_w = login.width + 26.0;
    let login_x = dismiss_x - rem(0.4) - login_w;
    let login_y = cy - login_h / 2.0;
    let copy = if short {
        "登录已过期"
    } else {
        "B 站登录状态已过期，本地播放与收藏不受影响"
    };
    ui.rect(0.0, y, ui.w, EXPIRY_H + BAR_BORDER, 0.0, ui.p.surface);
    ui.rect(0.0, y + EXPIRY_H, ui.w, BAR_BORDER, 0.0, ui.p.line);
    ui.rect(left, cy - 3.0, 6.0, 6.0, 3.0, ui.p.danger);
    let text_x = left + 14.0;
    let gap = if short { 8.0 } else { 12.0 };
    left_text(ui, copy, text_x, cy, login_x - gap - text_x, 12.8, 400);
    ui.rect(login_x, login_y, login_w, login_h, login_h / 2.0, ui.p.soft);
    ui.border(login_x, login_y, login_w, login_h, login_h / 2.0, ui.p.line);
    paint_line(ui, &login, login_x + 13.0, cy);
    ui.hit(login_x, login_y, login_w, login_h, go("login"));
    let size = rem(0.95);
    icon(
        ui,
        "close",
        dismiss_x + (dismiss - size) / 2.0,
        cy - size / 2.0,
        size,
        muted(ui),
    );
    ui.hit(
        dismiss_x,
        cy - dismiss / 2.0,
        dismiss,
        dismiss,
        Action::Run("ui.dismissSessionExpired", json!(null)),
    );
}

/// Called from the overlay pass so the menu is above the page and expiry banner.
pub fn render_more(ui: &mut Ui<'_>, unread: u64) {
    let shell = Shell::new(ui.w, ui.h, ui.route, ui.settings);
    if shell.extra != Some("more") || ui.settings["immersive"] == true {
        return;
    }
    let links = optins(ui.settings);
    let bounds = shell.menu(links.clone().count());
    let color = if ui.p.dark {
        Color::from_rgb(39, 41, 50)
    } else {
        ui.p.surface
    };
    shadow(ui, bounds, 12.0, true, 1.0);
    ui.rect(
        bounds.left,
        bounds.top,
        MENU_W,
        bounds.height(),
        12.0,
        color,
    );
    ui.border(
        bounds.left,
        bounds.top,
        MENU_W,
        bounds.height(),
        12.0,
        ui.p.strong,
    );
    hit(ui, bounds, Action::None);
    let x = bounds.left + 1.0 + MENU_PAD;
    let width = MENU_W - 2.0 * (1.0 + MENU_PAD);
    let active = section(ui.route);
    for (i, (name, label)) in links.enumerate() {
        let y = bounds.top + 1.0 + MENU_PAD + i as f32 * (MENU_ROW + MENU_GAP);
        let cy = y + MENU_ROW / 2.0;
        let selected = active == name;
        if selected {
            ui.rect(x, y, width, MENU_ROW, 10.0, ui.p.soft);
        }
        let icon_color = if selected { ink(ui) } else { muted(ui) };
        icon(ui, name, x + 12.0, cy - 8.0, 16.0, icon_color);
        let text_x = x + 12.0 + 16.0 + rem(0.65);
        let mut end = x + width - 12.0;
        if name == "messages" && unread > 0 {
            let count = if unread > 99 {
                "99+".to_owned()
            } else {
                unread.to_string()
            };
            let live = live_color(ui.p.dark);
            let badge = line(ui, &count, COUNT_FONT, 600, live, width);
            let w = (badge.width + 2.0 * MENU_PAD).max(20.0);
            let soft = live.with_a(if ui.p.dark { 36 } else { 26 });
            ui.rect(end - w, cy - 10.0, w, 20.0, 10.0, soft);
            paint_line(ui, &badge, end - (w + badge.width) / 2.0, cy);
            end -= w + rem(0.65);
        }
        left_text(
            ui,
            label,
            text_x,
            cy,
            end - text_x,
            13.76,
            if selected { 600 } else { 500 },
        );
        ui.hit(x, y, width, MENU_ROW, go(name));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shell_breakpoints_include_the_actual_outer_border() {
        let home = Route::root("home");
        let auto = Value::Null;
        let top = json!({"mobileNavPosition":"top"});
        let bottom = json!({"mobileNavPosition":"bottom", "safeAreaInsetBottom":17});
        assert_eq!(metrics(600., 844., &home, &auto), (51., 56.));
        assert_eq!(metrics(601., 844., &home, &auto), (57., 0.));
        assert_eq!(metrics(750., 844., &home, &bottom), (51., 73.));
        assert_eq!(metrics(751., 760., &home, &bottom), (57., 0.));
        assert_eq!(metrics(751., 761., &home, &bottom), (61., 0.));
        assert_eq!(metrics(320., 640., &home, &top), (57., 0.));
        assert_eq!(
            metrics(390., 844., &home, &json!({"sessionExpired":true})),
            (96., 56.)
        );
        assert_eq!(
            metrics(
                390.,
                844.,
                &home,
                &json!({"sessionExpired":true,"immersive":true})
            ),
            (0., 0.)
        );
    }

    #[test]
    fn mobile_title_and_bar_visibility_follow_the_vue_route() {
        for (route, title, bottom) in [
            (Route::root("live"), "直播", 56.),
            (Route::new("live", json!({"roomId":"812"})), "直播间", 0.),
            (Route::root("detail"), "视频", 0.),
            (Route::root("player"), "Miao", 0.),
            (Route::root("login"), "Miao", 0.),
            (Route::root("later"), "收藏", 56.),
            (Route::root("plugin"), "扩展插件", 56.),
            (Route::root("space"), "UP 主空间", 56.),
        ] {
            assert_eq!(mobile_title(&route), title);
            assert_eq!(metrics(390., 844., &route, &Value::Null), (51., bottom));
        }
    }

    #[test]
    fn optins_fold_only_in_mobile_media_queries() {
        let shell = |w, settings: &Value| Shell::new(w, 844., &Route::root("home"), settings);
        assert_eq!(
            tabs(&Value::Null).map(|link| link.0).collect::<Vec<_>>(),
            ["home", "search", "history", "favorites"]
        );
        assert_eq!(shell(390., &Value::Null).extra, None);
        let mut settings = json!({"showRankingNav":true, "showFollowingNav":true});
        assert_eq!(tabs(&settings).count(), 5);
        assert_eq!(shell(390., &settings).extra, Some("ranking"));
        settings["mobileNavPosition"] = json!("top");
        assert_eq!(shell(600., &settings).extra, Some("more"));
        assert_eq!(shell(601., &settings).extra, None);
        settings["showMessagesNav"] = json!(true);
        assert_eq!(shell(601., &settings).extra, Some("messages"));
        settings["mobileNavPosition"] = json!("bottom");
        assert_eq!(shell(750., &settings).extra, Some("more"));
        assert_eq!(shell(751., &settings).extra, Some("messages"));
    }

    #[test]
    fn original_mobile_toolbar_and_popover_bounds() {
        let settings = json!({"showRankingNav":true, "showLiveNav":true, "showDownloadsNav":true, "showMessagesNav":true});
        let shell = Shell::new(390., 844., &Route::root("home"), &settings);
        assert_eq!(shell.utility(0), Rect::from_xywh(330., 3., 44., 44.));
        assert_eq!(shell.utility(2), Rect::from_xywh(237.21875, 3., 44., 44.));
        assert_eq!(
            shell.menu(4),
            Rect::from_xywh(129.21875, 52.59375, 168., 196.359375)
        );
    }

    #[test]
    fn auth_link_uses_the_native_host_identity() {
        assert_eq!(auth_target(&Value::Null), Route::root("login"));
        let mut auth = json!({"status":"authenticated","user":{"id":" 10001 "}});
        assert_eq!(
            auth_target(&auth),
            Route::new("space", json!({"mid":10001}))
        );
        auth["user"]["id"] = json!("  ");
        assert_eq!(auth_target(&auth), Route::root("settings"));
    }

    #[test]
    fn route_motion_uses_the_token_curve_for_both_directions() {
        let home = Route::root("home");
        let video = Route::root("detail");
        // At Bezier parameter 0.5 the CSS curve is (0.275, 0.8).
        assert_eq!(ease(0.0), 0.0);
        assert!((ease(44.0) - 0.8).abs() < 0.0001);
        assert_eq!(ease(160.0), 1.0);
        let leaving = Motion {
            from: &home,
            to: &video,
            t: ease(44.0),
        };
        let entering = Motion {
            from: &video,
            to: &home,
            t: ease(44.0),
        };
        assert!((leaving.amount(bottom_visible) - 0.2).abs() < 0.0001);
        assert!((entering.amount(bottom_visible) - 0.8).abs() < 0.0001);
        assert_eq!(entering.active("search"), 0.0);
    }
}
