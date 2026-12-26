//! Native watch page. The media anchor and the tab bars are siblings of the
//! scroll surfaces so replacing the artwork with the live stage never reflows
//! the page. Dimensions follow VideoDetailView.vue and its child components.
use crate::model::{Action, Block, Button, Card, Page, Route};
use crate::ui::Ui;
use chrono::{DateTime, Local};
use regex::Regex;
use serde_json::{Value, json};
use skia_safe::textlayout::{
    Paragraph, ParagraphBuilder, ParagraphStyle, PlaceholderAlignment, PlaceholderStyle,
    RectHeightStyle, RectWidthStyle, TextBaseline, TextStyle,
};
use skia_safe::{
    AutoCanvasRestore, BlurStyle, Color, FontStyle, MaskFilter, Paint, PaintCap, PaintJoin,
    PaintStyle, Path, Rect, font_style,
};
use std::cell::RefCell;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::sync::LazyLock;
use std::time::{SystemTime, UNIX_EPOCH};

const DESKTOP: f32 = 1000.;
const COLUMN_GAP: f32 = 24.;
const TAB_GAP: f32 = 4.;

// Keep the same 1/64px precision as PageFrame for repeated CSS lengths.
fn layout_px(dp: f32) -> f32 {
    (dp * 64.).floor() / 64.
}

fn s(v: &Value) -> &str {
    v.as_str().unwrap_or_default().trim()
}

fn n(v: &Value) -> u64 {
    v.as_u64().or_else(|| s(v).parse().ok()).unwrap_or_default()
}

fn rows(v: &Value) -> &[Value] {
    v.as_array().map(Vec::as_slice).unwrap_or_default()
}

fn coarse_pointer(settings: &Value) -> bool {
    settings["coarsePointer"]
        .as_bool()
        .unwrap_or(cfg!(target_os = "android"))
}

// Matches @media (max-width: 600px), (pointer: coarse). Viewport-only
// rules such as the title font size and mobile tab height stay independent.
fn touch(ui: &Ui<'_>) -> bool {
    ui.w <= 600. || coarse_pointer(ui.settings)
}

fn local(changes: Value) -> Action {
    Action::Run("ui.params", changes)
}

fn detail_change(route: &Route, patch: Value) -> Action {
    let mut params = route.params.clone();
    if let Value::Object(map) = patch {
        for (key, value) in map {
            params[key] = value;
        }
    }
    Action::Replace(Route::new("detail", params))
}

fn space(mid: &Value) -> Action {
    match n(mid) {
        0 => Action::None,
        mid => Action::Go(Route::new("space", json!({"mid":mid}))),
    }
}

fn copy(value: &str) -> Action {
    Action::Run("ui.copy", json!({"text": value}))
}

fn count(value: u64, tab: bool) -> String {
    let (scale, unit) = match value {
        100_000_000.. if !tab => (100_000_000, "亿"),
        10_000.. => (10_000, "万"),
        1_000.. if tab => (1_000, "k"),
        _ => return value.to_string(),
    };
    let scaled = format!("{:.1}", value as f64 / scale as f64);
    format!("{}{unit}", scaled.trim_end_matches(".0"))
}

fn timestamp(ms: u64) -> String {
    let sec = ms / 1000;
    if sec >= 3600 {
        format!("{}:{:02}:{:02}", sec / 3600, sec / 60 % 60, sec % 60)
    } else {
        format!("{:02}:{:02}", sec / 60, sec % 60)
    }
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64
}

fn epoch_ms(value: u64) -> u64 {
    if value > 1_000_000_000_000 {
        value
    } else {
        value * 1000
    }
}

fn date(value: u64, relative: bool) -> String {
    if value == 0 {
        return String::new();
    }
    let ms = epoch_ms(value);
    if relative {
        let age = now_ms().saturating_sub(ms) / 1000;
        match age {
            0..60 => return "刚刚".into(),
            60..3600 => return format!("{}分钟前", age / 60),
            3600..86400 => return format!("{}小时前", age / 3600),
            86400..604800 => return format!("{}天前", age / 86400),
            _ => {}
        }
    }
    let Ok(ms) = i64::try_from(ms) else {
        return String::new();
    };
    DateTime::from_timestamp_millis(ms)
        .map(|t| t.with_timezone(&Local).format("%Y-%m-%d").to_string())
        .unwrap_or_default()
}

#[derive(Debug)]
struct Layout {
    left: f32,
    top: f32,
    main: f32,
    rail: f32,
    height: f32,
    stage: [f32; 4],
    back_height: f32,
    back_y: f32,
}

impl Layout {
    fn new(vw: f32, vh: f32, body: [f32; 4], side: bool, large_targets: bool) -> Self {
        let [x, y, w, h] = body;
        let desktop = vw >= DESKTOP;
        let max_width = if !desktop {
            768.
        } else if side {
            1248.
        } else {
            928.
        };
        let width = w.min(max_width);
        let left = x + (w - width) * 0.5;
        let rail = if !desktop || !side {
            0.
        } else if vw >= 1360. {
            400.
        } else {
            376.
        };
        let main = if rail > 0. {
            width - rail - COLUMN_GAP
        } else {
            width
        }
        .max(0.);
        let back_height = if large_targets { 44. } else { 32. };
        let pad = if desktop { 0. } else { 1.6 };
        let bar = if desktop {
            back_height
        } else {
            f32::max(36., back_height + pad)
        };
        let back_y = y + (bar + pad - back_height) * 0.5;
        let gap = if !desktop || (vh <= 760. && side) {
            5.6
        } else {
            8.
        };
        let top = y + bar + gap;
        let height = (y + h - top).max(0.);
        // .media-sticky-shell extends through the PageFrame gutters on phones.
        let bleed = if vw <= 480. {
            14.
        } else if vw <= 750. {
            20.
        } else {
            0.
        };
        let stage_w = main + bleed * 2.;
        let cap = if desktop {
            (vh * 0.54).clamp(192., 576.)
        } else {
            vh * 0.4
        };
        let stage_h = (stage_w * 9. / 16.).min(cap).min(height);
        Self {
            left,
            top,
            main,
            rail,
            height,
            back_height,
            back_y,
            stage: [left - bleed, top, stage_w, stage_h],
        }
    }
}

struct Watch<'a> {
    blocks: &'a [Block],
    tracks: TrackPanel<'a>,
    detail: &'a Value,
    extra: &'a Value,
    hero: Option<&'a Card>,
    loading: bool,
    playing: bool,
    comments: bool,
    related: bool,
    subtitles: bool,
    chapters: &'a [Value],
    parts: &'a [Value],
    sections: &'a [Value],
    season: bool,
}

impl<'a> Watch<'a> {
    fn new(ui: &Ui<'_>, page: &'a Page, playing: bool) -> Self {
        let extra = &page.extra;
        let detail = &extra["detail"];
        let (blocks, tracks) = TrackPanel::split(&page.blocks);
        let hero = blocks.iter().find_map(|block| match block {
            Block::Hero(card) => Some(card),
            _ => None,
        });
        let loading = !detail.is_object()
            && (ui.loading || blocks.is_empty() || (hero.is_some() && blocks.len() == 1));
        let online = detail["offline"] != true;
        let settings = if ui.settings.is_object() {
            ui.settings
        } else {
            &extra["settings"]
        };
        let p = &ui.route.params;
        let focus = n(&p["focusRpid"]) > 0 || n(&p["focusRootRpid"]) > 0;
        let sections = rows(&detail["season"]["sections"]);
        let season = sections
            .iter()
            .any(|section| !rows(&section["episodes"]).is_empty())
            || rows(&detail["pgc"]["seasons"]).len() > 1;
        Self {
            blocks,
            tracks,
            detail,
            extra,
            hero,
            loading,
            playing,
            comments: online && (settings["showComments"] != false || focus),
            related: online && settings["showRelated"] != false,
            subtitles: settings["showSubtitles"] == true,
            chapters: if settings["showVideoChapters"] == true {
                rows(&extra["chapters"])
            } else {
                &[]
            },
            parts: rows(&detail["parts"]),
            sections,
            season,
        }
    }

    fn queue(&self) -> bool {
        self.parts.len() > 1
            || self.season
            || !self.chapters.is_empty()
            || !rows(&self.extra["queue"]["items"]).is_empty()
    }

    fn total(&self) -> u64 {
        self.extra["comments"]["total"]
            .as_u64()
            .unwrap_or_else(|| n(&self.detail["stats"]["reply"]))
    }

    fn disabled(&self) -> bool {
        self.detail["pgc"]["canInteract"] == false
    }

    fn authenticated(&self, ui: &Ui<'_>) -> bool {
        let auth = if ui.auth.is_object() {
            ui.auth
        } else {
            &self.extra["auth"]
        };
        auth["status"] == "authenticated"
    }

    fn play_at(&self, ms: u64, part: &str) -> Action {
        if self.playing && (part.is_empty() || part == s(&self.extra["partId"])) {
            return Action::Run("ui.seek", json!({"positionMs":ms}));
        }
        let Some(Card {
            action:
                Action::Play {
                    video_id,
                    part_id,
                    title,
                    cover,
                    ..
                },
            ..
        }) = self.hero
        else {
            return Action::None;
        };
        Action::Play {
            video_id: video_id.clone(),
            part_id: if part.is_empty() {
                part_id.clone()
            } else {
                part.into()
            },
            title: title.clone(),
            cover: cover.clone(),
            start_ms: ms,
        }
    }
}

pub fn render(
    ui: &mut Ui<'_>,
    page: &Page,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    playing: bool,
) -> (f32, Option<[f32; 4]>) {
    if w <= 0. || h <= 0. {
        return (h.max(0.), None);
    }
    let watch = Watch::new(ui, page, playing);
    let desktop = ui.w >= DESKTOP;
    let tabs = watch.tabs(desktop, &ui.route.params);
    let layout = Layout::new(ui.w, ui.h, [x, y, w, h], !tabs.is_empty(), touch(ui));
    let p = ui.p;
    let bx = layout.left - if desktop { 6.4 } else { 5.6 };
    let bh = layout.back_height;
    let tw = advance(ui, "返回", 13., false);
    let bw = 6.4 + 16. + 7.2 + tw + 10.4;
    let hover = ui.hovered(bx, layout.back_y, bw, bh);
    let color = if hover { p.ink } else { p.muted };
    if hover {
        ui.rect(bx, layout.back_y, bw, bh, bh * 0.5, p.soft);
    }
    ui.icon(
        "back",
        bx + 6.4,
        layout.back_y + (bh - 16.) * 0.5,
        16.,
        color,
    );
    let back = paragraph(ui, "返回", tw, 13., 1.25, false, color);
    let line = 13. * 1.25;
    paint_lines(
        ui,
        &back,
        bx + 29.6,
        layout.back_y + (bh - line) * 0.5,
        tw,
        line,
    );
    ui.hit(bx, layout.back_y, bw, bh, Action::Back);

    if layout.height <= 0. || layout.main <= 0. {
        return (h, None);
    }
    if watch.hero.is_none() && !watch.loading {
        ui.scroll("watch-error", x, layout.top, w, layout.height, |ui| {
            detail_error(ui, page, w)
        });
        return (h, None);
    }

    let [sx, sy, sw, sh] = layout.stage;
    let radius = if ui.w <= 750. { 0. } else { 12. };
    if let Some(hero) = watch.hero {
        // Keep the transition anchor even if the network artwork is missing.
        ui.cover(hero, sx, sy, sw, sh, radius);
        if !playing && matches!(hero.action, Action::Play { .. } | Action::Live { .. }) {
            ui.hit(sx, sy, sw, sh, hero.action.clone());
        }
    } else {
        ui.rect(sx, sy, sw, sh, radius, p.soft);
    }
    if radius == 0. {
        ui.rect(sx, sy + sh - 1., sw, 1., 0., p.line);
    } else {
        ui.border(
            sx - 1.,
            sy - 1.,
            sw + 2.,
            sh + 2.,
            radius + 1.,
            p.line.with_a(20),
        );
    }

    if desktop {
        if layout.height > sh {
            ui.scroll(
                "watch-main",
                layout.left,
                sy + sh,
                layout.main,
                layout.height - sh,
                |ui| watch.info(ui, 12., (layout.main - 4.).max(1.), true) + 24.,
            );
        }
        if layout.rail > 0. {
            watch.rail(ui, &layout, &tabs);
        }
    } else {
        watch.mobile(ui, &layout, &tabs);
    }
    // Return the original slot even when docked. The player host uses exactly
    // this rectangle for both ends of the fullscreen transition.
    (h, Some(layout.stage))
}

fn detail_error(ui: &mut Ui<'_>, page: &Page, w: f32) -> f32 {
    let desc = page
        .blocks
        .iter()
        .find_map(|b| match b {
            Block::Text(t) | Block::Empty(t) => Some(t.as_str()),
            Block::Row { meta, .. } => Some(meta.as_str()),
            _ => None,
        })
        .unwrap_or_default();
    let (title, hint, retry) = if desc.contains("课堂") || desc.contains("CHEESE") {
        (
            "B 站课堂内容暂不支持站内播放",
            "请在官方客户端查看该课程内容。",
            false,
        )
    } else if desc.contains("地区")
        || desc.contains("REGION")
        || desc.contains("GEO_BLOCKED")
        || desc.contains("-10403")
    {
        (
            "当前地区暂无播放版权",
            "当前网络地区暂不支持播放该剧集，可返回浏览其他内容。",
            false,
        )
    } else if desc.contains("大会员") || desc.contains("VIP") {
        (
            "该剧集为大会员专享，暂无法播放",
            "可在官方客户端查看，或返回浏览其他内容。",
            false,
        )
    } else {
        ("视频信息加载失败", "请检查网络连接后重试。", true)
    };
    let p = ui.p;
    let width = w.min(448.);
    let x = (w - width) * 0.5;
    let title = paragraph(ui, title, width - 50., 15., 1.45, true, p.ink);
    let hint = paragraph(ui, hint, width - 50., 13., 1.55, false, p.muted);
    let bh = if touch(ui) { 44. } else { 36. };
    let height = 66. + 32. + 12. + title.height() + 8. + hint.height() + 16. + bh;
    panel(ui, x, 40., width, height, 16., ui.p.line);
    glyph(ui, Glyph::Info, w * 0.5 - 16., 73., 32., p.muted, false);
    let mut y = 117.;
    for para in [title, hint] {
        let pw = para.longest_line().min(width - 50.);
        y += paint_text(ui, &para, (w - pw) * 0.5, y, width - 50.) + 8.;
    }
    let label = if retry { "重试" } else { "返回上一页" };
    let bw = ui.measure(label, 14., false) + 34.;
    let left = (w - bw) * 0.5;
    pill(ui, left, y + 8., bw, bh, label, 14., false);
    ui.hit(
        left,
        y + 8.,
        bw,
        bh,
        if retry { Action::Refresh } else { Action::Back },
    );
    height + 80.
}

fn panel(ui: &mut Ui<'_>, x: f32, y: f32, w: f32, h: f32, radius: f32, border: Color) {
    let p = ui.p;
    // --shadow-sm. Include the blur margin in the recorded picture bounds.
    ui.paint(x - 5., y - 5., w + 10., h + 10., |canvas| {
        #[cfg(target_os = "android")]
        if crate::ui::panel_shadow(canvas, Rect::from_xywh(5., 6., w, h), radius, p.dark) {
            return;
        }
        let mut shadow = Paint::default();
        let mut layer = |sigma, color: Color| {
            shadow
                .set_anti_alias(true)
                .set_color(color)
                .set_mask_filter(MaskFilter::blur(BlurStyle::Normal, sigma, true));
            canvas.draw_round_rect(Rect::from_xywh(5., 6., w, h), radius, radius, &shadow);
        };
        if p.dark {
            layer(1., Color::BLACK.with_a(71));
        } else {
            layer(1.5, Color::from_argb(10, 15, 23, 42));
            layer(0.5, Color::from_argb(5, 15, 23, 42));
        }
    });
    ui.rect(x, y, w, h, radius, p.surface);
    ui.border(x, y, w, h, radius, border);
}

fn pill(ui: &mut Ui<'_>, x: f32, y: f32, w: f32, h: f32, label: &str, size: f32, bold: bool) {
    let p = ui.p;
    ui.rect(x, y, w, h, h * 0.5, p.soft);
    ui.border(x, y, w, h, h * 0.5, p.line);
    ui.center(label, x, y, w, h, size, bold, p.ink);
}

fn skeleton(ui: &mut Ui<'_>, x: f32, mut y: f32, w: f32, lines: usize) -> f32 {
    for i in 0..lines {
        if i > 0 {
            y += 10.4;
        }
        let width = if lines > 1 && i == lines - 1 {
            w * 0.65
        } else {
            w
        };
        ui.rect(x, y, width, 12.8, 6., ui.p.soft);
        y += 12.8;
    }
    y
}

fn label(
    ui: &mut Ui<'_>,
    text: &str,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    size: f32,
    bold: bool,
    color: Color,
) {
    if w > 0. && !text.is_empty() {
        ui.text(
            text,
            x,
            y + (h - size * 1.45) * 0.5,
            w,
            size,
            bold,
            color,
            1,
        );
    }
}

fn text_builder(
    ui: &Ui<'_>,
    size: f32,
    line: f32,
    bold: bool,
    color: Color,
    limit: Option<usize>,
) -> ParagraphBuilder {
    let mut style = TextStyle::new();
    style
        .set_font_families(crate::ui::FONT_FAMILIES)
        .set_locale("zh-CN")
        .set_font_size(size)
        .set_color(color)
        .set_height_override(true)
        .set_height(line)
        .set_half_leading(true);
    if bold {
        style.set_font_style(FontStyle::new(
            font_style::Weight::SEMI_BOLD,
            font_style::Width::NORMAL,
            font_style::Slant::Upright,
        ));
    }
    if line == 1.38 {
        style.set_letter_spacing(-0.015 * size);
    }
    let mut para = ParagraphStyle::new();
    para.set_text_style(&style)
        .set_letter_spacing_by_css_spec(true);
    if let Some(limit) = limit {
        para.set_max_lines(limit).set_ellipsis("…");
    }
    ParagraphBuilder::new(&para, ui.fonts.clone())
}

fn paragraph(
    ui: &Ui<'_>,
    text: &str,
    w: f32,
    size: f32,
    line: f32,
    bold: bool,
    color: Color,
) -> Paragraph {
    let _scope = lim_ui_core::profile::scope("DetailText");
    let mut para = text_builder(ui, size, line, bold, color, None)
        .add_text(text)
        .build();
    para.layout(w.max(1.));
    para
}

// Keep fractional advances when laying out adjacent flex items. Rounding
// each label up to a pixel shifts the entire row and can trigger early wraps.
fn advance(ui: &Ui<'_>, text: &str, size: f32, bold: bool) -> f32 {
    if text.is_empty() {
        return 0.;
    }
    let width = paragraph(ui, text, 1e6, size, 1.45, bold, ui.p.ink).longest_line();
    (width * 64.).round() / 64.
}

// Only cache numbers. Paragraphs, strings, actions and image bindings must
// always come from the current page. Keep at most 16 KiB of row measurements
// per UI thread, in traversal order, so appending a page preserves the prefix.
const MEASURE_LIMIT: usize = 1024;

#[derive(Default)]
struct Heights(Vec<(u64, f32)>);

impl Heights {
    fn in_band<T>(
        &mut self,
        index: usize,
        key: u64,
        visible: impl Fn(f32) -> bool,
        layout: impl FnOnce() -> (f32, T),
    ) -> (f32, Option<T>) {
        if let Some(&(saved, height)) = self.0.get(index)
            && saved == key
            && height.is_finite()
            && !visible(height)
        {
            return (height, None);
        }
        // A cold row uses its real shaping pass. Keep that same layout for
        // painting when visible, so a row is never shaped twice on a miss.
        let (height, run) = layout();
        if index < MEASURE_LIMIT {
            if index >= self.0.len() {
                self.0
                    .resize((index + 1).next_power_of_two(), (0, f32::NAN));
            }
            self.0[index] = (key, height);
        }
        (height, visible(height).then_some(run))
    }
}

thread_local! {
    static HEIGHTS: RefCell<Heights> = const { RefCell::new(Heights(Vec::new())) };
    // Lazily allocated by the UI thread only. Header badges, names, dates
    // and counts repeat across both replies and subsequent control frames.
    static ADVANCES: RefCell<Vec<(u64, f32)>> = const { RefCell::new(Vec::new()) };
}

fn fingerprint(value: impl Hash) -> u64 {
    let mut hasher = DefaultHasher::new();
    value.hash(&mut hasher);
    hasher.finish()
}

fn list_advance(ui: &Ui<'_>, text: &str, size: f32, bold: bool) -> f32 {
    let key = fingerprint((text, size.to_bits(), bold));
    ADVANCES.with_borrow_mut(|slots| {
        const LIMIT: usize = 512;
        if slots.is_empty() {
            slots.resize(LIMIT, (0, f32::NAN));
        }
        // A short probe avoids shaping the same two colliding labels on
        // every frame. Eviction just falls back to the original measurement.
        let mut slot = key as usize % LIMIT;
        for i in 0..8 {
            let index = (slot + i) % LIMIT;
            let (saved, width) = slots[index];
            if width.is_nan() {
                slot = index;
                break;
            }
            if key == saved {
                return width;
            }
        }
        let width = advance(ui, text, size, bold);
        slots[slot] = (key, width);
        width
    })
}

