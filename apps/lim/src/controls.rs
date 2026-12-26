//! Retained overlays for PlayerView, LiveRoomView and MiniPlayerBar.
//! The owner of the video surface also owns the clock, gestures and visibility.
//! Optional session UI state lives under route.params.playerUi, never in the decoder.
mod progress;

use progress::Playhead;
pub use progress::TransportClock;

use crate::model::{Action, Route};
use crate::playback::Status;
use crate::ui::Ui;
use serde_json::{Value, json};
use skia_safe::{
    AutoCanvasRestore, BlurStyle, ClipOp, Color, FontStyle, MaskFilter, Paint, PaintCap, PaintJoin,
    PaintStyle, Path, RRect, Rect, TileMode,
    font_style::{Slant, Width},
    gradient::{Colors, Gradient, Interpolation, shaders},
    textlayout::{Paragraph, ParagraphBuilder, ParagraphStyle, TextAlign, TextStyle},
};
use std::{borrow::Cow, sync::OnceLock, time::Instant};

const INK: Color = Color::new(0xfff2f3f5);
const BASE: Color = Color::new(0xff0e0f12);
const CTA: Color = Color::new(0xffedeef0);
const HUD: Color = Color::new(0xff121318);
const PANEL: Color = Color::new(0xff16171c);

fn alpha(color: Color, opacity: f32) -> Color {
    color.with_a((color.a() as f32 * opacity.clamp(0., 1.)).round() as u8)
}

fn run(name: &'static str) -> Action {
    Action::Run(name, Value::Null)
}

fn more(panel: &str) -> Action {
    Action::Run("player.more", json!(panel))
}

fn progress_ratio(position: u64, duration: u64) -> f32 {
    if duration == 0 {
        0.
    } else {
        position.min(duration) as f32 / duration as f32
    }
}

// PlayerView uses unbounded minutes in the control row, even for long videos.
fn clock(ms: u64) -> String {
    clock_seconds(ms / 1000)
}

fn clock_seconds(seconds: u64) -> String {
    format!("{}:{:02}", seconds / 60, seconds % 60)
}

fn gesture_clock(ms: u64) -> String {
    let s = ms / 1000;
    if s < 3600 {
        format!("{:02}:{:02}", s / 60, s % 60)
    } else {
        format!("{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60)
    }
}

fn delta_clock(ms: i64) -> String {
    // JS Math.round breaks ties toward +infinity.
    let seconds = (ms as i128 + 500).div_euclid(1000);
    let sign = if seconds < 0 {
        "-"
    } else if seconds == 0 {
        "±"
    } else {
        "+"
    };
    format!("{sign}{:02}:{:02}", seconds.abs() / 60, seconds.abs() % 60)
}

fn seconds() -> f64 {
    static EPOCH: OnceLock<Instant> = OnceLock::new();
    EPOCH.get_or_init(Instant::now).elapsed().as_secs_f64()
}

// Sample the CSS easing curve for the repeating indicator animations. The
// surrounding page handles transitions and supplies each new frame.
fn pulse(period: f64, handles: [f32; 4]) -> f32 {
    let phase = (seconds() % period / period) as f32;
    let t = 1. - (phase * 2. - 1.).abs();
    let [x1, y1, x2, y2] = handles;
    let bezier = |u: f32, a: f32, b: f32| {
        let v = 1. - u;
        3. * v * v * u * a + 3. * v * u * u * b + u * u * u
    };
    let (mut lo, mut hi) = (0., 1.);
    for _ in 0..12 {
        let u = (lo + hi) / 2.;
        if bezier(u, x1, x2) < t {
            lo = u
        } else {
            hi = u
        }
    }
    bezier((lo + hi) / 2., y1, y2)
}

fn coarse(props: &Value) -> bool {
    props["coarsePointer"]
        .as_bool()
        .unwrap_or(cfg!(target_os = "android"))
}

fn paused(status: &Status) -> bool {
    status.paused || status.ended
}

fn toggle_icon(status: &Status) -> &'static str {
    if paused(status) { "play" } else { "pause" }
}

fn volume_icon(volume: f32) -> &'static str {
    if volume <= 0. { "muted" } else { "volume" }
}

type Bounds = [f32; 4];
type Span<'a> = (&'a str, f32, i32, Color);

// One SkParagraph keeps the differently tinted parts of each timestamp on
// the same baseline and preserves tabular digits, including while scrubbing.
fn paragraph(
    fonts: &skia_safe::textlayout::FontCollection,
    spans: &[Span<'_>],
    width: f32,
    lines: usize,
    align: TextAlign,
) -> Paragraph {
    let mut style = ParagraphStyle::new();
    style
        .set_max_lines(lines)
        .set_ellipsis("…")
        .set_text_align(align);
    let mut builder = ParagraphBuilder::new(&style, fonts.clone());
    let mut text = TextStyle::new();
    text.set_font_families(crate::ui::FONT_FAMILIES)
        .set_locale("zh-CN")
        .set_height_override(true)
        .set_half_leading(true)
        .set_height(1.5);
    text.add_font_feature("tnum", 1);
    for &(content, size, weight, color) in spans {
        text.set_font_size(size)
            .set_font_style(FontStyle::new(weight.into(), Width::NORMAL, Slant::Upright))
            .set_color(color);
        builder.push_style(&text).add_text(content).pop();
    }
    let mut result = builder.build();
    result.layout(width.max(1.));
    result
}

fn line(ui: &mut Ui<'_>, [x, y, w, h]: Bounds, spans: &[Span<'_>], align: TextAlign) {
    if w <= 0. || h <= 0. {
        return;
    }
    let text = paragraph(&ui.fonts, spans, w, 1, align);
    ui.paint(x, y, w, h, |canvas| {
        text.paint(canvas, (0., (h - text.height()) / 2.));
    });
}

fn center(ui: &mut Ui<'_>, bounds: Bounds, span: Span<'_>) {
    line(ui, bounds, &[span], TextAlign::Center);
}

fn shadow(ui: &mut Ui<'_>, [x, y, w, h]: Bounds, radius: f32, layers: &[(f32, f32, Color)]) {
    let pad = layers
        .iter()
        .map(|(dy, blur, _)| dy.abs() + blur * 1.5)
        .fold(0., f32::max);
    ui.paint(x - pad, y - pad, w + 2. * pad, h + 2. * pad, |canvas| {
        let canvas = AutoCanvasRestore::guard(canvas, true);
        let base = Rect::from_xywh(pad, pad, w, h);
        canvas.clip_rrect(
            RRect::new_rect_xy(base, radius, radius),
            ClipOp::Difference,
            true,
        );
        let mut paint = Paint::default();
        paint.set_anti_alias(true);
        for &(dy, blur, color) in layers.iter().rev() {
            paint.set_color(color).set_mask_filter(MaskFilter::blur(
                BlurStyle::Normal,
                blur * 0.5,
                true,
            ));
            canvas.draw_round_rect(Rect::from_xywh(pad, pad + dy, w, h), radius, radius, &paint);
        }
    });
}

fn theme_shadow(ui: &mut Ui<'_>, bounds: Bounds, radius: f32, large: bool) {
    let tint = if ui.p.dark {
        Color::BLACK
    } else {
        Color::new(0xff0f172a)
    };
    let [(y1, b1, a1), (y2, b2, a2)] = match (ui.p.dark, large) {
        (true, true) => [(20., 48., 0.58), (2., 6., 0.36)],
        (true, false) => [(8., 24., 0.44), (1., 2., 0.28)],
        (false, true) => [(20., 48., 0.14), (4., 12., 0.06)],
        (false, false) => [(8., 24., 0.08), (2., 6., 0.04)],
    };
    shadow(
        ui,
        bounds,
        radius,
        &[(y1, b1, alpha(tint, a1)), (y2, b2, alpha(tint, a2))],
    );
}

fn capsule(ui: &mut Ui<'_>, [x, y, w, h]: Bounds, fill: Color, border: f32) {
    ui.rect(x, y, w, h, h / 2., fill);
    if border > 0. {
        ui.border(x, y, w, h, h / 2., alpha(Color::WHITE, border));
    }
}

enum Edge {
    Header,
    Footer,
    Live,
    PipHeader,
    PipFooter,
}

