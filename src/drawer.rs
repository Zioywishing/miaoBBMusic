//! PlayerView's dark settings panel. All coordinates inside the scroll lane
//! are local to the panel. The stage owner handles motion and outside clicks.
use crate::{
    controls::{live_line, live_quality},
    model::{Action, Block, Button, Page, Route},
    playback::Status,
    ui::{Palette, Ui},
};
use serde_json::{Value, json};
use skia_safe::{
    AutoCanvasRestore, BlurStyle, ClipOp, Color, FontStyle, MaskFilter, Paint, PaintCap, PaintJoin,
    PaintStyle, Path, Rect,
    font_style::{Slant, Width},
    textlayout::{Paragraph, ParagraphBuilder, ParagraphStyle, TextAlign, TextStyle},
};
use std::cell::Cell;

type Box4 = [f32; 4];
const RATES: [f64; 9] = [0.5, 0.6, 0.75, 0.8, 0.9, 1., 1.25, 1.5, 2.];
const RATIOS: [(&str, &str); 4] = [
    ("fit", "适应"),
    ("fill", "填充"),
    ("16:9", "16:9"),
    ("4:3", "4:3"),
];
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

fn section_key(section: &str) -> &'static str {
    match section {
        "quality" => "drawer.section.quality",
        "line" => "drawer.section.line",
        "audio" | "audioQuality" => "drawer.section.audio",
        "speed" => "drawer.section.speed",
        "sleep" | "timer" => "drawer.section.sleep",
        "plugins" | "scenes" | "audioScenes" => "drawer.section.plugins",
        "settings" | "display" => "drawer.section.display",
        "info" => "drawer.section.info",
        "queue" => "drawer.section.queue",
        "loop" => "drawer.section.loop",
        "subtitles" | "tracks" => "drawer.section.subtitles",
        "danmaku" => "drawer.section.danmaku",
        "download" => "drawer.section.download",
        "extension" => "drawer.section.extension",
        _ => "drawer.section.hub",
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
    Action::Run("ui.params", value)
}
fn run(command: &'static str) -> Action {
    Action::Run(command, Value::Null)
}
fn button<'a>(blocks: &'a [Block], method: &'a str) -> Option<&'a Button> {
    buttons(blocks, method).next()
}
fn buttons<'a>(blocks: &'a [Block], method: &'a str) -> impl Iterator<Item = &'a Button> {
    blocks
        .iter()
        .flat_map(|b| match b {
            Block::Buttons(items) => items.as_slice(),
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
    section: &'a str,
    status: &'a Status,
    tracks: &'a [Block],
    queue: &'a Page,
    route: &'a Value,
    props: &'a Value,
    settings: &'a Value,
    touch: bool,
}

pub fn render(
    ui: &mut Ui<'_>,
    section: &str,
    status: &crate::playback::Status,
    tracks: &[Block],
    queue: &Page,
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
    let d = Drawer {
        section,
        status,
        tracks,
        queue,
        route,
        props,
        settings: ui.settings,
        touch: ui.w <= 600.
            || props["coarsePointer"]
                .as_bool()
                .unwrap_or(cfg!(target_os = "android")),
    };
    let full = props["fullscreen"] == true;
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
    let downloads =
        (section == "download").then(|| download_candidates(&ui.scene.script.program(), props));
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
    if full && live_selector(status.live, section) {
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
    let active_key = section_key(section);
    let mut section_slots = None;
    for key in DRAWER_SECTION_KEYS {
        let slots = ui
            .scene
            .disclosures
            .bind(ui.engine, key, key == active_key, ui.scene.reduced);
        if key == active_key {
            section_slots = slots;
        }
    }
    if !matches!(section, "subtitles" | "tracks") {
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
                flow.y += extensions.detail(
                    flow.ui,
                    &id,
                    inset,
                    start,
                    inner,
                    dpr,
                    !status.paused && !status.ended,
                );
                end = flow.y;
                return;
            } else if matches!(section, "plugins" | "audioScenes" | "scenes") {
                flow.y += extensions.catalog(flow.ui, inset, flow.y, inner, true, false);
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

fn quality(value: u32, live: bool) -> String {
    if live {
        return live_quality(value).into();
    }
    match value {
        0 => "默认",
        6 => "240P",
        16 => "360P",
        32 => "480P",
        64 => "720P",
        74 => "720P 60帧",
        80 => "1080P",
        112 => "1080P 高码率",
        116 => "1080P 60帧",
        120 => "4K",
        125 => "HDR",
        126 => "杜比视界",
        127 => "8K",
        _ => return format!("画质 {value}"),
    }
    .into()
}
fn audio(value: u32) -> String {
    match value {
        0 => "默认",
        30216 => "标准 · 64K AAC",
        30232 => "清晰 · 132K AAC",
        30280 => "高品质 · 192K AAC",
        30251 => "Hi-Res 无损 · FLAC",
        _ => return format!("音轨 {value}"),
    }
    .into()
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

enum HubRow<'a> {
    Link(&'a str, String, Action),
    AudioFocus(bool),
    Volume(f32),
}
impl HubRow<'_> {
    fn height(&self) -> f32 {
        match self {
            Self::Link(..) => 46.,
            Self::AudioFocus(_) => 58.4,
            Self::Volume(_) => 71.9,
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
        if self.settings["showVideoChapters"] == true {
            list(&self.props["chapters"])
        } else {
            &[]
        }
    }
    fn queue_enabled(&self) -> bool {
        self.settings["enablePlayQueue"] == true
            || self.queue.extra["enabled"] == true
            || self.queue_count() > 0
    }
    fn queue_count(&self) -> usize {
        if self.settings["enablePlayQueue"] == false {
            return 0;
        }
        self.queue.extra["items"].as_array().map_or_else(
            || {
                self.queue
                    .blocks
                    .iter()
                    .filter(|b| {
                        matches!(
                            b,
                            Block::Row {
                                action: Action::Run("queue.play", _),
                                ..
                            }
                        )
                    })
                    .count()
            },
            Vec::len,
        )
    }
    fn queue_label(&self) -> (&'static str, String) {
        let eps = self.episodes();
        let chapters = if self.chapters().is_empty() && self.settings["showVideoChapters"] != false
        {
            track_blocks(self.tracks, "章节", "")
                .iter()
                .filter(|block| {
                    matches!(
                        block,
                        Block::Row {
                            action: Action::Run("player.seek", _),
                            ..
                        }
                    )
                })
                .count()
        } else {
            self.chapters().len()
        };
        if !self.queue_enabled() {
            if eps > 0 {
                return ("合集", format!("{eps} 集"));
            }
            if chapters > 0 {
                return ("章节", format!("{chapters} 章"));
            }
            let parts = self.parts().len();
            if parts > 1 {
                return ("分 P", format!("{parts} P"));
            }
            let extra = &self.queue.extra;
            let meta = if s(&extra["playMode"]) == "single" {
                "单曲循环"
            } else if extra["autoNext"]
                .as_bool()
                .unwrap_or(self.settings["autoPlayNext"] == true)
            {
                "自动连播"
            } else {
                "顺序播放"
            };
            return ("播放模式", meta.into());
        }
        let count = self.queue_count();
        let title = if eps > 0 {
            "合集与队列"
        } else if chapters > 0 {
            "章节与队列"
        } else {
            "播放队列与分 P"
        };
        let meta = if count > 0 {
            format!("{count} 首")
        } else if eps > 0 {
            format!("合集 · {eps} 集")
        } else if chapters > 0 {
            format!("章节 · {chapters} 章")
        } else {
            format!("{} P", self.parts().len())
        };
        (title, meta)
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
    fn video_quality(&self) -> String {
        self.props["qualityLabel"]
            .as_str()
            .map(str::trim)
            .filter(|q| !q.is_empty())
            .map_or_else(
                || quality(self.video_quality_id(), self.status.live),
                str::to_owned,
            )
    }
    fn audio_quality(&self) -> String {
        let qn = self.audio_quality_id();
        let info = self.stream();
        if qn == 0 || (qn == 30251 && !info.hires_flac(qn)) {
            let label = info.codec("audioCodecLabel", "audioCodec");
            return if label.is_empty() {
                "默认".into()
            } else {
                label.into()
            };
        }
        audio(qn)
    }
    fn aspect(&self) -> (&'static str, &'static str) {
        let v = self
            .route
            .get("aspectRatio")
            .or_else(|| self.props.get("aspectRatio"))
            .unwrap_or(&self.settings["aspectRatio"]);
        RATIOS
            .iter()
            .copied()
            .find(|(k, _)| *k == s(v))
            .unwrap_or(RATIOS[0])
    }
    fn mirror(&self) -> bool {
        self.route
            .get("mirrorHorizontal")
            .or_else(|| self.props.get("mirrorHorizontal"))
            .unwrap_or(&self.settings["mirrorHorizontal"])
            == true
    }
    fn points(&self) -> [Option<u64>; 2] {
        ["loopA", "loopB"].map(|k| self.props.get(k).unwrap_or(&self.queue.extra[k]).as_u64())
    }
    fn subtitle_meta(&self) -> &str {
        if self.props["subtitleStatus"] == "loading"
            || self.tracks.iter().any(
                |b| matches!(b,Block::Row{title,meta,..} if title=="在线字幕" && meta=="正在加载…"),
            )
        {
            return "加载中";
        }
        let Some(first) = button(self.tracks, "tracks.primary") else {
            if self.props["subtitleNeedLogin"] == true
                || self
                    .tracks
                    .iter()
                    .any(|b| matches!(b,Block::Text(v) if v.contains("登录")))
            {
                return "需登录";
            }
            return "暂无";
        };
        if self.props["subtitleActive"] == false {
            return "已关";
        }
        if first.active {
            return &first.label;
        }
        buttons(self.tracks, "tracks.primary")
            .find(|b| b.active)
            .map_or("已关", |b| &b.label)
    }

    fn header(&self, ui: &mut Ui<'_>, x: f32, y: f32, w: f32) {
        let theme = ui.p;
        let title = match self.section {
            "extension" => "播放器插件",
            "plugins" | "scenes" | "audioScenes" => "音效与插件",
            "tracks" | "subtitles" => "字幕",
            "loop" => "区间循环与书签",
            "sleep" | "timer" => "定时关闭",
            "danmaku" => "弹幕设置",
            "info" => "媒体信息",
            "display" | "settings" => "画面设置",
            "download" => "缓存到本地",
            "queue" if !self.queue_enabled() => {
                if self.episodes() > 0 {
                    "合集"
                } else if !self.chapters().is_empty() {
                    "章节"
                } else if self.parts().len() > 1 {
                    "分 P"
                } else {
                    "播放模式"
                }
            }
            "queue" if self.episodes() > 0 => "合集与队列",
            "queue" => "播放队列",
            "quality" => "画质",
            "line" => "线路",
            "audio" | "audioQuality" => "音轨质量",
            "speed" => "播放速度",
            _ => "播放器设置",
        };
        let back = title != "播放器设置" && self.props["sidebarFromHub"] != false;
        let bar_area = Rect::from_xywh((x - 10.).max(0.), (y - 3.).max(0.), w + 20., 44.);
        let bar = crate::components::TopBar::layout(bar_area, 44., 0.);
        if back {
            crate::components::icon_button(
                ui,
                bar.back,
                "back",
                18.,
                theme.ink,
                more(if self.section == "extension" {
                    "plugins"
                } else {
                    ""
                }),
            );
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
        match self.section {
            "quality" | "audio" | "audioQuality" | "speed" | "line" => self.options(f),
            "sleep" | "timer" => self.sleep(f),
            "plugins" | "scenes" | "audioScenes" => self.plugins(f),
            "settings" | "display" => self.display(f),
            "info" => self.info(f),
            "queue" => self.queue(f),
            "loop" => self.practice(f),
            "subtitles" | "tracks" => return self.subtitles(f),
            "danmaku" => self.danmaku(f),
            _ => self.hub(f),
        }
        None
    }

    fn hub(&self, f: &mut Flow<'_, '_>) {
        use HubRow::*;
        let st = self.status;
        let mut play = Vec::new();
        let available = |ok: bool, tab: &str| {
            if ok && self.props["qualityPending"] != true {
                more(tab)
            } else {
                Action::None
            }
        };
        play.push(Link(
            "画质",
            self.video_quality(),
            available(!st.qualities.is_empty(), "quality"),
        ));
        if st.live {
            let line = live_line(&st.lines, st.line).into_owned();
            play.push(Link("线路", line, available(!st.lines.is_empty(), "line")));
        } else {
            play.push(Link(
                "音质",
                self.audio_quality(),
                available(!st.audio_qualities.is_empty(), "audio"),
            ));
            play.push(Link("倍速", format!("{}×", st.speed), more("speed")));
        }
        play.push(Volume(st.volume.clamp(0., 1.)));
        if !st.live && self.settings["showDanmaku"] == true {
            let count = self.danmaku_count();
            let enabled = self.props["danmakuEnabled"]
                .as_bool()
                .unwrap_or_else(|| button(self.tracks, "tracks.danmaku").is_some_and(|b| b.active));
            play.push(Link(
                "弹幕设置与发送",
                if enabled {
                    format!("已开 · {count}")
                } else {
                    "已关".into()
                },
                more("danmaku"),
            ));
        }
        if !st.live {
            let (title, meta) = self.queue_label();
            play.push(Link(title, meta, more("queue")));
        }
        play.push(Link(
            "截取当前画面",
            String::new(),
            run("player.screenshot"),
        ));
        let mut aspect = self.aspect().1.to_string();
        if self.mirror() {
            aspect.push_str(" · 镜像")
        }
        play.push(Link("画面设置", aspect, more("settings")));
        if !st.live {
            let pending = self.props["downloadPending"] == true;
            play.push(Link(
                "缓存到本地",
                if pending {
                    "添加中"
                } else {
                    "视频 / 音频"
                }
                .into(),
                if pending {
                    Action::None
                } else {
                    more("download")
                },
            ));
        }
        let info = self.stream();
        let source = if st.offline || info.flag("offline") {
            "本地缓存".into()
        } else if info.hires_flac(self.audio_quality_id()) {
            "Hi-Res FLAC".into()
        } else if info.flag("audioOnly") {
            self.audio_quality()
        } else {
            self.video_quality()
        };
        play.push(Link("媒体信息", source, more("info")));
        self.group(f, "播放", play);
        f.y += 14.;
        let mut tools = vec![AudioFocus(self.audio_focus())];
        if !st.live {
            if self.settings["showSubtitles"] == true {
                tools.push(Link("字幕", self.subtitle_meta().into(), more("tracks")));
            }
            let bookmarks = list(&self.queue.extra["bookmarks"]).len();
            let range = match self.points() {
                [Some(a), Some(b)] => format!("{}–{}", time(a), time(b)),
                _ if bookmarks > 0 => format!("{bookmarks} 个书签"),
                _ => "未设置".into(),
            };
            tools.push(Link("区间循环与书签", range, more("loop")));
        }
        let label = self.props["sleepLabel"]
            .as_str()
            .filter(|l| !l.is_empty())
            .unwrap_or("关闭");
        tools.push(Link("定时关闭", label.into(), more("sleep")));
        self.group(f, "扩展与工具", tools);
        f.y += 14.;
        let n = self.active_plugins() + usize::from(self.props["externalEffect"] == true);
        let meta = if n == 0 {
            "未启用".into()
        } else {
            format!("已启用 {n} 项")
        };
        self.group(f, "插件", vec![Link("管理插件", meta, more("plugins"))]);
        f.y += 14.;
    }

    fn group(&self, f: &mut Flow<'_, '_>, title: &str, rows: Vec<HubRow<'_>>) {
        let theme = f.ui.p;
        f.label(title);
        f.y += 6.;
        let height = 2. + rows.iter().map(HubRow::height).sum::<f32>();
        f.row(height, |ui, b @ [x, top, w, _]| {
            card(ui, b);
            let mut y = top + 1.;
            for (i, row) in rows.into_iter().enumerate() {
                let h = row.height();
                if i > 0 {
                    ui.rect(x + 15., y, w - 16., 1., 0., theme.line);
                }
                match row {
                    HubRow::Link(label, value, action) => {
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
                    HubRow::AudioFocus(on) => {
                        left(
                            ui,
                            [x + 15., y, w - 75., h],
                            "纯听省电模式",
                            (13., 400, theme.ink),
                        );
                        hit(
                            ui,
                            [x + 1., y, w - 2., h],
                            Action::Run("player.audioFocus", json!(!on)),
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
                    HubRow::Volume(v) => {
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

fn scene_save(nodes: &[Value], copy: bool) -> Action {
    Action::Input {
        label: if copy {
            "另存为新场景（同名会覆盖）"
        } else {
            "保存场景（同名会覆盖）"
        }
        .into(),
        initial: String::new(),
        submit: Box::new(Action::Run(
            "audioScenes.save",
            json!({"name":"$input","nodes":nodes}),
        )),
    }
}

fn scene_restore(scene: &Value) -> Action {
    // The host rechecks installed plugins and confirms partial restores.
    Action::Run("audioScenes.restore", json!({"id":scene["id"]}))
}

fn scene_remove(scene: &Value) -> Action {
    Action::Confirm(
        format!("删除场景「{}」？", s(&scene["name"])),
        Box::new(Action::Run("audioScenes.remove", json!({"id":scene["id"]}))),
    )
}

fn scene_menu(scene: &Value, active: &[Value], has_room: bool) -> Action {
    let id = &scene["id"];
    let name = s(&scene["name"]);
    let mut actions = vec![
        Button::new("恢复场景", scene_restore(scene)),
        Button::new(
            "重命名",
            Action::Input {
                label: "重命名场景".into(),
                initial: name.into(),
                submit: Box::new(Action::Run(
                    "audioScenes.rename",
                    json!({"id":id,"name":"$input"}),
                )),
            },
        ),
    ];
    if has_room {
        // Save a copy of the original scene, including unavailable plugins.
        actions.push(Button::new(
            "另存为",
            scene_save(list(&scene["nodes"]), true),
        ));
    }
    if !active.is_empty() {
        actions.push(Button::new(
            "用当前设置覆盖",
            Action::Confirm(
                format!("用当前音效设置覆盖场景「{name}」？"),
                Box::new(Action::Run(
                    "audioScenes.save",
                    json!({"id":id,"name":name,"nodes":active}),
                )),
            ),
        ));
    }
    Action::Menu(actions)
}

pub(crate) fn live_selector(live: bool, section: &str) -> bool {
    live && matches!(section, "quality" | "line")
}

impl Drawer<'_> {
    fn live_options(&self, ui: &mut Ui<'_>, popup: &mut crate::app::popup::Popup, stage: Box4) {
        let theme = ui.p;
        let st = self.status;
        let quality = self.section == "quality";
        let count = if quality {
            st.qualities.len()
        } else {
            st.lines.len()
        };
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
            let title = if quality {
                "直播画质"
            } else {
                "直播线路"
            };
            ui.text(
                title,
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
                for i in 0..count {
                    let (label, active, action) = if quality {
                        let q = st.qualities[i];
                        (
                            live_quality(q).to_owned(),
                            q == self.video_quality_id(),
                            Action::Run("player.quality", json!(q)),
                        )
                    } else {
                        (
                            live_line(&st.lines, i).into_owned(),
                            i == st.line,
                            Action::Run("player.line", json!(i)),
                        )
                    };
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
        let st = self.status;
        let first = f.y;
        match self.section {
            "line" => {
                for i in 0..st.lines.len() {
                    option(
                        f,
                        &live_line(&st.lines, i),
                        i == st.line,
                        Action::Run("player.line", json!(i)),
                        46.,
                    );
                }
            }
            "quality" => {
                for &value in &st.qualities {
                    option(
                        f,
                        &quality(value, st.live),
                        value == self.video_quality_id(),
                        Action::Run("player.quality", json!(value)),
                        46.,
                    );
                }
            }
            "audio" | "audioQuality" => {
                for &value in &st.audio_qualities {
                    option(
                        f,
                        &audio(value),
                        value == self.audio_quality_id(),
                        Action::Run("player.audioQuality", json!(value)),
                        46.,
                    );
                }
            }
            _ => {
                for rate in RATES {
                    option(
                        f,
                        &format!("{rate}×"),
                        (rate - st.speed).abs() < 0.005,
                        Action::Run("player.speed", json!(rate)),
                        46.,
                    );
                }
            }
        }
        if f.y > first {
            f.y -= 4.;
        }
    }

    fn sleep(&self, f: &mut Flow<'_, '_>) {
        let theme = f.ui.p;
        let mode = s(&self.props["sleepMode"]);
        let label = s(&self.props["sleepLabel"]);
        let fading = self.props["sleepFading"] == true;
        let active = fading || !matches!(mode, "" | "off") || !label.is_empty();
        let preset = self.props["sleepPreset"]
            .as_u64()
            .or_else(|| label.strip_suffix(" 分钟")?.parse().ok());
        if active {
            let summary = if fading {
                "音量渐弱中，即将暂停…".into()
            } else if mode == "end-of-track" {
                "当前视频播完后自动停止".into()
            } else if mode == "end-of-queue" {
                "当前队列播完后自动停止".into()
            } else {
                format!("将在 {label} 后渐弱暂停")
            };
            f.row(
                if self.touch { 59.6 } else { 51.6 },
                |ui, b @ [x, y, w, h]| {
                    panel(ui, b, 12., theme.soft, theme.strong);
                    let bw = if fading { 74. } else { 50. };
                    let r = [x + w - bw - 13., y + 9.8, bw, h - 19.6];
                    panel(ui, r, 20., theme.surface, theme.line);
                    center(
                        ui,
                        r,
                        if fading { "取消定时" } else { "取消" },
                        (12., 500, theme.ink),
                    );
                    hit(ui, r, Action::Run("player.timer", json!(0)));
                    left(
                        ui,
                        [x + 15., y, w - bw - 40., h],
                        &summary,
                        (13., 500, theme.ink),
                    );
                },
            );
            f.y += 12.;
        }
        let h = if self.touch { 48. } else { 46. };
        for minutes in [0_u64, 15, 30, 45, 60] {
            let title = if minutes == 0 {
                "关闭".into()
            } else {
                format!("{minutes} 分钟")
            };
            let selected = if active {
                preset == Some(minutes)
            } else {
                minutes == 0
            };
            option(
                f,
                &title,
                selected,
                Action::Run("player.timer", json!(minutes)),
                h,
            );
        }
        if !self.status.live {
            for (id, title) in [
                ("end-of-track", "播完当前视频停止"),
                ("end-of-queue", "播完当前队列停止"),
            ] {
                if id == "end-of-queue" && self.queue_count() < 2 && mode != id {
                    continue;
                }
                option(
                    f,
                    title,
                    mode == id,
                    Action::Run("player.timerEnd", json!(id)),
                    h,
                );
            }
        }
        f.y -= 4.;
    }

    fn audio_scenes(&self, f: &mut Flow<'_, '_>, nodes: &[Value], items: &[Value]) {
        let theme = f.ui.p;
        use miaobb_native_core::infrastructure::storage::sqlite::MAX_AUDIO_SCENES;

        // PlayerPluginList.vue uses the viewport breakpoint, not the width
        // of the panel or the type of pointing device.
        let size = if f.ui.w <= 600. { 44. } else { 40. };
        let manage = !items.is_empty() && self.route["drawerManageScenes"] == true;
        let room = items.len() < MAX_AUDIO_SCENES;
        let active: Vec<_> = if f.draw {
            nodes.iter().filter_map(scene_node).collect()
        } else {
            Vec::new()
        };
        f.row(
            if items.is_empty() { 32. } else { size },
            |ui, [x, y, w, h]| {
                left(ui, [x, y, w, h], "声效场景", (11.84, 400, theme.muted));
                if !items.is_empty() {
                    let end = x + w - size;
                    let color = if ui.hovered(end, y, size, h) {
                        theme.ink
                    } else {
                        theme.muted
                    };
                    right(
                        ui,
                        [end, y, size - 4., h],
                        if manage { "完成" } else { "管理" },
                        (12.16, 400, color),
                    );
                    hit(
                        ui,
                        [end, y, size, h],
                        params(json!({"drawerManageScenes":!manage})),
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
                    let count = format!("{} 个插件", saved.len());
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
                    hit(ui, [x, y, w - size, h], scene_menu(item, &active, room));
                    let delete = [x + w - size, center - size / 2., size, size];
                    let color = if ui.hovered(delete[0], delete[1], size, size) {
                        ui.rect(delete[0], delete[1], size, size, 4., theme.soft);
                        ui.p.danger
                    } else {
                        theme.muted
                    };
                    ui.icon("trash", x + w - size / 2. - 7.6, center - 7.6, 15.2, color);
                    hit(ui, delete, scene_remove(item));
                    ui.rect(x, y + h - 1., w, 1., 0., theme.line);
                });
            }
        });
        if !manage {
            f.row(45., |ui, [x, y, w, _]| {
                let selected = items
                    .iter()
                    .position(|scene| nodes.len() == active.len() && scene_matches(scene, &active));
                let bypass = if nodes.is_empty() {
                    Action::None
                } else {
                    Action::Run("player.pluginBypass", json!(true))
                };
                let mut entries = Vec::with_capacity(items.len() + 2);
                entries.push(crate::tabs::Entry::new(
                    "全部直通",
                    nodes.is_empty(),
                    bypass,
                ));
                for (i, item) in items.iter().enumerate() {
                    entries.push(crate::tabs::Entry::new(
                        s(&item["name"]),
                        selected == Some(i),
                        scene_restore(item),
                    ));
                }
                if room && !active.is_empty() {
                    entries.push(crate::tabs::Entry::new(
                        "+ 保存场景",
                        false,
                        scene_save(&active, false),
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
        let scenes_loading = !self.props["audioScenes"].is_object() && nodes.is_empty();
        let scenes = !nodes.is_empty() || !items.is_empty();
        if scenes_loading {
            f.row(32., |ui, b| {
                left(ui, b, "声效场景", (11.84, 400, theme.muted))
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
        f.disclose("drawer.audioScenes", scenes, |f| {
            self.audio_scenes(f, nodes, items);
        });
        let names = self.plugin_names();
        let n = self.active_plugins();
        // The scene strip owns bypass. Retain the newer one-click restore
        // button for the temporary snapshot kept by the native player.
        if (n > 0 && !scenes) || (n == 0 && self.props["pluginsBypassed"] == true) {
            f.row(55.6, |ui, b @ [x, y, w, h]| {
                card(ui, b);
                let description = if n == 0 {
                    "已全部直通".into()
                } else {
                    format!("已启用 {n} 个插件节点")
                };
                left(
                    ui,
                    [x + 13., y, w - 118., h],
                    &description,
                    (12., 500, theme.muted),
                );
                let btn = [x + w - 93., y + 9.8, 80., 36.];
                panel(ui, btn, 18., theme.surface, theme.line);
                center(
                    ui,
                    btn,
                    if n == 0 {
                        "恢复插件"
                    } else {
                        "全部直通"
                    },
                    (12., 500, theme.ink),
                );
                hit(ui, btn, Action::Run("player.pluginBypass", json!(n > 0)));
            });
            f.y += 10.4;
        }
        let expanded = n > 1 && self.route["drawerPluginOrder"] == true;
        if n > 1 {
            f.row(44., |ui, b @ [x, y, w, h]| {
                left(
                    ui,
                    [x + 14., y, w - 56., h],
                    "调整顺序",
                    (13., 500, theme.ink),
                );
                ui.icon(
                    if expanded { "up" } else { "down" },
                    x + w - 29.,
                    y + h / 2. - 7.6,
                    15.2,
                    theme.muted,
                );
                hit(ui, b, params(json!({"drawerPluginOrder":!expanded})));
            });
        }
        f.disclose("drawer.plugins.order", expanded, |f| {
            for (i, name) in names.iter().enumerate() {
                f.row(44., |ui, [x, y, w, h]| {
                    left(ui, [x + 14., y, w - 108., h], name, (13., 400, theme.ink));
                    for (dx, to, path) in [
                        (88., i.checked_sub(1), "M12 19V5 M5 12l7-7 7 7"),
                        (
                            44.,
                            (i + 1 < names.len()).then_some(i + 1),
                            "M12 5v14 M5 12l7 7 7-7",
                        ),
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
        if !names.is_empty() {
            f.row(34., |ui, b| {
                left(
                    ui,
                    b,
                    &format!("当前处理链：{}", names.join(" → ")),
                    (12., 400, theme.muted),
                )
            });
        }
    }

    fn display(&self, f: &mut Flow<'_, '_>) {
        let theme = f.ui.p;
        f.label("画面比例");
        f.y += 8.;
        let options = RATIOS.map(|(v, title)| {
            Button::new(title, params(json!({"aspectRatio":v}))).active(v == self.aspect().0)
        });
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
            let on = self.mirror();
            hit(ui, b, params(json!({"mirrorHorizontal":!on})));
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
        let mut rows = Vec::new();
        if st.offline || info.flag("offline") {
            rows.push(("播放来源", "本地离线缓存".to_owned()));
        }
        // A user-selected listening mode only suspends video decoding.
        // Keep the actual source dimensions visible when the track exists.
        let audio_only = info.flag("audioOnly");
        let dimensions = info.integer("videoWidth").zip(info.integer("videoHeight"));
        let has_quality =
            self.video_quality_id() > 0 || !s(&self.props["qualityLabel"]).trim().is_empty();
        if st.live {
            if has_quality && dimensions.is_some() {
                rows.push(("画质", self.video_quality()));
            }
            if st.line < st.lines.len() {
                rows.push(("线路", live_line(&st.lines, st.line).into_owned()));
            }
        }
        let video = if audio_only {
            "仅音频".into()
        } else if let Some((w, h)) = dimensions {
            let mut value = format!("{w} × {h}");
            if let Some(fps) = info.number("fps") {
                value += &format!(" · {}fps", (fps * 100.).round() / 100.);
            }
            value
        } else if has_quality {
            self.video_quality()
        } else {
            "—".into()
        };
        rows.push(("视频规格", video));
        if !audio_only {
            rows.push((
                "视频编码",
                spec(&[
                    info.codec("videoCodecLabel", "videoCodec"),
                    &info.bitrate("videoBitrateKbps"),
                ]),
            ));
        }
        rows.push(("音频规格", info.audio_spec()));
        let path = if audio_only {
            "仅音频"
        } else if self.audio_focus() {
            "纯听模式 · 视频解码已暂停"
        } else {
            "视频运行中"
        };
        rows.push(("解码路径", path.to_owned()));
        let chain = self.plugin_names();
        rows.push((
            "活跃插件链",
            if chain.is_empty() {
                "直通（未启用插件）".into()
            } else {
                chain.join(" → ")
            },
        ));
        if info.aac_fallback() {
            rows.push((
                "音轨状态",
                "设备不支持无损 FLAC，已自动回落高品质 AAC".into(),
            ));
        }
        let width = f.w - 130.;
        let mut height = 2.;
        let mut lines = Vec::new();
        for (title, value) in rows {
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
        let blocks = &self.queue.blocks;
        let points = self.points();
        let active = matches!(points,[Some(a),Some(b)] if b>a);
        let count = ms(self
            .props
            .get("loopCount")
            .unwrap_or(&self.queue.extra["loopCount"]));
        let clear = button(blocks, "queue.loopClear");
        f.row(32., |ui, [x, y, w, h]| {
            let summary = if active || count > 0 {
                format!("已循环 {count} 次")
            } else {
                "按 A / B 键快速标记区间".into()
            };
            left(
                ui,
                [x + 2.4, y, w - if clear.is_some() { 108. } else { 4.8 }, h],
                &summary,
                (13., 400, theme.muted),
            );
            if let Some(b) = clear {
                let r = [x + w - 102.4, y, 100., h];
                panel(ui, r, h / 2., theme.soft, theme.line);
                center(ui, r, "清除循环 (X)", (12., 500, theme.ink));
                hit(ui, r, b.action.clone());
            }
        });
        f.y += 14.;
        let row_h = if self.touch { 60. } else { 56.6 };
        f.row(2. + row_h * 2., |ui, b @ [x, y, w, _]| {
            card(ui, b);
            ui.rect(x + 13., y + 1. + row_h, w - 14., 1., 0., theme.line);
            for (i, (name, mark, nudge)) in [
                ("A 点", "queue.loopA", "queue.nudgeA"),
                ("B 点", "queue.loopB", "queue.nudgeB"),
            ]
            .into_iter()
            .enumerate()
            {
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
                let set = button(blocks, mark).map_or_else(|| run(mark), |b| b.action.clone());
                for (delta, label, dx, width) in
                    [(-500, "-0.5s", 171.2, 46.), (500, "+0.5s", 121.2, 48.6)]
                {
                    let r = [x + w - dx, cy - h / 2., width, h];
                    center(
                        ui,
                        r,
                        label,
                        (
                            12.,
                            400,
                            if points[i].is_some() {
                                theme.muted
                            } else {
                                theme.muted.with_a(89)
                            },
                        ),
                    );
                    if points[i].is_some() {
                        let mut args = payload(&set).clone();
                        args["deltaMs"] = json!(delta);
                        hit(ui, r, Action::Run(nudge, args));
                    }
                }
                let r = [x + w - 68.6, cy - h / 2., 55.6, h];
                panel(ui, r, 8., theme.hover, theme.line);
                center(ui, r, "设当前", (12., 550, theme.ink));
                hit(ui, r, set);
            }
        });
        f.y += 14.;
        self.practice_rates(f);
        f.y += 14.;
        let bookmarks = list(&self.queue.extra["bookmarks"]);
        f.row(19.5, |ui, b| {
            left(ui, b, "片段书签", (13., 500, theme.muted));
            right(
                ui,
                b,
                &format!("{}/50", bookmarks.len()),
                (12., 400, theme.muted),
            );
        });
        f.y += 10.;
        if active {
            let save=blocks.iter().find_map(|b|match b{
                Block::Buttons(items)=>items.iter().find(|v|matches!(&v.action,Action::Input{submit,..} if matches!(submit.as_ref(),Action::Run("queue.bookmarkSave",_)))),
                _=>None,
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
                    if let Some(btn) = save {
                        hit(ui, b, btn.action.clone());
                        if let Action::Input { submit, .. } = &btn.action {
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
        let mut saved = Vec::new();
        for b in blocks {
            match b {
                Block::Text(t) if t.contains("书签") => {
                    f.row(34., |ui, r| left(ui, r, t, (12., 400, theme.muted)))
                }
                Block::Buttons(items)
                    if items.iter().any(|v| {
                        matches!(
                            v.action,
                            Action::Run(
                                "queue.bookmarkSave" | "queue.bookmarks" | "queue.bookmarkRemove",
                                _
                            )
                        )
                    }) =>
                {
                    chips(f, items, 34., false)
                }
                Block::Row {
                    title,
                    meta,
                    action: Action::Run("queue.bookmarkApply", args),
                    buttons,
                    ..
                } => {
                    let bm = bookmarks
                        .iter()
                        .find(|v| v["id"] == args["id"])
                        .unwrap_or(&Value::Null);
                    saved.push((
                        ms(&bm["startMs"]),
                        ms(&bm["endMs"]),
                        ms(&bm["createdAt"]),
                        title,
                        meta,
                        args,
                        buttons,
                    ));
                }
                _ => {}
            }
        }
        saved.sort_by_key(|row| (row.0, row.1, row.2));
        for (i, (_, _, _, title, meta, args, buttons)) in saved.into_iter().enumerate() {
            f.y += if i == 0 { 10. } else { 4. };
            f.row(
                if self.touch { 54. } else { 50. },
                |ui, b @ [x, y, w, h]| {
                    panel(
                        ui,
                        b,
                        10.,
                        if meta.starts_with("循环中") {
                            theme.hover
                        } else {
                            theme.soft
                        },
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
                        meta,
                        (12., 400, theme.muted),
                    );
                    hit(ui, b, Action::Run("queue.bookmarkApply", args.clone()));
                    if let Some(delete) = buttons.first() {
                        ui.icon("trash", x + w - 34.6, y + h / 2. - 7.6, 15.2, theme.muted);
                        ui.hit(x + w - 49., y, 44., h, delete.action.clone());
                    }
                },
            );
        }
    }

    fn practice_rates(&self, f: &mut Flow<'_, '_>) {
        let theme = f.ui.p;
        let rate = (self.status.speed.clamp(0.5, 2.) * 100.).round() / 100.;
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
                    (3.4, 41.9, "-0.05", rate - 0.05),
                    (104., 45., "+0.05", rate + 0.05),
                ] {
                    let r = [sx + dx, y + 16.4, width, step];
                    let enabled = (0.5..=2.).contains(&next);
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
                    if enabled {
                        hit(
                            ui,
                            r,
                            Action::Run("player.speed", json!((next * 100.).round() / 100.)),
                        );
                    }
                }
                let readout = [sx + 47.7, y + 16.4, 54.6, step];
                if rate != 1. {
                    ui.rect(readout[0], readout[1], 54.6, step, step / 2., theme.hover);
                    hit(ui, readout, Action::Run("player.speed", json!(1.)));
                }
                center(
                    ui,
                    readout,
                    &format!("{rate:.2}×"),
                    (
                        13.,
                        600,
                        if rate == 1. {
                            theme.ink.with_a(115)
                        } else {
                            theme.ink
                        },
                    ),
                );
                let cw = (w - 26. - 3. * 5.6) / 4.;
                for (i, &v) in RATES[..8].iter().enumerate() {
                    let r = [
                        x + 13. + (i % 4) as f32 * (cw + 5.6),
                        y + 23. + stepper + (i / 4) as f32 * (cell + 5.6),
                        cw,
                        cell,
                    ];
                    if rate == v {
                        ui.rect(r[0], r[1], cw, cell, 8., theme.cta);
                    } else {
                        panel(ui, r, 8., theme.surface, theme.line);
                    }
                    let label = if v == 1. {
                        "1.0×".into()
                    } else {
                        format!("{v}×")
                    };
                    center(
                        ui,
                        r,
                        &label,
                        if rate == v {
                            (12., 600, theme.on_cta)
                        } else {
                            (12., 500, theme.muted)
                        },
                    );
                    hit(ui, r, Action::Run("player.speed", json!(v)));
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

fn controls_block(f: &mut Flow<'_, '_>, b: &Block, touch: bool) {
    let theme = f.ui.p;
    let h = if touch { 44. } else { 32. };
    match b {
        Block::Buttons(items) => chips(f, items, h, false),
        Block::Row {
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
        Block::Text(v) | Block::Empty(v) => {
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
        Block::Section(v) => f.label(v),
        _ => {
            if f.draw {
                f.y += f.ui.block(b, f.x, f.y, f.w);
            }
        }
    }
}

fn track_blocks<'a>(blocks: &'a [Block], name: &str, until: &str) -> &'a [Block] {
    let Some(start) = blocks
        .iter()
        .position(|b| matches!(b,Block::Section(v) if v==name))
    else {
        return &[];
    };
    let rest = &blocks[start + 1..];
    let end = rest
        .iter()
        .position(|b| matches!(b,Block::Section(v) if v==until))
        .unwrap_or(rest.len());
    &rest[..end]
}
fn group_buttons<'a>(blocks: &'a [Block], key: &str) -> &'a [Button] {
    blocks
        .iter()
        .find_map(|b| match b {
            Block::Buttons(v)
                if v.first()
                    .is_some_and(|v| matches!(&v.action,Action::Run(k,_) if *k==key)) =>
            {
                Some(v.as_slice())
            }
            _ => None,
        })
        .unwrap_or_default()
}

impl Drawer<'_> {
    fn subtitles(&self, f: &mut Flow<'_, '_>) -> Option<(usize, f32, f32)> {
        let theme = f.ui.p;
        let toggle = button(self.tracks, "tracks.subtitles");
        let blocks = track_blocks(self.tracks, "字幕与歌词", "章节");
        let blocks = if blocks.is_empty() && toggle.is_none() {
            self.tracks
        } else {
            blocks
        };
        let primary = group_buttons(blocks, "tracks.primary");
        let secondary = group_buttons(blocks, "tracks.secondary");
        let offsets = group_buttons(blocks, "tracks.offset");
        let cues: Vec<_> = blocks
            .iter()
            .filter_map(|b| match b {
                Block::Row {
                    action: Action::Run("player.seek", v),
                    ..
                } => Some(v),
                _ => None,
            })
            .collect();
        let active = cues.iter().rposition(|v| {
            ms(&v["ms"]) <= self.status.position_ms
                && v["endMs"]
                    .as_u64()
                    .is_none_or(|end| end > self.status.position_ms)
        });
        let h = if self.touch { 44. } else { 32. };
        if !primary.is_empty() {
            f.row(h, |ui, [x, y, w, h]| {
                let progress = if cues.is_empty() {
                    String::new()
                } else if let Some(i) = active {
                    format!("{} / {}", i + 1, cues.len())
                } else {
                    format!("共 {} 句", cues.len())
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
                        let label = if off { "关闭" } else { b.label.as_str() };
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
        } else if let Some(btn) = toggle {
            f.row(58.4, |ui, b @ [x, y, w, h]| {
                card(ui, b);
                left(
                    ui,
                    [x + 15., y, w - 75., h],
                    "字幕与歌词",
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
        if !secondary.is_empty() || offsets.len() >= 3 {
            f.row(h, |ui, [x, y, w, h]| {
                if !secondary.is_empty() {
                    let selected = secondary.iter().find(|v| v.active).unwrap_or(&secondary[0]);
                    let value = if payload(&selected.action)["track"].is_null() {
                        "关闭"
                    } else {
                        &selected.label
                    };
                    let width = (ui.measure(value, 13., false) + 62.).min(w - 180.);
                    left(ui, [x, y, 26., h], "双语", (12., 400, theme.muted));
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
                if offsets.len() >= 3 {
                    right(ui, [x, y, w - 123.2, h], "偏移", (12., 400, theme.muted));
                    let label = offsets[1]
                        .label
                        .trim_start_matches("复位（")
                        .trim_end_matches(" 秒）");
                    let value = if label == "已同步" {
                        "0.0s".into()
                    } else {
                        format!("{label}s")
                    };
                    for (i, (dx, width, title)) in [
                        (120., 32., "−"),
                        (84.8, 49.6, value.as_str()),
                        (32., 32., "+"),
                    ]
                    .into_iter()
                    .enumerate()
                    {
                        let r = [x + w - dx, y, width, h];
                        let disabled = i == 1 && label == "已同步";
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
        let query = if cues.len() >= 15 {
            s(&self.route["drawerSubtitleQuery"]).trim().to_lowercase()
        } else {
            String::new()
        };
        if cues.len() >= 15 {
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
                            "搜索字幕或歌词…"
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
                            label: "搜索字幕或歌词…".into(),
                            initial: query.clone(),
                            submit: Box::new(params(json!({"drawerSubtitleQuery":"$input"}))),
                        },
                    );
                    if !query.is_empty() {
                        ui.icon("close", x + w - 28., y + h / 2. - 7., 14., theme.muted);
                        ui.hit(
                            x + w - 42.,
                            y,
                            42.,
                            h,
                            params(json!({"drawerSubtitleQuery":""})),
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
            for block in blocks {
                match block {
                    Block::Section(name) if name == "第二字幕" => continue,
                    Block::Buttons(v)
                        if !v.is_empty()
                            && (v.as_slice() == primary || v.as_slice() == secondary) =>
                    {
                        continue;
                    }
                    Block::Buttons(v) if v.len() >= 3 && v.as_slice() == offsets => {
                        if v.len() > 3 {
                            chips(f, &v[3..], h, false);
                        }
                    }
                    Block::Row {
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
                    _ => controls_block(f, block, self.touch),
                }
                f.y += 5.6;
            }
            if !query.is_empty() && !matched_any {
                f.notice("未找到匹配的字幕");
            }
            if blocks.is_empty() && toggle.is_none() {
                f.notice("暂无字幕");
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
        let queue_enabled = self.queue_enabled();
        let queue_len = self.queue_count();
        let season_len = self.episodes();
        let parts = self.parts();
        let chapters = self.chapters();
        let mut tracks = Vec::new();
        if chapters.is_empty() && self.settings["showVideoChapters"] != false {
            for b in track_blocks(self.tracks, "章节", "") {
                if let Block::Row {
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
        let mut options = Vec::new();
        if !chapters.is_empty() {
            options.push(("chapters", "章节", chapters.len()));
        }
        if season_len > 0 {
            options.push(("season", "合集", season_len));
        }
        if parts.len() > 1 {
            options.push(("parts", "分 P", parts.len()));
        }
        if queue_enabled {
            let short = options.len() >= 3;
            options.push(("queue", if short { "队列" } else { "播放队列" }, queue_len));
        }
        let tabs = if queue_enabled {
            (!chapters.is_empty() && (season_len > 0 || parts.len() > 1 || queue_len > 0))
                || (season_len > 0 && (parts.len() > 1 || queue_len > 0))
        } else {
            options.len() > 1
        };
        let selected = s(&self.route["drawerQueueTab"]);
        let tab = if tabs && options.iter().any(|(k, _, _)| *k == selected) {
            selected
        } else if queue_enabled
            && tabs
            && queue_len > 0
            && extra["currentIndex"].as_i64().unwrap_or(-1) >= 0
        {
            "queue"
        } else if season_len > 0 {
            "season"
        } else if parts.len() > 1 {
            "parts"
        } else if !chapters.is_empty() {
            "chapters"
        } else if queue_enabled {
            "queue"
        } else {
            ""
        };
        f.row(57.2, |ui, r @ [x, y, w, h]| {
            card(ui, r);
            let (label, path) = match s(&extra["playMode"]) {
                "single" => (
                    "单曲循环",
                    Some("M17 2l4 4-4 4 M3 11V9a3 3 0 0 1 3-3h15 M7 22l-4-4 4-4 M21 13v2a3 3 0 0 1-3 3H3 M11 11l1-1v4"),
                ),
                "loop" if queue_enabled => ("列表循环", None),
                "shuffle" if queue_enabled => (
                    "随机",
                    Some("M18 3l3 3-3 3 M18 15l3 3-3 3 M3 6h2c7 0 7 12 14 12h2 M3 18h2c2 0 3-1 5-3 M14 9c2-2 3-3 5-3h2"),
                ),
                _ => (if queue_enabled { "顺序" } else { "顺序播放" }, None),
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
            let on = extra["autoNext"]
                .as_bool()
                .unwrap_or(self.settings["autoPlayNext"] == true);
            left(
                ui,
                [x + w - 113., y, 54., h],
                "自动连播",
                (13., 400, theme.secondary),
            );
            let toggle_x = (x + 8.2 + bw + 8.).min(x + w - 113.);
            ui.hit(
                toggle_x,
                y,
                (x + w - toggle_x).max(100.),
                h,
                Action::Run("queue.autoNext", json!({"enabled": !on})),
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
        if tabs {
            f.y += 14.;
            let choices: Vec<_> = options
                .iter()
                .map(|&(key, label, count)| {
                    Button::new(
                        format!("{label} ({count})"),
                        params(json!({"drawerQueueTab":key,"drawerQuery":""})),
                    )
                    .active(tab == key)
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
                let episodes = self.season_head(f);
                self.episode_list(f, "season", episodes);
            } else if tab == "chapters" {
                f.label(&format!("视频章节 ({})", chapters.len()));
                f.y += 8.;
                self.episode_list(f, "chapters", chapters);
            } else {
                if parts.len() > 1 && (!tabs || tab == "parts") {
                    f.label(&format!("分 P ({})", parts.len()));
                    f.y += 8.;
                    self.episode_list(f, "parts", parts);
                    if !tabs && queue_enabled {
                        f.y += 14.;
                    }
                }
                if queue_enabled && tab == "queue" {
                    self.queue_items(f);
                }
            }
        });
    }

    fn current_episode(&self, ep: &Value, vid: &str) -> bool {
        let pgc_ep = ms(&self.detail()["pgc"]["epId"]);
        (pgc_ep > 0 && pgc_ep == ms(&ep["epId"]))
            || (!vid.is_empty() && (episode_id(ep) == vid || ep["videoId"] == vid))
    }

    fn season_head(&self, f: &mut Flow<'_, '_>) -> &[Value] {
        let theme = f.ui.p;
        let season = self.season();
        let sections = list(&season["sections"]);
        let vid = self.video_id();
        let current = |ep: &Value| self.current_episode(ep, &vid);
        let active = sections
            .iter()
            .position(|v| list(&v["episodes"]).iter().any(current))
            .unwrap_or_default();
        let chosen = self.route["drawerSeason"]
            .as_u64()
            .map_or(active, |i| i as usize);
        let Some(section) = sections.get(chosen).or_else(|| sections.first()) else {
            return &[];
        };
        let count = self.episodes();
        let queue_enabled = self.queue_enabled();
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
                            params(json!({"drawerSeason":i,"drawerQuery":""})),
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

    fn episode_list(&self, f: &mut Flow<'_, '_>, kind: &str, items: &[Value]) {
        let theme = f.ui.p;
        let chapter = kind == "chapters";
        let part = kind == "parts";
        let query = if items.len() >= 15 {
            s(&self.route["drawerQuery"]).trim().to_lowercase()
        } else {
            String::new()
        };
        if items.len() >= 15 {
            let hint = if chapter {
                "筛章节…"
            } else if part {
                "筛分 P…"
            } else {
                "筛合集…"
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
                            submit: Box::new(params(json!({"drawerQuery":"$input"}))),
                        },
                    );
                    if !query.is_empty() {
                        ui.icon("close", x + w - 28., y + h / 2. - 7., 14., theme.muted);
                        ui.hit(x + w - 42., y, 42., h, params(json!({"drawerQuery":""})));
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

    fn queue_items(&self, f: &mut Flow<'_, '_>) {
        let theme = f.ui.p;
        let count = self.queue_count();
        let extra = &self.queue.extra;
        let reorder = count > 1 && self.route["drawerReorder"] == true;
        let actions = group_buttons(&self.queue.blocks, "queue.mode");
        let clear = actions
            .iter()
            .find(|v| matches!(v.action, Action::Confirm(..)));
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
                &format!("播放队列 ({count})"),
                (12., 500, theme.muted),
            );
            let mut dx = x + w - 3.2;
            if let Some(button) = clear.filter(|_| !reorder) {
                dx -= 44.8;
                let r = [dx, y, 44.8, h];
                center(ui, r, "清空", (12., 500, theme.muted));
                hit(ui, r, button.action.clone());
            }
            if count > 1 {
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
                    if reorder { "完成" } else { "排序" },
                    (12., 500, if reorder { theme.ink } else { theme.muted }),
                );
                hit(ui, r, params(json!({"drawerReorder":!reorder})));
            }
        });
        f.y += 8.;
        let loading =
            count == 0
                && extra["ready"] == false
                && !self.queue.blocks.iter().any(
                    |b| matches!(b, Block::Buttons(v) if v.iter().any(|btn| btn.label == "重试")),
                );
        let reorder_slots = f.ui.scene.disclosures.bind(
            f.ui.engine,
            "drawer.queue.reorder",
            reorder,
            f.ui.scene.reduced,
        );
        let mut index = 0_usize;
        let mut practice = false;
        for block in &self.queue.blocks {
            match block {
                Block::Section(label) => {
                    practice = !label.starts_with("播放队列");
                    continue;
                }
                _ if practice => continue,
                Block::Buttons(items) if items.as_slice() == actions => continue,
                Block::Empty(_) if count == 0 => continue,
                Block::Text(t) if loading && t == "正在读取播放设置…" => continue,
                Block::Row {
                    title,
                    meta,
                    action,
                    buttons,
                    ..
                } => {
                    let i = index;
                    index += 1;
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
                        let row = &extra["items"][i];
                        let sub = if row.is_object() {
                            format!(
                                "{} · {}",
                                s(&row["authorName"]),
                                time(ms(&row["durationMs"]))
                            )
                        } else {
                            meta.clone()
                        };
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
                        let menu = match buttons.first().map(|v| &v.action) {
                            Some(Action::Menu(opts)) => opts.as_slice(),
                            _ => buttons.as_slice(),
                        };
                        let get = |method: &str| {
                            menu.iter()
                                .find(|btn| matches!(&btn.action,Action::Run(op,_) if *op==method))
                        };
                        if reorder {
                            let (shift, opacity) = reorder_slots
                                .map(|(s, o)| (Some(s), Some(o)))
                                .unwrap_or((None, None));
                            crate::controls::layer(ui, shift, opacity, true, |ui| {
                                for (n, key, path) in [
                                    (1., "queue.up", "M12 19V5 M5 12l7-7 7 7"),
                                    (0., "queue.down", "M12 5v14 M5 12l7 7 7-7"),
                                ] {
                                    let sx = x + w - size - 5. - n * (size + 4.);
                                    let button = get(key);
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
                                    ui.hit(
                                        sx,
                                        y,
                                        size,
                                        h,
                                        button.map_or(Action::None, |v| v.action.clone()),
                                    );
                                }
                            });
                        } else if let Some(remove) = get("queue.remove") {
                            let sx = x + w - size - 5.;
                            ui.icon(
                                "trash",
                                sx + size / 2. - 8.,
                                y + h / 2. - 8.,
                                16.,
                                theme.muted,
                            );
                            ui.hit(sx, y, size, h, remove.action.clone());
                        }
                    });
                }
                _ => {
                    controls_block(f, block, self.touch);
                    f.y += 6.;
                }
            }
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
            } else {
                f.row(53.5, |ui, b| {
                    card(ui, b);
                    center(
                        ui,
                        b,
                        "队列为空，可从视频详情或收藏添加。",
                        (13., 400, theme.muted),
                    );
                });
            }
        }
    }
}

impl Drawer<'_> {
    fn danmaku_count(&self) -> u64 {
        self.props["danmakuCount"]
            .as_u64()
            .or_else(|| {
                self.tracks.iter().find_map(|b| {
                    if let Block::Section(v) = b {
                        v.strip_prefix("弹幕 · ")?.strip_suffix(" 条")?.parse().ok()
                    } else {
                        None
                    }
                })
            })
            .unwrap_or_default()
    }

    fn danmaku(&self, f: &mut Flow<'_, '_>) {
        let theme = f.ui.p;
        let settings = &self.settings["danmaku"];
        let toggle = button(self.tracks, "tracks.danmaku");
        let enabled = toggle.map_or(self.props["danmakuEnabled"] == true, |t| t.active);
        f.row(62., |ui, b @ [x, y, w, h]| {
            card(ui, b);
            left(ui, [x + 15., y, 60., h], "弹幕显示", (14., 600, theme.ink));
            left(
                ui,
                [x + 79., y, w - 146., h],
                &format!("共 {} 条弹幕", self.danmaku_count()),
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
        let mode = self.route["drawerDmMode"].as_u64().unwrap_or(1);
        let color = self.route["drawerDmColor"].as_str().unwrap_or("#FFFFFF");
        f.row(40.4,|ui,b @ [x,y,w,h]|{
            panel(ui,b,h/2.,theme.soft,theme.line);
            let guest=ui.auth["status"]=="anonymous";
            let hint=if guest{"登录后发送弹幕"}else{"发一条友善的弹幕…"};
            left(ui,[x+17.,y,w-82.,h],hint,(13.,400,ui.p.tertiary));
            right(ui,[x+17.,y,w-36.,h],"发送",(12.,550,theme.muted.with_a(140)));
            let send=Action::Run("danmaku.send",json!({"cid":self.part_id(),"partId":self.part_id(),"videoId":self.video_id(),
                "bvid":self.video_id(),"text":"$input","timeMs":self.status.position_ms,"color":color,"mode":mode,"fontSize":25}));
            hit(ui,b,if guest{Action::Go(Route::root("login"))}else{Action::Input{label:hint.into(),initial:String::new(),submit:Box::new(send)}});
        });
        f.y += 9.6;
        f.row(38.8, |ui, [x, y, w, h]| {
            let entries = [
                crate::tabs::Entry::new("滚动", mode == 1, params(json!({"drawerDmMode": 1}))),
                crate::tabs::Entry::new("顶部", mode == 5, params(json!({"drawerDmMode": 5}))),
                crate::tabs::Entry::new("底部", mode == 4, params(json!({"drawerDmMode": 4}))),
            ];
            crate::tabs::segmented(ui, "drawer.danmaku.mode", x, y, w, h, &entries, 12.);
        });
        f.y += 9.6;
        f.row(28.4, |ui, [x, y, w, h]| {
            let colors: [u32; 8] = [
                0xffffff, 0xfe0302, 0xff7204, 0xffff00, 0x00cd00, 0x66ccff, 0xcc0273, 0x89d5ff,
            ];
            for (i, rgb) in colors.into_iter().enumerate() {
                let value = format!("#{rgb:06X}");
                let left = x + 2.4 + i as f32 * (w - 26.8) / 7.;
                let top = y + 3.2;
                if color == value {
                    ui.rect(left - 4., top - 4., 30., 30., 15., theme.ink);
                    ui.rect(left - 2., top - 2., 26., 26., 13., theme.surface);
                }
                panel(
                    ui,
                    [left, top, 22., 22.],
                    11.,
                    Color::new(0xff000000 | rgb),
                    Color::new(0x5cffffff),
                );
                ui.hit(left - 6., y, 34., h, params(json!({"drawerDmColor":value})));
            }
        });
        f.y += 14.;
        let style = |key: &str| {
            buttons(self.tracks, "tracks.style").find(|b| payload(&b.action)["key"] == key)
        };
        let number = |key: &str, default: f32| {
            style(key)
                .and_then(|b| {
                    let raw = b.label.split_whitespace().last()?;
                    let v = raw.trim_end_matches(['×', '%']).parse::<f32>().ok()?;
                    Some(if raw.ends_with('%') { v / 100. } else { v })
                })
                .unwrap_or_else(|| settings[key].as_f64().map_or(default, |v| v as f32))
        };
        let opacity = number("opacity", 0.85);
        let area = number("area", 0.5);
        let size = number("fontSize", 20.);
        let speed = number("speed", 1.);
        let area_h = 40.4;
        f.row(262.4 + area_h, |ui, b @ [x, y, w, _]| {
            card(ui, b);
            let tw = w - 30.;
            for (dy, title, label, key, v, min, max, step) in [
                (
                    15.,
                    "透明度",
                    format!("{:.0}%", opacity * 100.),
                    "opacity",
                    opacity,
                    0.2,
                    1.,
                    0.05,
                ),
                (
                    121.2 + area_h,
                    "字号",
                    format!("{size:.0}px"),
                    "fontSize",
                    size,
                    14.,
                    28.,
                    1.,
                ),
                (
                    190.3 + area_h,
                    "速度",
                    format!("{speed:.1}×"),
                    "speed",
                    speed,
                    0.6,
                    1.6,
                    0.1,
                ),
            ] {
                let row = [x + 15., y + dy, tw, 19.5];
                left(ui, row, title, (13., 400, theme.secondary));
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
                "显示区域",
                (13., 400, theme.secondary),
            );
            let ty = y + 109.2;
            let entries = [
                crate::tabs::Entry::new(
                    "1/4",
                    (area - 0.25).abs() < 0.01,
                    Action::Run("tracks.style", json!({"key": "area", "value": 0.25})),
                ),
                crate::tabs::Entry::new(
                    "1/2",
                    (area - 0.5).abs() < 0.01,
                    Action::Run("tracks.style", json!({"key": "area", "value": 0.5})),
                ),
                crate::tabs::Entry::new(
                    "3/4",
                    (area - 0.75).abs() < 0.01,
                    Action::Run("tracks.style", json!({"key": "area", "value": 0.75})),
                ),
                crate::tabs::Entry::new(
                    "全屏",
                    (area - 1.0).abs() < 0.01,
                    Action::Run("tracks.style", json!({"key": "area", "value": 1.0})),
                ),
            ];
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
        f.row(222.8, |ui, b @ [x, y, w, _]| {
            card(ui, b);
            for (i, (label, key, switch_key, field)) in [
                ("屏蔽顶部", "top", "drawer.danmaku.top", "blockTop"),
                ("屏蔽底部", "bottom", "drawer.danmaku.bottom", "blockBottom"),
                ("屏蔽滚动", "scroll", "drawer.danmaku.scroll", "blockScroll"),
                (
                    "防重叠",
                    "overlap",
                    "drawer.danmaku.overlap",
                    "preventOverlap",
                ),
            ]
            .into_iter()
            .enumerate()
            {
                let btn = style(key);
                let on = btn.map_or_else(
                    || settings[field].as_bool().unwrap_or(key == "overlap"),
                    |b| {
                        if key == "overlap" {
                            b.active
                        } else {
                            !b.active
                        }
                    },
                );
                let top = y + 1. + 55.2 * i as f32;
                if i > 0 {
                    ui.rect(x + 15., top, w - 16., 1., 0., theme.line);
                }
                left(
                    ui,
                    [x + 15., top, w - 75., 55.2],
                    label,
                    (13., 400, theme.ink),
                );
                let action = btn.map_or_else(
                    || Action::Run("tracks.style", json!({"key":key})),
                    |v| v.action.clone(),
                );
                hit(ui, [x + 1., top, w - 2., 55.2], action);
                switch(ui, switch_key, x + w - 15., top + 27.6, on, Action::None);
            }
        });
        for block in self
            .tracks
            .iter()
            .take_while(|b| !matches!(b,Block::Section(s) if s=="字幕与歌词" || s=="章节"))
        {
            if matches!(block, Block::Row { .. } | Block::Empty(_) | Block::Text(_)) {
                controls_block(f, block, self.touch);
            }
        }
    }
}

use crate::bindings::Program;
use crate::download_batch::{WINDOW, decide as decide_download, selectable};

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
        let values: Vec<_> = list(&plan["qualities"])
            .iter()
            .filter_map(|v| v.as_u64().and_then(|n| u32::try_from(n).ok()))
            .collect();
        let buttons: Vec<_> = values
            .iter()
            .map(|&qn| {
                let action = if plan["canEdit"] != true {
                    Action::None
                } else {
                    params(json!({"drawerQuality":qn}))
                };
                Button::new(quality(qn, false), action).active(plan["quality"] == qn)
            })
            .collect();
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
        for (mode, title) in [("video", "缓存完整视频"), ("audio", "仅缓存音频")] {
            if mode == "audio" {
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
                download_button(ui, b, title, mode == "video", action);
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
        let switch = |audio| {
            if plan["canEdit"] != true {
                Action::None
            } else {
                params(json!({"drawerAudio":audio}))
            }
        };
        let modes = [
            Button::new("视频", switch(false)).active(!audio),
            Button::new("仅音频", switch(true)).active(audio),
        ];
        f.row(if self.touch { 44.4 } else { 40.4 }, |ui, b| {
            segments(ui, "drawer.download.mode", b, &modes, 12.)
        });
        if !audio {
            f.y += 7.2;
            self.download_qualities(f, true, &plan);
        }
        f.y += 7.2;
        let all = available
            .get(..ms(&plan["all"]) as usize)
            .unwrap_or_default();
        let update = |keys: &[&str], limit: bool| {
            params(json!({"drawerDownloads":keys,"drawerDownloadFor":current,"drawerLimit":limit}))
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
                    ui.hit(x, y, 86., h, update(all, false));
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
                    let enabled = selectable(item, mode) && plan["canEdit"] == true;
                    let on = chosen.iter().any(|v| v["key"] == item["key"]);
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
                        let mut keys: Vec<_> = chosen.iter().map(|v| s(&v["key"])).collect();
                        let key = s(&item["key"]);
                        let limit = !on && plan["canAdd"] != true;
                        if on {
                            keys.retain(|v| *v != key);
                        } else if !limit {
                            keys.push(key);
                        }
                        ui.hit(0., y, w, h, update(&keys, limit));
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

    #[test]
    fn unavailable_scene_can_be_copied_renamed_or_deleted_without_active_nodes() {
        let item =
            json!({"id":"s","name":"夜间","nodes":[{"pluginId":"missing","nodeId":"effect"}]});
        let Action::Menu(menu) = scene_menu(&item, &[], true) else {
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
        let Action::Confirm(_, remove) = scene_remove(&item) else {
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
        let Action::Input { submit, .. } = scene_save(&nodes, false) else {
            panic!()
        };
        assert_eq!(
            *submit,
            Action::Run("audioScenes.save", json!({"name":"$input","nodes":nodes}))
        );
        let item = json!({"id":"s","name":"通勤"});
        let Action::Menu(menu) = scene_menu(&item, &nodes, false) else {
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