// A lane can still have the old offset when a sort, filter or width
// change shortens its list. Ui::scroll clamps after measuring the content.
// In that case fill the missing part of the last window before presenting
// this frame. Never draw a straddling row or its hit targets twice.
struct RowBand {
    before: f32,
    index: usize,
}

impl RowBand {
    fn visible(&self, ui: &Ui<'_>, y: f32, height: f32) -> bool {
        y + height < self.before && ui.visible_band(y, height)
    }

    fn measure<T>(
        &self,
        ui: &Ui<'_>,
        index: usize,
        key: u64,
        y: f32,
        layout: impl FnOnce() -> (f32, T),
    ) -> (f32, Option<T>) {
        HEIGHTS.with_borrow_mut(|cache| {
            cache.in_band(index, key, |height| self.visible(ui, y, height), layout)
        })
    }
}

fn windowed_rows(ui: &mut Ui<'_>, mut draw: impl FnMut(&mut Ui<'_>, &mut RowBand) -> f32) -> f32 {
    let end = draw(
        ui,
        &mut RowBand {
            before: f32::INFINITY,
            index: 0,
        },
    );
    if let Some((id, top, height)) = ui.window
        && top > end
    {
        let original = ui.window;
        ui.window = Some((id, (end - height).max(0.), height));
        // visible_band includes one viewport above the requested offset.
        draw(
            ui,
            &mut RowBand {
                before: top - height,
                index: 0,
            },
        );
        ui.window = original;
    }
    end
}

fn paint_text(ui: &mut Ui<'_>, para: &Paragraph, x: f32, y: f32, w: f32) -> f32 {
    ui.paint(x, y, w, para.height(), |canvas| {
        para.paint(canvas, (0., 0.))
    });
    para.height()
}

// Blink uses integer font metrics and places the odd pixel of leading
// below the baseline. SkParagraph's default half-leading can put CJK text
// a pixel lower. Use the actual font run, preserving fractional CSS heights.
fn paint_lines(ui: &mut Ui<'_>, para: &Paragraph, x: f32, y: f32, w: f32, line_height: f32) -> f32 {
    if para.line_number() == 0 {
        return 0.;
    }
    let (_, metrics) = para.get_font_at(0).metrics();
    let ascent = -metrics.ascent.round();
    let descent = metrics.descent.round();
    let baseline = ascent + ((line_height - ascent - descent) * 0.5).floor();
    let dy = baseline - para.alphabetic_baseline().round();
    paint_text(ui, para, x, y + dy, w);
    layout_px(line_height) * para.line_number() as f32
}

fn line_label(
    ui: &mut Ui<'_>,
    text: &str,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    size: f32,
    line: f32,
    bold: bool,
    color: Color,
) {
    if w > 0. && !text.is_empty() {
        let mut para = text_builder(ui, size, line, bold, color, Some(1))
            .add_text(text)
            .build();
        para.layout(w.ceil());
        let height = size * line;
        paint_lines(ui, &para, x, y + (h - height) * 0.5, w, height);
    }
}

fn avatar(ui: &mut Ui<'_>, name: &str, url: &str, x: f32, y: f32, size: f32, font: f32) {
    let p = ui.p;
    ui.rect(x, y, size, size, size * 0.5, p.soft);
    let initial = name
        .trim()
        .chars()
        .next()
        .unwrap_or('U')
        .to_uppercase()
        .to_string();
    ui.center(&initial, x, y, size, size, font, true, p.muted);
    if !url.is_empty() {
        ui.image(url, x + 1., y + 1., size - 2., size - 2., (size - 2.) * 0.5);
    }
    ui.border(x, y, size, size, size * 0.5, p.line.with_a(20));
}

// Additional Lucide paths used by VideoInteractBar and CommentItem, under
// the same @lucide/vue licenses as the common paths in icons.rs.
#[derive(Clone, Copy)]
enum Glyph {
    Like,
    Coins,
    Star,
    Follow,
    Following,
    Heart,
    Down,
    CornerDownRight,
    Info,
    Reply,
    Smile,
    Send,
    Enqueue,
    Repeat,
    RepeatOne,
    Shuffle,
    Ordered,
    ArrowUp,
    ArrowDown,
}

fn glyph(ui: &mut Ui<'_>, kind: Glyph, x: f32, y: f32, size: f32, color: Color, filled: bool) {
    ui.paint(x,y,size,size,|canvas| {
        let c = AutoCanvasRestore::guard(canvas,true);
        c.scale((size/24.,size/24.));
        let mut pen = Paint::default();
        pen.set_anti_alias(true).set_color(color).set_stroke_width(1.5)
            .set_style(if filled { PaintStyle::StrokeAndFill } else { PaintStyle::Stroke })
            .set_stroke_cap(PaintCap::Round).set_stroke_join(PaintJoin::Round);
        macro_rules! draw {
            ($d:literal) => {{
                thread_local! { static SHAPE:Path = Path::from_svg($d).expect("valid interaction icon"); }
                SHAPE.with(|shape| { c.draw_path(shape,&pen); });
            }};
        }
        match kind {
            Glyph::Like => draw!(
                "M15 5.88 14 10h5.83a2 2 0 0 1 1.92 2.56l-2.33 8A2 2 0 0 1 17.5 22H4a2 2 0 0 1-2-2v-8a2 2 0 0 1 2-2h2.76a2 2 0 0 0 1.79-1.11L12 2a3.13 3.13 0 0 1 3 3.88Z M7 10v12"
            ),
            Glyph::Coins => {
                draw!("M13.744 17.736a6 6 0 1 1-7.48-7.48 M15 6h1v4 M6.134 14.768l.866-.5 2 3.464");
                c.draw_circle((16.,8.),6.,&pen);
            }
            Glyph::Star => draw!(
                "M11.525 2.295a.53.53 0 0 1 .95 0l2.31 4.679a2.123 2.123 0 0 0 1.595 1.16l5.166.756a.53.53 0 0 1 .294.904l-3.736 3.638a2.123 2.123 0 0 0-.611 1.878l.882 5.14a.53.53 0 0 1-.771.56l-4.618-2.428a2.122 2.122 0 0 0-1.973 0L6.396 21.01a.53.53 0 0 1-.77-.56l.881-5.139a2.122 2.122 0 0 0-.611-1.879L2.16 9.795a.53.53 0 0 1 .294-.906l5.165-.755a2.122 2.122 0 0 0 1.597-1.16z"
            ),
            Glyph::Follow | Glyph::Following => {
                draw!("M16 21v-2a4 4 0 0 0-4-4H6a4 4 0 0 0-4 4v2");
                c.draw_circle((9.,7.),4.,&pen);
                if matches!(kind,Glyph::Follow) { draw!("M19 8v6 M16 11h6"); }
                else { draw!("M16 11l2 2 4-4"); }
            }
            Glyph::Heart => draw!("M2 9.5a5.5 5.5 0 0 1 9.591-3.676.56.56 0 0 0 .818 0A5.49 5.49 0 0 1 22 9.5c0 2.29-1.5 4-3 5.5l-5.492 5.313a2 2 0 0 1-3 .019L5 15c-1.5-1.5-3-3.2-3-5.5Z"),
            Glyph::Down => draw!("M6 9l6 6 6-6"),
            Glyph::CornerDownRight => draw!("M15 10l5 5-5 5 M4 4v7a4 4 0 0 0 4 4h12"),
            Glyph::Info => {
                c.draw_circle((12.,12.),10.,&pen);
                draw!("M12 16v-4 M12 8h.01");
            }
            Glyph::Reply => draw!("M22 17a2 2 0 0 1-2 2H6.828a2 2 0 0 0-1.414.586l-2.202 2.202A.71.71 0 0 1 2 21.286V5a2 2 0 0 1 2-2h16a2 2 0 0 1 2 2z"),
            Glyph::Enqueue => draw!("M16 5H3 M11 12H3 M16 19H3 M18 9v6 M21 12h-6"),
            Glyph::Repeat | Glyph::RepeatOne => {
                draw!("M17 2l4 4-4 4 M3 11v-1a4 4 0 0 1 4-4h14 M7 22l-4-4 4-4 M21 13v1a4 4 0 0 1-4 4H3");
                if matches!(kind,Glyph::RepeatOne) { draw!("M11 10h1v4"); }
            }
            Glyph::Ordered => draw!("M11 5h10 M11 12h10 M11 19h10 M4 4h1v5 M4 9h2 M6.5 20H3.4c0-1 2.6-1.925 2.6-3.5a1.5 1.5 0 0 0-2.6-1.02"),
            Glyph::Shuffle => draw!("M18 14l4 4-4 4 M18 2l4 4-4 4 M2 18h1.973a4 4 0 0 0 3.3-1.7l5.454-8.6a4 4 0 0 1 3.3-1.7H22 M2 6h1.972a4 4 0 0 1 3.6 2.2 M22 18h-6.041a4 4 0 0 1-3.3-1.8l-.359-.45"),
            Glyph::ArrowUp => draw!("M5 12l7-7 7 7 M12 19V5"),
            Glyph::ArrowDown => draw!("M12 5v14 M19 12l-7 7-7-7"),
            Glyph::Smile => {
                c.draw_circle((12.,12.),10.,&pen);
                draw!("M8 14s1.5 2 4 2 4-2 4-2 M9 9h.01 M15 9h.01");
            }
            Glyph::Send => draw!("M3.714 3.048a.498.498 0 0 0-.683.627l2.843 7.627a2 2 0 0 1 0 1.396l-2.842 7.627a.498.498 0 0 0 .682.627l18-8.5a.5.5 0 0 0 0-.904z M6 12h16"),
        }
    });
}

struct Tab {
    id: &'static str,
    title: &'static str,
    count: String,
    dot: bool,
}

impl Tab {
    fn new(id: &'static str, title: &'static str) -> Self {
        Self {
            id,
            title,
            count: String::new(),
            dot: false,
        }
    }

    fn counted(id: &'static str, title: &'static str, count: String) -> Self {
        Self {
            id,
            title,
            count,
            dot: false,
        }
    }
}

fn selected<'a>(tabs: &'a [Tab], value: &str) -> &'a str {
    tabs.iter()
        .find(|t| t.id == value)
        .or_else(|| tabs.first())
        .map_or("", |t| t.id)
}

// .mobile-tab uses flex: 1 1 auto, so the label and optional count contribute
// to the basis before remaining space is distributed across tabs.
fn tab_strip(ui: &mut Ui<'_>, tabs: &[Tab], key: &str, active: &str, w: f32, h: f32) -> f32 {
    let mobile = key == "watchMobile";
    let compact = key == "watchQueue" && ui.w <= 380.;
    let pad = if mobile {
        4.8
    } else if compact {
        8.8
    } else {
        12.
    };
    let gap = if mobile { 3.52 } else { 4.8 };
    let size = if compact { 12.48 } else { 13. };
    let p = ui.p;
    let mut total = TAB_GAP * tabs.len().saturating_sub(1) as f32;
    let mut widths = Vec::with_capacity(tabs.len());
    for tab in tabs {
        let title = advance(ui, tab.title, size, active == tab.id);
        let counter = if tab.dot {
            5. + gap
        } else if compact || tab.count.is_empty() {
            0.
        } else {
            advance(ui, &tab.count, 11.52, active == tab.id) + gap
        };
        widths.push((title, counter));
        total += title + counter + pad * 2.;
    }
    let share = if mobile {
        (w - total) / tabs.len().max(1) as f32
    } else {
        0.
    };
    let mut x = 0.;
    for (tab, (title, counter)) in tabs.iter().zip(widths) {
        let current = active == tab.id;
        let width = (title + counter + pad * 2. + share).max(0.);
        let hover = ui.hovered(x, 0., width, h);
        if current || hover && !mobile {
            ui.rect(x, 0., width, h, if mobile { 9. } else { h * 0.5 }, p.soft);
        }
        let counter = if width < title + counter { 0. } else { counter };
        let text_x = x + ((width - title - counter) * 0.5).max(0.);
        line_label(
            ui,
            tab.title,
            text_x,
            0.,
            title.min(width),
            h,
            size,
            1.5,
            current,
            if current || hover { p.ink } else { p.muted },
        );
        if counter > 0. {
            if tab.dot {
                ui.rect(text_x + title + gap, (h - 5.) * 0.5, 5., 5., 2.5, p.accent);
            } else {
                ui.center(
                    &tab.count,
                    text_x + title + gap,
                    0.,
                    counter - gap,
                    h,
                    11.52,
                    current,
                    p.muted,
                );
            }
        }
        if !current {
            let mut patch = json!({(key):tab.id});
            if active == "comments" || tab.id == "comments" {
                patch["watchCommentsSeen"] = json!(true);
            }
            ui.hit(x, 0., width, h, local(patch));
        }
        x += width + TAB_GAP;
    }
    total
}

impl Watch<'_> {
    fn tabs(&self, desktop: bool, params: &Value) -> Vec<Tab> {
        let mut tabs = vec![];
        if !desktop {
            tabs.push(Tab::new("info", "简介"));
        }
        if self.comments {
            // The mobile CommentSection mounts only on first selection.
            // Until then Vue shows stats.reply, even when our catalog has
            // already prefetched the comment page and its live count.
            let opened = desktop
                || params["watchCommentsSeen"] == true
                || params["watchMobile"] == "comments"
                || params["tab"] == "comments"
                || n(&params["focusRpid"]) > 0
                || n(&params["focusRootRpid"]) > 0;
            let total = if opened {
                self.total()
            } else {
                self.detail["stats"]["reply"]
                    .as_u64()
                    .unwrap_or_else(|| self.total())
            };
            tabs.push(Tab::counted(
                "comments",
                "评论",
                if total > 0 {
                    count(total, true)
                } else {
                    String::new()
                },
            ));
        }
        if desktop && (self.queue() || self.related) {
            let label = if !self.related {
                "选集"
            } else if self.queue() {
                "相关与选集"
            } else {
                "相关"
            };
            tabs.push(Tab::new("browse", label));
        } else if !desktop && self.queue() {
            let label = if self.parts.len() > 1 || self.detail["pgc"].is_object() && self.season {
                "选集"
            } else if self.season {
                "合集"
            } else if !self.chapters.is_empty() {
                "章节"
            } else {
                "队列"
            };
            tabs.push(Tab::new("queue", label));
        }
        if self.subtitles {
            tabs.push(Tab {
                dot: !self.tracks.primary.is_empty(),
                ..Tab::new("subtitles", "字幕")
            });
        }
        tabs
    }

    fn rail(&self, ui: &mut Ui<'_>, layout: &Layout, tabs: &[Tab]) {
        let p = ui.p;
        let x = layout.left + layout.main + COLUMN_GAP;
        let y = layout.top;
        let width = layout.rail;
        let active = selected(tabs, s(&ui.route.params["watchSide"]));
        let header = if tabs.len() > 1 { 50. } else { 0. };
        panel(ui, x, y, width, layout.height, 16., ui.p.line);
        if header > 0. {
            let sort = if active == "comments" && !self.disabled() {
                comment_sort(ui, x + width - 15., y + 10.5, true) + 8.
            } else {
                0.
            };
            let available = width - 30. - sort;
            ui.hscroll("watch-side-tabs", x + 15., y + 9.5, available, 32., |ui| {
                tab_strip(ui, tabs, "watchSide", active, available, 32.)
            });
            ui.rect(x + 1., y + header, width - 2., 1., 0., p.line);
        }
        let height = layout.height - header - 2.;
        if height <= 0. {
            return;
        }
        let id = match active {
            "comments" => "watch-side-comments",
            "browse" => "watch-side-browse",
            _ => "watch-side-subtitles",
        };
        ui.scroll(id, x + 1., y + header + 1., width - 2., height, |ui| {
            let w = width - 30.;
            let mut y = 13.6;
            match active {
                "comments" => y = self.comment_list(ui, 14., y, w, true, header > 0.),
                "browse" => {
                    if self.queue() {
                        y = self.queue_panel(ui, 14., y, w);
                        if self.related {
                            y += 16.;
                        }
                    }
                    if self.related {
                        y = self.related_list(ui, 14., y, w);
                    }
                }
                _ => y = self.subtitle_panel(ui, 14., y, w),
            }
            y + 16.
        });
    }

    fn mobile(&self, ui: &mut Ui<'_>, layout: &Layout, tabs: &[Tab]) {
        let p = ui.p;
        let x = layout.left;
        let w = layout.main;
        let params = &ui.route.params;
        let requested = s(&params["watchMobile"]);
        let focused = params["tab"] == "comments"
            || n(&params["focusRpid"]) > 0
            || n(&params["focusRootRpid"]) > 0;
        let active = selected(
            tabs,
            if requested.is_empty() && focused {
                "comments"
            } else {
                requested
            },
        );
        let mut y = layout.top + layout.stage[3] + 8.;
        if tabs.len() > 1 {
            let h = if ui.w <= 600. { 44. } else { 40. };
            ui.rect(x, y, w, h + 10., 12., p.surface);
            ui.border(x, y, w, h + 10., 12., p.line);
            ui.hscroll("watch-mobile-tabs", x + 5., y + 5., w - 10., h, |ui| {
                tab_strip(ui, tabs, "watchMobile", active, w - 10., h)
            });
            y += h + 18.;
        }
        let height = layout.top + layout.height - y;
        if height <= 0. {
            return;
        }
        let id = match active {
            "comments" => "watch-mobile-comments",
            "queue" => "watch-mobile-queue",
            "subtitles" => "watch-mobile-subtitles",
            _ => "watch-mobile-info",
        };
        ui.scroll(id, x, y, w, height, |ui| {
            let bottom = match active {
                "comments" => self.comment_list(ui, 0., 4., w, false, true),
                "queue" => self.queue_panel(ui, 0., 4., w),
                "subtitles" => self.subtitle_panel(ui, 0., 4., w),
                _ => self.info(ui, 4., w, false),
            };
            bottom + 24.
        });
    }
}