fn shade(ui: &mut Ui<'_>, [x, y, w, h]: Bounds, height: f32, radius: f32, edge: Edge) {
    let top = matches!(edge, Edge::Header | Edge::PipHeader);
    let (start, mid, stop) = match edge {
        Edge::Header => (0.78, 0.24, 0.65),
        Edge::Footer => (0.84, 0.38, 0.55),
        Edge::Live => (0.84, 0.36, 0.56),
        Edge::PipHeader => (0.76, 0.38, 0.5),
        Edge::PipFooter => (0.84, 0.42, 0.5),
    };
    let height = height.min(h);
    let offset = if top { 0. } else { h - height };
    ui.paint(x, y + offset, w, height, |canvas| {
        let canvas = AutoCanvasRestore::guard(canvas, true);
        if radius > 0. {
            let bounds = Rect::from_xywh(0., -offset, w, h);
            canvas.clip_rrect(RRect::new_rect_xy(bounds, radius, radius), None, true);
        }
        let base = Color::from_rgb(10, 11, 14);
        let colors = [
            alpha(base, start).into(),
            alpha(base, mid).into(),
            base.with_a(0).into(),
        ];
        let positions = [0., stop, 1.];
        let gradient = Gradient::new(
            Colors::new(&colors, Some(&positions), TileMode::Clamp, None),
            Interpolation::default(),
        );
        let (from, to) = if top { (0., height) } else { (height, 0.) };
        let mut paint = Paint::default();
        paint.set_shader(shaders::linear_gradient(
            ((0., from), (0., to)),
            &gradient,
            None,
        ));
        canvas.draw_rect(Rect::from_xywh(0., 0., w, height), &paint);
    });
}

// Player-specific Lucide glyphs from @lucide/vue 1.41.0. License notices
// are in icons.rs. All other symbols go through the shared LIM icon layer.
fn icon(ui: &mut Ui<'_>, name: &str, x: f32, y: f32, size: f32, color: Color) {
    let path = match name {
        "next" | "prev" => {
            "M21 4v16 M6.029 4.285A2 2 0 0 0 3 6v12a2 2 0 0 0 3.029 1.715l9.997-5.998a2 2 0 0 0 .003-3.432z"
        }
        "queue" => {
            "M21 5H3 M10 12H3 M10 19H3 M15 12.003a1 1 0 0 1 1.517-.859l4.997 2.997a1 1 0 0 1 0 1.718l-4.997 2.997a1 1 0 0 1-1.517-.86z"
        }
        "cc" => "M7 15h4 M15 15h2 M7 11h2 M13 11h4",
        "comment" => {
            "M22 17a2 2 0 0 1-2 2H6.828a2 2 0 0 0-1.414.586l-2.202 2.202A.71.71 0 0 1 2 21.286V5a2 2 0 0 1 2-2h16a2 2 0 0 1 2 2z"
        }
        "comment-off" => {
            "M19 19H6.828a2 2 0 0 0-1.414.586l-2.202 2.202A.7.7 0 0 1 2 21.286V5a2 2 0 0 1 1.184-1.826 M2 2 22 22 M8.656 3H20a2 2 0 0 1 2 2v11.344"
        }
        "shrink" => "M14 10 21 3 M20 10h-6V4 M3 21l7-7 M4 14h6v6",
        "reload" => "M21 12a9 9 0 1 1-9-9c2.52 0 4.93 1 6.74 2.74L21 8 M21 3v5h-5",
        _ => return ui.icon(name, x, y, size, color),
    };
    ui.paint(x, y, size, size, |canvas| {
        let canvas = AutoCanvasRestore::guard(canvas, true);
        canvas.scale((size / 24., size / 24.));
        if name == "prev" {
            canvas.translate((24., 0.)).scale((-1., 1.));
        }
        let mut paint = Paint::default();
        paint
            .set_color(color)
            .set_anti_alias(true)
            .set_style(PaintStyle::Stroke)
            .set_stroke_width(1.5)
            .set_stroke_cap(PaintCap::Round)
            .set_stroke_join(PaintJoin::Round);
        if name == "cc" {
            canvas.draw_round_rect(Rect::from_xywh(3., 5., 18., 14.), 2., 2., &paint);
        }
        if let Some(path) = Path::from_svg(path) {
            canvas.draw_path(&path, &paint);
        }
    });
}

fn button(
    ui: &mut Ui<'_>,
    [x, y, w, h]: Bounds,
    name: &str,
    size: f32,
    color: Color,
    action: Action,
) {
    icon(
        ui,
        name,
        x + (w - size) / 2.,
        y + (h - size) / 2.,
        size,
        color,
    );
    if action != Action::None {
        ui.hit(x, y, w, h, action);
    }
}

/// Container queries use the current stage, including during expansion.
/// Only the 600px/380px media queries are relative to the whole window.
#[derive(Debug)]
struct VodLayout {
    pad: f32,
    gap: f32,
    top: f32,
    bottom: f32,
    timeline: f32,
    button: f32,
}

impl VodLayout {
    // Insets describe the window. The inline video usually ends far above
    // the Android gesture area, so only count the portion it overlaps.
    fn bottom_inset(window_height: f32, stage_bottom: f32, safe_bottom: f32) -> f32 {
        (safe_bottom - (window_height - stage_bottom).max(0.)).max(0.)
    }

    fn new(viewport: f32, stage: f32, safe_bottom: f32, pip: bool) -> Self {
        if pip {
            return Self {
                pad: 8.8,
                gap: 3.2,
                top: 21.6,
                bottom: 7.2,
                timeline: 28.,
                button: 36.,
            };
        }
        if viewport <= 380. {
            return Self {
                pad: 8.,
                gap: 1.6,
                top: 2.,
                bottom: 3.2,
                timeline: 21.6,
                button: 36.,
            };
        }
        let (pad, gap, top, bottom, button): (f32, f32, f32, f32, f32) = if stage <= 520. {
            (8., 1.6, 8., 5.6, 44.)
        } else if stage <= 860. {
            (12., 1.6, 40., 8., 38.)
        } else {
            (18., 3.2, 44., 10., 38.)
        };
        Self {
            pad,
            gap,
            top: if viewport <= 600. { 8. } else { top },
            bottom: bottom.max(safe_bottom),
            timeline: 36.,
            button,
        }
    }

    fn height(&self, pip: bool) -> f32 {
        // .timeline has a -4px bottom margin. Only PiP uses a grid gap.
        let gap = if pip { 1.6 } else { 0. };
        self.top + self.timeline - 4. + gap + self.button + self.bottom
    }
}

struct Stage<'a> {
    rect: Bounds,
    status: &'a Status,
    props: &'a Value,
    fullscreen: bool,
    pip: bool,
    radius: f32,
}

pub fn render(
    ui: &mut Ui<'_>,
    rect: [f32; 4],
    status: &crate::playback::Status,
    title: &str,
    fullscreen: bool,
    visible: bool,
) {
    let [x, y, w, h] = rect;
    if w <= 0. || h <= 0. {
        return;
    }
    let route = ui.route;
    let props = &route.params["playerUi"];
    let pip = props["desktopMini"] == true && !status.live;
    let stage = Stage {
        rect,
        status,
        props,
        fullscreen,
        pip,
        radius: if fullscreen || pip {
            0.
        } else if status.live {
            if ui.w <= 999. { 0. } else { 12. }
        } else if ui.w <= 750. {
            4.
        } else {
            12.
        },
    };
    // The surface stays interactive while the chrome is hidden. All specific
    // controls are registered afterwards, so they win over this hit target.
    ui.hit(x, y, w, h, run("player.controls"));
    let error = status.error.as_deref().filter(|s| !s.is_empty());
    // The host attaches "sidebar" only while Modal::Drawer is open. Its
    // boolean selects split (true) or overlay (false) presentation.
    let drawer_open = props["sidebar"].is_boolean();
    let shown = visible
        || paused(status)
        || drawer_open
        || (!status.live && (status.loading || error.is_some()));
    if (!status.live || fullscreen) && !status.audio_only && props["audioFocusMode"] != true {
        let brightness = props["stageBrightness"].as_f64().unwrap_or(1.) as f32;
        if brightness < 0.999 {
            ui.rect(
                x,
                y,
                w,
                h,
                stage.radius,
                alpha(Color::BLACK, (1. - brightness).clamp(0., 1.) * 0.78),
            );
        }
    }
    if shown && !status.live && props["boostActive"] != true && (fullscreen || !drawer_open) {
        stage.header(ui, title);
    }
    if let Some(message) = error {
        stage.error(ui, message);
        if status.live {
            return;
        }
    } else if status.loading {
        stage.spinner(ui);
    } else if !status.live && paused(status) && !drawer_open {
        let (d, lift) = if h <= 240. { (48., 8.8) } else { (60., 0.) };
        let left = x + (w - d) / 2.;
        let top = y + (h - d) / 2. - lift;
        let bounds = [left, top, d, d];
        theme_shadow(ui, bounds, d / 2., false);
        capsule(ui, bounds, alpha(BASE, 0.68), 0.16);
        ui.icon(
            "play",
            left + (d - 24.) / 2. + 1.,
            top + (d - 24.) / 2.,
            24.,
            INK,
        );
        ui.hit(left, top, d, d, run("player.toggle"));
    }
    stage.hud(ui);
    if !status.live && !pip {
        stage.auto_next(ui);
    }
    if shown {
        if status.live {
            stage.live_bar(ui);
        } else {
            stage.vod_bar(ui);
        }
    }
}

