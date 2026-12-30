//! Retained overlays for PlayerView, LiveRoomView and MiniPlayerBar.
//! The owner of the video surface also owns the clock, gestures and visibility.
//! Optional session UI state lives under route.params.playerUi, never in the decoder.
mod geometry;
mod progress;
pub(crate) use geometry::{StageMotion, center as stage_center};
pub(crate) use progress::indicator;

use progress::Playhead;
pub use progress::TransportClock;

use crate::bindings::Program;
use crate::model::{Action, Route};
use crate::playback::Status;
use crate::ui::Ui;
use lim_ui_core::{ClipScope, HitMode, NodeShape, Prop, Reactive, SaveLayerSpec, Slot, VisualSpec};
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use serde_json::{Value, json};
use skia_safe::{
    AutoCanvasRestore, BlurStyle, ClipOp, Color, FontStyle, MaskFilter, Paint, PaintCap, PaintJoin,
    PaintStyle, Path, RRect, Rect, TileMode,
    font_style::{Slant, Width},
    gradient::{Colors, Gradient, Interpolation, shaders},
    textlayout::{Paragraph, ParagraphBuilder, ParagraphStyle, TextAlign, TextStyle},
};
use std::cell::RefCell;
use std::{borrow::Cow, rc::Rc, sync::OnceLock, time::Instant};

const INK: Color = Color::new(0xfff2f3f5);
const BASE: Color = Color::new(0xff0e0f12);
const CTA: Color = Color::new(0xffedeef0);
const HUD: Color = Color::new(0xff121318);
const PANEL: Color = Color::new(0xff16171c);

fn alpha(color: Color, opacity: f32) -> Color {
    color.with_a((color.a() as f32 * opacity.clamp(0., 1.)).round() as u8)
}

// Pure presentation results only. The cache never stores a Program, a session
// identifier, text from the current media, or a native action payload.
#[derive(Default)]
pub(crate) struct Projection<K, V>(RefCell<Option<(K, Rc<V>)>>);
impl<K: Serialize + PartialEq, V: DeserializeOwned> Projection<K, V> {
    pub(crate) const fn new() -> Self {
        Self(RefCell::new(None))
    }
    pub(crate) fn get(&self, program: &Program, key: K) -> anyhow::Result<Rc<V>> {
        if let Some((old, value)) = self.0.borrow().as_ref()
            && *old == key
        {
            return Ok(value.clone());
        }
        let value = Rc::new(program.controls::<V>(&key)?);
        self.0.replace(Some((key, value.clone())));
        Ok(value)
    }
}

#[derive(Clone, Copy, Deserialize, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
enum Intent {
    Back,
    Restore,
    Controls,
    Lock,
    Toggle,
    Pip,
    Settings,
    Sleep,
    Loop,
    ClearLoop,
    Next,
    Volume,
    Fullscreen,
    Speed,
    Subtitles,
    Danmaku,
    Scrub,
    Retry,
    Line,
    Quality,
    ConfirmAutoNext,
    CancelAutoNext,
    Queue,
    Close,
}

impl Intent {
    fn action(self) -> Action {
        let name = match self {
            Self::Back => return Action::Back,
            Self::Restore => return Action::Go(Route::root("player")),
            Self::Controls => "player.controls",
            Self::Lock => "player.lock",
            Self::Toggle => "player.toggle",
            Self::Pip => "player.pip",
            Self::Settings => "player.more",
            Self::Sleep => "player.sleep",
            Self::Loop => return Action::Run("player.more", json!("loop")),
            Self::ClearLoop => "player.clearLoop",
            Self::Next => "player.next",
            Self::Volume => "player.volume",
            Self::Fullscreen => "player.fullscreen",
            Self::Speed => return Action::Run("player.more", json!("speed")),
            Self::Subtitles => "player.subtitles",
            Self::Danmaku => "player.danmaku",
            Self::Scrub => "player.scrub",
            Self::Retry => "player.retry",
            Self::Line => return Action::Run("player.more", json!("line")),
            Self::Quality => return Action::Run("player.more", json!("quality")),
            Self::ConfirmAutoNext => "player.confirmAutoNext",
            Self::CancelAutoNext => "player.cancelAutoNext",
            Self::Queue => "player.queue",
            Self::Close => "player.close",
        };
        Action::Run(name, Value::Null)
    }
}

fn action(intent: Option<Intent>) -> Action {
    intent.map_or(Action::None, Intent::action)
}

#[derive(Deserialize)]
struct Control {
    icon: String,
    intent: Intent,
}