// VideoDetailView keeps all of this below the stage, also in playback mode.
impl Watch<'_> {
    fn info(&self, ui: &mut Ui<'_>, mut y: f32, w: f32, desktop: bool) -> f32 {
        let p = ui.p;
        let title = self.hero.map_or("", |card| card.title.trim());
        if !title.is_empty() {
            let size = if ui.w <= 600. { 17. } else { 20. };
            let para = paragraph(ui, title, w, size, 1.38, true, p.ink);
            y += paint_lines(ui, &para, 0., y, w, size * 1.38);
        } else {
            y = skeleton(ui, 0., y, w, 2);
        }
        if self.loading {
            y += 8.;
            let preview = &ui.route.params["tile"];
            let author = s(&preview["creator"]);
            let author = if author.is_empty() {
                self.hero
                    .and_then(|c| c.meta.split("  ·  ").next())
                    .unwrap_or("")
            } else {
                author
            };
            if !author.is_empty() {
                y += ui.text(author, 0., y, w, 13., false, p.muted, 1) + 12.;
            }
            y = skeleton(ui, 0., y + 4., w, 3);
            y = skeleton(ui, 0., y + 16., w, if desktop { 4 } else { 3 }) + 16.;
        } else if self.detail.is_object() {
            y = self.interactions(ui, y + 5.6, w);
            let staff = rows(&self.detail["staff"]);
            if !self.detail["pgc"].is_object() && staff.len() > 1 {
                y = staff_strip(ui, staff, y + 10.4, w);
            }
            if self.detail["pgc"]["isPreview"] == true {
                y += 10.4;
                let h = 2. + 17.6 + 13. * 1.45;
                panel(ui, 0., y, w, h, 12., p.line);
                glyph(
                    ui,
                    Glyph::Info,
                    15.4,
                    y + (h - 15.2) * 0.5,
                    15.2,
                    p.muted,
                    false,
                );
                label(
                    ui,
                    "大会员专享，当前试看前段",
                    38.6,
                    y,
                    w - 54.,
                    h,
                    13.,
                    false,
                    p.secondary,
                );
                y += h;
            }
            if let Some((part, ms)) = self.resume_candidate(ui) {
                y = self.resume_bar(ui, y + 12., w, part, ms);
            }
            y = self.description(ui, y + 14., w);
            if self.authenticated(ui)
                && !self.detail["pgc"].is_object()
                && !s(&self.detail["bvid"]).is_empty()
                && !s(&self.extra["partId"]).is_empty()
                && self.detail["offline"] != true
            {
                y = self.summary(ui, y + 10.4, w);
            }
            if ui.route.params["tab"] == "download" {
                y += 12.;
                for block in self.tab_content() {
                    y += ui.block(block, 0., y, w);
                }
                let back = detail_change(ui.route, json!({"tab":"info"}));
                y += ui.buttons(&[Button::new("收起", back)], 0., y, w);
            }
        } else {
            // Standalone host pages, e.g. a live stream without a video DTO.
            for block in self.blocks {
                if !matches!(block, Block::Hero(_)) {
                    y += ui.block(block, 0., y, w);
                }
            }
            return y;
        }
        if !desktop && self.related {
            y = self.related_list(ui, 0., y, w);
        }
        y
    }

    // The catalog retains action-bearing blocks for on-demand tabs. Identify
    // the selector by its route, never by translated action labels.
    fn tab_content(&self) -> &[Block] {
        let offset = self.blocks.iter().position(|b| {
            matches!(b,Block::Buttons(buttons)
            if buttons.iter().any(|b| matches!(&b.action,Action::Replace(r) if r.params["tab"]=="info"))
            && buttons.iter().any(|b| matches!(&b.action,Action::Replace(r) if r.params["tab"]=="download")))
        });
        offset.map_or(&[], |index| &self.blocks[index + 1..])
    }

    fn primary(&self) -> &[Button] {
        self.blocks
            .iter()
            .find_map(|b| match b {
                Block::Buttons(buttons)
                    if buttons
                        .iter()
                        .any(|b| matches!(&b.action,Action::Go(r) if r.name=="favorites")) =>
                {
                    Some(buttons.as_slice())
                }
                _ => None,
            })
            .unwrap_or_default()
    }

    fn share_url(&self, time: u64) -> String {
        let ep = n(&self.detail["pgc"]["epId"]);
        let id = s(&self.detail["bvid"]);
        let mut link = if ep > 0 {
            format!("https://www.bilibili.com/bangumi/play/ep{ep}")
        } else {
            let mut link = format!("https://www.bilibili.com/video/{id}");
            if let Some(i) = self
                .parts
                .iter()
                .position(|p| p["id"] == self.extra["partId"])
                && i > 0
            {
                link.push_str(&format!("?p={}", i + 1));
            }
            link
        };
        if time > 0 {
            link.push(if link.contains('?') { '&' } else { '?' });
            link.push_str(&format!("t={time}"));
        }
        link
    }

    fn part_duration(&self) -> u64 {
        self.parts
            .iter()
            .find(|p| p["id"] == self.extra["partId"])
            .map(|p| n(&p["durationMs"]))
            .filter(|d| *d > 0)
            .unwrap_or_else(|| n(&self.detail["durationMs"]))
    }

    fn more(&self, ui: &Ui<'_>) -> Action {
        let mut buttons = vec![];
        let actions = self.primary();
        if let Some(b) = actions.iter().find(|b| {
            matches!(&b.action,Action::Confirm(_,a)
            if matches!(a.as_ref(),Action::Run("video.interact",v) if v["action"]=="triple"))
        }) {
            buttons.push(Button::new("一键三连", self.login_or(ui, b.action.clone())));
        }
        // Preserve the resolved episode and selected CID. The detail DTO
        // alone may expose only bvid and an array of several candidate parts.
        let item = json!({
            "videoId":self.extra["videoId"], "partId":self.extra["partId"],
            "title":self.detail["title"],"authorName":self.detail["creator"],
            "authorId":self.detail["authorId"],"coverId":self.detail["coverResourceId"],
            "durationMs":self.part_duration()
        });
        buttons.push(Button::new(
            "加入播放队列",
            Action::Run("ui.enqueueAll", json!({"items":[item]})),
        ));
        if let Some(b) = actions.iter().find(|b| {
            matches!(
                b.action,
                Action::Run("watchLater.add" | "watchLater.remove", _)
            )
        }) {
            let label = if matches!(b.action, Action::Run("watchLater.remove", _)) {
                "移出稍后再看"
            } else {
                "加入稍后再看"
            };
            buttons.push(Button::new(label, self.login_or(ui, b.action.clone())).active(b.active));
        }
        if !s(&self.detail["bvid"]).is_empty() || n(&self.detail["pgc"]["epId"]) > 0 {
            buttons.push(Button::new("复制视频链接", copy(&self.share_url(0))));
            if self.playing && ui.position_ms >= 1000 {
                buttons.push(Button::new(
                    format!("复制当前进度链接（{}）", timestamp(ui.position_ms)),
                    copy(&self.share_url(ui.position_ms / 1000)),
                ));
            }
        }
        if let Some(b) = actions
            .iter()
            .find(|b| matches!(&b.action, Action::Play { start_ms: 0, .. }))
        {
            buttons.push(Button::new(&b.label, self.play_at(0, "")));
        }
        if self.detail["offline"] != true {
            buttons.push(Button::new(
                "下载",
                detail_change(ui.route, json!({"tab":"download"})),
            ));
        }
        Action::Menu(buttons)
    }

    fn login_or(&self, ui: &Ui<'_>, action: Action) -> Action {
        if self.authenticated(ui) {
            action
        } else {
            Action::Go(Route::root("login"))
        }
    }

    fn coin(&self, ui: &Ui<'_>, coined: u64, liked: bool) -> Action {
        if coined >= 2 {
            return Action::None;
        }
        let mut options = vec![];
        for amount in 1..=(2 - coined) {
            for select_like in [false, true] {
                if liked && select_like {
                    continue;
                }
                let text = format!(
                    "{amount} 枚硬币{}",
                    if select_like { "，同时点赞" } else { "" }
                );
                let action = Action::Run(
                    "video.interact",
                    json!({
                        "videoId":self.detail["bvid"], "action":"coin",
                        "multiply":amount, "selectLike":select_like,
                    }),
                );
                let confirm = Action::Confirm(format!("确认投{text}？"), Box::new(action));
                options.push(
                    Button::new(text, confirm).active(amount == 2 - coined && select_like != liked),
                );
            }
        }
        self.login_or(ui, Action::Menu(options))
    }

    fn follow(&self, ui: &Ui<'_>) -> Option<Button> {
        let pgc = &self.detail["pgc"];
        if !pgc.is_object() {
            return self.blocks.iter().find_map(|b| match b {
                Block::Row {buttons,..} => buttons.iter().find(|btn| match &btn.action {
                    Action::Run("video.interact",v) => v["action"]=="follow",
                    Action::Confirm(_,action) => matches!(action.as_ref(),Action::Run("video.interact",v) if v["action"]=="unfollow"),
                    _ => false
                }).map(|b| Button::new(&b.label,self.login_or(ui,b.action.clone())).active(b.active)),
                _ => None,
            });
        }
        let choices = self.blocks.iter().find_map(|b| match b {
            Block::Buttons(buttons)
                if buttons.first().is_some_and(|b| match &b.action {
                    Action::Run("pgc.follow", _) => true,
                    Action::Confirm(_, a) => matches!(a.as_ref(), Action::Run("pgc.follow", _)),
                    _ => false,
                }) =>
            {
                Some(buttons)
            }
            _ => None,
        })?;
        let verb = if matches!(n(&pgc["seasonType"]), 1 | 4) {
            "追番"
        } else {
            "追剧"
        };
        let first = &choices[0];
        if !first.active {
            return Some(Button::new(verb, self.login_or(ui, first.action.clone())));
        }
        let mut opts = choices[1..].to_vec();
        let text = opts
            .iter()
            .find(|b| b.active)
            .map_or_else(|| format!("已{verb}"), |b| b.label.clone());
        opts.push(Button::new(format!("取消{verb}"), first.action.clone()));
        Some(Button::new(text, self.login_or(ui, Action::Menu(opts))).active(true))
    }

    fn interactions(&self, ui: &mut Ui<'_>, mut y: f32, w: f32) -> f32 {
        let p = ui.p;
        let d = self.detail;
        let pgc = &d["pgc"];
        let stats = &d["stats"];
        let rel = &d["relation"];
        let status = s(&pgc["publishStatus"])
            .split([',', '，', '·'])
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .collect::<Vec<_>>()
            .join(" · ");
        let rating = s(&pgc["ratingScore"]);
        let mut meta = vec![];
        let views = stats["view"].as_u64().unwrap_or_else(|| n(&d["playCount"]));
        if views > 0 {
            meta.push(format!("{}播放", count(views, false)));
        }
        if ui.settings["showDanmaku"] == true
            && let Some(total) = stats["danmaku"]
                .as_u64()
                .or_else(|| d["danmakuCount"].as_u64())
        {
            meta.push(format!("{}弹幕", count(total, false)));
        }
        let published = n(&d["pubdate"]);
        if published > 0 {
            meta.push(date(published, false));
        } else if !status.is_empty() {
            meta.push(status.clone());
        }
        if !rating.is_empty() && !status.is_empty() {
            meta.push(format!("{rating}分"));
        }
        if !meta.is_empty() {
            let stats = paragraph(ui, &meta.join(" · "), w, 13., 1.45, false, p.muted);
            y += paint_lines(ui, &stats, 0., y, w, 13. * 1.45) + 10.;
        }
        y += 2.4;

        let name = if s(&d["creator"]).is_empty() {
            s(&pgc["seasonTitle"])
        } else {
            s(&d["creator"])
        };
        let face = if s(&d["authorAvatar"]).is_empty() && pgc.is_object() {
            s(&d["coverResourceId"])
        } else {
            s(&d["authorAvatar"])
        };
        let kind = match n(&pgc["seasonType"]) {
            1 => "番剧",
            2 => "电影",
            3 => "纪录片",
            4 => "国创",
            5 => "电视剧",
            7 => "综艺",
            _ => "",
        };
        let subtitle = if status.is_empty() && !rating.is_empty() {
            format!("{rating}分")
        } else {
            status
        };
        let subtitle = [kind, subtitle.as_str()]
            .into_iter()
            .filter(|s| !s.is_empty())
            .collect::<Vec<_>>()
            .join(" · ");
        let follow = self.follow(ui);
        let compact = ui.w <= 480.;
        let small = ui.w <= 360.;
        let stack = ui.w <= 640.;
        let large = touch(ui);
        let following = follow.as_ref().is_some_and(|btn| btn.active);
        let caret = pgc.is_object() && following;
        let follow_pad = if small {
            12.48
        } else if following {
            14.
        } else {
            16.
        };
        let follow_w = follow.as_ref().map_or(0., |btn| {
            advance(ui, &btn.label, 13., true)
                + 22.
                + 2. * follow_pad
                + if caret { 18.4 } else { 0. }
        });
        let follow_h: f32 = if large { 44. } else { 34. };
        let text_w = advance(ui, name, 14., true)
            .max(advance(ui, &subtitle, 12., false))
            .min(224.);
        let reserve = if follow.is_some() { follow_w + 12. } else { 0. };
        let identity = (36. + 10. + text_w + 5.6).min((w - reserve).max(0.));

        let liked = rel["liked"] == true;
        let coined = n(&rel["coined"]);
        let primary = self.primary();
        let like = primary.iter().find(|b| {
            matches!(&b.action,Action::Run("video.interact",payload)
            if matches!(s(&payload["action"]),"like"|"unlike"))
        });
        let favorite = primary
            .iter()
            .find(|b| matches!(&b.action,Action::Go(route) if route.name=="favorites"));
        let saved = favorite.is_some_and(|b| b.active)
            || rel["favorited"] == true
            || self.extra["favorite"] == true;
        let action_count = |key: &str, fallback: &str| {
            let num = n(&stats[key]);
            if num > 0 {
                count(num, false)
            } else {
                fallback.into()
            }
        };
        let actions = [
            (
                Glyph::Like,
                action_count("like", "赞"),
                liked,
                like.map_or(Action::None, |b| self.login_or(ui, b.action.clone())),
            ),
            (
                Glyph::Coins,
                action_count("coin", "投币"),
                coined > 0,
                if like.is_some() {
                    self.coin(ui, coined, liked)
                } else {
                    Action::None
                },
            ),
            (
                Glyph::Star,
                action_count("favorite", if saved { "已收藏" } else { "收藏" }),
                saved,
                favorite.map_or(Action::None, |b| b.action.clone()),
            ),
        ];
        let h = if large { 44. } else { 36. };
        let more_w = if small { 40. } else { h };
        let (pad, icon_gap, size, gap) = if small {
            (8., 3.52, 12., 4.)
        } else if compact {
            (10., 4.48, 12.48, 5.6)
        } else {
            (14., 6.4, 13., 8.)
        };
        let outer_gap = if compact { 5.6 } else { 8. };
        let icon = if compact { 14.4 } else { 15.2 };
        let mut widths = actions
            .each_ref()
            .map(|(_, text, on, _)| advance(ui, text, size, *on) + icon + icon_gap + 2. * pad + 2.);
        let available = (w - more_w - outer_gap - gap * 2.).max(0.);
        let basis = widths.iter().sum::<f32>();
        if basis > available {
            for item in &mut widths {
                *item *= available / basis;
            }
        }
        let actions_w = widths.iter().sum::<f32>() + gap * 2. + outer_gap + more_w;
        let wrap = stack || identity + reserve + 16. + actions_w > w;
        let author_h = if follow.is_some() {
            follow_h.max(40.8)
        } else {
            40.8
        };
        let row = if wrap { author_h } else { author_h.max(h) };
        let cy = y + row * 0.5;
        avatar(ui, name, face, 0., cy - 18., 36., 13.44);
        let name_w = (identity - 51.6).max(0.);
        let ty = cy - if subtitle.is_empty() { 10.5 } else { 18.94 };
        line_label(ui, name, 46., ty, name_w, 21., 14., 1.5, true, p.ink);
        if !subtitle.is_empty() {
            line_label(
                ui,
                &subtitle,
                46.,
                ty + 22.28,
                name_w,
                15.6,
                12.,
                1.3,
                false,
                p.muted,
            );
        }
        if n(&d["authorId"]) > 0 {
            if ui.hovered(0., cy - 20.4, identity, 40.8) {
                ui.rect(46., ty + 19., name_w, 1., 0., p.strong);
            }
            ui.hit(0., cy - 20.4, identity, 40.8, space(&d["authorId"]));
        }
        if let Some(btn) = follow {
            let x = if stack { w - follow_w } else { identity + 12. };
            let fy = cy - follow_h * 0.5;
            let hover = !ui.pending && ui.hovered(x, fy, follow_w, follow_h);
            let (background, color) = match (following, hover) {
                (true, true) => (p.hover, p.ink),
                (true, false) => (p.soft, p.secondary),
                (false, true) => (
                    Color::from(if p.dark { 0xffdcdfe4 } else { 0xff2a2d35 }),
                    p.on_cta,
                ),
                (false, false) => (p.cta, p.on_cta),
            };
            ui.rect(x, fy, follow_w, follow_h, follow_h * 0.5, background);
            if following {
                ui.border(
                    x,
                    fy,
                    follow_w,
                    follow_h,
                    follow_h * 0.5,
                    if hover { p.strong } else { p.line },
                );
            }
            let start = x + follow_pad + 1.;
            if pgc.is_object() && following {
                ui.icon("check", start, cy - 7.2, 14.4, color);
            } else {
                let glyph_kind = if pgc.is_object() {
                    Glyph::Heart
                } else if following {
                    Glyph::Following
                } else {
                    Glyph::Follow
                };
                glyph(ui, glyph_kind, start, cy - 7.2, 14.4, color, false);
            }
            let tw = advance(ui, &btn.label, 13., true);
            line_label(
                ui,
                &btn.label,
                start + 20.,
                fy,
                tw,
                follow_h,
                13.,
                1.25,
                true,
                color,
            );
            if caret {
                glyph(
                    ui,
                    Glyph::Down,
                    x + follow_w - follow_pad - 13.8,
                    cy - 6.4,
                    12.8,
                    color,
                    false,
                );
            }
            if !ui.pending {
                ui.hit(x, fy, follow_w, follow_h, btn.action);
            }
        }
        let ay = if wrap {
            y + row + if stack { 10. } else { 12. }
        } else {
            cy - h * 0.5
        };
        let mut x = if wrap { 0. } else { w - actions_w };
        for ((kind, text, on, action), width) in actions.into_iter().zip(widths) {
            let disabled = action == Action::None || self.disabled();
            let hover = !disabled && !ui.pending && ui.hovered(x, ay, width, h);
            let color = if on || hover { p.ink } else { p.secondary };
            let ink = if disabled { color.with_a(107) } else { color };
            ui.rect(
                x,
                ay,
                width,
                h,
                h * 0.5,
                if hover {
                    p.hover
                } else if on {
                    p.accent.with_a(if p.dark { 33 } else { 26 })
                } else {
                    p.soft
                },
            );
            if !on || hover {
                ui.border(
                    x,
                    ay,
                    width,
                    h,
                    h * 0.5,
                    if hover { p.strong } else { p.line },
                );
            }
            let tw = advance(ui, &text, size, on).min((width - icon - icon_gap - 4.).max(0.));
            let left = x + (width - icon - icon_gap - tw) * 0.5;
            glyph(
                ui,
                kind,
                left,
                ay + (h - icon) * 0.5,
                icon,
                if on { p.accent } else { ink },
                on && !matches!(kind, Glyph::Coins),
            );
            if tw > 0. {
                line_label(
                    ui,
                    &text,
                    left + icon + icon_gap,
                    ay,
                    tw,
                    h,
                    size,
                    1.25,
                    on,
                    ink,
                );
            }
            if !disabled && !ui.pending {
                ui.hit(x, ay, width, h, action);
            }
            x += width + gap;
        }
        let mx = if stack {
            w - more_w
        } else {
            x - gap + outer_gap
        };
        let hover = ui.hovered(mx, ay, more_w, h);
        ui.rect(
            mx,
            ay,
            more_w,
            h,
            h * 0.5,
            if hover { p.hover } else { p.soft },
        );
        ui.border(
            mx,
            ay,
            more_w,
            h,
            h * 0.5,
            if hover { p.strong } else { p.line },
        );
        ui.icon(
            "more",
            mx + (more_w - icon) * 0.5,
            ay + (h - icon) * 0.5,
            icon,
            if hover { p.ink } else { p.secondary },
        );
        ui.hit(mx, ay, more_w, h, self.more(ui));
        (ay + h).max(y + row)
    }
}

fn staff_strip(ui: &mut Ui<'_>, staff: &[Value], y: f32, w: f32) -> f32 {
    let h = if touch(ui) { 44. } else { 40. };
    ui.hscroll("watch-staff", 0., y, w, h + 3.2, |ui| {
        let p = ui.p;
        let mut x = 0.;
        for member in staff {
            let name = s(&member["name"]);
            let role = s(&member["title"]);
            let text_w = ui
                .measure(name, 12.48, true)
                .max(ui.measure(role, 10.88, false))
                .min(104.);
            let width = 2. + 5.6 + 26. + 7.2 + text_w + 11.2;
            panel(ui, x, 1.6, width, h, h * 0.5, ui.p.line);
            let cy = 1.6 + h * 0.5;
            avatar(
                ui,
                name,
                s(&member["avatarUrl"]),
                x + 6.6,
                cy - 13.,
                26.,
                11.52,
            );
            let top = cy - if role.is_empty() { 7.8 } else { 14.648 };
            label(ui, name, x + 39.8, top, text_w, 15.6, 12.48, true, p.ink);
            label(
                ui,
                role,
                x + 39.8,
                top + 16.24,
                text_w,
                13.056,
                10.88,
                false,
                p.muted,
            );
            ui.hit(x, 1.6, width, h, space(&member["mid"]));
            x += width + 8.;
        }
        x + 16.
    });
    y + h + 3.2
}

// SkParagraph placeholders keep inline hit boxes on the same shaped lines as
// surrounding CJK text, including mixed-width punctuation and emoji.
// The cold measurement pass borrows the DTO. Construct action payloads
// only if this exact paragraph is going to be mounted in the viewport.
enum Jump {
    Time(u64),
    Video,
}

enum Inline<'a> {
    Chip(&'a str, f32, Jump),
    Mention(&'a str, f32, &'a Value),
    Emote {
        url: &'a str,
        side: f32,
        baseline: f32,
    },
}

struct Rich<'a> {
    text: Paragraph,
    spans: Vec<Inline<'a>>,
    links: Vec<(std::ops::Range<usize>, &'a str)>,
}

static TOKENS: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
    r#"(?i:https?://)[^\s　-〿一-鿿！-￯<>"'“”‘’]+|BV1[a-zA-Z0-9]{9}|(?i:av)[1-9][0-9]{3,11}|[0-9]{1,2}[:：][0-9]{2}[:：][0-9]{2}|[0-9]{1,3}[:：][0-9]{2}|\[[^\[\]\r\n]+\]|@[^\s@:：,，.。!！?？;；()（）\[\]【】<>"']+"#
).unwrap()
});
static VIDEO_URL: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
    r"(?i)^https?://(?:(?:www|m)\.)?bilibili\.com/(?:video/(BV1[a-z0-9]{9}|av[1-9][0-9]{3,11})|bangumi/play/((?:ep|ss)[1-9][0-9]*))(?:[/?#]|$)"
).unwrap()
});

// Match the URLs accepted by the native navigation handler. Other HTTP(S)
// links can still be copied without exposing them to an external application.
static BILI_EXTERNAL: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)^https://(?:(?:[a-z0-9-]+\.)*bilibili\.com|(?:www\.)?b23\.tv)(?:[/?#]|$)")
        .unwrap()
});

fn trim_web_link(raw: &str) -> &str {
    let mut unpaired = raw
        .matches(')')
        .count()
        .saturating_sub(raw.matches('(').count());
    raw.trim_end_matches(|ch| match ch {
        ')' if unpaired > 0 => {
            unpaired -= 1;
            true
        }
        '.' | ',' | ';' | ':' | '!' | '?' | ']' | '】' | '》' | '」' | '』' | '，' | '。'
        | '；' | '：' | '！' | '？' => true,
        _ => false,
    })
}

fn time_token(raw: &str, before: &str, after: &str) -> Option<u64> {
    let invalid_edge = |chars: &mut dyn Iterator<Item = char>| {
        matches!(chars.next(), Some(':' | '：'))
            && chars.next().is_some_and(|ch| ch.is_ascii_digit())
    };
    let word = |ch: char| ch.is_ascii_alphanumeric() || matches!(ch, '_' | '.');
    if before.ends_with('/')
        || before.ends_with(word)
        || after.starts_with(word)
        || invalid_edge(&mut before.chars().rev())
        || invalid_edge(&mut after.chars())
    {
        return None;
    }
    let mut parts = raw.rsplit([':', '：']);
    let sec = parts.next()?.parse::<u64>().ok()?;
    let min = parts.next()?.parse::<u64>().ok()?;
    let hours = parts.next();
    if sec >= 60 || hours.is_some() && min >= 60 {
        return None;
    }
    let hours = hours.unwrap_or("0").parse::<u64>().ok()?;
    Some((hours * 3600 + min * 60 + sec) * 1000)
}