impl Stage<'_> {
    fn header(&self, ui: &mut Ui<'_>, title: &str) {
        let [x, y, w, _] = self.rect;
        let p = self.props;
        if self.pip {
            shade(ui, self.rect, 63.2, 0., Edge::PipHeader);
            line(
                ui,
                [x + 8.8, y + 7.2, w - 59.2, 36.],
                &[(title, 12., 500, alpha(INK, 0.9))],
                TextAlign::Left,
            );
            button(
                ui,
                [x + w - 44.8, y + 7.2, 36., 36.],
                "expand",
                16.,
                INK,
                run("player.pip"),
            );
            return;
        }
        let sleep = p["sleepLabel"].as_str().unwrap_or_default();
        let pip = p["pipSupported"] == true;
        let loop_a = p["loopA"].as_u64();
        let loop_b = p["loopB"].as_u64();
        let back = if w <= 520. { 44. } else { 38. };
        let row_h: f32 = if self.fullscreen { back } else { 0. };
        let row_h = if loop_a.is_some() {
            row_h.max(if self.fullscreen { 42. } else { 38. })
        } else {
            row_h.max(36.)
        };
        let (pad, top) = if self.fullscreen {
            (16., 12.)
        } else {
            (12., 10.4)
        };
        let cy = y + top + row_h / 2.;
        let mut right = x + w - pad;
        if self.fullscreen {
            shade(ui, self.rect, top + row_h + 32., 0., Edge::Header);
            button(
                ui,
                [x + pad, cy - back / 2., back, back],
                "back",
                18.,
                INK,
                Action::Back,
            );
        }
        if pip {
            let bounds = [right - 36., cy - 18., 36., 36.];
            capsule(ui, bounds, alpha(BASE, 0.58), 0.14);
            button(ui, bounds, "pip", 18., alpha(INK, 0.92), run("player.pip"));
            right -= 44.;
        }
        if !sleep.is_empty() {
            let label = if w <= 480. && p["sleepMode"] == "end-of-track" {
                "终"
            } else {
                sleep
            };
            let tw = ui.measure(label, 12., false) + 45.2;
            let sx = right - tw;
            capsule(ui, [sx, cy - 18., tw, 36.], alpha(BASE, 0.66), 0.14);
            ui.icon("history", sx + 13., cy - 6.8, 13.6, INK);
            center(
                ui,
                [sx + 32.2, cy - 18., tw - 45.2, 36.],
                (label, 12., 500, INK),
            );
            ui.hit(sx, cy - 18., tw, 36., run("player.sleep"));
            right -= tw + 8.;
        }
        if let Some(a) = loop_a {
            let count = p["loopCount"].as_u64().unwrap_or(0);
            let mut label = match (loop_b, w <= 480.) {
                (None, true) => "A".into(),
                (None, false) => format!("A {} – …", clock(a)),
                (Some(_), true) => "A-B".into(),
                (Some(b), false) => format!("A-B {}–{}", clock(a), clock(b)),
            };
            if loop_b.is_some() && count > 0 {
                label.push_str(&format!(" · ×{count}"));
            }
            let d = if self.fullscreen { 40. } else { 36. };
            let mw = ui.measure(&label, 12., false) + 22.4;
            let sx = right - mw - d - 2.;
            capsule(
                ui,
                [sx, cy - d / 2. - 1., mw + d + 2., d + 2.],
                alpha(BASE, 0.72),
                0.14,
            );
            center(ui, [sx + 1.8, cy - d / 2., mw, d], (&label, 12., 500, INK));
            ui.hit(sx + 1., cy - d / 2., mw, d, more("loop"));
            ui.rect(
                right - d - 1.,
                cy - d / 2.,
                1.,
                d,
                0.,
                alpha(Color::WHITE, 0.12),
            );
            button(
                ui,
                [right - d - 1., cy - d / 2., d, d],
                "close",
                13.6,
                alpha(INK, 0.74),
                run("player.clearLoop"),
            );
            right = sx - 8.;
        }
        if self.fullscreen {
            let left = x + pad + back + 8.;
            let size = if w <= 860. { 13. } else { 14. };
            line(
                ui,
                [left, cy - row_h / 2., right - left, row_h],
                &[(title, size, 500, alpha(INK, 0.92))],
                TextAlign::Left,
            );
        }
    }

    fn vod_bar(&self, ui: &mut Ui<'_>) {
        let [x, y, w, h] = self.rect;
        let p = self.props;
        let s = self.status;
        let l = VodLayout::new(
            ui.w,
            w,
            VodLayout::bottom_inset(ui.h, y + h, p["safeBottom"].as_f64().unwrap_or(0.) as f32),
            self.pip,
        );
        let d = l.button;
        let bounds_h = l.height(self.pip);
        let top = y + h - bounds_h;
        let row = y + h - l.bottom - d;
        let edge = if self.pip {
            Edge::PipFooter
        } else {
            Edge::Footer
        };
        shade(ui, self.rect, bounds_h, self.radius, edge);
        let mut left = x + l.pad;
        let mut right = x + w - l.pad;
        let duration = s.duration_ms;
        let draft = p["scrubMs"]
            .as_u64()
            .filter(|_| duration > 0)
            .map(|ms| ms.min(duration));
        let playhead = Playhead::new(s, draft);
        self.timeline(
            ui,
            [left, top + l.top, right - left, l.timeline],
            playhead,
            draft,
        );
        let step = d + l.gap;
        let size = if self.pip { 16. } else { 18. };
        if !self.pip && w > 860. && p["canPrev"] == true {
            button(ui, [left, row, d, d], "prev", size, INK, run("player.prev"));
            left += step;
        }
        button(
            ui,
            [left, row, d, d],
            toggle_icon(s),
            size,
            INK,
            run("player.toggle"),
        );
        left += step;
        if (self.pip || w > 860.) && p["canNext"] == true {
            button(ui, [left, row, d, d], "next", size, INK, run("player.next"));
            left += step;
        }
        if self.pip {
            right -= d;
            button(
                ui,
                [right, row, d, d],
                volume_icon(s.volume),
                size,
                INK,
                run("player.volume"),
            );
            left += 4.;
        } else {
            right -= d;
            let expand = if self.fullscreen { "shrink" } else { "expand" };
            button(
                ui,
                [right, row, d, d],
                expand,
                size,
                INK,
                run("player.fullscreen"),
            );
            right -= step;
            button(
                ui,
                [right, row, d, d],
                "more",
                size,
                INK,
                run("player.more"),
            );
            let cc = ui.settings["showSubtitles"] == true;
            let active = cc && p["subtitleActive"] == true;
            if active
                || p["activePluginCount"].as_u64().unwrap_or(0) > 0
                || (p["loopA"].is_number() && p["loopB"].is_number())
                || sleep_active(p)
            {
                ui.rect(right + d - 12.2, row + 7.2, 5., 5., 2.5, ui.p.accent);
            }
            if cc && w > 639. {
                right -= step;
                button(
                    ui,
                    [right, row, d, d],
                    "cc",
                    size,
                    alpha(INK, if active { 1. } else { 0.72 }),
                    run("player.subtitles"),
                );
                if active {
                    ui.rect(right + d * 0.32, row + d - 6.8, d * 0.36, 2., 1., INK);
                }
            }
            if ui.settings["showDanmaku"] == true {
                right -= step;
                self.comments_button(ui, [right, row, d, d], size);
            }
            if w > 520. {
                let slider = if w > 860. { 72. } else { 0. };
                right -= l.gap + volume_width(d, slider);
                self.volume(ui, right, row, d, slider);
            }
            left += 6.4;
        }
        playhead.label(
            ui,
            [left, row, right - left - l.gap, d],
            w > 319. || self.pip,
            self.pip,
        );
    }

    fn comments_button(&self, ui: &mut Ui<'_>, bounds: Bounds, size: f32) {
        let enabled = self.props["danmakuEnabled"]
            .as_bool()
            .unwrap_or(ui.settings["danmaku"]["enabled"] != false);
        let icon = if enabled || self.status.live {
            "comment"
        } else {
            "comment-off"
        };
        let opacity = if enabled {
            1.
        } else if self.status.live {
            0.52
        } else {
            0.58
        };
        button(
            ui,
            bounds,
            icon,
            size,
            alpha(INK, opacity),
            run("player.danmaku"),
        );
    }

    fn volume(&self, ui: &mut Ui<'_>, x: f32, y: f32, d: f32, slider: f32) {
        let live = self.status.live;
        let v = self.status.volume.clamp(0., 1.);
        let size = if live { 16.8 } else { 18. };
        button(
            ui,
            [x, y, d, d],
            volume_icon(v),
            size,
            INK,
            run("player.volume"),
        );
        if slider <= 0. {
            return;
        }
        let sx = x + d + 4.;
        let cy = y + d / 2.;
        let thumb = if live { 11.2 } else { 11. };
        ui.rect(sx, cy - 1.5, slider, 3., 1.5, alpha(Color::WHITE, 0.24));
        if v > 0. {
            ui.rect(
                sx,
                cy - 1.5,
                slider * (v * 100.).round() / 100.,
                3.,
                1.5,
                INK,
            );
        }
        let tx = sx + (slider - thumb) * v;
        let ty = cy - thumb / 2. - if live { 0.06 } else { 0. };
        shadow(
            ui,
            [tx, ty, thumb, thumb],
            thumb / 2.,
            &[(1., 3., alpha(Color::BLACK, if live { 0.4 } else { 0.45 }))],
        );
        ui.rect(tx, ty, thumb, thumb, thumb / 2., INK);
        // Native hit nodes mirror the range input's 0.05 increments. The
        // center of the thumb travels between the two end radii.
        let mut start = sx;
        for step in 0..=20 {
            let end = if step == 20 {
                sx + slider
            } else {
                sx + thumb / 2. + (slider - thumb) * (step as f32 + 0.5) / 20.
            };
            ui.hit(
                start,
                cy - 12.,
                end - start,
                24.,
                Action::Run("player.volume", json!(step as f64 / 20.)),
            );
            start = end;
        }
    }

    fn timeline(
        &self,
        ui: &mut Ui<'_>,
        [x, y, w, h]: Bounds,
        playhead: Playhead,
        draft: Option<u64>,
    ) {
        if w <= 0. {
            return;
        }
        let p = self.props;
        let duration = self.status.duration_ms;
        let active = draft
            .or_else(|| p["hoverMs"].as_u64())
            .filter(|_| duration > 0);
        let height = if active.is_some() { 5. } else { 3. };
        let cy = y + h / 2.;
        let top = cy - height / 2.;
        let buffered = progress_ratio(p["bufferedMs"].as_u64().unwrap_or(0), duration);
        ui.rect(x, top, w, height, height / 2., alpha(Color::WHITE, 0.22));
        if buffered > 0. {
            ui.rect(
                x,
                top,
                w * buffered,
                height,
                height / 2.,
                alpha(Color::WHITE, 0.34),
            );
        }
        // Keep the fill under the static chapter and loop marks. Mount it at
        // zero too, so a newly started video can advance without a rebuild.
        if duration > 0 {
            let paint = crate::scene::fill(INK);
            playhead.rail(ui, [x, top, w, height], move |canvas, ratio| {
                if ratio > 0. {
                    canvas.draw_round_rect(
                        Rect::from_wh(w * ratio, height),
                        height / 2.,
                        height / 2.,
                        &paint,
                    );
                }
            });
        }
        if !self.pip && duration > 0 {
            let mut chapter = "";
            if ui.settings["showVideoChapters"] == true
                && let Some(chapters) = p["chapters"].as_array()
            {
                for ch in chapters {
                    let Some(start) = ch["fromMs"].as_u64() else {
                        continue;
                    };
                    if active.is_some_and(|ms| {
                        ms >= start && ms < ch["toMs"].as_u64().unwrap_or(u64::MAX)
                    }) {
                        chapter = ch["title"].as_str().unwrap_or("");
                    }
                    if start > 0 && start < duration {
                        let tick = progress_ratio(start, duration).clamp(0.005, 0.995);
                        ui.rect(
                            x + w * tick - 0.75,
                            cy - 3.6,
                            1.5,
                            7.2,
                            1.,
                            alpha(BASE, 0.72),
                        );
                    }
                }
            }
            let marker = |key: &str| p[key].as_u64().map(|ms| progress_ratio(ms, duration) * w);
            let (a, b) = (marker("loopA"), marker("loopB"));
            if let (Some(from), Some(to)) = (a, b) {
                ui.rect(
                    x + from,
                    top - 1.,
                    (to - from).max(w * 0.005),
                    height + 2.,
                    (height + 2.) / 2.,
                    alpha(CTA, 0.68),
                );
            }
            for (pos, label) in [(a, "A"), (b, "B")] {
                let Some(offset) = pos else { continue };
                let mw = ui.measure(label, 10.4, true) + 9.6;
                let left = x + offset - mw / 2.;
                ui.rect(left, top - 19.2, mw, 14.04, 4., CTA);
                center(ui, [left, top - 19.2, mw, 14.04], (label, 10.4, 700, BASE));
            }
            if let Some(ms) = active {
                let ms = ms.min(duration);
                let mut label = clock(ms);
                if !chapter.is_empty() {
                    label.push_str(&format!(" · {chapter}"));
                }
                // A ready thumbnail is one cropped videoshot tile. A missing or
                // still-loading sheet keeps the timestamp usable immediately.
                let tile = p["scrubThumbUrl"].as_str().filter(|url| !url.is_empty());
                let (frame_w, frame_h) = if self.rect[2] <= 600. {
                    (128., 72.)
                } else {
                    (160., 90.)
                };
                let offset = (w / 2.).min(if tile.is_some() {
                    frame_w / 2. + 12.
                } else {
                    56.
                });
                let cx = x + (progress_ratio(ms, duration) * w).clamp(offset, w - offset);
                let text_limit = if ui.w <= 600. { 128. } else { 160. };
                let (tw, th, inset) = if tile.is_some() {
                    (frame_w + 10., frame_h + 32.6, 9.)
                } else {
                    (
                        ((ui.measure(&label, 12., false) + 8.).min(text_limit) + 22.8)
                            .min(w * 0.78),
                        27.8,
                        15.4,
                    )
                };
                let px = cx - tw / 2.;
                let py = y - 8. - th;
                let bounds = [px, py, tw, th];
                theme_shadow(ui, bounds, 10., true);
                ui.rect(px, py, tw, th, 10., alpha(HUD, 0.94));
                ui.border(px, py, tw, th, 10., alpha(Color::WHITE, 0.16));
                if let Some(url) = tile {
                    ui.image(url, px + 5., py + 5., frame_w, frame_h, 7.);
                }
                center(
                    ui,
                    [px + inset, py + th - 22.8, tw - 2. * inset, 16.2],
                    (&label, 12., 500, INK),
                );
            }
        }
        if active.is_some() || coarse(p) {
            playhead.thumb(ui, x, cy, w);
        }
        if duration > 0 && self.status.error.is_none() {
            ui.hit(x, y, w, h, run("player.scrub"));
        }
    }

    fn spinner(&self, ui: &mut Ui<'_>) {
        let [x, y, w, h] = self.rect;
        let live = self.status.live;
        let reason = if live {
            ""
        } else {
            self.props["waitReason"].as_str().unwrap_or("")
        };
        let d = if live { 22.4 } else { 24. };
        let top = y + (h - d) / 2. - if reason.is_empty() { 0. } else { 17.3 };
        self.ring(
            ui,
            x + (w - d) / 2.,
            top,
            d,
            2.,
            if live { INK } else { alpha(INK, 0.82) },
        );
        if !reason.is_empty() {
            center(
                ui,
                [x, top + d + 13.6, w, 21.],
                (reason, 14., 400, alpha(INK, 0.84)),
            );
        }
    }

    fn ring(&self, ui: &mut Ui<'_>, x: f32, y: f32, d: f32, stroke: f32, color: Color) {
        let rotation = if self.props["reducedMotion"] == true {
            0.
        } else {
            (seconds() % 0.96 / 0.96 * 360.) as f32
        };
        ui.paint(x, y, d, d, |canvas| {
            let mut paint = Paint::default();
            paint
                .set_anti_alias(true)
                .set_style(PaintStyle::Stroke)
                .set_stroke_width(stroke)
                .set_color(color);
            let rect = Rect::from_xywh(stroke / 2., stroke / 2., d - stroke, d - stroke);
            canvas.draw_arc(rect, 45. + rotation, 270., false, &paint);
        });
    }

    fn error(&self, ui: &mut Ui<'_>, message: &str) {
        let [x, y, w, h] = self.rect;
        let s = self.status;
        let small = s.live && ui.w <= 480.;
        let padding = if small { 16. } else { 24. };
        let gap = if small {
            10.
        } else if s.live {
            14.4
        } else {
            13.6
        };
        ui.rect(
            x,
            y,
            w,
            h,
            self.radius,
            alpha(BASE, if s.live { 0.90 } else { 0.84 }),
        );
        let mut action = run("player.retry");
        let mut primary = if s.live {
            String::from("刷新流")
        } else {
            String::from("重试")
        };
        let alternate = s.live && s.lines.len() > 1;
        if alternate {
            let index = (s.line.saturating_add(1)) % s.lines.len();
            primary = format!("切换至{}", live_line(&s.lines, index));
            action = Action::Run("player.line", json!(index));
        }
        let available = (w - padding * 2.).max(1.);
        let secondary_w = if alternate {
            ui.measure("刷新流", 13., false) + 34.
        } else {
            0.
        };
        let primary_w = (ui.measure(&primary, 13., false) + 36.).min(available);
        let wrap = alternate && primary_w + secondary_w + 10. > available;
        let actions_h = if wrap { 86. } else { 38. };
        let max_lines = ((h - 2. * padding - actions_h - gap) / 21.).floor().max(1.) as usize;
        let text = paragraph(
            &ui.fonts,
            &[(message, 14., 400, INK)],
            available,
            max_lines,
            TextAlign::Center,
        );
        let top = y + (h - actions_h - gap - text.height()) / 2.;
        ui.paint(x + padding, top, available, text.height(), |canvas| {
            text.paint(canvas, (0., 0.))
        });
        let left = x
            + (w - primary_w
                - if alternate && !wrap {
                    secondary_w + 10.
                } else {
                    0.
                })
                / 2.;
        let row = top + text.height() + gap;
        let bounds = [left, row, primary_w, 38.];
        capsule(ui, bounds, CTA, 0.);
        center(ui, bounds, (&primary, 13., 550, BASE));
        ui.hit(left, row, primary_w, 38., action);
        if alternate {
            let (sx, sy) = if wrap {
                (x + (w - secondary_w) / 2., row + 48.)
            } else {
                (left + primary_w + 10., row)
            };
            let bounds = [sx, sy, secondary_w, 38.];
            capsule(ui, bounds, alpha(Color::WHITE, 0.08), 0.16);
            center(ui, bounds, ("刷新流", 13., 500, INK));
            ui.hit(sx, sy, secondary_w, 38., run("player.retry"));
        }
        if s.live && self.fullscreen {
            let d = if ui.w <= 600. || coarse(self.props) {
                44.
            } else {
                40.
            };
            let bw = 54. + ui.measure("退出全屏", 13., false);
            let sx = x + (self.props["safeLeft"].as_f64().unwrap_or(0.) as f32).max(12.);
            let sy = y + (self.props["safeTop"].as_f64().unwrap_or(0.) as f32).max(12.);
            let bounds = [sx, sy, bw, d];
            shadow(ui, bounds, d / 2., &[(6., 20., alpha(Color::BLACK, 0.38))]);
            capsule(ui, bounds, alpha(PANEL, 0.88), 0.18);
            ui.icon(
                "exit-fullscreen",
                sx + 16.2,
                sy + (d - 15.2) / 2.,
                15.2,
                INK,
            );
            center(
                ui,
                [sx + 37.8, sy, bw - 54., d],
                ("退出全屏", 13., 500, INK),
            );
            ui.hit(sx, sy, bw, d, run("player.fullscreen"));
        }
    }

    fn live_bar(&self, ui: &mut Ui<'_>) {
        let [x, y, w, h] = self.rect;
        let p = self.props;
        let s = self.status;
        let tiny = ui.w <= 380.;
        let narrow = ui.w <= 480.;
        let touch = ui.w <= 600. || coarse(p);
        let pad = if tiny {
            5.6
        } else if narrow {
            7.2
        } else {
            12.
        };
        let gap = if tiny { 2. } else { 4. };
        let d = if touch && !tiny { 44. } else { 36. };
        let bottom = if narrow { 5.6 } else { 8. };
        let top = if narrow { 24. } else { 32. };
        let row = y + h - bottom - d;
        let cy = row + d / 2.;
        let step = gap + d;
        shade(ui, self.rect, top + d + bottom, self.radius, Edge::Live);
        button(
            ui,
            [x + pad, row, d, d],
            toggle_icon(s),
            16.8,
            INK,
            run("player.toggle"),
        );
        button(
            ui,
            [x + pad + step, row, d, d],
            "reload",
            16.8,
            INK,
            run("player.retry"),
        );

        let label_x = x + pad + 2. * step + 4.;
        let label_w = 34. + ui.measure("直播中", 12., false);
        if !tiny {
            capsule(
                ui,
                [label_x, cy - 13., label_w, 26.],
                alpha(BASE, 0.64),
                0.12,
            );
            let dot = if ui.p.dark {
                Color::new(0xfffb5a7a)
            } else {
                Color::new(0xffdc3545)
            };
            let opacity = if p["reducedMotion"] == true {
                1.
            } else {
                1. - 0.55 * pulse(2.2, [0.42, 0., 0.58, 1.])
            };
            ui.rect(label_x + 11., cy - 3., 6., 6., 3., alpha(dot, opacity));
            center(
                ui,
                [label_x + 23., cy - 13., label_w - 34., 26.],
                ("直播中", 12., 550, INK),
            );
        }
        let quality = p["qualityLabel"]
            .as_str()
            .map(str::trim)
            .filter(|label| !label.is_empty())
            .unwrap_or_else(|| live_quality(s.quality));
        let line_name = live_line(&s.lines, s.line);
        let pad_x = if tiny {
            8.
        } else if narrow {
            9.6
        } else if touch {
            12.
        } else {
            10.4
        };
        let text_h = if touch { 36. } else { 28. };
        let size = if tiny { 11.52 } else { 12. };
        let switches = [
            (s.lines.len() > 1, line_name.as_ref(), "line"),
            (!s.qualities.is_empty(), quality, "quality"),
        ]
        .map(|(show, label, menu)| {
            show.then(|| {
                (
                    label,
                    menu,
                    ui.measure(label, size, false) + 2. * pad_x + 2.,
                )
            })
        });
        let dm = ui.settings["showDanmaku"] == true;
        let slider = if touch { 0. } else { 68. };
        let volume = volume_width(d, slider);
        let left_w = d + step + if tiny { 0. } else { gap + 4. + label_w };
        let right_w = volume
            + step
            + switches
                .iter()
                .flatten()
                .map(|(_, _, bw)| bw + gap)
                .sum::<f32>()
            + if dm { step } else { 0. };
        let group_gap = if tiny {
            2.
        } else if narrow {
            3.2
        } else {
            8.
        };
        let mut right = x + pad + live_right_offset(w - 2. * pad, group_gap, left_w, right_w);
        self.volume(ui, right, row, d, slider);
        right += volume + gap;
        if dm {
            self.comments_button(ui, [right, row, d, d], 16.8);
            right += step;
        }
        for (label, menu, width) in switches.into_iter().flatten() {
            let bounds = [right, cy - text_h / 2., width, text_h];
            capsule(ui, bounds, alpha(BASE, 0.62), 0.14);
            center(ui, bounds, (label, size, 500, INK));
            ui.hit(right, cy - text_h / 2., width, text_h, more(menu));
            right += width + gap;
        }
        let fs = if self.fullscreen {
            "exit-fullscreen"
        } else {
            "fullscreen"
        };
        button(
            ui,
            [right, row, d, d],
            fs,
            16.8,
            INK,
            run("player.fullscreen"),
        );
    }

    fn auto_next(&self, ui: &mut Ui<'_>) {
        let p = self.props;
        let (Some(title), Some(seconds)) = (
            p["autoNextTarget"]["title"].as_str(),
            p["autoNextSeconds"].as_u64(),
        ) else {
            return;
        };
        if seconds == 0 {
            return;
        }
        let [x, y, w, h] = self.rect;
        let text = format!("即将播放：{title} ({seconds}s)");
        let play = ui.measure("立即播放", 12., false) + 27.6;
        let cancel = ui.measure("取消", 12., false) + 27.6;
        let fixed = 42.8 + play + cancel;
        let width = (fixed + ui.measure(&text, 13., false)).min(w - 36.);
        if width < fixed {
            return;
        }
        let sx = x + w - width - 18.;
        let sy = y + h - 140.;
        theme_shadow(ui, [sx, sy, width, 52.], 12., true);
        ui.rect(sx, sy, width, 52., 12., alpha(PANEL, 0.95));
        ui.border(sx, sy, width, 52., 12., alpha(Color::WHITE, 0.14));
        line(
            ui,
            [sx + 15.4, sy + 9., width - fixed, 34.],
            &[(&text, 13., 400, INK)],
            TextAlign::Left,
        );
        let mut left = sx + width - 11.4 - cancel - 8. - play;
        for (label, bw, action, primary) in [
            ("立即播放", play, "player.confirmAutoNext", true),
            ("取消", cancel, "player.cancelAutoNext", false),
        ] {
            let bounds = [left, sy + 9., bw, 34.];
            capsule(
                ui,
                bounds,
                if primary {
                    CTA
                } else {
                    alpha(Color::WHITE, 0.08)
                },
                if primary { 0. } else { 0.16 },
            );
            center(
                ui,
                bounds,
                (label, 12., 500, if primary { BASE } else { INK }),
            );
            ui.hit(left, sy + 9., bw, 34., run(action));
            left += bw + 8.;
        }
    }

    fn live_notice(&self, ui: &mut Ui<'_>, notice: &str) {
        let [x, y, w, _] = self.rect;
        let switching = self.props["autoSwitching"] == true;
        let (offset, inset, size, height) = if ui.w <= 380. {
            (8., 11.4, 11.2, 25.12)
        } else {
            (12., 14.6, 12., 29.4)
        };
        let reserve = if switching { 19.2 } else { 0. };
        let width = (2. * inset + reserve + ui.measure(notice, size, false)).min(w - 32.);
        let left = x + (w - width) / 2.;
        let top = y + offset;
        let bounds = [left, top, width, height];
        shadow(
            ui,
            bounds,
            height / 2.,
            &[(6., 18., alpha(Color::BLACK, 0.36))],
        );
        capsule(ui, bounds, alpha(PANEL, 0.86), 0.12);
        if switching {
            self.ring(
                ui,
                left + inset,
                top + height / 2. - 6.,
                12.,
                1.5,
                Color::new(0xffb4b8c2),
            );
        }
        center(
            ui,
            [
                left + inset + reserve,
                top,
                width - 2. * inset - reserve,
                height,
            ],
            (notice, size, 500, INK),
        );
    }

    fn hud(&self, ui: &mut Ui<'_>) {
        let [x, y, w, h] = self.rect;
        let p = self.props;
        let boost = p["boostActive"] == true && !self.status.live;
        let toast = p["hudToast"].as_str().unwrap_or("");
        let cx = x + w / 2.;
        if self.status.live
            && let Some(notice) = p["autoSwitchNotice"].as_str().filter(|n| !n.is_empty())
        {
            self.live_notice(ui, notice);
        } else if boost || !toast.is_empty() {
            let label = if boost { "2.0× 快进中" } else { toast };
            let safe = p["safeTop"].as_f64().unwrap_or(0.) as f32;
            let top = y + safe.max(if boost { 13.6 } else { 16. });
            let inset = if boost { 14.6 } else { 15.4 };
            let extra = if boost {
                ui.measure("▸▸", 13., true) + 5.6
            } else {
                0.
            };
            let width = (ui.measure(label, 13., boost) + inset * 2. + extra).min(w - 24.);
            let bounds = [cx - width / 2., top, width, 32.7];
            theme_shadow(ui, bounds, 16.35, false);
            capsule(ui, bounds, alpha(HUD, 0.88), 0.14);
            let left = bounds[0] + inset;
            if boost {
                let opacity = if p["reducedMotion"] == true {
                    0.9
                } else {
                    0.55 + 0.45 * pulse(0.9, [0.42, 0., 0.58, 1.])
                };
                center(
                    ui,
                    [left, top, extra - 5.6, 32.7],
                    ("▸▸", 13., 550, alpha(INK, opacity)),
                );
            }
            center(
                ui,
                [left + extra, top, width - 2. * inset - extra, 32.7],
                (label, 13., if boost { 550 } else { 500 }, INK),
            );
        }
        if boost {
            return;
        }
        let gesture = &p["gestureHud"];
        let cy = y + if self.status.live || h > 259. {
            (h * 0.3).max(56.)
        } else if h <= 195. {
            h * 0.38
        } else {
            h * 0.4
        };
        match gesture["mode"].as_str() {
            Some("seek") if !self.status.live => {
                let duration = self.status.duration_ms;
                let target = gesture["targetMs"].as_u64().unwrap_or(0).min(duration);
                let delta = delta_clock(gesture["deltaMs"].as_i64().unwrap_or(0));
                let current = gesture_clock(target);
                let total = format!(" / {}", gesture_clock(duration));
                let time_w = ui.measure(&current, 13., true) + ui.measure(&total, 12., false);
                let spans = [
                    (current.as_str(), 13., 600, INK),
                    (total.as_str(), 12., 500, alpha(INK, 0.62)),
                ];
                if let Some(url) = gesture["thumbUrl"].as_str().filter(|url| !url.is_empty()) {
                    // In the shortest embedded stage the compact metadata
                    // remains visible with the thumbnail itself suppressed.
                    let (fw, fh, r) = if h <= 259. {
                        (112., 63., 6.)
                    } else {
                        (160., 90., 8.)
                    };
                    let (pad, height, min_w) = if h <= 195. {
                        (14.6, 35.9, 156.)
                    } else {
                        (13.4, fh + 43.9, fw + 14.)
                    };
                    let delta_w = ui.measure(&delta, 12., true);
                    let width = (2. * pad + time_w + 12. + delta_w).max(min_w);
                    let left = cx - width / 2.;
                    let top = cy - height / 2.;
                    hud_panel(ui, [left, top, width, height], false);
                    if h > 195. {
                        ui.image(url, left + 7., top + 7., fw, fh, r);
                        ui.border(left + 7., top + 7., fw, fh, r, alpha(Color::WHITE, 0.08));
                    }
                    let row = top + if h <= 195. { 8.2 } else { fh + 14.2 };
                    line(
                        ui,
                        [left + pad, row, width - 2. * pad - delta_w - 12., 19.5],
                        &spans,
                        TextAlign::Left,
                    );
                    line(
                        ui,
                        [left + pad, row, width - 2. * pad, 19.5],
                        &[(&delta, 12., 600, alpha(INK, 0.88))],
                        TextAlign::Right,
                    );
                    return;
                }
                let width = (34. + time_w).max(168.);
                let left = cx - width / 2.;
                let top = cy - 74.45 / 2.;
                hud_panel(ui, [left, top, width, 74.45], false);
                center(
                    ui,
                    [left, top + 10.6, width, 18.75],
                    (&delta, 15., 650, INK),
                );
                line(
                    ui,
                    [left, top + 32.55, width, 19.5],
                    &spans,
                    TextAlign::Center,
                );
                meter(
                    ui,
                    [left + 17., top + 60.85, width - 34., 3.],
                    progress_ratio(target, duration),
                    0.16,
                    CTA,
                );
            }
            Some(mode @ ("volume" | "brightness")) if self.fullscreen => {
                let live = self.status.live;
                let level = gesture["value"].as_f64().unwrap_or(0.).clamp(0., 1.) as f32;
                let icon = if mode == "brightness" {
                    "sun"
                } else {
                    volume_icon(level)
                };
                let (width, height, gap, text_w) = if live {
                    (152., 40.72, 10., 40.)
                } else {
                    (194., 44., 10.4, 38.4)
                };
                let left = cx - width / 2.;
                let top = cy - height / 2.;
                hud_panel(ui, [left, top, width, height], live);
                ui.icon(icon, left + 15.4, cy - 8., 16., INK);
                let track = width - 30.8 - 16. - 2. * gap - text_w;
                meter(
                    ui,
                    [left + 31.4 + gap, cy - 2., track, 4.],
                    level,
                    if live { 0.2 } else { 0.18 },
                    if live { INK } else { CTA },
                );
                let label = format!("{}%", (level * 100.).round() as u32);
                line(
                    ui,
                    [left + width - 15.4 - text_w, top, text_w, height],
                    &[(&label, 12.48, if live { 400 } else { 600 }, INK)],
                    TextAlign::Right,
                );
            }
            _ => {}
        }
    }
}