#[derive(Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
struct StageInput {
    r#type: &'static str,
    full: bool,
    landscape: bool,
    desktop_mini: bool,
    pip_supported: bool,
    locked: bool,
    drawer: bool,
    live: bool,
    paused: bool,
    ended: bool,
    loading: bool,
    error: bool,
    has_error: bool,
    audio_only: bool,
    audio_focus: bool,
    boost: bool,
    toast: bool,
    notice: bool,
    gesture: bool,
    duration: bool,
    muted: bool,
    can_next: bool,
    auto_title: bool,
    countdown: bool,
    sleep_label: bool,
    end_of_track: bool,
    loop_a: bool,
    chapters: bool,
    subtitles: bool,
    subtitle_active: bool,
    comments: bool,
    enabled: Option<bool>,
    default_enabled: bool,
    lines: u32,
    line: u32,
    qualities: bool,
    current_quality: u32,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct StagePlan {
    pip: bool,
    locked: bool,
    boost: bool,
    surface: Intent,
    lock: Option<Intent>,
    dim: bool,
    header: bool,
    back: Intent,
    settings: Intent,
    expand: Option<Intent>,
    sleep: Option<Intent>,
    compact_sleep: Option<String>,
    r#loop: Option<Intent>,
    clear_loop: Option<Intent>,
    error_only: bool,
    exit: Option<Intent>,
    retry: Intent,
    retry_label: String,
    alternate: Option<usize>,
    alternate_prefix: String,
    exit_label: String,
    boost_label: String,
    speed_label: String,
    spinner: bool,
    notice: bool,
    toast: bool,
    gesture: bool,
    auto_next: bool,
    countdown: bool,
    upcoming: String,
    countdown_buttons: [CountdownButton; 2],
    play: Control,
    next: Option<Intent>,
    volume: Control,
    fullscreen: Control,
    scrub: Option<Intent>,
    preview: bool,
    chapters: bool,
    speed: Option<Intent>,
    subtitles: Option<Intent>,
    subtitle_active: bool,
    comments: Option<Intent>,
    comment_icon: String,
    comment_alpha: f32,
    live_label: String,
    quality_label: String,
    live_menus: Vec<LiveMenu>,
}

#[derive(Deserialize)]
struct CountdownButton {
    label: String,
    intent: Intent,
    primary: bool,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
enum LiveMenu {
    Line,
    Quality,
}

fn nonempty(v: &Value) -> bool {
    v.as_str().is_some_and(|s| !s.is_empty())
}

fn stage_plan(
    ui: &Ui<'_>,
    s: &Status,
    full: bool,
    landscape: bool,
) -> anyhow::Result<Rc<StagePlan>> {
    thread_local! {static PLAN:Projection<StageInput,StagePlan>=const {Projection::new()};}
    let p = &ui.route.params["playerUi"];
    let key = StageInput {
        r#type: "stage",
        full,
        landscape,
        desktop_mini: p["desktopMini"] == true,
        pip_supported: p["pipSupported"] == true,
        locked: p["screenLocked"] == true,
        drawer: p["sidebar"].is_boolean(),
        live: s.live,
        paused: s.paused,
        ended: s.ended,
        loading: s.loading,
        error: s.error.as_ref().is_some_and(|s| !s.is_empty()),
        has_error: s.error.is_some(),
        audio_only: s.audio_only,
        audio_focus: p["audioFocusMode"] == true,
        boost: p["boostActive"] == true,
        toast: nonempty(&p["hudToast"]),
        notice: nonempty(&p["autoSwitchNotice"]),
        gesture: p["gestureHud"]["mode"].is_string(),
        duration: s.duration_ms > 0,
        muted: s.volume <= 0.,
        can_next: p["canNext"] == true,
        auto_title: p["autoNextTarget"]["title"].is_string(),
        countdown: p["autoNextSeconds"].as_u64().is_some_and(|n| n > 0),
        sleep_label: nonempty(&p["sleepLabel"]),
        end_of_track: p["sleepMode"] == "end-of-track",
        loop_a: p["loopA"].is_u64(),
        chapters: ui.scene.preferences.chapters,
        subtitles: ui.scene.preferences.subtitles,
        subtitle_active: p["subtitleActive"] == true,
        comments: ui.scene.preferences.comments,
        enabled: p["danmakuEnabled"].as_bool(),
        default_enabled: ui.scene.preferences.default_comments,
        lines: s.lines.len().try_into()?,
        line: s.line.try_into()?,
        qualities: !s.qualities.is_empty(),
        current_quality: if s.live { s.quality } else { 0 },
    };
    PLAN.with(|plan| plan.get(&ui.scene.script.program(), key))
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
    crate::motion::elapsed(EPOCH.get_or_init(crate::motion::now)).as_secs_f64()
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

pub(crate) fn pause_diameter(view_width: f32, [_, _, w, h]: Bounds, full: bool) -> f32 {
    match (view_width <= crate::chrome::NARROW, full) {
        (true, false) => 60_f32,
        (true, true) => 72.,
        (false, false) => 76.,
        (false, true) => 88.,
    }
    .min(h * 0.44)
    .min(w * 0.44)
}

pub(crate) fn pause_badge(
    ui: &mut Ui<'_>,
    [x, y, w, h]: Bounds,
    size: f32,
    active: bool,
    matrix: Slot<skia_safe::Matrix>,
    hit_matrix: Option<Slot<skia_safe::Matrix>>,
    plate: &mut crate::glass::PausePlate,
    video: bool,
    foreground: Option<Slot<f32>>,
) {
    let stage = [x, y, w, h];
    let (x, y) = (x + (w - size) / 2., y + (h - size) / 2.);
    layer(ui, Some(matrix), foreground, false, |ui| {
        theme_shadow(ui, [x, y, size, size], size * 0.5, false);
        if !video {
            capsule(ui, [x, y, size, size], alpha(BASE, 0.42), 0.35);
        }
    });
    if video {
        plate.mount(ui, stage, size);
    } else {
        plate.clear();
    }
    layer(ui, Some(matrix), foreground, false, |ui| {
        let bar = size * 0.09;
        for dx in [-0.1, 0.1] {
            ui.rect(
                x + size * (0.5 + dx) - bar / 2.,
                y + size * 0.32,
                bar,
                size * 0.36,
                bar / 2.,
                INK,
            );
        }
    });
    if active {
        layer(ui, hit_matrix, None, true, |ui| {
            ui.hit(x, y, size, size, Intent::Toggle.action())
        });
    }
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
    let paint_shadow = |canvas: &skia_safe::Canvas, w: f32| {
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
    };
    ui.paint(x - pad, y - pad, w + 2. * pad, h + 2. * pad, |canvas| {
        #[cfg(any(test, target_os = "android"))]
        if draw_shadow_tile(canvas, w, h, radius, pad, layers, paint_shadow) {
            return;
        }
        paint_shadow(canvas, w)
    });
}

// Blur the static silhouette once, including its transparent cutout. Keeping
// this in logical pixels avoids changing blur shaders at every zoom level.
// For long bars only the constant middle section stretches horizontally.
#[cfg(any(test, target_os = "android"))]
fn draw_shadow_tile(
    canvas: &skia_safe::Canvas,
    w: f32,
    h: f32,
    radius: f32,
    pad: f32,
    layers: &[(f32, f32, Color)],
    paint: impl FnOnce(&skia_safe::Canvas, f32),
) -> bool {
    use skia_safe as sk;
    struct Entry {
        geometry: [f32; 4],
        layers: Vec<(f32, f32, Color)>,
        image: sk::Image,
        bytes: usize,
    }
    thread_local! {
        static TILES: std::cell::RefCell<Vec<Entry>> = const {std::cell::RefCell::new(Vec::new())};
    }
    const BUDGET: usize = 2 * 1024 * 1024;
    let inner = w.min(2. * (radius + pad).ceil() + 4.);
    let width = (inner + 2. * pad).ceil() as i32;
    let height = (h + 2. * pad).ceil() as i32;
    if !(4..=640).contains(&width) || !(4..=384).contains(&height) {
        return false;
    }
    let geometry = [inner, h, radius, pad];
    let image = TILES.with_borrow_mut(|cache| {
        if let Some(hit) = cache
            .iter()
            .find(|item| item.geometry == geometry && item.layers == layers)
        {
            return Some(hit.image.clone());
        }
        let _scope = lim_ui_core::profile::scope("ShadowTile");
        let mut surface = sk::surfaces::raster_n32_premul((width, height))?;
        surface.canvas().clear(Color::TRANSPARENT);
        paint(surface.canvas(), inner);
        let image = surface.image_snapshot();
        let bytes = (width * height * 4) as usize;
        while cache.len() >= 24 || bytes + cache.iter().map(|e| e.bytes).sum::<usize>() > BUDGET {
            cache.remove(0);
        }
        cache.push(Entry {
            geometry,
            layers: layers.to_vec(),
            image: image.clone(),
            bytes,
        });
        Some(image)
    });
    let Some(image) = image else { return false };
    if inner == w {
        canvas.draw_image(&image, (0., 0.), None);
    } else {
        let center = sk::IRect::new(width / 2 - 1, 1, width / 2 + 1, height - 1);
        canvas.draw_image_nine(
            &image,
            center,
            Rect::from_wh(w + 2. * pad, height as f32),
            sk::FilterMode::Linear,
            None,
        );
    }
    true
}

pub(crate) fn theme_shadow(ui: &mut Ui<'_>, bounds: Bounds, radius: f32, large: bool) {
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
    crate::components::pill(
        ui,
        Rect::from_xywh(x, y, w, h),
        fill,
        (border > 0.).then(|| alpha(Color::WHITE, border)),
    );
}

fn overlay_fade(
    ui: &mut Ui<'_>,
    key: &'static str,
    visible: bool,
    reduced: bool,
) -> (bool, Option<Slot<f32>>) {
    let slot = ui.scene.switches.bind(ui.engine, key, visible, reduced);
    (visible || slot.is_some(), slot)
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

// Player-specific Lucide glyphs not in icons.rs. All shared symbols go through
// the unified LIM icon layer (`src/icons.rs`).
fn icon(ui: &mut Ui<'_>, name: &str, x: f32, y: f32, size: f32, color: Color) {
    let mapped = match name {
        "cc" => Some("captions"),
        "reload" => Some("retry"),
        "shrink" => Some("exit-fullscreen"),
        _ => None,
    };
    if let Some(shared) = mapped {
        return ui.icon(shared, x, y, size, color);
    }
    let path = match name {
        "next" | "prev" => {
            "M21 4v16 M6.029 4.285A2 2 0 0 0 3 6v12a2 2 0 0 0 3.029 1.715l9.997-5.998a2 2 0 0 0 .003-3.432z"
        }
        "queue" => {
            "M21 5H3 M10 12H3 M10 19H3 M15 12.003a1 1 0 0 1 1.517-.859l4.997 2.997a1 1 0 0 1 0 1.718l-4.997 2.997a1 1 0 0 1-1.517-.86z"
        }
        "comment" => {
            "M22 17a2 2 0 0 1-2 2H6.828a2 2 0 0 0-1.414.586l-2.202 2.202A.71.71 0 0 1 2 21.286V5a2 2 0 0 1 2-2h16a2 2 0 0 1 2 2z"
        }
        "comment-off" => {
            "M19 19H6.828a2 2 0 0 0-1.414.586l-2.202 2.202A.7.7 0 0 1 2 21.286V5a2 2 0 0 1 1.184-1.826 M2 2 22 22 M8.656 3H20a2 2 0 0 1 2 2v11.344"
        }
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
    crate::components::icon_action(ui, Rect::from_xywh(x, y, w, h), size, action, |ui, x, y| {
        icon(ui, name, x, y, size, color)
    });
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

    // The row is measured once per mount. Disabled controls and their gaps
    // collapse together, leaving the time label as the only flexible track.
    fn row(&self, area: Rect, w: f32, pip: bool, next: bool, cc: bool, danmaku: bool) -> [Rect; 8] {
        let d = self.button;
        let gap = self.gap;
        let track = |enabled: bool, width| Some(if enabled { width + gap } else { 0. });
        let [play, _, next, _, time, _, volume, dm, cc, speed, end] = crate::components::row(
            area,
            [
                Some(d),
                Some(gap),
                track(pip && next, d),
                Some(if pip { 4. } else { 6.4 }),
                None,
                Some(gap),
                track(
                    !pip && w > 520.,
                    volume_width(d, if w > 860. { 72. } else { 0. }),
                ),
                track(!pip && danmaku, d),
                track(!pip && cc && w > 639., d),
                track(!pip, d),
                Some(d),
            ],
        );
        [play, next, time, volume, dm, cc, speed, end]
    }

    fn height(&self, pip: bool) -> f32 {
        // .timeline has a -4px bottom margin. Only PiP uses a grid gap.
        let gap = if pip { 1.6 } else { 0. };
        self.top + self.timeline - 4. + gap + self.button + self.bottom
    }
}

struct Stage<'a> {
    plan: &'a StagePlan,
    motion: &'a StageMotion,
    rect: Bounds,
    status: &'a Status,
    props: &'a Value,
    fullscreen: bool,
    pip: bool,
    radius: f32,
}

// A local group keeps its paint and hit nodes in the same window coordinates.
pub(crate) fn layer(
    ui: &mut Ui<'_>,
    transform: Option<Slot<skia_safe::Matrix>>,
    opacity: Option<Slot<f32>>,
    interactive: bool,
    draw: impl FnOnce(&mut Ui<'_>),
) {
    if transform.is_none() && opacity.is_none() && interactive {
        draw(ui);
        return;
    }
    let parent = ui.parent;
    let order = ui.scene.order.len();
    ui.parent = ui.scene.add(
        ui.engine,
        parent,
        Rect::from_wh(ui.w, ui.h),
        VisualSpec {
            transform: transform.map_or_else(
                || Prop::Static(skia_safe::Matrix::new_identity()),
                Prop::Slot,
            ),
            hit: if interactive {
                HitMode::PassThroughSelf
            } else {
                HitMode::IgnoreSubtree
            },
            layer: opacity.map(|slot| SaveLayerSpec {
                opacity: Prop::Slot(slot),
                ..Default::default()
            }),
            ..Default::default()
        },
    );
    draw(ui);
    ui.parent = parent;
    if !interactive {
        // IgnoreSubtree filters pointer events. Keyboard access uses a separate
        // list of nodes in registration order.
        ui.scene.order.truncate(order);
    }
}

pub(crate) fn shown(ui: &Ui<'_>, status: &Status, visible: bool) -> bool {
    thread_local! {static PLAN:Projection<Value,bool>=const {Projection::new()};}
    let props = &ui.route.params["playerUi"];
    let key = json!({"type":"visibility","visible":visible,"locked":props["screenLocked"]==true,
        "paused":status.paused,"ended":status.ended,"drawer":props["sidebar"].is_boolean(),"live":status.live,
        "error":status.error.as_ref().is_some_and(|s|!s.is_empty())});
    *PLAN
        .with(|plan| plan.get(&ui.scene.script.program(), key))
        .expect("controls visibility")
}

pub(crate) fn render(
    ui: &mut Ui<'_>,
    motion: &StageMotion,
    rect: [f32; 4],
    status: &crate::playback::Status,
    title: &str,
    fullscreen: bool,
    shown: bool,
    opacity: Option<Slot<f32>>,
) {
    let [x, y, w, h] = rect;
    if w <= 0. || h <= 0. {
        return;
    }
    let route = ui.route;
    let props = &route.params["playerUi"];
    let plan = match stage_plan(ui, status, fullscreen, w > h) {
        Ok(plan) => plan,
        Err(error) => {
            ui.scene.error = Some(error);
            return;
        }
    };
    let pip = plan.pip;
    let stage = Stage {
        plan: &plan,
        motion,
        rect,
        status,
        props,
        fullscreen,
        pip,
        radius: 0.,
    };
    // The surface stays interactive while the chrome is hidden. All specific
    // controls are registered afterwards, so they win over this hit target.
    motion.stretch(ui, geometry::surface, |ui| {
        ui.hit(x, y, w, h, plan.surface.action());
    });
    let error = status.error.as_deref().filter(|s| !s.is_empty());
    let mounted = shown || opacity.is_some();
    if plan.dim {
        let brightness = props["stageBrightness"].as_f64().unwrap_or(1.) as f32;
        if brightness < 0.999 {
            motion.stretch(ui, geometry::surface, |ui| {
                ui.rect(
                    x,
                    y,
                    w,
                    h,
                    stage.radius,
                    alpha(Color::BLACK, (1. - brightness).clamp(0., 1.) * 0.78),
                );
            });
        }
    }
    let reduced =
        ui.scene.reduced || props["reducedMotion"] == true || ui.settings["reducedMotion"] == true;
    let boost = plan.boost;
    if plan.locked {
        let _ = overlay_fade(ui, "player.overlay.header", false, reduced);
        let _ = overlay_fade(ui, "player.overlay.error", false, reduced);
        let _ = overlay_fade(ui, "player.overlay.spinner", false, reduced);
        let _ = overlay_fade(ui, "player.overlay.autoNext", false, reduced);
        if mounted {
            layer(ui, None, opacity, shown, |ui| {
                stage.lock_button(ui, true);
            });
        }
        return;
    }
    let header_allowed = mounted && plan.header;
    let (header_keep, header_fade) = overlay_fade(ui, "player.overlay.header", !boost, reduced);
    if header_allowed && header_keep {
        layer(ui, None, opacity, shown, |ui| {
            layer(ui, None, header_fade, !boost && shown, |ui| {
                stage.header(ui, title, reduced)
            })
        });
    }
    let (error_keep, error_fade) =
        overlay_fade(ui, "player.overlay.error", error.is_some(), reduced);
    if let Some(message) = error {
        ui.scene.clock.overlays.error = Some(message.to_owned());
        layer(ui, None, error_fade, true, |ui| stage.error(ui, message));
    } else if error_keep {
        if let Some(cached) = ui.scene.clock.overlays.error.clone() {
            layer(ui, None, error_fade, false, |ui| stage.error(ui, &cached));
        }
    } else {
        ui.scene.clock.overlays.error = None;
    }
    if plan.error_only {
        let _ = overlay_fade(ui, "player.overlay.spinner", false, reduced);
        return;
    }
    let spinning = plan.spinner;
    let (spinner_keep, spinner_fade) =
        overlay_fade(ui, "player.overlay.spinner", spinning, reduced);
    if spinning {
        let reason = if status.live {
            String::new()
        } else {
            props["waitReason"].as_str().unwrap_or("").to_owned()
        };
        ui.scene.clock.overlays.spinner_reason = reason.clone();
        layer(ui, None, spinner_fade, false, |ui| {
            stage.spinner(ui, &reason)
        });
    } else if spinner_keep {
        let cached = ui.scene.clock.overlays.spinner_reason.clone();
        layer(ui, None, spinner_fade, false, |ui| {
            stage.spinner(ui, &cached)
        });
    } else {
        ui.scene.clock.overlays.spinner_reason.clear();
    }
    stage.hud(ui, reduced);
    if plan.auto_next {
        stage.auto_next(ui, reduced);
    } else {
        let _ = overlay_fade(ui, "player.overlay.autoNext", false, reduced);
    }
    if mounted {
        layer(ui, None, opacity, shown, |ui| {
            if status.live {
                stage.live_bar(ui);
            } else {
                stage.vod_bar(ui, reduced);
            }
            if plan.lock.is_some() {
                stage.lock_button(ui, false);
            }
        });
    }
}

impl Stage<'_> {
    fn lock_button(&self, ui: &mut Ui<'_>, locked: bool) {
        let [x, _, w, h] = self.rect;
        if w < 160. || h < 140. {
            return;
        }
        let safe_left = self.props["safeLeft"].as_f64().unwrap_or(0.) as f32;
        let d = 44.;
        let r = 12.;
        let bx = x + safe_left.max(16.);
        let position = move |[x, y, _, h]: Bounds| {
            let min_y = y + 56.;
            let max_y = (y + h - 104.).max(min_y);
            (x, (y + (h - d) * 0.5).clamp(min_y, max_y))
        };
        let by = position(self.rect).1;
        self.motion.follow(ui, position, |ui| {
            let bounds = [bx, by, d, d];
            shadow(ui, bounds, r, &[(4., 16., alpha(Color::BLACK, 0.34))]);
            let (bg, fg) = if locked {
                (alpha(Color::BLACK, 0.68), CTA)
            } else {
                (alpha(Color::BLACK, 0.52), INK)
            };
            ui.rect(bx, by, d, d, r, bg);
            ui.icon(
                if locked { "lock" } else { "unlock" },
                bx + (d - 18.) / 2.,
                by + (d - 18.) / 2.,
                18.,
                fg,
            );
            ui.hit(bx, by, d, d, action(self.plan.lock));
        });
    }
    fn header(&self, ui: &mut Ui<'_>, title: &str, reduced: bool) {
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
                action(self.plan.expand),
            );
            return;
        }
        let raw_sleep = p["sleepLabel"].as_str().unwrap_or_default();
        let pip = self.plan.expand.is_some();
        let loop_a = p["loopA"].as_u64();
        let loop_b = p["loopB"].as_u64();
        let loop_count = p["loopCount"].as_u64();
        let safe = crate::components::window(ui, false);
        let row = move |rect| crate::components::video_row_in(safe, rect);
        let area = row(self.rect);
        let compact = area.width() <= 480.;
        let pip = pip && area.width() > 496.;
        let live_sleep = if compact {
            self.plan.compact_sleep.as_deref().unwrap_or(raw_sleep)
        } else {
            raw_sleep
        };
        let has_sleep = self.plan.sleep.is_some();
        let (sleep_keep, sleep_fade) = overlay_fade(ui, "player.overlay.sleep", has_sleep, reduced);
        let sleep = if has_sleep {
            ui.scene.clock.overlays.sleep_label = live_sleep.to_owned();
            live_sleep.to_owned()
        } else if sleep_keep {
            ui.scene.clock.overlays.sleep_label.clone()
        } else {
            ui.scene.clock.overlays.sleep_label.clear();
            String::new()
        };
        let has_loop = self.plan.r#loop.is_some();
        let (loop_keep, loop_fade) = overlay_fade(ui, "player.overlay.loop", has_loop, reduced);
        let loop_info = if let Some(a) = loop_a {
            ui.scene.clock.overlays.loop_pill = Some((a, loop_b, loop_count));
            Some((a, loop_b, loop_count))
        } else if loop_keep {
            ui.scene.clock.overlays.loop_pill
        } else {
            ui.scene.clock.overlays.loop_pill = None;
            None
        };
        let loop_label = loop_info.map(|(a, b, count)| {
            let mut text = match (b, compact) {
                (None, true) => "A".into(),
                (None, false) => format!("A {} – …", clock(a)),
                (Some(_), true) => "A-B".into(),
                (Some(b), false) => format!("A-B {}–{}", clock(a), clock(b)),
            };
            if let Some(count) = count.filter(|&c| c > 0 && b.is_some()) {
                text.push_str(&format!(" · ×{count}"));
            }
            text
        });
        let d = if self.fullscreen { 40. } else { 36. };
        let lw = loop_label
            .as_ref()
            .map_or(0., |label| ui.measure(label, 12., false) + 24.4 + d);
        let tw = if sleep.is_empty() {
            0.
        } else {
            ui.measure(&sleep, 12., false) + 45.2
        };
        let tools = lw + tw + if lw > 0. { 8. } else { 0. } + if pip { 48. } else { 0. };
        let wrap = tools + 96. > area.width();
        let bar = crate::components::TopBar::layout(area, 44. + if wrap { 0. } else { tools }, 8.);
        let cy = area.center_y();
        let extra = if wrap { 76. } else { 32. };
        self.motion.stretch(
            ui,
            move |r: Bounds| {
                let [x, y, w, h] = r;
                Rect::from_xywh(x, y, w, (row(r).bottom - y + extra).min(h))
            },
            |ui| shade(ui, self.rect, area.bottom - y + extra, 0., Edge::Header),
        );
        let start = move |r| {
            let row = row(r);
            (row.left, row.top)
        };
        let end = move |r| {
            let row = row(r);
            (row.right, row.top)
        };
        self.motion.follow(ui, start, |ui| {
            button(
                ui,
                [
                    bar.back.left,
                    bar.back.top,
                    bar.back.width(),
                    bar.back.height(),
                ],
                "back",
                22.,
                INK,
                self.plan.back.action(),
            )
        });
        let settings = bar.actions.right - 44.;
        self.motion.follow(ui, end, |ui| {
            button(
                ui,
                [settings, cy - 22., 44., 44.],
                "settings",
                22.,
                INK,
                self.plan.settings.action(),
            )
        });
        let extras = |ui: &mut Ui<'_>, x: f32, cy: f32| {
            let [loop_slot, _, sleep_slot, pip_slot] = crate::components::row(
                Rect::from_xywh(x, cy - 22., tools, 44.),
                [Some(lw), None, Some(tw), Some(if pip { 48. } else { 0. })],
            );
            if pip {
                button(
                    ui,
                    [pip_slot.left + 8., cy - 18., 36., 36.],
                    "pip",
                    18.,
                    alpha(INK, 0.92),
                    action(self.plan.expand),
                );
            }
            if tw > 0. {
                let sx = sleep_slot.left;
                layer(ui, None, sleep_fade, has_sleep, |ui| {
                    capsule(ui, [sx, cy - 18., tw, 36.], alpha(BASE, 0.66), 0.14);
                    ui.icon("history", sx + 13., cy - 6.8, 13.6, INK);
                    center(
                        ui,
                        [sx + 32.2, cy - 18., tw - 45.2, 36.],
                        (&sleep, 12., 500, INK),
                    );
                    if has_sleep {
                        ui.hit(sx, cy - 22., tw, 44., action(self.plan.sleep));
                    }
                });
            }
            if let Some(label) = &loop_label {
                let sx = loop_slot.left;
                let mw = lw - d - 2.;
                layer(ui, None, loop_fade, has_loop, |ui| {
                    capsule(
                        ui,
                        [sx, cy - d / 2. - 1., lw, d + 2.],
                        alpha(BASE, 0.72),
                        0.14,
                    );
                    center(ui, [sx + 1.8, cy - d / 2., mw, d], (label, 12., 500, INK));
                    if has_loop {
                        ui.hit(sx + 1., cy - 22., mw, 44., action(self.plan.r#loop));
                    }
                    let split = loop_slot.right - d - 1.;
                    ui.rect(split, cy - d / 2., 1., d, 0., alpha(Color::WHITE, 0.12));
                    button(
                        ui,
                        [split, cy - d / 2., d, d],
                        "close",
                        13.6,
                        alpha(INK, 0.74),
                        action(self.plan.clear_loop),
                    );
                });
            }
        };
        if wrap && tools > 0. {
            self.motion.follow(ui, start, |ui| {
                ui.hscroll(
                    "stage.tools",
                    area.left,
                    area.bottom,
                    area.width(),
                    44.,
                    |ui| {
                        extras(ui, 0., 22.);
                        tools
                    },
                );
            });
        } else if tools > 0. {
            self.motion
                .follow(ui, end, |ui| extras(ui, bar.actions.left, cy));
        }
        if self.fullscreen {
            let size = if w <= 860. { 13. } else { 14. };
            let r = bar.title;
            let width = (r.width() - if tools > 0. { 8. } else { 0. }).max(0.);
            let reserved = area.width() - width;
            self.motion.follow(ui, start, |ui| {
                self.motion.clip_text(
                    ui,
                    r,
                    move |rect| row(rect).width() - reserved,
                    |ui| {
                        line(
                            ui,
                            [r.left, r.top, width, r.height()],
                            &[(title, size, 500, alpha(INK, 0.92))],
                            TextAlign::Left,
                        );
                    },
                );
            });
        }
    }

    fn vod_bar(&self, ui: &mut Ui<'_>, reduced: bool) {
        let [_, y, w, h] = self.rect;
        let p = self.props;
        let (vw, vh, pip) = (ui.w, ui.h, self.pip);
        let safe = p["safeBottom"].as_f64().unwrap_or(0.) as f32;
        let layout =
            move |bottom| VodLayout::new(vw, w, VodLayout::bottom_inset(vh, bottom, safe), pip);
        let l = layout(y + h);
        let d = l.button;
        let bounds_h = l.height(self.pip);
        let top = y + h - bounds_h;
        let row = y + h - l.bottom - d;
        let edge = if self.pip {
            Edge::PipFooter
        } else {
            Edge::Footer
        };
        self.motion.stretch(
            ui,
            move |[x, y, w, h]| {
                let height = layout(y + h).height(pip).min(h);
                Rect::from_xywh(x, y + h - height, w, height)
            },
            |ui| shade(ui, self.rect, bounds_h, self.radius, edge),
        );
        let start = move |[x, y, _, h]: Bounds| (x, y + h - layout(y + h).bottom);
        self.motion
            .follow(ui, start, |ui| self.vod_row(ui, &l, top, row, reduced));
    }

    fn vod_row(&self, ui: &mut Ui<'_>, l: &VodLayout, top: f32, row: f32, reduced: bool) {
        let [x, _, w, _] = self.rect;
        let s = self.status;
        let p = self.props;
        let d = l.button;
        let strip = Rect::from_xywh(x + l.pad, row, (w - 2. * l.pad).max(0.), d);
        let duration = s.duration_ms;
        let draft = p["scrubMs"]
            .as_u64()
            .filter(|_| duration > 0)
            .map(|ms| ms.min(duration));
        let playhead = Playhead::new(s, draft);
        self.timeline(
            ui,
            [strip.left, top + l.top, strip.width(), l.timeline],
            playhead,
            draft,
            reduced,
        );
        let [play, next, time, volume, dm, cc, speed, end] = l.row(
            strip,
            w,
            self.pip,
            self.plan.next.is_some(),
            self.plan.subtitles.is_some(),
            self.plan.comments.is_some(),
        );
        let size = if self.pip { 16. } else { 18. };
        let bounds = |r: Rect| [r.left, r.top, d, d];
        button(
            ui,
            bounds(play),
            &self.plan.play.icon,
            size,
            INK,
            self.plan.play.intent.action(),
        );
        if next.width() > 0. {
            button(ui, bounds(next), "next", size, INK, action(self.plan.next));
        }
        self.motion.follow(
            ui,
            |[_, _, w, _]| (w, 0.),
            |ui| {
                if self.pip {
                    button(
                        ui,
                        bounds(end),
                        &self.plan.volume.icon,
                        size,
                        INK,
                        self.plan.volume.intent.action(),
                    );
                    return;
                }
                let expand = &self.plan.fullscreen.icon;
                button(
                    ui,
                    bounds(end),
                    expand,
                    size,
                    INK,
                    self.plan.fullscreen.intent.action(),
                );
                let rate = if (s.speed - 1.).abs() < 0.001 {
                    self.plan.speed_label.clone()
                } else {
                    format!("{}×", s.speed)
                };
                center(ui, bounds(speed), (&rate, 13., 550, INK));
                ui.hit(speed.left, row, d, d, action(self.plan.speed));
                if cc.width() > 0. {
                    let active = self.plan.subtitle_active;
                    button(
                        ui,
                        bounds(cc),
                        "cc",
                        size,
                        alpha(INK, if active { 1. } else { 0.72 }),
                        action(self.plan.subtitles),
                    );
                    if active {
                        ui.rect(cc.left + d * 0.32, row + d - 6.8, d * 0.36, 2., 1., INK);
                    }
                }
                if dm.width() > 0. {
                    self.comments_button(ui, bounds(dm), size);
                }
                if volume.width() > 0. {
                    self.volume(ui, volume.left, row, d, if w > 860. { 72. } else { 0. });
                }
            },
        );
        let width = time.width();
        self.motion.clip_text(
            ui,
            time,
            move |r| width + r[2] - w,
            |ui| {
                playhead.label(
                    ui,
                    [time.left, row, width, d],
                    w > 319. || self.pip,
                    self.pip,
                );
            },
        );
    }

    fn comments_button(&self, ui: &mut Ui<'_>, bounds: Bounds, size: f32) {
        button(
            ui,
            bounds,
            &self.plan.comment_icon,
            size,
            alpha(INK, self.plan.comment_alpha),
            action(self.plan.comments),
        );
    }

    fn volume(&self, ui: &mut Ui<'_>, x: f32, y: f32, d: f32, slider: f32) {
        let live = self.status.live;
        let v = self.status.volume.clamp(0., 1.);
        let size = if live { 16.8 } else { 18. };
        button(
            ui,
            [x, y, d, d],
            &self.plan.volume.icon,
            size,
            INK,
            self.plan.volume.intent.action(),
        );
        if slider <= 0. {
            return;
        }
        let sx = x + d + 4.;
        let cy = y + d / 2.;
        let thumb = if live { 11.2 } else { 11. };
        ui.rect(sx, cy - 1.5, slider, 3., 1.5, alpha(Color::WHITE, 0.24));
        if v > 0. {
            ui.rect(sx, cy - 1.5, slider * v, 3., 1.5, INK);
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
        let hit_h = d.max(36.);
        ui.slider(sx, cy - hit_h * 0.5, slider, hit_h, move |at| {
            let ratio = ((at * slider - thumb * 0.5) / (slider - thumb).max(1.)).clamp(0., 1.);
            Action::Run("player.volume", json!((ratio * 100.).round() as f64 / 100.))
        });
    }

    fn timeline(
        &self,
        ui: &mut Ui<'_>,
        [x, y, w, h]: Bounds,
        playhead: Playhead,
        draft: Option<u64>,
        reduced: bool,
    ) {
        if w <= 0. {
            return;
        }
        let p = self.props;
        let duration = self.status.duration_ms;
        let active = draft
            .or_else(|| p["hoverMs"].as_u64())
            .filter(|_| duration > 0);
        let cy = y + h / 2.;
        let buffered = progress_ratio(p["bufferedMs"].as_u64().unwrap_or(0), duration);
        // Use a fixed envelope for the 3→5dp track. Chapter ticks remain
        // between the fill and the thumb, and the input hit box never shifts.
        let padding = self.rect[2] - w;
        let track_width = move |r: Bounds| (r[2] - padding).max(1.);
        playhead.track(
            ui,
            [x, cy - 2.5, w, 5.],
            self.motion.rect_slot().map(|rect| (rect, padding)),
            buffered,
            active.is_some(),
            reduced,
        );
        if self.plan.preview {
            let mut chapter = "";
            let mut ticks = Vec::new();
            if self.plan.chapters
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
                        ticks.push(progress_ratio(start, duration).clamp(0.005, 0.995));
                    }
                }
            }
            if !ticks.is_empty() {
                let tick_paint = crate::scene::fill(alpha(BASE, 0.72));
                playhead.rail(ui, [x, cy - 4., w, 8.], move |canvas, _, hover, w| {
                    let height = 5. + 2.2 * hover;
                    let top = 4. - height * 0.5;
                    for &tick in &ticks {
                        canvas.draw_round_rect(
                            Rect::from_xywh(w * tick - 0.75, top, 1.5, height),
                            0.75,
                            0.75,
                            &tick_paint,
                        );
                    }
                });
            }
            let marker = |key: &str| p[key].as_u64().map(|ms| progress_ratio(ms, duration));
            let (a, b) = (marker("loopA"), marker("loopB"));
            if let (Some(from), Some(to)) = (a, b) {
                let fraction = (to - from).max(0.005);
                let fill = crate::scene::fill(alpha(CTA, 0.68));
                playhead.rail(ui, [x, cy - 3.5, w, 7.], move |canvas, _, hover, width| {
                    let height = 5. + 2. * hover;
                    let rect = Rect::from_xywh(from * width, 1. - hover, width * fraction, height);
                    canvas.draw_round_rect(rect, height / 2., height / 2., &fill);
                });
            }
            for (pos, label) in [(a, "A"), (b, "B")] {
                let Some(offset) = pos else { continue };
                let mw = ui.measure(label, 10.4, true) + 9.6;
                let left = x - mw / 2.;
                let fill = crate::scene::fill(CTA);
                let text = paragraph(
                    &ui.fonts,
                    &[(label, 10.4, 700, BASE)],
                    mw,
                    1,
                    TextAlign::Center,
                );
                playhead.rail(
                    ui,
                    [left, cy - 21.7, w + mw, 15.04],
                    move |canvas, _, hover, width| {
                        let canvas = AutoCanvasRestore::guard(canvas, true);
                        canvas.translate((offset * width, 0.));
                        let top = 1. - hover;
                        let rect = Rect::from_xywh(0., top, mw, 14.04);
                        canvas.draw_round_rect(rect, 4., 4., &fill);
                        text.paint(&canvas, (0., top + (14.04 - text.height()) / 2.));
                    },
                );
            }
            let (preview_keep, preview_fade) =
                overlay_fade(ui, "player.overlay.scrubPreview", active.is_some(), reduced);
            let preview_data = if let Some(ms) = active {
                let ms = ms.min(duration);
                let tile = p["scrubThumbUrl"]
                    .as_str()
                    .filter(|url| !url.is_empty())
                    .map(str::to_owned);
                let data = (ms, chapter.to_owned(), tile);
                ui.scene.clock.overlays.scrub_preview = Some(data.clone());
                Some(data)
            } else if preview_keep {
                ui.scene.clock.overlays.scrub_preview.clone()
            } else {
                ui.scene.clock.overlays.scrub_preview = None;
                None
            };
            if let Some((ms, chapter, tile)) = preview_data {
                layer(ui, None, preview_fade, false, |ui| {
                    let mut label = clock(ms);
                    if !chapter.is_empty() {
                        label.push_str(&format!(" · {chapter}"));
                    }
                    let (frame_w, frame_h) = if self.rect[2] <= 600. {
                        (128., 72.)
                    } else {
                        (160., 90.)
                    };
                    let limit = if tile.is_some() {
                        frame_w / 2. + 12.
                    } else {
                        56.
                    };
                    let anchor = move |width: f32| {
                        let offset = (width / 2.).min(limit);
                        (progress_ratio(ms, duration) * width).clamp(offset, width - offset)
                    };
                    let cx = x + anchor(w);
                    self.motion.follow(
                        ui,
                        move |r| (anchor(track_width(r)), 0.),
                        |ui| {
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
                            if let Some(url) = tile.as_deref() {
                                ui.scrub_image(url, px + 5., py + 5., frame_w, frame_h, 7.);
                            }
                            center(
                                ui,
                                [px + inset, py + th - 22.8, tw - 2. * inset, 16.2],
                                (&label, 12., 500, INK),
                            );
                        },
                    );
                });
            }
        }
        playhead.thumb(ui, x, cy, w, coarse(p));
        if let Some(scrub) = self.plan.scrub {
            self.motion.stretch(
                ui,
                move |r| Rect::from_xywh(x, y, track_width(r), h),
                |ui| {
                    ui.hit(x, y, w, h, scrub.action());
                },
            );
        }
    }