// Width, text shaping and the failed-image fallback determine the message
// height. Identity, playback and interaction state affect the live hit nodes
// only. Do not invalidate unrelated rows just because one image failed.
fn message_key(item: &Value, width: f32, sub: bool, failed: impl Fn(&str) -> bool) -> u64 {
    let mut key = DefaultHasher::new();
    (
        "comment",
        width.to_bits(),
        sub,
        &item["message"],
        &item["mentions"],
    )
        .hash(&mut key);
    for emote in rows(&item["emotes"]) {
        let url = s(&emote["url"]);
        (
            &emote["text"],
            emote["size"] == 2,
            url.is_empty() || failed(url),
        )
            .hash(&mut key);
    }
    key.finish()
}

impl<'a> Rich<'a> {
    fn new(ui: &Ui<'_>, raw: &'a str, w: f32, comment: Option<&'a Value>, sub: bool) -> Self {
        let size = if sub { 13. } else { 13.5 };
        let large = touch(ui);
        let body = comment.is_none();
        let line = if !body {
            1.58
        } else if large {
            1.95
        } else {
            1.65
        };
        let color = if body || sub {
            ui.p.secondary
        } else {
            ui.p.ink
        };
        let mut builder = text_builder(ui, size, line, false, color, None);
        let mut spans = Vec::new();
        let mut links = Vec::new();
        // get_rects_for_range addresses the laid-out paragraph in UTF-16,
        // with one U+FFFC for each placeholder, while regex offsets are bytes.
        let mut units = 0;
        let mut cursor = 0;
        let word = |ch: char| ch.is_ascii_alphanumeric() || ch == '_';
        for token in TOKENS.find_iter(raw) {
            let before = &raw[..token.start()];
            let after = &raw[token.end()..];
            let mut end = token.end();
            let mut text = token.as_str();
            let mut font = if body { size * 0.86 } else { size * 0.82 };
            let (width, height, inline) = if let Some(name) = text.strip_prefix('@') {
                let Some(c) = comment else {
                    continue;
                };
                let mid = &c["mentions"][name];
                if n(mid) == 0 || before.ends_with(word) {
                    continue;
                }
                // .mention-jump inherits App.vue's 2.5rem button min-height.
                (
                    list_advance(ui, text, size, true),
                    40.,
                    Inline::Mention(text, size, mid),
                )
            } else if text.starts_with('[') {
                let Some(c) = comment else {
                    continue;
                };
                let Some(emoji) = rows(&c["emotes"]).iter().find(|e| e["text"] == text) else {
                    continue;
                };
                let url = s(&emoji["url"]);
                if url.is_empty() || ui.image_failed(url) {
                    // Shape .seg-emote-fallback as text so the next word (or
                    // another inline target) wraps at the new advance.
                    let plain = &raw[cursor..token.start()];
                    builder.add_text(plain);
                    let mut style = builder.peek_style();
                    style.set_color(ui.p.muted).set_font_size(size * 0.92);
                    builder.push_style(&style).add_text(text).pop();
                    units += plain.encode_utf16().count() + text.encode_utf16().count();
                    cursor = end;
                    continue;
                }
                let (em, mx, my, descent) = if emoji["size"] == 2 {
                    (2.35, 0.14, 0.12, 0.45)
                } else {
                    (1.35, 0.08, 0., 0.25)
                };
                let side = size * em;
                let height = side + 2. * my * size;
                let baseline = height - size * descent;
                (
                    side + 2. * mx * size,
                    height,
                    Inline::Emote {
                        url,
                        side,
                        baseline,
                    },
                )
            } else {
                let jump = if text.as_bytes()[0].is_ascii_digit() {
                    let Some(ms) = time_token(text, before, after) else {
                        continue;
                    };
                    if body {
                        font = size * 0.88;
                    }
                    Jump::Time(ms)
                } else {
                    if before.ends_with(word) {
                        continue;
                    }
                    if text.contains("://") {
                        text = trim_web_link(text);
                        end = token.start() + text.len();
                        let Some(captures) = VIDEO_URL.captures(text) else {
                            if body
                                && text.split_once("://").is_some_and(|(_, rest)| {
                                    !rest.starts_with('/') && !rest.is_empty()
                                })
                            {
                                let plain = &raw[cursor..token.start()];
                                units += plain.encode_utf16().count();
                                builder.add_text(plain);
                                let mut style = builder.peek_style();
                                style.set_color(ui.p.ink);
                                builder.push_style(&style).add_text(text).pop();
                                style.set_font_size(size * 0.78).set_color(ui.p.muted);
                                builder.push_style(&style).add_text(" ↗").pop();
                                let start = units;
                                units += text.encode_utf16().count() + 2;
                                links.push((start..units, text));
                                cursor = end;
                            }
                            continue;
                        };
                        text = captures
                            .get(1)
                            .or_else(|| captures.get(2))
                            .unwrap()
                            .as_str();
                    } else if after.starts_with(word) {
                        continue;
                    }
                    Jump::Video
                };
                let height = if !body {
                    22.4
                } else {
                    font * 1.45 + if large { 5.76 } else { 1.6 }
                };
                let width =
                    list_advance(ui, text, font, false) + if large && body { 16. } else { 15.36 };
                (width, height, Inline::Chip(text, font, jump))
            };
            if cursor < token.start() {
                let plain = &raw[cursor..token.start()];
                units += plain.encode_utf16().count();
                builder.add_text(plain);
            }
            let (alignment, offset) = match &inline {
                Inline::Emote { baseline, .. } => (PlaceholderAlignment::Baseline, *baseline),
                _ => (PlaceholderAlignment::Middle, 0.),
            };
            builder.add_placeholder(&PlaceholderStyle::new(
                width.min(w),
                height,
                alignment,
                TextBaseline::Alphabetic,
                offset,
            ));
            spans.push(inline);
            units += 1;
            cursor = end;
        }
        if cursor < raw.len() {
            builder.add_text(&raw[cursor..]);
        }
        let mut text = builder.build();
        text.layout(w.max(1.));
        Self { text, spans, links }
    }

    fn draw(self, ui: &mut Ui<'_>, watch: &Watch<'_>, x: f32, y: f32, w: f32) -> f32 {
        let p = ui.p;
        let h = paint_text(ui, &self.text, x, y, w);
        for (range, link) in self.links {
            let action = if BILI_EXTERNAL.is_match(link) {
                Action::Run("ui.openUrl", json!({"url":link}))
            } else {
                Action::Menu(vec![Button::new("复制链接", copy(link))])
            };
            for slot in
                self.text
                    .get_rects_for_range(range, RectHeightStyle::Tight, RectWidthStyle::Tight)
            {
                let r = slot.rect;
                ui.rect(x + r.left, y + r.bottom - 1., r.width(), 1., 0., p.strong);
                ui.hit(x + r.left, y + r.top, r.width(), r.height(), action.clone());
            }
        }
        for (slot, span) in self
            .text
            .get_rects_for_placeholders()
            .into_iter()
            .zip(self.spans)
        {
            let r = slot.rect;
            let (left, top, width, height) = (x + r.left, y + r.top, r.width(), r.height());
            match span {
                Inline::Emote { url, side, .. } => {
                    ui.image_layer(
                        url,
                        left + (width - side) * 0.5,
                        top + (height - side) * 0.5,
                        side,
                        side,
                        0.,
                    );
                }
                Inline::Chip(text, size, jump) => {
                    let action = match jump {
                        Jump::Time(ms) => watch.play_at(ms, ""),
                        Jump::Video => {
                            let id = if text[..2].eq_ignore_ascii_case("BV") {
                                format!("BV{}", &text[2..])
                            } else {
                                text.to_ascii_lowercase()
                            };
                            if [
                                s(&watch.detail["bvid"]),
                                s(&watch.extra["videoId"]),
                                s(&ui.route.params["videoId"]),
                            ]
                            .iter()
                            .any(|v| v.eq_ignore_ascii_case(&id))
                            {
                                Action::None
                            } else {
                                Action::Go(Route::new("detail", json!({"videoId":id})))
                            }
                        }
                    };
                    ui.rect(left + 1.6, top, width - 3.2, height, 6., p.soft);
                    ui.center(text, left, top, width, height, size, false, p.ink);
                    if action != Action::None {
                        ui.hit(left, top, width, height, action);
                    }
                }
                Inline::Mention(text, size, mid) => {
                    let color = if p.dark {
                        p.accent
                    } else {
                        Color::from_rgb(189, 51, 93)
                    };
                    ui.center(text, left, top, width, height, size, true, color);
                    ui.hit(left, top, width, height, space(mid));
                }
            }
        }
        h
    }
}

fn description_caption(body: &str, open: bool) -> String {
    if open {
        return "简介".into();
    }
    let raw = body.split_whitespace().collect::<Vec<_>>().join(" ");
    if raw.is_empty() {
        return "简介".into();
    }
    let mut text = String::new();
    let mut units = 0;
    for c in raw.chars() {
        units += c.len_utf16();
        if units > 56 {
            text.push('…');
            break;
        }
        text.push(c);
    }
    text
}

// Shared accordion box from VideoDetailView and VideoAiSummaryPanel. The
// measured body height is used for the outer background before it is drawn.
fn accordion(
    ui: &mut Ui<'_>,
    y: f32,
    w: f32,
    title: &str,
    open: bool,
    body: f32,
    action: Action,
) -> (f32, f32) {
    let p = ui.p;
    let text = if open { "收起" } else { "展开" };
    let tw = advance(ui, text, 13., false);
    let width = w - 34. - layout_px(13.6) - tw;
    let mut heading = paragraph(ui, title, width, 13.44, 1.5, false, p.secondary);
    let line_height = layout_px(13.44 * 1.5);
    let content = heading.line_number() as f32 * line_height;
    let header = (content + layout_px(8.8) * 2.).max(44.);
    let inset = 1. + layout_px(3.2);
    let h = 2. * inset + header + if open { 8. + body + 12. } else { 0. };
    let hover = ui.hovered(0., y, w, h);
    panel(ui, 0., y, w, h, 12., if hover { p.strong } else { p.line });
    let top = y + inset;
    if ui.hovered(17., top, w - 34., header) {
        heading = paragraph(ui, title, width, 13.44, 1.5, false, p.ink);
    }
    paint_lines(
        ui,
        &heading,
        17.,
        top + (header - content) * 0.5,
        width,
        line_height,
    );
    line_label(
        ui,
        text,
        w - 17. - tw,
        top,
        tw,
        header,
        13.,
        1.5,
        false,
        p.muted,
    );
    ui.hit(17., top, w - 34., header, action);
    (top + header + 8., y + h)
}

impl Watch<'_> {
    fn description(&self, ui: &mut Ui<'_>, y: f32, w: f32) -> f32 {
        let p = ui.p;
        let open = ui.route.params["descriptionOpen"] == true;
        let raw = self.detail["description"].as_str().unwrap_or_default();
        let caption = description_caption(raw, open);
        let width = (w - 34.).max(1.);
        let body = (open && !raw.is_empty()).then(|| Rich::new(ui, raw, width, None, false));
        let mut height = body.as_ref().map_or(0., |b| b.text.height() + 3.2);
        let mut tags = vec![];
        let large = touch(ui);
        let tag_h = if large { 36. } else { 30. };
        let pad = if large { 13.8 } else { 12.52 };
        let mut x = 0.;
        let mut tag_y = 0.;
        let mut seen = std::collections::HashSet::new();
        if open {
            for tag in rows(&self.extra["tags"]) {
                let name = s(&tag["tagName"]);
                if name.is_empty() || !seen.insert(name.to_lowercase()) {
                    continue;
                }
                let tw =
                    (2. * pad + ui.measure("#", 12., false) + 2.4 + ui.measure(name, 12., false))
                        .min(width);
                if x > 0. && x + tw > width {
                    x = 0.;
                    tag_y += tag_h + 7.2;
                }
                tags.push((x, tag_y, tw, name));
                x += tw + 7.2;
                if tags.len() == 12 {
                    break;
                }
            }
        }
        let tags_error = open && !s(&self.extra["tagsError"]).is_empty();
        let gap = if body.is_none() { 4. } else { 25. };
        if !tags.is_empty() {
            height += gap + tag_y + tag_h;
        } else if tags_error {
            height += gap + tag_h;
        }
        let (mut top, end) = accordion(
            ui,
            y,
            w,
            &caption,
            open,
            height + 12.,
            local(json!({"descriptionOpen":!open})),
        );
        if let Some(rich) = body {
            top += 3.2;
            top += rich.draw(ui, self, 17., top, width);
            if !tags.is_empty() || tags_error {
                ui.rect(17., top + 12., width, 1., 0., p.line);
            }
        }
        if tags_error && tags.is_empty() {
            ui.center(
                "标签加载失败，点击重试",
                17.,
                top + gap,
                width,
                tag_h,
                12.,
                false,
                p.muted,
            );
            ui.hit(17., top + gap, width, tag_h, Action::Refresh);
        }
        for (left, dy, tw, name) in tags {
            let tx = 17. + left;
            let ty = top + gap + dy;
            ui.rect(tx, ty, tw, tag_h, tag_h * 0.5, p.soft);
            ui.border(tx, ty, tw, tag_h, tag_h * 0.5, p.line);
            let hash = ui.measure("#", 12., false);
            ui.center("#", tx + pad, ty, hash, tag_h, 12., false, p.muted);
            label(
                ui,
                name,
                tx + pad + hash + 2.4,
                ty,
                tw - 2. * pad - hash - 2.4,
                tag_h,
                12.,
                false,
                p.secondary,
            );
            ui.hit(
                tx,
                ty,
                tw,
                tag_h,
                Action::Go(Route::new("search", json!({"query":name}))),
            );
        }
        end
    }

    fn summary(&self, ui: &mut Ui<'_>, y: f32, w: f32) -> f32 {
        let p = ui.p;
        let params = &ui.route.params;
        let selected = params["tab"] == "summary";
        let open = selected && params["summaryClosed"] != true;
        let toggle = if selected {
            local(json!({"summaryClosed":open}))
        } else {
            detail_change(ui.route, json!({"tab":"summary","summaryClosed":false}))
        };
        let summary = &self.extra["summary"];
        let width = (w - 34.).max(1.);
        let mut lines = vec![];
        let mut dividers = vec![];
        let mut height = 0.;
        let mut retry = false;
        let pending = ui.loading && !summary.is_object();
        if open && !pending {
            let lead = s(&summary["summary"]);
            if !lead.is_empty() {
                let para = paragraph(ui, lead, width, 14., 1.65, false, p.secondary);
                lines.push((0., 2.4, None, para));
                height = lines[0].3.height() + 2.4;
            }
            for (i, entry) in rows(&summary["outline"]).iter().enumerate() {
                if i > 0 || height > 0. {
                    height += if i > 0 { 10.4 } else { 13.6 };
                    dividers.push(height);
                    height += if i > 0 { 11.4 } else { 13. };
                }
                for (idx, line) in std::iter::once(entry)
                    .chain(rows(&entry["partOutline"]))
                    .enumerate()
                {
                    let ms = n(&line["timestamp"]).saturating_mul(1000);
                    let clock = timestamp(ms);
                    let sub = idx > 0;
                    let tw = ui.measure(&clock, 12., true) + 16.4;
                    let x = tw + if sub { 8. } else { 8.8 };
                    let title = s(&line[if sub { "content" } else { "title" }]);
                    let para = if sub {
                        paragraph(ui, title, width - x, 13., 1.55, false, p.secondary)
                    } else {
                        paragraph(ui, title, width - x, 13.6, 1.45, true, p.ink)
                    };
                    height += if idx == 1 {
                        7.2
                    } else if sub {
                        6.4
                    } else {
                        0.
                    };
                    let h = para.height().max(26.);
                    lines.push((x, height, Some((clock, tw, ms, sub)), para));
                    height += h;
                }
            }
            if lines.is_empty() {
                retry = !s(&self.extra["summaryError"]).is_empty()
                    || self.tab_content().iter().any(|block| {
                        matches!(
                            block,
                            Block::Row {
                                action: Action::Refresh,
                                ..
                            }
                        )
                    });
                let msg = if retry {
                    "AI 视频总结加载失败，请稍后重试。"
                } else if summary["status"] == "unsupported" {
                    "当前视频暂不支持 AI 总结"
                } else {
                    "该视频暂未生成 AI 总结"
                };
                let para = paragraph(
                    ui,
                    msg,
                    width - if retry { 78. } else { 0. },
                    13.,
                    1.55,
                    false,
                    p.muted,
                );
                height = 2.4 + para.height().max(if retry { 44. } else { 0. });
                lines.push((0., 2.4, None, para));
            }
        } else if pending {
            height = 3.2 + 59.2;
        }
        let (top, end) = accordion(ui, y, w, "AI 视频总结", open, height + 13.6, toggle);
        if !open {
            return end;
        }
        if pending {
            skeleton(ui, 17., top + 3.2, width, 3);
        }
        for dy in dividers {
            ui.rect(17., top + dy, width, 1., 0., p.line);
        }
        for (left, dy, chip, para) in lines {
            if let Some((clock, tw, ms, sub)) = chip {
                let ink = if p.dark {
                    p.accent
                } else {
                    Color::from_rgb(189, 51, 93)
                };
                ui.rect(17., top + dy, tw, 26., 6., p.soft);
                if !sub {
                    ui.border(17., top + dy, tw, 26., 6., p.line);
                }
                ui.center(&clock, 17., top + dy, tw, 26., 12., true, ink);
                let extra = if touch(ui) { 8.8 } else { 0. };
                ui.hit(
                    17.,
                    top + dy - extra,
                    tw,
                    26. + 2. * extra,
                    self.play_at(ms, ""),
                );
            }
            paint_text(ui, &para, 17. + left, top + dy, width - left);
        }
        if retry {
            let h = if touch(ui) { 44. } else { 32. };
            pill(ui, w - 83., top + 2.4, 66., h, "重试", 12.48, true);
            ui.hit(w - 83., top + 2.4, 66., h, Action::Refresh);
        }
        end
    }
}

fn valid_resume(position: u64, duration: u64) -> bool {
    position >= 5_000 && (duration == 0 || position < duration.saturating_sub(10_000))
}