fn hud_panel(ui: &mut Ui<'_>, bounds: Bounds, live: bool) {
    let [x, y, w, h] = bounds;
    let layers = [
        (12., 32., alpha(Color::BLACK, 0.48)),
        (2., 6., alpha(Color::BLACK, 0.32)),
    ];
    shadow(ui, bounds, 12., if live { &layers[..1] } else { &layers });
    ui.rect(x, y, w, h, 12., alpha(PANEL, 0.88));
    ui.border(x, y, w, h, 12., alpha(Color::WHITE, 0.12));
}

fn meter(ui: &mut Ui<'_>, [x, y, w, h]: Bounds, ratio: f32, opacity: f32, fill: Color) {
    ui.rect(x, y, w, h, h / 2., alpha(Color::WHITE, opacity));
    if ratio > 0. {
        ui.rect(x, y, w * ratio, h, h / 2., fill);
    }
}

// The two LiveRoomView groups have min-width:0 and proportional flex shrink,
// while their individual buttons keep the CSS minimum touch dimensions.
fn live_right_offset(inner: f32, gap: f32, left: f32, right: f32) -> f32 {
    let scale = ((inner - gap) / (left + right)).clamp(0., 1.);
    inner - scale * right
}

pub(crate) fn live_line(lines: &[String], index: usize) -> Cow<'_, str> {
    match lines.get(index).map(|line| line.trim()) {
        Some("" | "线路") => format!("线路 {}", index + 1).into(),
        Some(label) => label.into(),
        None => "—".into(),
    }
}