    fn spinner(&self, ui: &mut Ui<'_>, reason: &str) {
        let [x, y, w, h] = self.rect;
        let live = self.status.live;
        let d = if live { 22.4 } else { 24. };
        let position = |[x, y, w, h]: Bounds| (x + w * 0.5, y + (h * 0.10).clamp(12., 40.));
        let top = position([x, y, w, h]).1;
        self.motion.follow(ui, position, |ui| {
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
        });
    }

    fn ring(&self, ui: &mut Ui<'_>, x: f32, y: f32, d: f32, stroke: f32, color: Color) {
        let reduced = self.props["reducedMotion"] == true || ui.settings["reducedMotion"] == true;
        let mut paint = Paint::default();
        paint
            .set_anti_alias(true)
            .set_style(PaintStyle::Stroke)
            .set_stroke_width(stroke)
            .set_color(color);
        let rect = Rect::from_xywh(stroke / 2., stroke / 2., d - stroke, d - stroke);
        let draw = move |canvas: &skia_safe::Canvas| {
            let rotation = if reduced {
                0.
            } else {
                (seconds() % 0.96 / 0.96 * 360.) as f32
            };
            canvas.draw_arc(rect, 45. + rotation, 270., false, &paint);
        };
        if reduced {
            ui.paint(x, y, d, d, draw);
        } else {
            progress::indicator(ui, [x, y, d, d], draw);
        }
    }