impl Watch<'_> {
    fn resume_candidate(&self, ui: &Ui<'_>) -> Option<(usize, u64)> {
        let p = &ui.route.params;
        if self.parts.is_empty()
            || p["resumeDismissed"] == true
            || !p["startMs"].is_null()
            || n(&p["partId"]) > 0
            || n(&p["partNumber"]) > 0
            || (ui.settings["resumePlayback"] == true && ui.settings["showResumePrompt"] != true)
        {
            return None;
        }
        let duration = |idx: usize| {
            let part = n(&self.parts[idx]["durationMs"]);
            if part > 0 {
                part
            } else {
                n(&self.detail["durationMs"])
            }
        };
        let lookup = |id: &Value| self.parts.iter().position(|p| n(&p["id"]) == n(id));
        let previous = &self.extra["resume"];
        let local = lookup(&previous["partId"]).unwrap_or(0);
        let pos = n(&previous["positionMs"]);
        if self.authenticated(ui) && ui.settings["syncCloudHistory"] != false {
            let pgc = &self.detail["pgc"];
            let cloud = &self.extra["cloudProgress"];
            let (idx, ms, done) = if pgc.is_object() {
                (
                    Some(0),
                    n(&pgc["lastTimeMs"]),
                    pgc["lastFinished"] == true
                        || n(&pgc["lastEpId"]) == 0
                        || pgc["lastEpId"] != pgc["epId"],
                )
            } else {
                (
                    lookup(&cloud["cid"]),
                    n(&cloud["positionMs"]),
                    cloud["finished"] == true,
                )
            };
            let fresh = now_ms().saturating_sub(epoch_ms(n(&previous["watchedAt"]))) < 60_000;
            let ahead = idx.is_some_and(|i| i != local) || ms > pos.saturating_add(10_000);
            let remote = idx.unwrap_or(0);
            if !done && valid_resume(ms, duration(remote)) && (pos <= 5_000 || !fresh && ahead) {
                return Some((remote, ms));
            }
        }
        valid_resume(pos, duration(local)).then_some((local, pos))
    }

    fn resume_bar(&self, ui: &mut Ui<'_>, y: f32, w: f32, part: usize, ms: u64) -> f32 {
        let p = ui.p;
        let large = touch(ui);
        let small = ui.w <= 360.;
        let id = s(&self.parts[part]["id"]);
        let part_num = if self.parts.len() > 1 && id != s(&self.extra["partId"]) {
            format!("P{} ", part + 1)
        } else {
            String::new()
        };
        let text = format!("上次看到 {part_num}{}", timestamp(ms));
        let bh = if large { 40. } else { 32. };
        let dismiss = if small { 36. } else { bh };
        let height = bh + if small { 14.8 } else { 16.4 };
        let size = if small { 12.48 } else { 13. };
        let bw = ui.measure("继续播放", size, true) + if small { 21.2 } else { 26. };
        let bx = w - if small { 7.4 } else { 9. } - dismiss - 4. - bw;
        let left = if small { 9.8 } else { 14.6 };
        let start = left + 14.4 + if small { 4.8 } else { 6.4 };
        let top = y + (height - bh) * 0.5;
        panel(ui, 0., y, w, height, 12., ui.p.line);
        ui.icon("history", left, y + (height - 14.4) * 0.5, 14.4, p.muted);
        label(
            ui,
            &text,
            start,
            y,
            bx - start - 8.,
            height,
            13.,
            false,
            p.secondary,
        );
        ui.rect(bx, top, bw, bh, bh * 0.5, p.soft);
        ui.center("继续播放", bx, top, bw, bh, size, true, p.ink);
        ui.hit(bx, top, bw, bh, self.play_at(ms, id));
        let dx = bx + bw + 4.;
        ui.icon(
            "close",
            dx + (dismiss - 16.) * 0.5,
            top + (bh - 16.) * 0.5,
            16.,
            p.muted,
        );
        ui.hit(dx, top, dismiss, bh, local(json!({"resumeDismissed":true})));
        y + height
    }

    fn related_list(&self, ui: &mut Ui<'_>, x: f32, mut y: f32, w: f32) -> f32 {
        let p = ui.p;
        let queue_auto = self.extra["queue"]["autoNext"].as_bool();
        let auto = queue_auto
            .or_else(|| ui.settings["autoNext"].as_bool())
            .unwrap_or(ui.settings["autoPlayNext"] == true);
        let tx = x + w - 40.;
        let tw = advance(ui, "自动连播", 12., false);
        line_label(ui, "相关推荐", x, y, w - 108., 44., 14., 1.5, true, p.ink);
        ui.center("自动连播", tx - 7.2 - tw, y, tw, 44., 12., false, p.muted);
        ui.rect(
            tx,
            y + 11.,
            40.,
            22.,
            11.,
            if auto { p.cta } else { p.soft },
        );
        if !auto {
            ui.border(tx, y + 11., 40., 22., 11., p.strong);
        }
        ui.rect(
            tx + if auto { 21. } else { 3. },
            y + 14.,
            16.,
            16.,
            8.,
            if auto { p.on_cta } else { p.muted },
        );
        if !ui.pending {
            ui.hit(
                tx - 7.2 - tw,
                y,
                47.2 + tw,
                44.,
                if queue_auto.is_some() {
                    Action::Run("queue.autoNext", json!({"enabled":!auto}))
                } else {
                    Action::Run(
                        "settings.update",
                        json!({"autoNext":!auto,"autoPlayNext":!auto}),
                    )
                },
            );
        }
        ui.rect(x, y + 49.6, w, 1., 0., p.line);
        y += 58.6;
        let related = rows(&self.extra["related"]);
        if self.loading
            || self.extra["supplemented"] != true
                && related.is_empty()
                && self.extra["relatedError"].is_null()
        {
            for _ in 0..5 {
                ui.rect(x + 8., y + 8., 120., 67.5, 12., p.soft);
                skeleton(ui, x + 138.4, y + 8., w - 146.4, 2);
                y += 87.5;
            }
            return y - 4.;
        }
        if self.extra["relatedError"].is_string() {
            return retry_panel(ui, x, y, w, "相关推荐加载失败", false);
        }
        if related.is_empty() {
            ui.center("暂无相关推荐", x, y, w, 59.5, 13., false, p.muted);
            return y + 59.5;
        }
        let large = touch(ui);
        let pad = if large { 8. } else { 0. };
        let left = x + pad;
        let text_x = left + 130.4;
        let text_w = (w - pad * 2. - 130.4).max(1.);
        let dot = list_advance(ui, "·", 12., false);
        windowed_rows(ui, |ui, band| {
            let mut y = y;
            for (index, item) in related.iter().enumerate() {
                let top = y + 8.;
                let author = s(&item["creator"]);
                let views = format!("{}播放", count(n(&item["playCount"]), false));
                let aw = list_advance(ui, author, 12., false).min(144.).min(text_w);
                let vw = list_advance(ui, &views, 12., false);
                let wrap = aw + dot + 11.2 + vw > text_w;
                let open_author = n(&item["authorId"]) > 0;
                let mh = if open_author {
                    if large { 23.2 } else { 22.4 }
                } else {
                    16.8
                };
                let next_line = if wrap { mh + 2.4 } else { 0. };
                // Metadata may wrap under a two-line title on a narrow rail.
                let bottom =
                    |title_h: f32| (top + 67.5).max(top + title_h + 4.48 + next_line + mh) + 12.;
                let title_text = s(&item["title"]);
                let key = fingerprint(("related", title_text, text_w.to_bits(), large));
                let (title_h, title) = HEIGHTS.with_borrow_mut(|cache| {
                    cache.in_band(
                        index,
                        key,
                        |h| band.visible(ui, y, bottom(h) - y),
                        || {
                            let mut title = text_builder(ui, 13., 1.42, false, p.ink, Some(2))
                                .add_text(title_text)
                                .build();
                            title.layout(text_w);
                            let height = layout_px(13. * 1.42) * title.line_number() as f32;
                            (height.max(if large { 36. } else { 35.2 }), title)
                        },
                    )
                });
                let Some(title) = title else {
                    y = bottom(title_h);
                    continue;
                };
                let id = ["bvid", "id", "videoId"]
                    .into_iter()
                    .map(|k| s(&item[k]))
                    .find(|s| !s.is_empty())
                    .unwrap_or("");
                let cover = if !s(&item["coverResourceId"]).is_empty() {
                    s(&item["coverResourceId"])
                } else {
                    s(&item["coverUrl"])
                };
                let mut params = json!({"videoId":id,"tile":item,"authorId":item["authorId"]});
                if n(&item["partId"]) > 0 {
                    params["partId"] = item["partId"].clone();
                }
                let card = Card {
                    title: title_text.to_owned(),
                    cover: cover.into(),
                    meta: String::new(),
                    action: Action::Go(Route::new("detail", params)),
                    badge: timestamp(n(&item["durationMs"])),
                };
                if ui.hovered(left - 8., y, w - pad * 2. + 16., 83.5) {
                    ui.rect(left - 8., y, w - pad * 2. + 16., 83.5, 10., p.soft);
                }
                ui.cover(&card, left, top, 120., 67.5, 8.);
                ui.border(left - 1., top - 1., 122., 69.5, 9., p.line.with_a(20));
                let bw = advance(ui, &card.badge, 11., false) + 11.2;
                let bh = 11. * 1.3 + 2.56;
                let bx = left + 120. - 4.8 - bw;
                let by = top + 67.5 - 4.8 - bh;
                ui.rect(bx, by, bw, bh, 5., Color::from_argb(199, 14, 15, 18));
                ui.center(&card.badge, bx, by, bw, bh, 11., false, Color::WHITE);
                paint_lines(ui, &title, text_x, top, text_w, 13. * 1.42);
                let inset = if large { 4. } else { 2.4 };
                let meta_y = top + title_h + 4.48;
                if !id.is_empty() {
                    ui.hit(left, top, 120., 67.5, card.action.clone());
                    ui.hit(
                        text_x,
                        top - inset,
                        text_w,
                        title_h + inset * 2.,
                        card.action,
                    );
                }
                let target = if large { 44. } else { 40. };
                let hover =
                    open_author && ui.hovered(text_x, meta_y + (mh - target) * 0.5, aw, target);
                line_label(
                    ui,
                    author,
                    text_x,
                    meta_y,
                    aw,
                    mh,
                    12.,
                    1.4,
                    false,
                    if hover { p.ink } else { p.muted },
                );
                if open_author {
                    ui.hit(
                        text_x,
                        meta_y + (mh - target) * 0.5,
                        aw,
                        target,
                        space(&item["authorId"]),
                    );
                }
                let dot_x = if wrap { text_x } else { text_x + aw + 5.6 };
                ui.center(
                    "·",
                    dot_x,
                    meta_y + next_line,
                    dot,
                    mh,
                    12.,
                    false,
                    p.tertiary,
                );
                line_label(
                    ui,
                    &views,
                    dot_x + dot + 5.6,
                    meta_y + next_line,
                    vw,
                    mh,
                    12.,
                    1.4,
                    false,
                    p.muted,
                );
                y = bottom(title_h);
            }
            y
        }) - 4.
    }

    fn subtitle_panel(&self, ui: &mut Ui<'_>, x: f32, mut y: f32, w: f32) -> f32 {
        let tracks = &self.tracks;
        let p = ui.p;
        let large = touch(ui);
        if !tracks.primary.is_empty() {
            let h = if large { 44. } else { 32. };
            let count = tracks.lines.len();
            let active = tracks.active(ui.position_ms);
            let progress = if count == 0 || !tracks.pager.is_empty() {
                String::new()
            } else if let Some(i) = active {
                format!("{} / {count}", i + 1)
            } else {
                format!("共 {count} 句")
            };
            let tw = ui.measure(&progress, 11.52, false);
            let available = if tw > 0. { w - tw - 8. } else { w };
            ui.hscroll("watch-track-tabs", x, y, available, h, |ui| {
                let mut left = 0.;
                for button in tracks.toggle.into_iter().chain(tracks.primary) {
                    let toggle = matches!(button.action, Action::Run("tracks.subtitles", _));
                    let text = if toggle { "关闭" } else { &button.label };
                    let active = if toggle {
                        !button.active
                    } else {
                        button.active
                    };
                    let width = ui.measure(text, 13., active) + 24.;
                    if active {
                        ui.rect(left, 0., width, h, h * 0.5, p.soft);
                    }
                    ui.center(
                        text,
                        left,
                        0.,
                        width,
                        h,
                        13.,
                        active,
                        if active { p.ink } else { p.muted },
                    );
                    if !active {
                        ui.hit(left, 0., width, h, button.action.clone());
                    }
                    left += width + 4.8;
                }
                left - 4.8
            });
            label(ui, &progress, x + w - tw, y, tw, h, 11.52, false, p.muted);
            ui.rect(x, y + h + 7.2, w, 1., 0., p.line);
            y += h + 18.2;
            y = tracks.tools(ui, x, y, w);
            y = tracks.files(ui, x, y, w);
        }
        if self.loading || tracks.loading && tracks.lines.is_empty() {
            y += 9.6;
            for _ in 0..6 {
                y = skeleton(ui, x, y, w, 1) + 13.6;
            }
            return y - 4.;
        }
        if !tracks.lines.is_empty() {
            let filter = if tracks.lines.len() >= 15 {
                let (top, q) = list_filter(ui, x, y, w, "subtitles");
                y = top;
                q
            } else {
                String::new()
            };
            let active = tracks.active(ui.position_ms);
            let duration = self.part_duration();
            let queue = &self.extra["queue"];
            y = windowed_rows(ui, |ui, band| {
                let mut y = y;
                let mut shown = false;
                for (i, cue) in tracks.lines.iter().enumerate() {
                    let caption = cue.text;
                    let ms = cue.start;
                    if !filter.is_empty()
                        && !caption.to_lowercase().contains(&filter)
                        && !cue.translation.to_lowercase().contains(&filter)
                    {
                        continue;
                    }
                    if shown {
                        y += 3.2;
                    }
                    shown = true;
                    let on = active == Some(i);
                    let size = if large { 44. } else { 38. };
                    let width = w - 76.4 - size;
                    // The active font is heavier and can change wrapping. Keep
                    // the original cue index even while filtering the list.
                    let key =
                        fingerprint(("cue", caption, cue.translation, width.to_bits(), on, large));
                    let (h, runs) = band.measure(ui, i, key, y, || {
                        let para = paragraph(
                            ui,
                            caption,
                            width,
                            13.5,
                            1.55,
                            on,
                            if on { p.ink } else { p.muted },
                        );
                        let second = (!cue.translation.is_empty()).then(|| {
                            paragraph(ui, cue.translation, width, 12., 1.45, false, p.muted)
                        });
                        let text_h =
                            para.height() + second.as_ref().map_or(0., |p| p.height() + 2.24);
                        (
                            2. + (text_h + 15.36).max(if large { 44. } else { 40. }),
                            (para, second),
                        )
                    });
                    let Some((para, second)) = runs else {
                        y += h;
                        continue;
                    };
                    let range = cue.range(duration);
                    let looping = range.is_some_and(|(a, b)| {
                        queue["loopA"]
                            .as_u64()
                            .is_some_and(|v| v.abs_diff(a) <= 250)
                            && queue["loopB"]
                                .as_u64()
                                .is_some_and(|v| v.abs_diff(b) <= 250)
                    });
                    if on || looping {
                        ui.rect(
                            x,
                            y,
                            w,
                            h,
                            10.,
                            if looping { p.accent.with_a(26) } else { p.soft },
                        );
                        ui.border(
                            x,
                            y,
                            w,
                            h,
                            10.,
                            if looping { p.accent.with_a(61) } else { p.line },
                        );
                    }
                    label(
                        ui,
                        &timestamp(ms),
                        x + 12.2,
                        y + 10.92,
                        43.2,
                        17.86,
                        11.52,
                        on,
                        if on { p.accent } else { p.muted },
                    );
                    paint_text(ui, &para, x + 63.4, y + 8.68, width);
                    if let Some(translation) = second {
                        paint_text(
                            ui,
                            &translation,
                            x + 63.4,
                            y + 8.68 + para.height() + 2.24,
                            width,
                        );
                    }
                    ui.hit(x + 1., y, w - size - 7.6, h, self.play_at(ms, ""));
                    if self.playing
                        && let Some((start, end)) = range
                    {
                        let bx = x + w - size - 1.;
                        glyph(
                            ui,
                            Glyph::Repeat,
                            bx + (size - 14.72) * 0.5,
                            y + (h - 14.72) * 0.5,
                            14.72,
                            if looping { p.accent } else { p.muted },
                            false,
                        );
                        ui.hit(
                            bx,
                            y + (h - size) * 0.5,
                            size,
                            size,
                            if looping {
                                Action::Run("queue.loopClear", Value::Null)
                            } else {
                                Action::Run("queue.loopRange", json!({"startMs":start,"endMs":end}))
                            },
                        );
                    }
                    y += h;
                }
                if !shown {
                    if band.visible(ui, y, 56.) {
                        ui.center(
                            &format!("未找到包含「{filter}」的字幕"),
                            x,
                            y,
                            w,
                            56.,
                            13.,
                            false,
                            p.muted,
                        );
                    }
                    y += 56.;
                }
                y
            });
            if !tracks.pager.is_empty() {
                y += ui.buttons(tracks.pager, x, y + 10., w) + 10.;
            }
            return y + 44.;
        }
        if let Some(open) = tracks.open {
            return y + ui.buttons(std::slice::from_ref(open), x, y, w);
        }
        let disabled = tracks.toggle.filter(|b| !b.active);
        let login = tracks.login && !self.authenticated(ui);
        let (text, button, action) = if let Some(toggle) = disabled {
            ("字幕已关闭", "开启字幕", toggle.action.clone())
        } else if login {
            (
                "登录后加载官方 / AI 字幕",
                "去登录",
                Action::Go(Route::root("login")),
            )
        } else if let Some(retry) = tracks.retry {
            ("字幕加载失败，请稍后重试", "重试", retry.action.clone())
        } else if tracks.toggle.is_some() {
            ("当前视频暂无字幕", "", Action::None)
        } else {
            (
                "",
                "字幕与歌词",
                Action::Run("player.more", json!("tracks")),
            )
        };
        y += 32.;
        if !text.is_empty() {
            ui.center(text, x + 16., y, w - 32., 20.15, 13., false, p.muted);
            y += 20.15;
        }
        if !button.is_empty() {
            if !text.is_empty() {
                y += 12.;
            }
            let h = if large { 44. } else { 36. };
            let bw = (ui.measure(button, 14., true) + 34.).min(w);
            let left = x + (w - bw) * 0.5;
            if login {
                ui.rect(left, y, bw, h, h * 0.5, p.cta);
                ui.center(button, left, y, bw, h, 14., true, p.on_cta);
            } else {
                pill(ui, left, y, bw, h, button, 14., true);
            }
            ui.hit(left, y, bw, h, action);
            y += h;
        }
        if tracks.primary.is_empty()
            && let Some(action) = tracks.import_action()
        {
            let height = if large { 44. } else { 36. };
            let label = "导入本地字幕 (.srt / .lrc)";
            let width = (ui.measure(label, 13., false) + 30.).min(w);
            y += 8.8;
            let left = x + (w - width) * 0.5;
            pill(ui, left, y, width, height, label, 13., false);
            ui.hit(left, y, width, height, action);
            y += height;
        }
        y + 32.
    }
}

struct Cue<'a> {
    text: &'a str,
    translation: &'a str,
    start: u64,
    end: Option<u64>,
}

impl Cue<'_> {
    // SubtitleLyricsPanel pads by 200 ms and enforces a 600 ms minimum.
    // A seek-only row cannot safely supply a loop end in a silent gap.
    fn range(&self, duration: u64) -> Option<(u64, u64)> {
        let start = self.start.saturating_sub(200);
        let end = self.end?.saturating_add(200);
        let end = if duration > 0 { end.min(duration) } else { end };
        Some((start, end.max(start.saturating_add(600))))
    }
}

fn lyric_op(action: &Action) -> &str {
    match action {
        Action::Run("tracks.lyrics", v) => s(&v["op"]),
        Action::Confirm(_, a) | Action::Input { submit: a, .. } => lyric_op(a),
        _ => "",
    }
}

// The host may append Tracks::blocks() to the render-time copy of the
// catalog page. Split at the typed switch group so track actions are never
// accidentally included in the catalog's download or summary content.
#[derive(Default)]
struct TrackPanel<'a> {
    toggle: Option<&'a Button>,
    primary: &'a [Button],
    secondary: &'a [Button],
    offsets: &'a [Button],
    open: Option<&'a Button>,
    pager: &'a [Button],
    lines: Vec<Cue<'a>>,
    imports: Vec<&'a Button>,
    export: Option<&'a Button>,
    remove: Option<&'a Button>,
    loading: bool,
    login: bool,
    retry: Option<&'a Button>,
}

impl<'a> TrackPanel<'a> {
    fn split(blocks: &'a [Block]) -> (&'a [Block], Self) {
        let mut panel = Self::default();
        let Some((first, toggle)) = blocks.iter().enumerate().find_map(|(idx, b)| {
            let Block::Buttons(buttons) = b else {
                return None;
            };
            buttons
                .iter()
                .find(|b| matches!(b.action, Action::Run("tracks.subtitles", _)))
                .map(|b| (idx, b))
        }) else {
            return (blocks, panel);
        };
        panel.toggle = Some(toggle);
        let (catalog, player) = blocks.split_at(first);
        let subtitles = player
            .iter()
            .skip_while(|b| !matches!(b,Block::Section(name) if name=="字幕与歌词"))
            .take_while(|b| !matches!(b,Block::Section(name) if name=="章节"));
        for b in subtitles {
            match b {
                Block::Buttons(buttons) => {
                    for button in buttons {
                        match lyric_op(&button.action) {
                            "file" | "paste" => panel.imports.push(button),
                            "export" => panel.export = Some(button),
                            _ => {}
                        }
                    }
                    match buttons.first().map(|b| &b.action) {
                        Some(Action::Run("tracks.primary", _)) => panel.primary = buttons,
                        Some(Action::Run("tracks.secondary", _)) => panel.secondary = buttons,
                        Some(Action::Run("tracks.offset", _)) => {
                            panel.offsets = buttons;
                            panel.open = buttons
                                .iter()
                                .find(|b| matches!(&b.action,Action::Run("tracks.lines",v) if v["page"]==0));
                        }
                        Some(Action::Run("tracks.lines", _)) => panel.pager = buttons,
                        _ => {}
                    }
                }
                Block::Row {
                    title,
                    meta,
                    action,
                    buttons,
                    ..
                } => match action {
                    Action::Run("player.seek", v) => panel.lines.push(Cue {
                        text: title,
                        translation: v["secondaryText"]
                            .as_str()
                            .or_else(|| meta.split_once(" · ").map(|(_, t)| t))
                            .unwrap_or_default(),
                        start: n(&v["ms"]),
                        end: v["endMs"].as_u64(),
                    }),
                    Action::Run("tracks.lyrics", _) => {
                        panel.remove = buttons.iter().find(|b| lyric_op(&b.action) == "remove")
                    }
                    Action::Run("tracks.retry", _) if !meta.contains("暂未保存") => {
                        panel.retry = buttons.first()
                    }
                    Action::None if meta.starts_with("正在加载") => panel.loading = true,
                    _ => {}
                },
                Block::Text(text) if text.contains("登录") => panel.login = true,
                _ => {}
            }
        }
        (catalog, panel)
    }

    fn active(&self, position: u64) -> Option<usize> {
        self.lines
            .iter()
            .rposition(|cue| cue.start <= position && cue.end.is_none_or(|end| position < end))
    }

    fn import_action(&self) -> Option<Action> {
        match self.imports.as_slice() {
            [] => None,
            [button] => Some(button.action.clone()),
            options => Some(Action::Menu(options.iter().copied().cloned().collect())),
        }
    }

    fn files(&self, ui: &mut Ui<'_>, x: f32, y: f32, w: f32) -> f32 {
        let p = ui.p;
        let h = if touch(ui) { 44. } else { 32. };
        let mut left = x;
        let mut any = false;
        for (text, action, danger) in [
            ("导入字幕", self.import_action(), false),
            ("导出字幕", self.export.map(|b| b.action.clone()), false),
            ("移除", self.remove.map(|b| b.action.clone()), true),
        ] {
            if let Some(action) = action {
                any = true;
                let width = ui.measure(text, 12., false) + 22.8;
                if danger {
                    left = x + w - width;
                }
                ui.rect(left, y, width, h, h * 0.5, p.soft);
                ui.border(left, y, width, h, h * 0.5, p.line);
                ui.center(
                    text,
                    left,
                    y,
                    width,
                    h,
                    12.,
                    false,
                    if danger { p.danger } else { p.secondary },
                );
                ui.hit(left, y, width, h, action);
                left += width + 6.4;
            }
        }
        if any {
            ui.rect(x, y + h + 5.6, w, 1., 0., p.line);
            y + h + 16.6
        } else {
            y
        }
    }