pub(crate) fn live_quality(qn: u32) -> &'static str {
    match qn {
        10_000 | 0 => "原画",
        400 => "蓝光",
        250 => "超清",
        150 => "高清",
        80 => "流畅",
        _ => "默认",
    }
}

fn volume_width(d: f32, slider: f32) -> f32 {
    d + 5.6 + if slider > 0. { slider + 4. } else { 0. }
}

fn sleep_active(p: &Value) -> bool {
    p["sleepMode"].as_str().is_some_and(|s| s != "off")
        || p["sleepLabel"].as_str().is_some_and(|s| !s.is_empty())
}

// The parent places this outer border box above its current navigation bar.
// Keep the 56dp inner row above any bottom safe-area padding.
struct MiniLayout {
    border: f32,
    radius: f32,
    pad_left: f32,
    pad_right: f32,
    gap: f32,
    cover_w: f32,
    cover_h: f32,
    compact: bool,
    show_next: bool,
    show_sleep: bool,
    button: f32,
    button_gap: f32,
}

impl MiniLayout {
    fn new(viewport: f32, touch: bool, dormant: bool) -> Self {
        let mobile = viewport <= 750.;
        let compact = viewport <= 420.;
        let tiny = viewport <= 340.;
        let pad = if tiny {
            6.4
        } else if compact {
            8.
        } else {
            12.
        };
        let (cover_w, cover_h) = if tiny {
            (44., 28.)
        } else if compact {
            (48., 30.)
        } else {
            (60., 36.)
        };
        Self {
            border: if mobile { 0. } else { 1. },
            radius: if mobile { 0. } else { 16. },
            pad_left: if mobile { pad } else { 10. },
            pad_right: pad,
            gap: if tiny {
                4.
            } else if compact {
                5.6
            } else if mobile {
                8.
            } else {
                14.
            },
            cover_w,
            cover_h,
            compact,
            show_next: !compact,
            show_sleep: viewport > 519. && !dormant,
            button: if mobile || touch { 44. } else { 36. },
            button_gap: if compact { 2. } else { 4. },
        }
    }