    fn error(&self, ui: &mut Ui<'_>, message: &str) {
        let [x, y, w, h] = self.rect;
        let s = self.status;
        self.motion.stretch(ui, geometry::surface, |ui| {
            ui.rect(
                x,
                y,
                w,
                h,
                self.radius,
                alpha(BASE, if s.live { 0.90 } else { 0.84 }),
            );
        });
        self.motion
            .follow(ui, stage_center, |ui| self.error_message(ui, message));
        if self.plan.exit.is_some() {
            let safe_top = self.props["safeTop"].as_f64().unwrap_or(0.) as f32;
            self.motion.follow(
                ui,
                move |[x, y, _, _]| (x, y.max(safe_top)),
                |ui| {
                    self.error_exit(ui, safe_top);
                },
            );
        }
    }

    fn error_message(&self, ui: &mut Ui<'_>, message: &str) {
        let s = self.status;
        let [x, y, w, h] = self.rect;
        let small = s.live && ui.w <= 480.;
        let padding = if small { 16. } else { 24. };
        let gap = if small {
            10.
        } else if s.live {
            14.4
        } else {
            13.6
        };
        let alternate = self.plan.alternate.is_some();
        let (primary, action) = match self.plan.alternate {
            Some(index) => (
                format!(
                    "{}{}",
                    self.plan.alternate_prefix,
                    live_line(&s.lines, index)
                ),
                Action::Run("player.line", json!(index)),
            ),
            None => (self.plan.retry_label.clone(), self.plan.retry.action()),
        };
        let available = (w - padding * 2.).max(1.);
        let secondary_w = if alternate {
            ui.measure(&self.plan.retry_label, 13., false) + 34.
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
            center(ui, bounds, (&self.plan.retry_label, 13., 500, INK));
            ui.hit(sx, sy, secondary_w, 38., self.plan.retry.action());
        }
    }