    fn tools(&self, ui: &mut Ui<'_>, x: f32, mut y: f32, w: f32) -> f32 {
        if self.secondary.is_empty() && self.offsets.len() < 3 {
            return y;
        }
        let p = ui.p;
        let large = touch(ui);
        let h = if large { 44. } else { 34. };
        let mut used = 0.;
        if !self.secondary.is_empty() {
            let label_text = self
                .secondary
                .iter()
                .find(|btn| btn.active)
                .filter(
                    |btn| !matches!(&btn.action,Action::Run("tracks.secondary",v) if v["track"].is_null()),
                )
                .map_or("关闭", |b| b.label.as_str());
            let bw = (ui.measure(label_text, 12., false) + 42.)
                .clamp(88., 168.)
                .min((w - 30.4).max(1.));
            label(ui, "双语", x, y, 24., h, 12., false, p.muted);
            let bx = x + 30.4;
            ui.rect(bx, y, bw, h, 10., p.soft);
            ui.border(bx, y, bw, h, 10., p.line);
            label(ui, label_text, bx + 11., y, bw - 39., h, 12., false, p.ink);
            glyph(
                ui,
                Glyph::Down,
                bx + bw - 26.,
                y + (h - 16.) * 0.5,
                16.,
                p.muted,
                false,
            );
            ui.hit(bx, y, bw, h, Action::Menu(self.secondary.to_vec()));
            used = 30.4 + bw + 12.;
        }
        let mut bh = h;
        if let [earlier, reset, later, ..] = self.offsets {
            let ms = |b: &Button| match &b.action {
                Action::Run("tracks.offset", v) => v["ms"].as_i64().unwrap_or_default(),
                _ => 0,
            };
            let prev = ms(earlier);
            let next = ms(later);
            let offset = if next - prev < 1000 && prev < 0 {
                next - 500
            } else {
                prev + 500
            };
            let shifted = offset != 0;
            let seconds = if shifted {
                format!("{:+.1}s", offset as f32 / 1000.)
            } else {
                "0.0s".into()
            };
            let mw = (ui.measure(&seconds, 12., shifted) + 16.4).max(49.6);
            let width = 24. + 9.6 + 64. + mw;
            if used > 0. && used + width > w {
                y += h + 5.6;
                used = 0.;
            }
            bh = if large { 44. } else { 32. };
            let mut left = if used == 0. { x } else { x + w - width };
            label(ui, "偏移", left, y, 24., bh, 12., false, p.muted);
            left += 27.2;
            for (b, t, bw, enabled) in [
                (earlier, "−", 32., offset > prev),
                (reset, seconds.as_str(), mw, shifted),
                (later, "+", 32., offset < next),
            ] {
                let readout = bw == mw;
                let accent = readout && shifted;
                ui.rect(
                    left,
                    y,
                    bw,
                    bh,
                    bh * 0.5,
                    if accent { p.accent.with_a(26) } else { p.soft },
                );
                ui.border(
                    left,
                    y,
                    bw,
                    bh,
                    bh * 0.5,
                    if accent { p.accent.with_a(61) } else { p.line },
                );
                let color = if !enabled {
                    p.secondary.with_a(97)
                } else if accent {
                    p.accent
                } else {
                    p.secondary
                };
                ui.center(
                    t,
                    left,
                    y,
                    bw,
                    bh,
                    if readout { 12. } else { 14.4 },
                    accent,
                    color,
                );
                if enabled {
                    ui.hit(left, y, bw, bh, b.action.clone());
                }
                left += bw + 3.2;
            }
            if used > 0. {
                bh = bh.max(h);
            }
        }
        ui.rect(x, y + bh + 6.4, w, 1., 0., p.line);
        y + bh + 17.4
    }
}

fn retry_panel(ui: &mut Ui<'_>, x: f32, y: f32, w: f32, msg: &str, comments: bool) -> f32 {
    let p = ui.p;
    let pad = if comments { 32. } else { 24. };
    let size = if comments { 14. } else { 13. };
    let h = if touch(ui) { 44. } else { 36. };
    let ty = y + pad;
    ui.center(msg, x, ty, w, size * 1.5, size, false, p.muted);
    let by = ty + size * 1.5 + if comments { 12. } else { 10.4 };
    let bw = 34. + 16. + 7.2 + ui.measure("重试", 14., false);
    let bx = x + (w - bw) * 0.5;
    ui.rect(bx, by, bw, h, h * 0.5, p.soft);
    ui.border(bx, by, bw, h, h * 0.5, p.line);
    ui.icon("retry", bx + 17., by + (h - 16.) * 0.5, 16., p.ink);
    ui.center("重试", bx + 40.2, by, bw - 57.2, h, 14., false, p.ink);
    ui.hit(bx, by, bw, h, Action::Refresh);
    by + h + pad
}

// WatchQueuePanel lists flow in the owning scroll surface. Only the horizontal
// tab and season selectors have their own scroll offset.
fn episode_id(ep: &Value) -> String {
    if ep["isPgc"] == true && n(&ep["epId"]) > 0 {
        format!("ep{}", n(&ep["epId"]))
    } else {
        s(&ep["videoId"]).to_owned()
    }
}

impl Watch<'_> {
    fn current_episode(&self, ep: &Value) -> bool {
        let id = n(&self.detail["pgc"]["epId"]);
        (id > 0 && id == n(&ep["epId"])) || episode_id(ep) == s(&self.extra["videoId"])
    }

    fn queue_panel(&self, ui: &mut Ui<'_>, x: f32, mut y: f32, w: f32) -> f32 {
        let p = ui.p;
        let large = touch(ui);
        let mut tabs = Vec::new();
        let season_count = self
            .sections
            .iter()
            .map(|s| rows(&s["episodes"]).len())
            .sum::<usize>()
            .max(n(&self.detail["season"]["epCount"]) as usize);
        if !self.chapters.is_empty() {
            tabs.push(Tab::counted(
                "chapters",
                "章节",
                self.chapters.len().to_string(),
            ));
        }
        if self.season {
            let title = if self.detail["pgc"].is_object() {
                "选集"
            } else {
                "合集"
            };
            tabs.push(Tab::counted("season", title, season_count.to_string()));
        }
        if self.parts.len() > 1 {
            tabs.push(Tab::counted("parts", "分 P", self.parts.len().to_string()));
        }
        let queue = &self.extra["queue"];
        let items = rows(&queue["items"]);
        if !items.is_empty() {
            tabs.push(Tab::counted(
                "queue",
                if tabs.len() >= 3 {
                    "队列"
                } else {
                    "播放队列"
                },
                items.len().to_string(),
            ));
        }
        let active = selected(&tabs, s(&ui.route.params["watchQueue"]));
        let progress = format!(
            "{}/{}",
            queue["currentIndex"].as_i64().unwrap_or(-1) + 1,
            items.len()
        );
        if tabs.len() > 1 {
            let h = if large { 44. } else { 32. };
            ui.hscroll("watch-queue-tabs", x, y, w, h, |ui| {
                tab_strip(ui, &tabs, "watchQueue", active, w, h)
            });
            y += h + 5.6;
            ui.rect(x, y, w, 1., 0., p.line);
            y += 11.;
        } else if active != "season" {
            let (title, tail) = match active {
                "chapters" => ("视频章节", format!("共 {} 章", self.chapters.len())),
                "queue" => ("播放队列", progress.clone()),
                _ => ("分 P 列表", format!("共 {} P", self.parts.len())),
            };
            label(ui, title, x, y, w - 90., 27.4, 14., true, p.ink);
            let tw = ui.measure(&tail, 12., false);
            ui.center(&tail, x + w - tw, y, tw, 27.4, 12., false, p.muted);
            ui.rect(x, y + 33., w, 1., 0., p.line);
            y += 44.;
        }
        let list = match active {
            "season" => {
                let (top, section) = self.season_header(ui, x, y, w, season_count);
                y = top;
                section
            }
            "parts" => self.parts,
            "queue" => {
                y = self.queue_toolbar(ui, x, y, w, if tabs.len() > 1 { &progress } else { "" });
                items
            }
            _ => self.chapters,
        };
        let query = if list.len() >= 15 && active != "queue" {
            let (top, query) = list_filter(ui, x, y, w, active);
            y = top;
            query
        } else {
            String::new()
        };
        let mut shown = false;
        let chapter = self
            .chapters
            .iter()
            .rposition(|item| n(&item["fromMs"]) <= ui.position_ms);
        for (i, item) in list.iter().enumerate() {
            let title = s(&item["title"]);
            let duration = n(&item["durationMs"]);
            let time = if active == "chapters" {
                timestamp(n(&item["fromMs"]))
            } else if duration > 0 || active == "parts" {
                timestamp(duration)
            } else {
                String::new()
            };
            let index = if active == "season" {
                format!("{:02}", i + 1)
            } else {
                (i + 1).to_string()
            };
            if !query.is_empty()
                && !title.to_lowercase().contains(&query)
                && !index.contains(&query)
                && !time.contains(&query)
                && !(active == "parts" && format!("p{index}").contains(&query))
            {
                continue;
            }
            if shown {
                y += 3.2;
            }
            shown = true;
            let (on, action) = match active {
                "chapters" => (chapter == Some(i), self.play_at(n(&item["fromMs"]), "")),
                "season" => {
                    let params =
                        json!({"videoId":episode_id(item),"partId":item["partId"],"tile":item});
                    (
                        self.current_episode(item),
                        Action::Go(Route::new("detail", params)),
                    )
                }
                "queue" => (
                    queue["currentIndex"] == i,
                    queue_action("queue.play", item, i),
                ),
                _ => {
                    let same = item["id"] == self.extra["partId"];
                    let params = json!({"partId":item["id"],"partNumber":null,"startMs":0,"summaryClosed":false});
                    (same, detail_change(ui.route, params))
                }
            };
            let h = match active {
                "queue" => 53.2,
                "chapters" => {
                    if large {
                        50.
                    } else {
                        46.
                    }
                }
                _ => {
                    if large {
                        48.
                    } else {
                        44.
                    }
                }
            };
            let hover = ui.hovered(x, y, w, h);
            if on || hover {
                ui.rect(x, y, w, h, 10., p.soft);
            }
            if on {
                ui.border(x, y, w, h, 10., p.line);
            }
            let text = if on || hover { p.ink } else { p.secondary };
            if active == "queue" {
                queue_row(ui, x, y, w, h, item, i, list.len(), on, &time, action);
                y += h;
                continue;
            }
            ui.hit(x, y, w, h, action);
            if active == "chapters" {
                let tw = ui.measure(&time, 11.52, false);
                let loop_w = if large { 44. } else { 36. };
                label(ui, &time, x + 10.6, y, tw, h, 11.52, false, p.muted);
                label(
                    ui,
                    title,
                    x + 19.4 + tw,
                    y,
                    w - tw - 34. - loop_w,
                    h,
                    13.,
                    on,
                    text,
                );
                let a = n(&item["fromMs"]);
                let b = n(&item["toMs"]).max(a.saturating_add(600));
                let duration = self.part_duration();
                let b = if duration > 0 { b.min(duration) } else { b };
                let looping = queue["loopA"]
                    .as_u64()
                    .is_some_and(|ms| ms.abs_diff(a) <= 250)
                    && queue["loopB"]
                        .as_u64()
                        .is_some_and(|ms| ms.abs_diff(b) <= 250);
                if self.playing {
                    let right = x + w - loop_w - 1.;
                    let loop_top = y + (h - loop_w) * 0.5;
                    let color = if looping {
                        p.accent
                    } else if ui.hovered(right, loop_top, loop_w, loop_w) {
                        ui.rect(right, loop_top, loop_w, loop_w, loop_w * 0.5, p.hover);
                        p.ink
                    } else if hover {
                        p.muted
                    } else {
                        p.muted
                            .with_a(if coarse_pointer(ui.settings) { 166 } else { 97 })
                    };
                    glyph(
                        ui,
                        Glyph::Repeat,
                        right + (loop_w - 14.72) * 0.5,
                        y + (h - 14.72) * 0.5,
                        14.72,
                        color,
                        false,
                    );
                    let action = if looping {
                        Action::Run("queue.loopClear", Value::Null)
                    } else {
                        Action::Run("queue.loopRange", json!({"startMs":a,"endMs":b}))
                    };
                    ui.hit(right, loop_top, loop_w, loop_w, action);
                }
            } else {
                label(
                    ui,
                    &index,
                    x + 11.4,
                    y,
                    26.4,
                    h,
                    12.,
                    on,
                    if on { p.accent } else { p.muted },
                );
                let tw = advance(ui, &time, 11.52, on);
                let mut right = x + w - 11.4 - tw;
                label(ui, &time, right, y, tw, h, 11.52, on, p.muted);
                let badge = s(&item["badge"]).chars().take(4).collect::<String>();
                if !badge.is_empty() {
                    let bw = ui.measure(&badge, 11., false) + 14.8;
                    right -= bw + if tw > 0. { 6.4 } else { 0. };
                    let top = y + (h - 19.41) * 0.5;
                    ui.rect(
                        right,
                        top,
                        bw,
                        19.41,
                        6.,
                        if on { p.surface } else { p.soft },
                    );
                    ui.border(right, top, bw, 19.41, 6., p.line);
                    ui.center(
                        &badge,
                        right,
                        top,
                        bw,
                        19.41,
                        11.,
                        false,
                        if on { p.secondary } else { p.muted },
                    );
                }
                label(ui, title, x + 45.8, y, right - x - 53.8, h, 13., on, text);
            }
            y += h;
        }
        if !shown && !query.is_empty() {
            let text = if active == "chapters" {
                "未找到匹配的章节"
            } else {
                "未找到匹配的分集"
            };
            ui.center(text, x, y, w, 52., 13., false, p.muted);
            y += 52.;
        }
        ui.rect(x, y + 12., w, 1., 0., p.line);
        y + 13.
    }

    fn season_header(
        &self,
        ui: &mut Ui<'_>,
        x: f32,
        mut y: f32,
        w: f32,
        count: usize,
    ) -> (f32, &[Value]) {
        let p = ui.p;
        let pgc = &self.detail["pgc"];
        let seasons = rows(&pgc["seasons"]);
        let large = touch(ui);
        if seasons.len() > 1 {
            let h = if large { 44. } else { 32. };
            ui.hscroll("watch-seasons", x, y + 1.6, w, h, |ui| {
                let mut left = 0.;
                for season in seasons {
                    let name = s(&season["seasonTitle"]);
                    let on = season["seasonId"] == pgc["seasonId"];
                    let width = (advance(ui, name, 12.48, on) + 26.).min(152.);
                    ui.rect(left, 0., width, h, h * 0.5, if on { p.cta } else { p.soft });
                    if !on {
                        ui.border(left, 0., width, h, h * 0.5, p.line);
                        let id = format!("ss{}", n(&season["seasonId"]));
                        ui.hit(
                            left,
                            0.,
                            width,
                            h,
                            Action::Go(Route::new("detail", json!({"videoId":id}))),
                        );
                    }
                    ui.center(
                        name,
                        left + 13.,
                        0.,
                        width - 26.,
                        h,
                        12.48,
                        on,
                        if on { p.on_cta } else { p.secondary },
                    );
                    left += width + 5.6;
                }
                left + 18.4
            });
            ui.rect(x, y + h + 10.4, w, 1., 0., p.line);
            y += h + 18.6;
        }
        let Some(first) = self.sections.first() else {
            return (y, &[]);
        };
        let section = self
            .sections
            .iter()
            .find(|section| section["sectionId"] == ui.route.params["watchSection"])
            .or_else(|| {
                self.sections.iter().find(|section| {
                    rows(&section["episodes"])
                        .iter()
                        .any(|ep| self.current_episode(ep))
                })
            })
            .unwrap_or(first);
        let episodes = || self.sections.iter().flat_map(|s| rows(&s["episodes"]));
        let pos = episodes().position(|ep| self.current_episode(ep));
        let tail = pos.map_or_else(
            || format!("共 {count} 集"),
            |i| format!("{} / {count}", i + 1),
        );
        let tw = advance(ui, &tail, 12., false);
        label(
            ui,
            s(&self.detail["season"]["title"]),
            x,
            y,
            w - tw - 12.,
            21.,
            14.,
            true,
            p.ink,
        );
        ui.center(&tail, x + w - tw, y, tw, 21., 12., false, p.muted);
        y += 26.6;
        let h = if large { 44. } else { 36. };
        let ew = 22.4 + 14.4 + 7.2 + advance(ui, "加入队列", 12., false);
        if self.sections.len() > 1 {
            let label_for = |entry: &Value| {
                format!(
                    "{}（{}）",
                    s(&entry["title"]),
                    rows(&entry["episodes"]).len()
                )
            };
            let options = self
                .sections
                .iter()
                .map(|entry| {
                    Button::new(
                        label_for(entry),
                        local(json!({"watchSection":entry["sectionId"],"seasonFilter":""})),
                    )
                    .active(entry["sectionId"] == section["sectionId"])
                })
                .collect();
            // UiSelect's label, .65rem gap and .42rem chevron with .15rem
            // margins size the pill up to .season-section-select's 13rem cap.
            let label_text = label_for(section);
            let chrome = 2. * 14.6 + 10.4 + 6.72 + 2. * 2.4;
            let bw = (advance(ui, &label_text, 13., false) + chrome)
                .min(208.)
                .min(w - ew - 8.);
            let hover = ui.hovered(x, y, bw, h);
            ui.rect(x, y, bw, h, h * 0.5, if hover { p.hover } else { p.soft });
            ui.border(x, y, bw, h, h * 0.5, if hover { p.strong } else { p.line });
            label(
                ui,
                &label_text,
                x + 14.6,
                y,
                bw - chrome,
                h,
                13.,
                false,
                p.ink,
            );
            glyph(
                ui,
                Glyph::Down,
                x + bw - 29.96,
                y + (h - 19.2) * 0.5,
                19.2,
                p.muted,
                false,
            );
            ui.hit(x, y, bw, h, Action::Menu(options));
        }
        let left = x + w - ew;
        let hover = ui.hovered(left, y, ew, h);
        if hover {
            ui.rect(left, y, ew, h, h * 0.5, p.soft);
        }
        let color = if hover { p.ink } else { p.secondary };
        glyph(
            ui,
            Glyph::Enqueue,
            left + 11.2,
            y + (h - 14.4) * 0.5,
            14.4,
            color,
            false,
        );
        label(
            ui,
            "加入队列",
            left + 32.8,
            y,
            ew - 44.,
            h,
            12.,
            false,
            color,
        );
        let items = episodes()
            .map(|ep| {
                json!({
                    "videoId":episode_id(ep),"partId":ep["partId"],"title":ep["title"],
                    "authorName":self.detail["creator"],"authorId":self.detail["authorId"],
                    "coverId":ep["coverResourceId"],"durationMs":ep["durationMs"]
                })
            })
            .collect::<Vec<_>>();
        if !items.is_empty() {
            ui.hit(
                left,
                y,
                ew,
                h,
                Action::Run("ui.enqueueAll", json!({"items":items})),
            );
        }
        ui.rect(x, y + h + 5.6, w, 1., 0., p.line);
        (y + h + 13.8, rows(&section["episodes"]))
    }

    fn queue_toolbar(&self, ui: &mut Ui<'_>, x: f32, y: f32, w: f32, progress: &str) -> f32 {
        let p = ui.p;
        let h = if touch(ui) { 44. } else { 36. };
        let queue = &self.extra["queue"];
        let (mode, icon) = match s(&queue["playMode"]) {
            "loop" => ("列表循环", Glyph::Repeat),
            "single" => ("单曲循环", Glyph::RepeatOne),
            "shuffle" => ("随机", Glyph::Shuffle),
            _ => ("顺序", Glyph::Ordered),
        };
        let can_reorder = rows(&queue["items"]).len() > 1;
        let editing = can_reorder && ui.route.params["watchReorder"] == true;
        let mut right = x + w;
        if !editing {
            let width = ui.measure("清空", 12., false) + 21.2;
            right -= width;
            ui.center("清空", right, y, width, h, 12., false, p.muted);
            ui.hit(right, y, width, h, Action::Run("queue.clear", Value::Null));
            right -= 4.;
        }
        if can_reorder {
            let text = if editing { "完成" } else { "排序" };
            let width = ui.measure(text, 12., editing) + 20.8;
            right -= width;
            if editing {
                ui.rect(right, y, width, h, h * 0.5, p.soft);
            }
            ui.center(
                text,
                right,
                y,
                width,
                h,
                12.,
                editing,
                if editing { p.ink } else { p.muted },
            );
            ui.hit(right, y, width, h, local(json!({"watchReorder":!editing})));
            right -= 4.;
        }
        let mw = ui.measure(mode, 12., false) + 42.8;
        let left = right - mw;
        label(ui, progress, x, y, left - x - 8., h, 12., false, p.muted);
        glyph(
            ui,
            icon,
            left + 10.6,
            y + (h - 14.4) * 0.5,
            14.4,
            p.muted,
            false,
        );
        label(ui, mode, left + 32.2, y, mw - 42.8, h, 12., false, p.muted);
        ui.hit(left, y, mw, h, Action::Run("queue.mode", Value::Null));
        ui.rect(x, y + h + 4.8, w, 1., 0., p.line);
        y + h + 13.
    }
}