    fn controls_width(&self) -> f32 {
        let count = 3 + usize::from(self.show_next) + usize::from(self.show_sleep);
        count as f32 * (self.button + self.button_gap) - self.button_gap
    }
}

pub fn mini(
    ui: &mut Ui<'_>,
    rect: [f32; 4],
    status: &crate::playback::Status,
    title: &str,
    cover: &str,
) {
    let [x, y, w, h] = rect;
    if w <= 0. || h <= 0. {
        return;
    }
    let route = ui.route;
    let p = &route.params["playerUi"];
    let dormant = p["dormant"] == true;
    let l = MiniLayout::new(ui.w, coarse(p), dormant);
    let palette = ui.p;
    let surface = if palette.dark {
        Color::new(0xff272932)
    } else {
        Color::WHITE
    };
    theme_shadow(ui, rect, l.radius, false);
    ui.rect(x, y, w, h, l.radius, surface);
    // Consume the gaps and the disabled Next target above the page.
    ui.hit(x, y, w, h, Action::None);

    let width = w - l.border * 2.;
    let playhead = Playhead::new(status, dormant.then_some(status.position_ms));
    let animate = status.loading && p["reducedMotion"] != true;
    let inner_r = (l.radius - l.border).max(0.);
    let clip =
        (inner_r > 0.).then(|| RRect::new_rect_xy(Rect::from_wh(width, h - 2.), inner_r, inner_r));
    let mut base = Paint::default();
    base.set_color(palette.line);
    let mut played = Paint::default();
    played.set_color(palette.cta);
    playhead.rail(
        ui,
        [x + l.border, y + 1., width, 2.],
        move |canvas, ratio| {
            let canvas = AutoCanvasRestore::guard(canvas, true);
            if let Some(clip) = clip {
                canvas.clip_rrect(clip, None, true);
            }
            canvas.draw_rect(Rect::from_wh(width, 2.), &base);
            let fill = Rect::from_wh(width * ratio, 2.);
            if animate {
                let opacity = 0.45 + 0.55 * pulse(1.92, [0.2, 0.8, 0.2, 1.]);
                let mut paint = played.clone();
                paint.set_color(alpha(palette.cta, opacity));
                canvas.draw_rect(fill, &paint);
            } else {
                canvas.draw_rect(fill, &played);
            }
        },
    );
    if l.border > 0. {
        ui.border(x, y, w, h, l.radius, palette.strong);
    } else {
        ui.rect(x, y, w, 1., 0., palette.strong);
    }

    let cy = y + 1. + (h - 1. - l.border).min(56.) / 2.;
    let main_left = x + l.border + l.pad_left;
    let controls_left = x + w - l.border - l.pad_right - l.controls_width();
    let main_w = (controls_left - l.gap - main_left).max(0.);
    let cover_x = main_left + if l.compact { 2.4 } else { 4. };
    let cover_y = cy - l.cover_h / 2.;
    let r = if l.compact { 8. } else { 10. };
    ui.rect(cover_x, cover_y, l.cover_w, l.cover_h, r, palette.soft);
    if cover.is_empty() {
        ui.icon(
            "play",
            cover_x + (l.cover_w - 16.) / 2.,
            cy - 8.,
            16.,
            palette.muted,
        );
    } else {
        ui.image(cover, cover_x, cover_y, l.cover_w, l.cover_h, r);
    }
    let inner = if palette.dark {
        Color::WHITE
    } else {
        Color::new(0xff0f172a)
    };
    ui.border(
        cover_x,
        cover_y,
        l.cover_w,
        l.cover_h,
        r,
        alpha(inner, 0.08),
    );
    let meta_left = cover_x + l.cover_w + if l.compact { 8. } else { 12. };
    let meta_w = main_left + main_w - meta_left - if l.compact { 2.4 } else { 6.4 };
    let author = p["authorName"].as_str().unwrap_or("");
    let sleeping = !dormant && sleep_active(p);
    let sleep_label = if sleeping && p["sleepFading"] == true {
        "即将暂停"
    } else if sleeping {
        p["sleepLabel"].as_str().unwrap_or("")
    } else {
        ""
    };
    let extra = if dormant {
        "· 上次队列".to_owned()
    } else if !sleep_label.is_empty() {
        format!("· {sleep_label}")
    } else {
        String::new()
    };
    let error = !dormant && status.error.as_ref().is_some_and(|s| !s.is_empty());
    let sub_h: f32 = if !author.is_empty() || !extra.is_empty() {
        18.
    } else if error {
        6.4
    } else {
        0.
    };
    let meta_h = 18.9 + 2. + sub_h;
    let main_h = (meta_h + if l.compact { 6.4 } else { 8. }).max(44.);
    if meta_w > 0. {
        let offset = if dormant || p["reducedMotion"] == true {
            0.
        } else {
            p["swipeOffsetX"].as_f64().unwrap_or(0.).clamp(-36., 36.) as f32
        };
        let left = meta_left + offset;
        let top = cy - meta_h / 2.;
        line(
            ui,
            [left, top, meta_w, 18.9],
            &[(title, 14., 550, palette.ink)],
            TextAlign::Left,
        );
        let sub_top = top + 20.9;
        let extra_w = if extra.is_empty() {
            0.
        } else {
            ui.measure(&extra, 12., false) + 4.
        };
        let author_w = (meta_w - extra_w - if error { 10.4 } else { 0. })
            .max(0.)
            .min(ui.measure(author, 12., false));
        if !author.is_empty() {
            line(
                ui,
                [left, sub_top, author_w, sub_h],
                &[(author, 12., 400, palette.muted)],
                TextAlign::Left,
            );
        }
        if !extra.is_empty() {
            let tint = if dormant {
                palette.muted
            } else {
                palette.secondary
            };
            line(
                ui,
                [left + author_w + 4., sub_top, extra_w - 4., sub_h],
                &[(&extra, 12., 400, tint)],
                TextAlign::Left,
            );
        }
        if error {
            ui.rect(
                left + author_w + extra_w + 4.,
                sub_top + (sub_h - 6.4) / 2.,
                6.4,
                6.4,
                3.2,
                palette.danger,
            );
        }
    }
    ui.hit(
        main_left,
        cy - main_h / 2.,
        main_w,
        main_h,
        Action::Go(Route::root("player")),
    );

    let d = l.button;
    let mut bx = controls_left;
    let can_next = p["canNext"] == true;
    for (present, symbol, action) in [
        (true, toggle_icon(status), "player.toggle"),
        (l.show_next, "next", "player.next"),
        (l.show_sleep, "history", "player.sleep"),
        (true, "queue", "player.queue"),
        (true, "close", "player.close"),
    ] {
        if !present {
            continue;
        }
        let bounds = [bx, cy - d / 2., d, d];
        if action == "player.toggle" || action == "player.sleep" && sleeping {
            capsule(ui, bounds, palette.soft, 0.);
        }
        let disabled = action == "player.next" && !can_next;
        let color = if disabled {
            alpha(palette.ink, 0.42)
        } else if action == "player.sleep" && !sleeping {
            palette.muted
        } else {
            palette.ink
        };
        button(
            ui,
            bounds,
            symbol,
            17.6,
            color,
            if disabled { Action::None } else { run(action) },
        );
        bx += d + l.button_gap;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(actual: f32, expected: f32) {
        assert!(
            (actual - expected).abs() < 0.01,
            "got {actual}, expected {expected}"
        );
    }

    #[test]
    fn player_view_media_and_container_queries_are_distinct() {
        // Measurements from PlayerView with the original web fixture.
        for (viewport, width, height, pad, button) in [
            (320., 320., 58.8, 8., 36.),
            (380., 380., 58.8, 8., 36.),
            (381., 381., 89.6, 8., 44.),
            (520., 520., 89.6, 8., 44.),
            (521., 521., 86., 12., 38.),
            (640., 640., 118., 12., 38.),
            (1280., 816., 118., 12., 38.),
            (1280., 860., 118., 12., 38.),
            (1280., 1280., 124., 18., 38.),
        ] {
            let l = VodLayout::new(viewport, width, 0., false);
            close(l.height(false), height);
            close(l.pad, pad);
            close(l.button, button);
        }
        close(VodLayout::new(390., 390., 24., false).bottom, 24.);
        close(VodLayout::new(420., 420., 0., true).height(true), 90.4);
        close(volume_width(38., 72.), 119.6);
        close(volume_width(36., 68.), 113.6);
    }

    #[test]
    fn live_controls_keep_both_flex_groups_at_phone_widths() {
        close(7.2 + live_right_offset(375.6, 3.2, 170., 196.), 186.8);
        close(7.2 + live_right_offset(375.6, 3.2, 170., 244.), 163.32);
        close(12. + live_right_offset(770., 8., 154., 255.2), 526.8);
    }

    #[test]
    fn mini_bar_visibility_and_touch_targets() {
        let tiny = MiniLayout::new(340., true, false);
        close(tiny.cover_w, 44.);
        close(tiny.cover_h, 28.);
        let small = MiniLayout::new(390., true, false);
        close(small.controls_width(), 136.);
        close(390. - small.pad_right - small.controls_width(), 246.);
        assert!(!small.show_next && !small.show_sleep);
        assert!(!MiniLayout::new(420., false, false).show_next);
        assert!(MiniLayout::new(421., false, false).show_next);
        assert!(!MiniLayout::new(519., false, false).show_sleep);
        assert!(MiniLayout::new(520., false, false).show_sleep);
        assert!(!MiniLayout::new(520., false, true).show_sleep);
        close(MiniLayout::new(750., false, false).button, 44.);
        close(MiniLayout::new(1138., true, false).button, 44.);
        let desktop = MiniLayout::new(1280., false, false);
        close(desktop.controls_width(), 196.);
        close(
            48. + 1184. - desktop.border - desktop.pad_right - desktop.controls_width(),
            1023.,
        );
    }

    #[test]
    fn player_clock_and_gesture_labels_follow_different_formats() {
        assert_eq!(clock(0), "0:00");
        assert_eq!(clock(3_610_999), "60:10");
        assert_eq!(gesture_clock(10_999), "00:10");
        assert_eq!(gesture_clock(3_610_999), "1:00:10");
        assert_eq!(delta_clock(-500), "±00:00");
        assert_eq!(delta_clock(-501), "-00:01");
        assert_eq!(delta_clock(61_500), "+01:02");
        close(progress_ratio(100, 0), 0.);
        close(progress_ratio(100, 80), 1.);
        close(progress_ratio(2, 8), 0.25);
    }
}