    fn error_exit(&self, ui: &mut Ui<'_>, safe_top: f32) {
        let [x, y, _, _] = self.rect;
        let d = if ui.w <= 600. || coarse(self.props) {
            44.
        } else {
            40.
        };
        let bw = 54. + ui.measure(&self.plan.exit_label, 13., false);
        let sx = x + (self.props["safeLeft"].as_f64().unwrap_or(0.) as f32).max(12.);
        let sy = y.max(safe_top) + 12.;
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
            (&self.plan.exit_label, 13., 500, INK),
        );
        ui.hit(sx, sy, bw, d, action(self.plan.exit));
    }

    fn live_bar(&self, ui: &mut Ui<'_>) {
        let [x, y, _, h] = self.rect;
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
        let height = top + d + bottom;
        self.motion.stretch(
            ui,
            move |[x, y, w, h]| Rect::from_xywh(x, y + h - height.min(h), w, height.min(h)),
            |ui| shade(ui, self.rect, height, self.radius, Edge::Live),
        );
        let label_w = 34. + ui.measure(&self.plan.live_label, 12., false);
        self.motion.follow(
            ui,
            |[x, y, _, h]| (x, y + h),
            |ui| {
                button(
                    ui,
                    [x + pad, row, d, d],
                    &self.plan.play.icon,
                    16.8,
                    INK,
                    self.plan.play.intent.action(),
                );
                button(
                    ui,
                    [x + pad + step, row, d, d],
                    "reload",
                    16.8,
                    INK,
                    self.plan.retry.action(),
                );

                let label_x = x + pad + 2. * step + 4.;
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
                    let bounds = [label_x + 11., cy - 3., 6., 6.];
                    if p["reducedMotion"] == true || ui.settings["reducedMotion"] == true {
                        ui.rect(bounds[0], bounds[1], 6., 6., 3., dot);
                    } else {
                        progress::indicator(ui, bounds, move |canvas| {
                            let opacity = 1. - 0.55 * pulse(2.2, [0.42, 0., 0.58, 1.]);
                            canvas.draw_circle(
                                (3., 3.),
                                3.,
                                &crate::scene::fill(alpha(dot, opacity)),
                            );
                        });
                    }
                    center(
                        ui,
                        [label_x + 23., cy - 13., label_w - 34., 26.],
                        (&self.plan.live_label, 12., 550, INK),
                    );
                }
            },
        );
        let quality = p["qualityLabel"]
            .as_str()
            .map(str::trim)
            .filter(|label| !label.is_empty())
            .unwrap_or(&self.plan.quality_label);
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
        let switches = self
            .plan
            .live_menus
            .iter()
            .map(|menu| {
                let (intent, label) = match menu {
                    LiveMenu::Line => (Intent::Line, line_name.as_ref()),
                    LiveMenu::Quality => (Intent::Quality, quality),
                };
                (
                    label,
                    intent,
                    ui.measure(label, size, false) + 2. * pad_x + 2.,
                )
            })
            .collect::<Vec<_>>();
        let dm = self.plan.comments.is_some();
        let slider = if touch { 0. } else { 68. };
        let volume = volume_width(d, slider);
        let left_w = d + step + if tiny { 0. } else { gap + 4. + label_w };
        let right_w = volume
            + step
            + switches.iter().map(|(_, _, bw)| bw + gap).sum::<f32>()
            + if dm { step } else { 0. };
        let group_gap = if tiny {
            2.
        } else if narrow {
            3.2
        } else {
            8.
        };
        let group = move |[x, y, w, h]: Bounds| {
            (
                x + pad + live_right_offset(w - 2. * pad, group_gap, left_w, right_w),
                y + h,
            )
        };
        let mut right = group(self.rect).0;
        self.motion.follow(ui, group, |ui| {
            self.volume(ui, right, row, d, slider);
            right += volume + gap;
            if dm {
                self.comments_button(ui, [right, row, d, d], 16.8);
                right += step;
            }
            for (label, menu, width) in switches {
                let bounds = [right, cy - text_h / 2., width, text_h];
                ui.scene.live_anchors[usize::from(menu == Intent::Quality)] = Some(bounds);
                capsule(ui, bounds, alpha(BASE, 0.62), 0.14);
                center(ui, bounds, (label, size, 500, INK));
                ui.hit(right, cy - text_h / 2., width, text_h, menu.action());
                right += width + gap;
            }
            let fs = &self.plan.fullscreen.icon;
            button(
                ui,
                [right, row, d, d],
                fs,
                16.8,
                INK,
                self.plan.fullscreen.intent.action(),
            );
        });
    }

    fn auto_next(&self, ui: &mut Ui<'_>, reduced: bool) {
        let p = self.props;
        let live = self
            .plan
            .countdown
            .then(|| p["autoNextTarget"]["title"].as_str())
            .flatten()
            .zip(p["autoNextSeconds"].as_u64())
            .map(|(t, s)| (t.to_owned(), s));
        let active = live.is_some();
        let (keep, fade) = overlay_fade(ui, "player.overlay.autoNext", active, reduced);
        let data = if let Some(d) = live {
            ui.scene.clock.overlays.auto_next = Some(d.clone());
            Some(d)
        } else if keep {
            ui.scene.clock.overlays.auto_next.clone()
        } else {
            ui.scene.clock.overlays.auto_next = None;
            None
        };
        let Some((title, seconds)) = data else {
            return;
        };
        let [x, y, w, h] = self.rect;
        let text = format!("{}{title} ({seconds}s)", self.plan.upcoming);
        let buttons = self.plan.countdown_buttons.each_ref().map(|button| {
            let width = ui.measure(&button.label, 12., false) + 27.6;
            (button.label.as_str(), width, button.intent, button.primary)
        });
        let fixed = 42.8 + buttons[0].1 + buttons[1].1;
        let width = (fixed + ui.measure(&text, 13., false)).min(w - 36.);
        if width < fixed {
            return;
        }
        let sx = x + w - width - 18.;
        let sy = y + h - 140.;
        let shift = self.motion.shift(ui.engine, |[x, y, w, h]| (x + w, y + h));
        layer(ui, shift, fade, active, |ui| {
            theme_shadow(ui, [sx, sy, width, 52.], 12., true);
            ui.rect(sx, sy, width, 52., 12., alpha(PANEL, 0.95));
            ui.border(sx, sy, width, 52., 12., alpha(Color::WHITE, 0.14));
            line(
                ui,
                [sx + 15.4, sy + 9., width - fixed, 34.],
                &[(&text, 13., 400, INK)],
                TextAlign::Left,
            );
            let mut left = sx + width - 11.4 - buttons[1].1 - 8. - buttons[0].1;
            for (label, bw, action, primary) in buttons {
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
                if active {
                    ui.hit(left, sy + 9., bw, 34., action.action());
                }
                left += bw + 8.;
            }
        });
    }

    fn live_notice(&self, ui: &mut Ui<'_>, notice: &str, switching: bool) {
        let [x, y, w, _] = self.rect;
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

    fn hud(&self, ui: &mut Ui<'_>, reduced: bool) {
        let [x, y, w, h] = self.rect;
        let p = self.props;
        let boost = self.plan.boost;
        let toast = p["hudToast"].as_str().unwrap_or("");
        let cx = x + w / 2.;
        let live_notice = self
            .plan
            .notice
            .then(|| {
                p["autoSwitchNotice"]
                    .as_str()
                    .filter(|n| !n.is_empty())
                    .map(|n| (n.to_owned(), p["autoSwitching"] == true))
            })
            .flatten();
        let (notice_keep, notice_fade) = overlay_fade(
            ui,
            "player.overlay.liveNotice",
            live_notice.is_some(),
            reduced,
        );
        let notice_data = if let Some(d) = live_notice {
            ui.scene.clock.overlays.live_notice = Some(d.clone());
            Some(d)
        } else if notice_keep {
            ui.scene.clock.overlays.live_notice.clone()
        } else {
            ui.scene.clock.overlays.live_notice = None;
            None
        };
        if let Some((notice, switching)) = notice_data {
            let shift = self
                .motion
                .shift(ui.engine, |[x, y, w, _]| (x + w * 0.5, y));
            layer(ui, shift, notice_fade, false, |ui| {
                self.live_notice(ui, &notice, switching)
            });
        }

        let safe = p["safeTop"].as_f64().unwrap_or(0.) as f32;
        let top_center = move |[x, y, w, _]: Bounds| (x + w * 0.5, y.max(safe));
        let show_boost = boost;
        let (boost_keep, boost_fade) =
            overlay_fade(ui, "player.overlay.boost", show_boost, reduced);
        if boost_keep {
            let shift = self.motion.shift(ui.engine, top_center);
            layer(ui, shift, boost_fade, false, |ui| {
                let label = self.plan.boost_label.as_str();
                let top = y.max(safe) + 13.6;
                let inset = 14.6;
                let extra = ui.measure("▸▸", 13., true) + 5.6;
                let width = (ui.measure(label, 13., true) + inset * 2. + extra).min(w - 24.);
                let bounds = [cx - width / 2., top, width, 32.7];
                theme_shadow(ui, bounds, 16.35, false);
                capsule(ui, bounds, alpha(HUD, 0.88), 0.14);
                let left = bounds[0] + inset;
                let area = [left, top, extra - 5.6, 32.7];
                if reduced {
                    center(ui, area, ("▸▸", 13., 550, alpha(INK, 0.9)));
                } else {
                    let arrows = paragraph(
                        &ui.fonts,
                        &[("▸▸", 13., 550, INK)],
                        area[2],
                        1,
                        TextAlign::Center,
                    );
                    progress::indicator(ui, area, move |canvas| {
                        let opacity = 0.55 + 0.45 * pulse(0.9, [0.42, 0., 0.58, 1.]);
                        let canvas = AutoCanvasRestore::guard(canvas, false);
                        canvas.save_layer_alpha_f(Rect::from_wh(area[2], area[3]), opacity);
                        arrows.paint(&canvas, (0., (area[3] - arrows.height()) / 2.));
                    });
                }
                center(
                    ui,
                    [left + extra, top, width - 2. * inset - extra, 32.7],
                    (label, 13., 550, INK),
                );
            });
        }

        let show_toast = self.plan.toast;
        let (toast_keep, toast_fade) =
            overlay_fade(ui, "player.overlay.toast", show_toast, reduced);
        let toast_text = if show_toast {
            ui.scene.clock.overlays.toast = toast.to_owned();
            toast.to_owned()
        } else if toast_keep {
            ui.scene.clock.overlays.toast.clone()
        } else {
            ui.scene.clock.overlays.toast.clear();
            String::new()
        };
        if !toast_text.is_empty() {
            let shift = self.motion.shift(ui.engine, top_center);
            layer(ui, shift, toast_fade, false, |ui| {
                let top = y.max(safe) + 16.;
                let inset = 15.4;
                let width = (ui.measure(&toast_text, 13., false) + inset * 2.).min(w - 24.);
                let bounds = [cx - width / 2., top, width, 32.7];
                theme_shadow(ui, bounds, 16.35, false);
                capsule(ui, bounds, alpha(HUD, 0.88), 0.14);
                center(
                    ui,
                    [bounds[0] + inset, top, width - 2. * inset, 32.7],
                    (&toast_text, 13., 500, INK),
                );
            });
        }

        let gesture_live = self.plan.gesture.then(|| &p["gestureHud"]);
        let (gesture_keep, gesture_fade) = overlay_fade(
            ui,
            "player.overlay.gesture",
            gesture_live.is_some(),
            reduced,
        );
        let gesture = if let Some(g) = gesture_live {
            ui.scene.clock.overlays.gesture = g.clone();
            g.clone()
        } else if gesture_keep {
            ui.scene.clock.overlays.gesture.clone()
        } else {
            ui.scene.clock.overlays.gesture = Value::Null;
            Value::Null
        };
        if !gesture["mode"].is_string() {
            return;
        }
        let live = self.status.live;
        let position = move |[x, y, w, h]: Bounds| {
            (
                x + w * 0.5,
                y + if live || h > 259. {
                    (h * 0.3).max(56.)
                } else if h <= 195. {
                    h * 0.38
                } else {
                    h * 0.4
                },
            )
        };
        let cy = position(self.rect).1;
        let shift = self.motion.shift(ui.engine, position);
        layer(ui, shift, gesture_fade, false, |ui| {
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
                            ui.scrub_image(url, left + 7., top + 7., fw, fh, r);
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
        });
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

fn volume_width(d: f32, slider: f32) -> f32 {
    d + 5.6 + if slider > 0. { slider + 4. } else { 0. }
}

#[derive(Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
enum Tone {
    Filled,
    Muted,
    Normal,
}

#[derive(Deserialize)]
struct MiniButton {
    icon: String,
    intent: Option<Intent>,
    tone: Tone,
}

#[derive(Deserialize)]
struct MiniPlan {
    buttons: Vec<MiniButton>,
    restore: Intent,
    error: bool,
    animate: bool,
    extra: Option<String>,
}

#[derive(Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
struct MiniInput {
    r#type: &'static str,
    mobile: bool,
    dormant: bool,
    paused: bool,
    ended: bool,
    loading: bool,
    error: bool,
    reduced: bool,
    can_next: bool,
    queue: bool,
    sleep_mode: bool,
    sleep_label: bool,
    fading: bool,
}

fn mini_plan(
    program: &Program,
    viewport: f32,
    status: &Status,
    p: &Value,
    queue: bool,
    reduced: bool,
) -> Rc<MiniPlan> {
    thread_local! {static PLAN:Projection<MiniInput,MiniPlan>=const {Projection::new()};}
    let key = MiniInput {
        r#type: "mini",
        mobile: viewport <= crate::chrome::NARROW,
        dormant: p["dormant"] == true,
        paused: status.paused,
        ended: status.ended,
        loading: status.loading,
        error: status.error.as_ref().is_some_and(|s| !s.is_empty()),
        reduced,
        can_next: p["canNext"] == true,
        queue,
        sleep_mode: p["sleepMode"].as_str().is_some_and(|m| m != "off"),
        sleep_label: nonempty(&p["sleepLabel"]),
        fading: p["sleepFading"] == true,
    };
    PLAN.with(|plan| plan.get(program, key))
        .expect("mini controls")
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
    count: usize,
    button: f32,
    button_gap: f32,
}

impl MiniLayout {
    fn new(viewport: f32, height: f32, touch: bool, count: usize) -> Self {
        let mobile = viewport <= crate::chrome::NARROW;
        let cover = (height / 2. + 8.).clamp(36., 44.);
        Self {
            border: if mobile { 0. } else { 1. },
            radius: if mobile { height / 2. } else { 24. },
            pad_left: if mobile { 8. } else { 10. },
            pad_right: if mobile { 10. } else { 12. },
            gap: if mobile { 8. } else { 14. },
            cover_w: if mobile { cover } else { 60. },
            cover_h: if mobile { cover } else { 36. },
            compact: mobile,
            count,
            button: if mobile || touch { 44. } else { 36. },
            button_gap: if mobile { 0. } else { 4. },
        }
    }

    fn controls_width(&self) -> f32 {
        self.count as f32 * (self.button + self.button_gap) - self.button_gap
    }
}

// Only retain what the bar paints. The host may clear the session, replace
// playerUi or attach the clock to another title before the bar has slid out.
pub(crate) struct MiniSnapshot {
    rect: Bounds,
    title: String,
    cover: String,
    author: String,
    dormant: bool,
    coarse: bool,
    plan: Rc<MiniPlan>,
    extra: String,
    reduced: bool,
    progress: Rc<progress::MiniProgress>,
}

impl MiniSnapshot {
    pub(crate) fn capture(
        ui: &Ui<'_>,
        rect: Bounds,
        status: &Status,
        title: &str,
        cover: &str,
        previous: Option<&Self>,
    ) -> Self {
        let p = &ui.route.params["playerUi"];
        let dormant = p["dormant"] == true;

        let reduced = p["reducedMotion"] == true || ui.settings["reducedMotion"] == true;
        let progress = previous
            .filter(|bar| {
                !dormant
                    && !bar.dormant
                    && bar.title == title
                    && bar.cover == cover
                    && bar.progress.duration_ms == status.duration_ms
            })
            .map_or_else(
                || Rc::new(progress::MiniProgress::new(status)),
                |bar| bar.progress.clone(),
            );
        let plan = mini_plan(
            &ui.scene.script.program(),
            ui.w,
            status,
            p,
            ui.scene.preferences.queue,
            reduced,
        );
        let label = plan
            .extra
            .as_deref()
            .unwrap_or_else(|| p["sleepLabel"].as_str().unwrap_or(""));
        let extra = if label.is_empty() {
            String::new()
        } else {
            format!("· {label}")
        };
        Self {
            rect,
            title: title.to_owned(),
            cover: cover.to_owned(),
            author: p["authorName"].as_str().unwrap_or("").to_owned(),
            dormant,
            coarse: coarse(p),
            plan,
            extra,
            reduced,
            progress,
        }
    }
}

pub(crate) fn mini(
    ui: &mut Ui<'_>,
    data: &MiniSnapshot,
    leaving: bool,
    drag: Slot<skia_safe::Matrix>,
) {
    let rect = data.rect;
    let [x, y, w, h] = rect;
    if w <= 0. || h <= 0. {
        return;
    }
    let title = data.title.as_str();
    let cover = data.cover.as_str();
    let dormant = data.dormant;
    let l = MiniLayout::new(ui.w, h, data.coarse, data.plan.buttons.len());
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

    let width = (w - 2. * l.radius).max(1.);
    let animate = data.plan.animate;
    let mut base = Paint::default();
    base.set_color(palette.line);
    let mut played = Paint::default();
    played.set_color(palette.cta);
    let rail = [x + l.radius, y + h - 4., width, 2.];
    let paint_rail = move |canvas: &skia_safe::Canvas, ratio: f32| {
        let canvas = AutoCanvasRestore::guard(canvas, true);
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
    };
    data.progress.paint(
        ui,
        rail,
        leaving || dormant,
        data.reduced,
        animate,
        paint_rail,
    );
    if l.border > 0. {
        ui.border(x, y, w, h, l.radius, palette.strong);
    }

    let cy = y + h / 2.;
    let main_left = x + l.border + l.pad_left;
    let controls_left = x + w - l.border - l.pad_right - l.controls_width();
    let main_w = (controls_left - l.gap - main_left).max(0.);
    // Only move the visual content of mini-main. Its restore target, the
    // transport buttons and the progress strip stay fixed during a swipe.
    let parent = ui.parent;
    if !dormant {
        let bounds = Rect::from_wh(ui.w, ui.h);
        let clip = ui.scene.add(
            ui.engine,
            parent,
            bounds,
            VisualSpec {
                hit: HitMode::IgnoreSubtree,
                clip: ClipScope::Children,
                shape: Reactive::Static(NodeShape::Rect(Rect::from_xywh(main_left, y, main_w, h))),
                ..Default::default()
            },
        );
        ui.parent = ui.scene.add(
            ui.engine,
            clip,
            bounds,
            VisualSpec {
                transform: Prop::Slot(drag),
                hit: HitMode::IgnoreSubtree,
                ..Default::default()
            },
        );
    }
    let cover_x = main_left + if l.compact { 2.4 } else { 4. };
    let cover_y = cy - l.cover_h / 2.;
    let r = if l.compact { l.cover_h / 2. } else { 12. };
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
        ui.image_layer_with_role(
            cover,
            crate::image_view::ImageRole::Cover,
            cover_x,
            cover_y,
            l.cover_w,
            l.cover_h,
            r,
        );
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
    let author = data.author.as_str();
    let extra = data.extra.as_str();
    let error = data.plan.error;
    // Always reserve the two-line baseline so the title never jumps 9 dp when
    // authorName arrives asynchronously.
    let sub_h: f32 = 18.;
    let meta_h = 18.9 + 2. + sub_h;
    let main_h = (meta_h + if l.compact { 6.4 } else { 8. }).max(44.);
    if meta_w > 0. {
        let left = meta_left;
        let top = cy - meta_h / 2.;
        line(
            ui,
            [left, top, meta_w, 18.9],
            &[(title, 14., 550, palette.ink)],
            TextAlign::Left,
        );
        let sub_top = top + 20.9;
        let extra_gap = if author.is_empty() || extra.is_empty() {
            0.
        } else {
            4.
        };
        let extra_w = if extra.is_empty() {
            0.
        } else {
            ui.measure(extra, 12., false) + extra_gap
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
                [
                    left + author_w + extra_gap,
                    sub_top,
                    (extra_w - extra_gap).min((meta_w - author_w - extra_gap).max(0.)),
                    sub_h,
                ],
                &[(extra, 12., 400, tint)],
                TextAlign::Left,
            );
        }
        if error {
            let dot_gap = if author_w + extra_w > 0. { 4. } else { 0. };
            ui.rect(
                left + author_w + extra_w + dot_gap,
                sub_top + (sub_h - 6.4) / 2.,
                6.4,
                6.4,
                3.2,
                palette.danger,
            );
        }
    }
    ui.parent = parent;
    ui.hit(
        main_left,
        cy - main_h / 2.,
        main_w,
        main_h,
        data.plan.restore.action(),
    );

    let d = l.button;
    let mut bx = controls_left;
    for control in &data.plan.buttons {
        let bounds = [bx, cy - d / 2., d, d];
        if control.tone == Tone::Filled {
            capsule(ui, bounds, palette.soft, 0.);
        }
        let color = if control.intent.is_none() {
            alpha(palette.ink, 0.42)
        } else if control.tone == Tone::Muted {
            palette.muted
        } else {
            palette.ink
        };
        button(
            ui,
            bounds,
            &control.icon,
            17.6,
            color,
            action(control.intent),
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
    fn vod_tracks_give_all_spare_space_to_time_and_only_offer_next_in_pip() {
        for w in [320., 360., 520., 640., 861., 1280.] {
            for pip in [false, true] {
                let l = VodLayout::new(w, w, 0., pip);
                let area = Rect::from_xywh(l.pad, 0., w - 2. * l.pad, l.button);
                let [play, next, time, _, dm, cc, _, end] = l.row(area, w, pip, true, true, true);
                close(play.left, area.left);
                close(end.right, area.right);
                assert_eq!(next.width() > 0., pip);
                assert!(time.width() > 0. && time.right <= end.left);
                let disabled = l.row(area, w, pip, false, false, false);
                close(
                    disabled[2].width(),
                    time.width() + dm.width() + cc.width() + next.width(),
                );
            }
        }
    }

    #[test]
    fn live_controls_keep_both_flex_groups_at_phone_widths() {
        close(7.2 + live_right_offset(375.6, 3.2, 170., 196.), 186.8);
        close(7.2 + live_right_offset(375.6, 3.2, 170., 244.), 163.32);
        close(12. + live_right_offset(770., 8., 154., 255.2), 526.8);
    }

    #[test]
    fn mini_bar_visibility_and_touch_targets() {
        let program = crate::script::Script::new().unwrap().program();
        let status = Status {
            paused: false,
            ended: false,
            ..Status::default()
        };
        let icons = |w, queue| {
            mini_plan(&program, w, &status, &Value::Null, queue, false)
                .buttons
                .iter()
                .map(|b| b.icon.clone())
                .collect::<Vec<_>>()
        };
        let layout = |w, h, touch, queue| MiniLayout::new(w, h, touch, icons(w, queue).len());
        for (viewport, h) in [(320., 56.), (390., 72.), (750., 64.)] {
            let m = layout(viewport, h, true, true);
            close(m.radius, h / 2.);
            close(m.cover_w, m.cover_h);
            close(m.button, 44.);
            close(m.controls_width(), 132.);
            assert_eq!(icons(viewport, true), ["pause", "queue", "close"]);
            let no_queue = layout(viewport, h, true, false);
            close(no_queue.controls_width(), 88.);
            assert_eq!(icons(viewport, false), ["pause", "close"]);
        }
        let tablet = layout(1138., 64., true, true);
        assert_eq!(
            icons(1138., true),
            ["pause", "next", "history", "queue", "close"]
        );
        close(tablet.button, 44.);
        let desktop = layout(1280., 64., false, true);
        close(desktop.controls_width(), 196.);
        close(
            48. + 1184. - desktop.border - desktop.pad_right - desktop.controls_width(),
            1023.,
        );
        let desktop_no_queue = layout(1280., 64., false, false);
        close(desktop_no_queue.controls_width(), 156.);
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