fn queue_action(method: &'static str, item: &Value, index: usize) -> Action {
    Action::Run(
        method,
        json!({"index":index,"videoId":item["videoId"],"partId":item["partId"]}),
    )
}

fn queue_row(
    ui: &mut Ui<'_>,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    item: &Value,
    i: usize,
    len: usize,
    on: bool,
    time: &str,
    select: Action,
) {
    let p = ui.p;
    let size = if touch(ui) { 44. } else { 36. };
    let editing = len > 1 && ui.route.params["watchReorder"] == true;
    let controls = if editing { size * 2. + 1.6 } else { size };
    let left = x + w - 1. - controls;
    // The desktop grip still reserves space before it becomes visible on hover.
    let start = if len > 1 && !editing && !coarse_pointer(ui.settings) {
        x + 20.
    } else {
        x
    };
    let tw = ui.measure(time, 11.52, false);
    let text_w = left - start - 57. - tw;
    let title = s(&item["title"]);
    let author = s(&item["authorName"]);
    label(
        ui,
        &(i + 1).to_string(),
        start + 9.8,
        y,
        22.4,
        h,
        12.,
        on,
        if on { p.accent } else { p.muted },
    );
    label(
        ui,
        title,
        start + 40.2,
        y,
        text_w,
        if author.is_empty() { h } else { h - 18.8 },
        13.,
        on,
        p.ink,
    );
    label(
        ui,
        author,
        start + 40.2,
        y + 19.5,
        text_w,
        h - 19.5,
        11.52,
        false,
        p.muted,
    );
    label(ui, time, left - 8.8 - tw, y, tw, h, 11.52, false, p.muted);
    ui.hit(x, y, (left - x).max(0.), h, select);
    let iy = y + (h - 14.4) * 0.5;
    let inset = (size - 14.4) * 0.5;
    if editing {
        for (x, icon, enabled, method) in [
            (left, Glyph::ArrowUp, i > 0, "queue.up"),
            (
                left + size + 1.6,
                Glyph::ArrowDown,
                i + 1 < len,
                "queue.down",
            ),
        ] {
            glyph(
                ui,
                icon,
                x + inset,
                iy,
                14.4,
                if enabled { p.ink } else { p.ink.with_a(71) },
                false,
            );
            if enabled {
                ui.hit(
                    x,
                    y + (h - size) * 0.5,
                    size,
                    size,
                    queue_action(method, item, i),
                );
            }
        }
    } else {
        ui.icon("close", left + inset, iy, 14.4, p.muted);
        ui.hit(
            left,
            y + (h - size) * 0.5,
            size,
            size,
            queue_action("queue.remove", item, i),
        );
    }
}

fn list_filter(ui: &mut Ui<'_>, x: f32, y: f32, w: f32, active: &str) -> (f32, String) {
    let (key, title) = match active {
        "subtitles" => ("subtitleFilter", "搜索字幕…"),
        "chapters" => ("chaptersFilter", "筛章节…"),
        "parts" => ("partsFilter", "筛分 P…"),
        _ => ("seasonFilter", "筛合集…"),
    };
    let p = ui.p;
    let query = s(&ui.route.params[key]).to_string();
    let h = if touch(ui) { 44. } else { 36. };
    ui.rect(x, y, w, h, h * 0.5, p.soft);
    ui.border(x, y, w, h, h * 0.5, p.line);
    ui.icon("search", x + 13., y + (h - 14.08) * 0.5, 14.08, p.muted);
    let (caption, color) = if query.is_empty() {
        (title, p.muted)
    } else {
        (query.as_str(), p.ink)
    };
    label(ui, caption, x + 33.48, y, w - 82., h, 13., false, color);
    ui.hit(
        x,
        y,
        w,
        h,
        Action::Input {
            label: title.trim_end_matches('…').into(),
            initial: query.clone(),
            submit: Box::new(local(json!({(key):"$input"}))),
        },
    );
    if !query.is_empty() {
        ui.icon("close", x + w - 30., y + (h - 14.) * 0.5, 14., p.muted);
        ui.hit(x + w - h, y, h, h, local(json!({(key):""})));
    }
    (
        y + h + if active == "subtitles" { 8. } else { 7.2 },
        query.to_lowercase(),
    )
}

fn comment_sort(ui: &mut Ui<'_>, right: f32, y: f32, rail: bool) -> f32 {
    let p = ui.p;
    let time = ui.route.params["commentSort"] == "time";
    let (pad, gap, sep, h) = if rail {
        (5.12, 2.4, 11.84, 30.)
    } else {
        (5.6, 3.2, 12., if touch(ui) { 40. } else { 32. })
    };
    let mut x = right;
    for (id, name, on) in [("time", "按时间", time), ("hot", "按热度", !time)] {
        let bw = advance(ui, name, 12.48, on) + 2. * pad;
        x -= bw;
        let hover = ui.hovered(x, y, bw, h);
        if hover {
            ui.rect(x, y, bw, h, 6., p.soft);
        }
        line_label(
            ui,
            name,
            x + pad,
            y,
            bw - 2. * pad,
            h,
            12.48,
            1.5,
            on,
            if on || hover { p.ink } else { p.muted },
        );
        if !on {
            let change = local(json!({"commentSort":id,"commentNext":null,"commentOffset":null}));
            ui.hit(x, y, bw, h, change);
        }
        if id == "time" {
            let sw = advance(ui, "/", sep, false);
            x -= sw + 2. * gap;
            ui.center("/", x + gap, y, sw, h, sep, false, p.tertiary);
        }
    }
    right - x
}

impl Watch<'_> {
    fn comment_target(&self) -> Value {
        let page = &self.extra["comments"];
        if !s(&page["oidStr"]).is_empty() {
            json!({"oidStr":page["oidStr"],"replyType":n(&page["replyType"]).max(1)})
        } else {
            json!({"videoId":self.detail["bvid"],"aid":self.detail["aid"]})
        }
    }

    fn compose(&self, root: u64, parent: u64, name: &str) -> Action {
        let mut payload = self.comment_target();
        payload["message"] = json!("$input");
        if root > 0 {
            payload["root"] = json!(root);
            payload["parent"] = json!(parent);
        }
        Action::Input {
            label: if parent > 0 {
                format!("回复 {name}")
            } else {
                "发表评论".into()
            },
            initial: if parent != root {
                format!("回复 @{name}：")
            } else {
                String::new()
            },
            submit: Box::new(Action::Run("comments.post", payload)),
        }
    }

    fn composer(&self, ui: &mut Ui<'_>, x: f32, y: f32, w: f32) -> f32 {
        let p = ui.p;
        let large = touch(ui);
        if !self.authenticated(ui) {
            let text = "登录后即可发表评论、点赞和回复";
            let h = if large { 40. } else { 34. };
            let bw = advance(ui, "去登录", 14., true) + 27.6;
            let tw = advance(ui, text, 13., false);
            let wrap = tw + bw + 10.4 > w - 29.2;
            let dy = if wrap { 29.9 } else { 0. };
            let height = h + 19.6 + dy;
            let bx = if wrap { x + 14.6 } else { x + w - 14.6 - bw };
            ui.rect(x, y, w, height, 12., p.soft);
            ui.border(x, y, w, height, 12., p.line);
            label(
                ui,
                text,
                x + 14.6,
                y + 9.8,
                w - 29.2,
                if wrap { 19.5 } else { h },
                13.,
                false,
                p.muted,
            );
            ui.center("去登录", bx, y + 9.8 + dy, bw, h, 14., true, p.ink);
            ui.hit(bx, y + 9.8 + dy, bw, h, Action::Go(Route::root("login")));
            return y + height;
        }
        let small = ui.w <= 420.;
        let bw = if large { 40. } else { 32. };
        let h = if large { 48.4 } else { 44.4 };
        let gap = if small { 3.2 } else { 5.6 };
        let left = x + if small { 13. } else { 16.2 };
        let sx = x + w - bw - if small { 5. } else { 6.6 };
        let emote = sx - gap - bw;
        let cy = y + h * 0.5;
        ui.rect(x, y, w, h, h * 0.5, p.soft);
        let hover = ui.hovered(x, y, w, h);
        ui.border(x, y, w, h, h * 0.5, if hover { p.strong } else { p.line });
        // The textarea's min-height is 2.25rem, with .45rem padding.
        line_label(
            ui,
            "发一条友善的评论...",
            left,
            cy - 18. + 7.2,
            emote - left - gap,
            19.6,
            14.,
            1.4,
            false,
            p.tertiary,
        );
        glyph(
            ui,
            Glyph::Smile,
            emote + (bw - 16.) * 0.5,
            cy - 8.,
            16.,
            p.muted,
            false,
        );
        glyph(
            ui,
            Glyph::Send,
            sx + (bw - 15.2) * 0.5,
            cy - 7.6,
            15.2,
            p.muted.with_a(107),
            false,
        );
        if !self.loading && !ui.pending {
            ui.hit(x, y, w, h, self.compose(0, 0, ""));
            let mut params = self.comment_target();
            params["emotes"] = json!(true);
            ui.hit(
                emote,
                cy - bw * 0.5,
                bw,
                bw,
                Action::Go(Route::new("comments", params)),
            );
        }
        y + h
    }

    fn comment_list(
        &self,
        ui: &mut Ui<'_>,
        x: f32,
        mut y: f32,
        w: f32,
        desktop: bool,
        embedded: bool,
    ) -> f32 {
        let p = ui.p;
        let data = &self.extra["comments"];
        let params = &ui.route.params;
        let switching_sort = self.extra["commentSort"].is_string()
            && (self.extra["commentSort"] == "time") != (params["commentSort"] == "time");
        let error = s(&self.extra["commentsError"]);
        let terminal =
            !switching_sort && (error.contains("关闭评论区") || error.contains("评论区已不存在"));
        let sort = !self.disabled() && !terminal;
        let large = touch(ui);
        if !embedded {
            let height = if large { 40. } else { 32. };
            label(ui, "评论", x, y, 32., height, 15., true, p.ink);
            if sort {
                label(
                    ui,
                    &count(self.total(), false),
                    x + 36.4,
                    y,
                    80.,
                    height,
                    13.,
                    false,
                    p.muted,
                );
                comment_sort(ui, x + w, y, false);
            }
            ui.rect(x, y + height + 5.6, w, 1., 0., p.line);
            y += height + 18.6;
        } else if !desktop && sort {
            comment_sort(ui, x + w, y - 3.2, false);
            y += if large { 44.8 } else { 36.8 };
        }
        if self.disabled() {
            ui.center("该剧集暂未开放评论", x, y, w, 160., 14., false, p.muted);
            return y + 160.;
        }
        if terminal {
            ui.rect(x, y, w, 115.8, 12., p.soft);
            ui.border(x, y, w, 115.8, 12., p.line);
            glyph(
                ui,
                Glyph::Reply,
                x + (w - 22.) * 0.5,
                y + 32.,
                22.,
                p.tertiary,
                false,
            );
            ui.center(error, x + 20., y + 62.8, w - 40., 21., 14., false, p.muted);
            return y + 115.8;
        }
        y = self.composer(ui, x, y, w) + 12.;
        if self.loading
            || switching_sort
            || !data.is_object() && error.is_empty() && self.extra["supplemented"] != true
        {
            for _ in 0..4 {
                ui.rect(x, y + 13.6, 36., 36., 18., p.soft);
                y = skeleton(ui, x + 42.4, y + 13.6, w - 42.4, 3) + 13.6;
                ui.rect(x, y, w, 1., 0., p.line);
                y += 1.;
            }
            return y;
        }
        if !error.is_empty() {
            return retry_panel(ui, x, y, w, "评论加载失败，请稍后重试。", true);
        }

        let mut seen = std::collections::HashSet::new();
        let items = || std::iter::once(&data["pinned"]).chain(rows(&data["items"]));
        let root = n(&params["focusRootRpid"]);
        let focus = if root > 0 {
            root
        } else {
            n(&params["focusRpid"])
        };
        y = windowed_rows(ui, |ui, band| {
            seen.clear();
            let mut y = y;
            if focus > 0 && params["watchFocusDismissed"] != true {
                let located = items().find(|item| n(&item["rpid"]) == focus);
                let top = y;
                // Only pointer type affects .located-close-btn. Its width
                // remains 1.75rem on a narrow desktop window.
                let close = if coarse_pointer(ui.settings) {
                    36.
                } else {
                    28.
                };
                let height = close + 16.4;
                if band.visible(ui, top, height) {
                    let cx = x + w - 11.4 - close;
                    let cy = top + 8.2;
                    let hover = ui.hovered(cx, cy, close, close);
                    ui.rect(x, top, w, height, 12., p.soft);
                    ui.rect(x, top + height - 12., w, 12., 0., p.soft);
                    ui.rect(x, top + height - 1., w, 1., 0., p.line);
                    let color = if p.dark {
                        p.accent
                    } else {
                        Color::from_rgb(189, 51, 93)
                    };
                    glyph(
                        ui,
                        Glyph::CornerDownRight,
                        x + 13.,
                        cy + (close - 14.) * 0.5,
                        14.,
                        color,
                        false,
                    );
                    label(ui, "定位评论", x + 32.6, cy, 48., close, 12., true, p.ink);
                    label(
                        ui,
                        "· 来自消息通知",
                        x + 86.2,
                        cy,
                        cx - x - 94.2,
                        close,
                        11.52,
                        false,
                        p.muted,
                    );
                    let inset = (close - 15.) * 0.5;
                    ui.icon(
                        "close",
                        cx + inset,
                        cy + inset,
                        15.,
                        if hover { p.ink } else { p.muted },
                    );
                    ui.hit(
                        cx,
                        cy,
                        close,
                        close,
                        local(json!({"watchFocusDismissed":true})),
                    );
                }
                y += height + 4.;
                if let Some(item) = located {
                    y = self.comment(ui, x + 14.6, y, w - 29.2, item, 0, band);
                    seen.insert(focus);
                } else {
                    if band.visible(ui, y, 40.) {
                        let mut target = self.comment_target();
                        target["root"] = json!(focus);
                        ui.center(
                            "查看全部回复",
                            x + 12.,
                            y,
                            w - 24.,
                            40.,
                            13.,
                            false,
                            p.secondary,
                        );
                        ui.hit(
                            x + 12.,
                            y,
                            w - 24.,
                            40.,
                            Action::Go(Route::new("comments", target)),
                        );
                    }
                    y += 40.;
                }
                y += 9.;
                if band.visible(ui, top, y - top) {
                    ui.border(x, top, w, y - top, 12., p.strong);
                }
                y += 17.6;
            }
            for item in items() {
                let rpid = n(&item["rpid"]);
                if rpid > 0 && seen.insert(rpid) {
                    y = self.comment(ui, x, y, w, item, 0, band);
                    if band.visible(ui, y, 1.) {
                        ui.rect(x, y, w, 1., 0., p.line);
                    }
                    y += 1.;
                }
            }
            y
        });
        let has_cursor = n(&data["next"]) > 0 || !s(&data["nextOffset"]).is_empty();
        if data["isEnd"] == false && has_cursor {
            let h = if large { 40. } else { 38. };
            let change =
                local(json!({"commentNext":data["next"],"commentOffset":data["nextOffset"]}));
            if self.extra["commentsMoreError"].is_string() {
                // An append failure belongs under the previous rows. Retry
                // the same opaque cursor instead of refreshing the video.
                y += 16.;
                let bw = advance(ui, "重试加载", 13., true) + 30.;
                let bh: f32 = if large { 44. } else { 36. };
                let msg = paragraph(
                    ui,
                    "评论加载失败，请稍后重试。",
                    w - bw - 8.,
                    13.,
                    1.45,
                    false,
                    p.danger,
                );
                let height = bh.max(msg.height());
                paint_text(ui, &msg, x, y + (height - msg.height()) * 0.5, w - bw - 8.);
                let by = y + (height - bh) * 0.5;
                pill(ui, x + w - bw, by, bw, bh, "重试加载", 13., true);
                ui.hit(x + w - bw, by, bw, bh, change);
                y += height;
            } else {
                let pending = data["next"] == params["commentNext"]
                    && data["nextOffset"] == params["commentOffset"];
                ui.center(
                    if pending {
                        "加载中…"
                    } else {
                        "加载更多评论"
                    },
                    x,
                    y + 12.,
                    w,
                    h,
                    14.,
                    false,
                    p.secondary,
                );
                if !pending {
                    ui.hit(x, y + 12., w, h, change);
                }
                y += 12. + h;
            }
        } else if seen.is_empty() {
            ui.center("暂无评论，来抢个沙发吧", x, y, w, 160., 14., false, p.muted);
            y += 160.;
        } else {
            let end = paragraph(ui, "没有更多评论了", w, 12., 1.5, false, p.tertiary);
            paint_lines(
                ui,
                &end,
                x + (w - end.longest_line()) * 0.5,
                y + 13.6,
                w,
                18.,
            );
            y += 31.6;
        }
        y
    }

    // Walk each component in the original layout order, including nested
    // previews. A long thread can show a child while its parent is offscreen.
    fn comment(
        &self,
        ui: &mut Ui<'_>,
        x: f32,
        mut y: f32,
        w: f32,
        item: &Value,
        root: u64,
        band: &mut RowBand,
    ) -> f32 {
        let p = ui.p;
        let sub = root > 0;
        let rpid = n(&item["rpid"]);
        let name = s(&item["memberName"]);
        let badges = ui.settings["showCommentBadges"] == true;
        let compact = ui.w <= 420.;
        let (pad, inset, diameter, gap) = if !sub {
            (13.6, 2.4, 32., 10.4)
        } else if compact {
            (8.8, 0., 24., 7.2)
        } else {
            (8.8, 0., 26.4, 8.)
        };
        let left = x + inset + diameter + gap;
        let width = (x + w - inset - left).max(1.);
        y += pad;
        let show_author = band.visible(ui, y, diameter);
        let level = if badges { n(&item["memberLevel"]) } else { 0 };
        let has_tags = level > 0 || item["isUp"] == true || item["isPinned"] == true;
        let mut dx = if show_author || has_tags {
            list_advance(ui, name, 13., true).min(width)
        } else {
            0.
        };
        if show_author {
            avatar(
                ui,
                name,
                s(&item["memberAvatar"]),
                x + inset,
                y,
                diameter,
                11.84,
            );
            label(ui, name, left, y, dx, 21.6, 13., true, p.ink);
            let author = space(&item["memberMid"]);
            if author != Action::None {
                ui.hit(x + inset, y, diameter, diameter, author.clone());
                ui.hit(left, y, dx, 21.6, author);
            }
        }
        let level_text = if level > 0 {
            format!("LV{level}")
        } else {
            String::new()
        };
        for (tag, show) in [
            ("UP", item["isUp"] == true),
            ("置顶", item["isPinned"] == true),
            (level_text.as_str(), level > 0),
        ] {
            if !show {
                continue;
            }
            let lv = tag.starts_with("LV");
            let pin = tag == "置顶";
            let bw = list_advance(ui, tag, 11., !lv)
                + if lv {
                    10.24
                } else if pin {
                    14.16
                } else {
                    12.16
                };
            let bh = if lv {
                16.45
            } else if pin {
                18.77
            } else {
                16.77
            };
            if dx + 5.6 + bw > width {
                dx = 0.;
                y += 27.2;
            } else {
                dx += 5.6;
            }
            let by = y + (21.6 - bh) * 0.5;
            if band.visible(ui, by, bh) {
                ui.rect(left + dx, by, bw, bh, 6., p.soft);
                if pin {
                    ui.border(left + dx, by, bw, bh, 6., p.line);
                }
                ui.center(
                    tag,
                    left + dx,
                    by,
                    bw,
                    bh,
                    11.,
                    !lv,
                    if lv { p.muted } else { p.secondary },
                );
            }
            dx += bw;
        }
        y += 26.4;
        let key = message_key(item, width, sub, |url| ui.image_failed(url));
        let line_height = (if sub { 13. } else { 13.5 }) * 1.58;
        let (height, rich) = band.measure(ui, band.index, key, y, || {
            let raw = item["message"].as_str().unwrap_or_default();
            let rich = Rich::new(ui, raw, width, Some(item), sub);
            let height = if rich.spans.is_empty() {
                layout_px(line_height) * rich.text.line_number() as f32
            } else {
                rich.text.height()
            };
            (height, rich)
        });
        band.index += 1;
        if let Some(rich) = rich {
            if rich.spans.is_empty() {
                paint_lines(ui, &rich.text, left, y, width, line_height);
            } else {
                rich.draw(ui, self, left, y, width);
            }
        }
        y += height;
        let pictures = rows(&item["pictures"]);
        if !pictures.is_empty() {
            y += 7.2;
            let size = 84_f32.min(width);
            let mut offset = 0.;
            for url in pictures.iter().filter_map(Value::as_str) {
                if offset + size > width {
                    offset = 0.;
                    y += size + 7.2;
                }
                if band.visible(ui, y, size) {
                    ui.image(url, left + offset, y, size, size, 8.);
                    ui.border(left + offset, y, size, size, 8., p.line.with_a(20));
                    ui.hit(
                        left + offset,
                        y,
                        size,
                        size,
                        Action::Go(Route::new("image", json!({"url":url,"caption":name}))),
                    );
                }
                offset += size + 7.2;
            }
            y += size;
        }
        if item["upLiked"] == true {
            y += 5.6;
            if band.visible(ui, y, 19.392) {
                let note = "UP 觉得很赞";
                let tw = list_advance(ui, note, 11.52, false);
                ui.rect(left, y, tw + 32., 19.392, 9.696, p.soft);
                glyph(
                    ui,
                    Glyph::Heart,
                    left + 8.,
                    y + 3.936,
                    11.52,
                    p.accent,
                    false,
                );
                ui.center(note, left + 24., y, tw, 19.392, 11.52, false, p.muted);
            }
            y += 19.392;
        }
        y = self.comment_footer(ui, left, y + 6.4, width, item, root, band);
        let replies = rows(&item["repliesPreview"]);
        let total = n(&item["replyCount"]);
        if !sub && (total > 0 || !replies.is_empty()) {
            y += 12.;
            let start = y;
            y += 1.6;
            let margin = if compact { 0. } else { 1.6 };
            let indent = margin + 2. + if compact { 10.4 } else { 12. };
            let child_x = left + indent;
            let child_w = width - indent;
            for (index, reply) in replies.iter().enumerate() {
                // .is-sub:last-of-type has no bottom border.
                if index > 0 {
                    if band.visible(ui, y, 1.) {
                        ui.rect(child_x, y, child_w, 1., 0., p.line);
                    }
                    y += 1.;
                }
                y = self.comment(ui, child_x, y, child_w, reply, rpid, band);
            }
            if total > 0 {
                let h = if touch(ui) { 40. } else { 34. };
                if band.visible(ui, y + 2.4, h) {
                    let text = format!("查看全部 {total} 条回复");
                    let tw = list_advance(ui, &text, 12., false).min((child_w - 29.6).max(0.));
                    let bw = tw + 37.6;
                    let hover = ui.hovered(child_x - 8., y + 2.4, bw, h);
                    if hover {
                        ui.rect(child_x - 8., y + 2.4, bw, h, h * 0.5, p.soft);
                    }
                    let color = if hover { p.ink } else { p.muted };
                    label(ui, &text, child_x, y + 2.4, tw, h, 12., false, color);
                    glyph(
                        ui,
                        Glyph::Down,
                        child_x + tw + 4.,
                        y + 2.4 + (h - 17.6) * 0.5,
                        17.6,
                        color,
                        false,
                    );
                    let mut target = self.comment_target();
                    target["root"] = json!(rpid);
                    ui.hit(
                        child_x - 8.,
                        y + 2.4,
                        bw,
                        h,
                        Action::Go(Route::new("comments", target)),
                    );
                }
                y += h + 2.4;
            }
            y += 2.4;
            if band.visible(ui, start, y - start) {
                ui.rect(left + margin, start, 2., y - start, 0., p.strong);
            }
        }
        y + pad
    }

    fn comment_footer(
        &self,
        ui: &mut Ui<'_>,
        x: f32,
        mut y: f32,
        w: f32,
        item: &Value,
        root: u64,
        band: &RowBand,
    ) -> f32 {
        let p = ui.p;
        let large = touch(ui);
        let compact = ui.w <= 420.;
        let sub = root > 0;
        let h = if large { 40. } else { 32. };
        let pad = if sub || compact {
            4.
        } else if large {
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
        let font = if compact { 11.52 } else { 12. };
        let icon_size = if compact { 12.48 } else { 13.12 };
        let icon_advance = icon_size + if sub || compact { 3.2 } else { 4. };
        let rpid = n(&item["rpid"]);
        let mut stamp = date(n(&item["ctime"]), true);
        let location = s(&item["location"]);
        if !location.is_empty() && ui.settings["showCommentBadges"] == true {
            if !stamp.is_empty() {
                stamp.push_str(" · ");
            }
            if !location.starts_with("IP属地") {
                stamp.push_str("IP属地：");
            }
            stamp.push_str(location);
        }
        let liked = item["liked"] == true;
        let likes = n(&item["likeCount"]);
        let like_text = if likes == 0 {
            "赞".to_string()
        } else {
            count(likes, false)
        };
        // Measure the same wrapping controls even when offscreen. Defer
        // building actions (in particular the full copy payload) until paint.
        #[derive(Clone, Copy, PartialEq)]
        enum Control {
            Like,
            Reply,
            Copy,
            Delete,
        }
        let account = n(&ui.auth["user"]["id"]);
        let own = account > 0 && account == n(&item["memberMid"]);
        let buttons = [
            (Control::Like, like_text.as_str(), Some(Glyph::Like)),
            (
                Control::Reply,
                "回复",
                (!compact && !sub).then_some(Glyph::Reply),
            ),
            (Control::Copy, "复制", None),
            (Control::Delete, "删除", None),
        ];
        let buttons = &buttons[..if own { 4 } else { 3 }];
        let mut widths = [0.; 4];
        for (&(control, text, icon), width) in buttons.iter().zip(&mut widths) {
            let selected = liked && control == Control::Like;
            let bw = list_advance(ui, text, font, selected)
                + pad * 2.
                + if icon.is_some() { icon_advance } else { 0. };
            *width = if control == Control::Copy {
                bw.max(font * 2.6)
            } else {
                bw
            };
        }
        let mut dx = 0.;
        if !stamp.is_empty() {
            let font = if sub { 11.52 } else { 12. };
            let tw = list_advance(ui, &stamp, font, false).min(w);
            let sw = if sub {
                4.8
            } else if compact {
                4.
            } else {
                5.6
            };
            let wrap = tw + sw + widths.iter().sum::<f32>() + gap * (buttons.len() - 1) as f32 > w;
            let stamp_height = if wrap { font * 1.5 } else { h };
            if band.visible(ui, y, stamp_height) {
                label(ui, &stamp, x, y, tw, stamp_height, font, false, p.muted);
            }
            if wrap {
                y += font * 1.5 + if compact && !sub { 4. } else { 2.4 };
            } else {
                dx = tw + sw;
            }
        }
        for (&(control, text, icon), bw) in buttons.iter().zip(widths) {
            if dx + bw > w + 0.5 && dx > 0. {
                dx = 0.;
                y += h + 2.4;
            }
            if !band.visible(ui, y, h) {
                dx += bw + gap;
                continue;
            }
            let selected = liked && control == Control::Like;
            let enabled = !ui.pending || control == Control::Copy;
            let hover = enabled && ui.hovered(x + dx, y, bw, h);
            if hover {
                ui.rect(x + dx, y, bw, h, 6., p.soft);
            }
            let color = if selected {
                if p.dark {
                    p.accent
                } else {
                    Color::from_rgb(189, 51, 93)
                }
            } else if hover {
                if control == Control::Delete {
                    p.danger
                } else {
                    p.ink
                }
            } else {
                p.muted
            };
            if let Some(icon) = icon {
                let tint = if selected { p.accent } else { color };
                glyph(
                    ui,
                    icon,
                    x + dx + pad,
                    y + (h - icon_size) * 0.5,
                    icon_size,
                    tint,
                    selected,
                );
                label(
                    ui,
                    text,
                    x + dx + pad + icon_advance,
                    y,
                    bw - 2. * pad - icon_advance,
                    h,
                    font,
                    selected,
                    color,
                );
            } else {
                label(
                    ui,
                    text,
                    x + dx + pad,
                    y,
                    bw - 2. * pad,
                    h,
                    font,
                    false,
                    color,
                );
            }
            if enabled {
                let action = match control {
                    Control::Like => {
                        let mut like = self.comment_target();
                        like["rpid"] = json!(rpid);
                        like["liked"] = json!(!liked);
                        self.login_or(ui, Action::Run("comments.like", like))
                    }
                    Control::Reply => {
                        let reply = self.compose(
                            if sub { root } else { rpid },
                            rpid,
                            s(&item["memberName"]),
                        );
                        self.login_or(ui, reply)
                    }
                    Control::Copy => copy(item["message"].as_str().unwrap_or_default()),
                    Control::Delete => {
                        let mut target = self.comment_target();
                        target["rpid"] = json!(rpid);
                        Action::Confirm(
                            "确定删除这条评论？".into(),
                            Box::new(Action::Run("comments.delete", target)),
                        )
                    }
                };
                ui.hit(x + dx, y, bw, h, action);
            }
            dx += bw + gap;
        }
        y + h
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn near(actual: f32, expected: f32) {
        assert!((actual - expected).abs() < 0.001, "{actual} != {expected}");
    }

    #[test]
    fn only_warm_offscreen_measurements_skip_shaping() {
        let mut heights = Heights::default();
        let intersects = |h| h >= 77.;
        let miss = heights.in_band(1, 12, intersects, || (76.96875, "cold"));
        assert_eq!(miss, (76.96875, None));
        let warm = heights.in_band(1, 12, intersects, || panic!("reshaped a hidden reply"));
        assert_eq!(warm, miss);
        // A changed paragraph can grow across the edge of the band.
        assert_eq!(
            heights.in_band(1, 13, intersects, || (77., "long")),
            (77., Some("long"))
        );
        // A visible row must always bind its current actions and images.
        assert_eq!(
            heights.in_band(1, 13, intersects, || (77., "new")),
            (77., Some("new"))
        );
        // A filter can jump directly to the last cue or beyond the cap.
        heights.in_band(MEASURE_LIMIT - 1, 1, |_| false, || (30., ()));
        for h in [44., 112.5] {
            assert_eq!(
                heights.in_band(MEASURE_LIMIT, 1, |_| false, || (h, ())),
                (h, None)
            );
        }
        assert!(heights.0.capacity() <= MEASURE_LIMIT);
    }

    #[test]
    fn message_measurement_tracks_inline_geometry_including_failed_emotes() {
        let mut item = json!({
            "message":"@朋友 1:23 [doge] [笑]",
            "mentions":{"朋友":12},
            "emotes":[{"text":"[doge]","url":"one","size":1},{"text":"[笑]","url":"two","size":2}]
        });
        let key = |item: &Value| message_key(item, 208.5, false, |_| false);
        let original = key(&item);
        assert_ne!(original, message_key(&item, 208.49, false, |_| false));
        assert_ne!(original, message_key(&item, 208.5, true, |_| false));
        let first_failed = message_key(&item, 208.5, false, |url| url == "one");
        assert_ne!(first_failed, original);
        assert_ne!(
            first_failed,
            message_key(&item, 208.5, false, |url| url == "two")
        );
        // Header and footer wrap independently of the paragraph.
        item["likeCount"] = json!(12345);
        item["location"] = json!("上海");
        assert_eq!(original, key(&item));
        for (field, change) in [
            ("mentions", Value::Null),
            ("message", json!("文字")),
            ("emotes", json!([])),
        ] {
            let mut edited = item.clone();
            edited[field] = change;
            assert_ne!(original, key(&edited));
        }
        item["emotes"][0]["size"] = json!(2);
        assert_ne!(original, key(&item));
    }

    #[test]
    fn comment_window_preserves_nested_hits_extent_and_paging_after_reflow() {
        let replies: Vec<_> = (1..=20)
            .map(|i| {
                json!({
                    "rpid":100+i, "memberMid":i, "memberName":"听众", "memberLevel":5,
                    "message":format!("回复 @朋友：1:23 {}", "循环播放".repeat(i%5)),
                    "mentions":{"朋友":200}, "liked":i%2==0, "likeCount":i*300
                })
            })
            .collect();
        let mut page = Page {
            extra: json!({"detail":{}, "comments":{
                "isEnd":false, "next":22, "nextOffset":"opaque",
                "items":[{"rpid":9, "memberName":"作者", "message":"评论", "isUp":true,
                    "replyCount":40, "repliesPreview":replies}]
            }}),
            ..Default::default()
        };
        let runtime = tokio::runtime::Builder::new_current_thread()
            .build()
            .unwrap();
        let images = crate::images::Images::new(runtime.handle().clone()).unwrap();
        let mut scene = crate::scene::Scene::new().unwrap();
        let route = Route::root("detail");
        let settings = json!({"coarsePointer":true,"showCommentBadges":true});
        let auth = json!({"status":"authenticated","user":{"id":"3"}});
        let mut mount = |page: &Page, offset: Option<f32>| {
            scene.clear().unwrap();
            let mut ui = Ui {
                window: offset.map(|v| ("watch-mobile-comments", v, 160.)),
                parent: scene.layer(scene.root, 390., 160.),
                fonts: scene.fonts.clone(),
                scene: &mut scene,
                images: &images,
                mouse: None,
                offsets: &mut Default::default(),
                p: crate::ui::Palette::new(false),
                w: 390.,
                h: 844.,
                route: &route,
                settings: &settings,
                auth: &auth,
                loading: false,
                pending: false,
                position_ms: 0,
                draft: "",
                editing: false,
                preedit: "",
                select_all: false,
                cursor: 0,
            };
            let watch = Watch::new(&ui, page, true);
            let end = watch.comment_list(&mut ui, 0., 4., 314., false, true);
            let actions = scene.actions.values().cloned().collect::<Vec<_>>();
            (end, actions)
        };
        let (end, top) = mount(&page, Some(0.));
        let (full, all) = mount(&page, None);
        assert_eq!(end, full);
        assert!(top.len() < all.len() / 2);
        let (middle, hits) = mount(&page, Some(end * 0.5));
        assert_eq!(middle, full);
        assert!(hits.len() < all.len() / 2);
        assert!(
            hits.iter()
                .any(|a| matches!(a, Action::Run("ui.seek",v) if v["positionMs"]==83000))
        );
        assert!(
            hits.iter()
                .any(|a| matches!(a, Action::Go(r) if r.name=="space" && r.params["mid"]==200))
        );
        assert!(hits.iter().any(|a| matches!(a, Action::Input{submit,..}
            if matches!(submit.as_ref(),Action::Run("comments.post",v) if v["root"]==9 && n(&v["parent"])>100))));
        let children = page.extra["comments"]["items"][0]["repliesPreview"]
            .as_array_mut()
            .unwrap();
        children[0]["message"] = json!("段落变化".repeat(60));
        children[1]["pictures"] = json!(["a", "b", "c", "d"]);
        let changed = mount(&page, Some(end * 0.5)).0;
        assert!(changed > full);
        assert_eq!(changed, mount(&page, None).0);

        // The old offset is far beyond the shortened thread. The final
        // nested action and the opaque cursor must both work immediately.
        page.extra["comments"]["items"][0]["repliesPreview"]
            .as_array_mut()
            .unwrap()
            .truncate(2);
        let (short, hits) = mount(&page, Some(end));
        assert_eq!(short, mount(&page, None).0);
        assert_eq!(
            hits.iter()
                .filter(|a| matches!(a,Action::Go(r) if r.name=="comments" && r.params["root"]==9))
                .count(),
            1
        );
        assert!(hits.iter().any(
            |a| matches!(a,Action::Run("ui.params",v) if v["commentNext"]==22 && v["commentOffset"]=="opaque")
        ));
    }

    #[test]
    fn pointer_override_changes_tablet_targets_without_changing_columns() {
        assert_eq!(coarse_pointer(&Value::Null), cfg!(target_os = "android"));
        let tablet = |setting| {
            let coarse = coarse_pointer(&json!({"coarsePointer":setting}));
            Layout::new(1138., 711., [32., 69., 1074., 630.], true, coarse)
        };
        let touch = tablet(true);
        let mouse = tablet(false);
        near(touch.top, 118.6);
        near(mouse.top, 106.6);
        near(touch.main, mouse.main);
        near(touch.rail, mouse.rail);
    }

    #[test]
    fn phone_gutters_cancel_only_for_media() {
        for (vw, inset) in [(320., 14.), (480., 14.), (481., 20.), (750., 20.)] {
            let frame = Layout::new(vw, 844., [inset, 64., vw - inset * 2., 740.], true, true);
            near(frame.left, inset);
            near(frame.main, vw - inset * 2.);
            near(frame.stage[0], 0.);
            near(frame.stage[1], 64. + 1.6 + 44. + 5.6);
            near(frame.stage[2], vw);
            near(frame.stage[3], (vw * 9. / 16.).min(844. * 0.4));
            near(frame.rail, 0.);
        }
    }

    #[test]
    fn desktop_uses_viewport_for_breakpoints_and_body_for_columns() {
        let tablet = Layout::new(999., 800., [32., 20., 935., 700.], true, false);
        near(tablet.main, 768.);
        near(tablet.left, 115.5);
        near(tablet.stage[3], 320.);
        for (vw, rail) in [(1000., 376.), (1359., 376.), (1360., 400.), (1920., 400.)] {
            let frame = Layout::new(vw, 740., [88., 72., 920., 620.], true, false);
            near(frame.rail, rail);
            near(frame.main + 24. + rail, 920.);
            near(frame.top, 72. + 32. + 5.6);
            near(frame.stage[3], frame.main * 9. / 16.);
            near(frame.top + frame.height, 692.);
        }
        let zen = Layout::new(1600., 760., [176., 40., 1248., 700.], false, false);
        near(zen.left, 336.);
        near(zen.main, 928.);
        near(zen.rail, 0.);
        near(zen.top, 80.);
        near(zen.stage[3], 760. * 0.54);
    }

    #[test]
    fn stage_clamps_on_short_landscape_windows() {
        let phone = Layout::new(844., 390., [32., 56., 780., 302.], true, true);
        near(phone.stage[3], 156.);
        let wide = Layout::new(1440., 350., [96., 50., 1248., 284.], true, false);
        near(wide.stage[3], 192.);
        assert!(wide.height > wide.stage[3]);
    }

    #[test]
    fn rich_text_recognizes_seek_targets_and_bilibili_urls() {
        assert_eq!(time_token("01:30", "从", "开始"), Some(90_000));
        assert_eq!(time_token("1：03：02", "", ""), Some(3_782_000));
        assert_eq!(time_token("00:60", "", ""), None);
        assert_eq!(time_token("00:30", "https://a/", ""), None);
        assert_eq!(time_token("00:30", "1:", ""), None);
        assert_eq!(time_token("00:30", "", "_foo"), None);
        let raw = "https://www.bilibili.com/video/BV1abc123xyz?p=2 01:30 [微笑] @小明";
        let hits: Vec<_> = TOKENS.find_iter(raw).map(|v| v.as_str()).collect();
        assert_eq!(&hits[1..], &["01:30", "[微笑]", "@小明"]);
        assert_eq!(&VIDEO_URL.captures(hits[0]).unwrap()[1], "BV1abc123xyz");
        assert!(
            VIDEO_URL
                .captures("https://example.org/video/BV1abc123xyz")
                .is_none()
        );
        assert!(BILI_EXTERNAL.is_match("https://space.bilibili.com/12345"));
        assert!(BILI_EXTERNAL.is_match("https://b23.tv/Ab1"));
        assert!(!BILI_EXTERNAL.is_match("http://www.bilibili.com/"));
        assert!(!BILI_EXTERNAL.is_match("https://bilibili.com.invalid/"));
        assert!(!BILI_EXTERNAL.is_match("https://bilibili.com@invalid.com/"));
        assert_eq!(
            trim_web_link("https://example.org/video/ab(c).),"),
            "https://example.org/video/ab(c)"
        );
        assert_eq!(
            trim_web_link("https://www.bilibili.com/video/BV1abc123xyz!"),
            "https://www.bilibili.com/video/BV1abc123xyz"
        );
    }

    #[test]
    fn subtitle_rows_preserve_timing_and_exclude_player_chapters() {
        let switch = Button::new(
            "字幕与歌词",
            Action::Run("tracks.subtitles", json!({"enabled":false})),
        )
        .active(true);
        let seek = |ms, end| Block::Row {
            title: "第一句".into(),
            meta: "00:01 · 第一行译文".into(),
            image: String::new(),
            action: Action::Run("player.seek", json!({"ms":ms,"endMs":end})),
            buttons: vec![],
        };
        let blocks = [
            Block::Text("详情".into()),
            Block::Buttons(vec![switch]),
            Block::Section("字幕与歌词".into()),
            seek(1100, 2000),
            Block::Section("章节".into()),
            seek(12000, 22000),
        ];
        let (catalog, track) = TrackPanel::split(&blocks);
        assert_eq!(catalog.len(), 1);
        assert_eq!(track.lines.len(), 1);
        assert_eq!(track.lines[0].translation, "第一行译文");
        assert_eq!(track.active(1099), None);
        assert_eq!(track.active(1100), Some(0));
        assert_eq!(track.active(2000), None);
        assert_eq!(track.lines[0].range(0), Some((900, 2200)));
        assert_eq!(track.lines[0].range(2100), Some((900, 2100)));
        let short = Cue {
            text: "",
            translation: "",
            start: 80,
            end: Some(200),
        };
        assert_eq!(short.range(2000), Some((0, 600)));
        let no_end = Cue { end: None, ..short };
        assert_eq!(no_end.range(2000), None);
    }

    #[test]
    fn description_and_progress_match_watch_rules() {
        assert_eq!(
            description_caption("  第一行 \n 第二行  ", false),
            "第一行 第二行"
        );
        assert_eq!(
            description_caption(&"字".repeat(57), false),
            format!("{}…", "字".repeat(56))
        );
        assert_eq!(description_caption("正文", true), "简介");
        assert_eq!(count(1234, true), "1.2k");
        assert_eq!(count(10000, true), "1万");
        assert_eq!(timestamp(3_600_000), "1:00:00");
        assert!(!valid_resume(4999, 90_000));
        assert!(valid_resume(5000, 90_000));
        assert!(valid_resume(79_999, 90_000));
        assert!(!valid_resume(80_000, 90_000));
    }
}
