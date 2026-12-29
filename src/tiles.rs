//! VideoTile, HomePageView and RankingPageView. All lengths are logical pixels
//! (the web app's root em is 16). Media queries use the window width, while
//! the auto-fill calculation uses the width left by the navigation shell.
use crate::model::{Action, Block, Button, Card, Page, Route};
use crate::ui::Ui;
use chrono::{DateTime, Local, Utc};
use serde_json::{Value, json};
use skia_safe::{
    Color, FontStyle, Paint, RRect, Rect,
    font_style::{Slant, Width},
    textlayout::{
        Paragraph, ParagraphBuilder, ParagraphStyle, PlaceholderStyle, TextDecoration, TextStyle,
    },
};
use std::{borrow::Cow, cell::RefCell, rc::Rc};

const MOBILE: f32 = crate::chrome::NARROW;
const META_GAP: f32 = layout_px(5.6);
const CAPTION_GAP: f32 = 4.0;
const COVER_RATIO: f32 = 9.0 / 16.0;

// Chromium stores positive box lengths in 64ths of a CSS px. Quantize each
// length before repeating it so long feeds don't drift by a pixel per screen.
const fn layout_px(dp: f32) -> f32 {
    (dp * 64.0) as i32 as f32 / 64.0
}

// App.vue overrides these two dark-mode tokens after tokens.css.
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

fn coarse_pointer(ui: &Ui<'_>) -> bool {
    ui.settings["coarsePointer"]
        .as_bool()
        .unwrap_or(cfg!(target_os = "android"))
}

// The narrow layout also enlarges the controls on fine-pointer windows.
// Only the pointer type determines whether the menu is visible at rest.
fn large_controls(ui: &Ui<'_>) -> bool {
    ui.w <= MOBILE || coarse_pointer(ui)
}

#[derive(Clone, Copy)]
struct Grid {
    columns: usize,
    cell: f32,
    column_gap: f32,
    row_gap: f32,
}

impl Grid {
    fn new(route: &str, viewport: f32, width: f32) -> Self {
        let column_gap = if viewport <= MOBILE { 12. } else { 16. };
        let max_cols = if viewport <= MOBILE {
            2
        } else if viewport < 1280. {
            4
        } else {
            5
        };
        let columns = if viewport <= MOBILE && width >= 268. {
            2
        } else {
            (((width + column_gap) / (if route == "history" { 210. } else { 196. } + column_gap))
                .floor() as usize)
                .clamp(1, max_cols)
        };
        Self {
            columns,
            cell: (width - column_gap * (columns - 1) as f32) / columns as f32,
            column_gap,
            row_gap: if viewport <= MOBILE { 20. } else { 24. },
        }
    }

    fn column(self, x: f32, column: usize) -> (f32, f32) {
        // Accumulate the unrounded fr tracks before rounding each boundary.
        let boundary = |i: usize| (self.cell as f64 * i as f64 * 64.0).floor() as f32 / 64.0;
        let start = boundary(column);
        (
            x + start + self.column_gap * column as f32,
            boundary(column + 1) - start,
        )
    }
}

struct TileBox {
    cover: Rect,
    caption_x: f32,
    caption_y: f32,
    caption_w: f32,
}

impl TileBox {
    fn new(viewport: f32, x: f32, y: f32, w: f32, skeleton: bool) -> Self {
        let _ = (viewport, skeleton);
        let cover = Rect::from_xywh(x, y, w, layout_px(w * COVER_RATIO));
        Self {
            cover,
            caption_x: x,
            caption_y: cover.bottom + 8.,
            caption_w: w,
        }
    }

    fn menu(&self, large: bool) -> Rect {
        let right = self.caption_x + self.caption_w;
        if large {
            Rect::from_xywh(right - 36.0, self.caption_y - 10.0, 44.0, 44.0)
        } else {
            Rect::from_xywh(right - 26.0, self.caption_y - 4.0, 30.0, 30.0)
        }
    }
}

fn string(v: &Value) -> &str {
    v.as_str().unwrap_or_default().trim()
}

fn count_label(n: u64) -> String {
    let (divisor, unit) = match n {
        100_000_000.. => (100_000_000.0, "亿"),
        10_000.. => (10_000.0, "万"),
        _ => return format!("{n}播放"),
    };
    // Vue keeps the fractional digit, including ".0". JS toFixed rounds
    // exact halves up, unlike Rust's ties-to-even decimal formatter.
    let value = n as f64 / divisor;
    let tenths = (value * 10.0).floor();
    let rounded = tenths as u64 + u64::from(value.mul_add(10.0, -tenths) >= 0.5);
    format!("{}.{}{unit}播放", rounded / 10, rounded % 10)
}

fn duration_ms(badge: &str) -> u64 {
    let mut seconds = 0_u64;
    let mut count = 0;
    for part in badge.trim().split(':') {
        let Ok(n) = part.parse::<u64>() else { return 0 };
        seconds = seconds.saturating_mul(60).saturating_add(n);
        count += 1;
    }
    if matches!(count, 2 | 3) {
        seconds.saturating_mul(1000)
    } else {
        0
    }
}

fn duration<'a>(card: &'a Card, item: &Value, search: bool) -> Cow<'a, str> {
    if let Some(ms) = item["durationMs"].as_u64() {
        // SearchPage formats long videos as total minutes.
        if search && ms >= 3_600_000 {
            return format!("{:02}:{:02}", ms / 60_000, ms / 1000 % 60).into();
        }
        if ms == 0 {
            return "00:00".into();
        }
    }
    Cow::Borrowed(&card.badge)
}

fn text_style(size: f32, leading: f32, weight: i32, color: Color) -> TextStyle {
    let mut style = TextStyle::new();
    style
        .set_font_families(crate::ui::FONT_FAMILIES)
        .set_locale("zh-CN")
        .set_font_style(FontStyle::new(weight.into(), Width::NORMAL, Slant::Upright))
        .set_font_size(size)
        .set_height(leading)
        .set_height_override(true)
        .set_half_leading(true)
        .set_color(color);
    style
}

// Blink rounds the ascender and descender before splitting CSS leading.
// SkParagraph centers the unrounded metrics, shifting e.g. 13px metadata
// down by a pixel. Use the actual resolved face, including Android fallback.
fn baseline_offset(p: &Paragraph, line_height: f32) -> f32 {
    let (_, metrics) = p.get_font_at(0).metrics();
    let ascent = (-metrics.ascent).round();
    let descent = metrics.descent.round();
    let leading = line_height - ascent - descent;
    ascent + (leading * 0.5).floor() - p.alphabetic_baseline().round()
}

// VideoTile's layout containment snaps the article origin independently
// of the text inside it. Keep this a paint-only adjustment. Rounding the
// tracks or hit targets instead would accumulate error on long feeds.
fn text_offset(article: Rect) -> (f32, f32) {
    (
        article.left.round() - article.left,
        article.top.round() - article.top,
    )
}

fn numeric_style(size: f32, leading: f32, weight: i32, color: Color) -> TextStyle {
    let mut style = text_style(size, leading, weight, color);
    style.add_font_feature("tnum", 1);
    style
}

// Shape each inline label once. In particular, rounding every author,
// separator and tab to a whole pixel shifts all subsequent flex items.
struct Label {
    paragraph: Rc<Paragraph>,
    text: Box<str>,
    style: TextStyle,
    width: f32,
    height: f32,
}

impl Label {
    fn shape(ui: &Ui<'_>, text: &str, width: f32, style: &TextStyle) -> Rc<Paragraph> {
        ui.scene.tile_labels.layout(text, width, style, || {
            let mut p = ParagraphStyle::new();
            p.set_text_style(style)
                .set_max_lines(1)
                .set_ellipsis("…")
                .set_apply_rounding_hack(false);
            ParagraphBuilder::new(&p, ui.fonts.clone())
                .add_text(text)
                .build()
        })
    }
    fn new(ui: &Ui<'_>, text: &str, style: &TextStyle) -> Self {
        let _scope = lim_ui_core::profile::scope("TileLabel");
        let paragraph = Self::shape(ui, text, 1e6, style);
        Self {
            text: text.into(),
            style: style.clone(),
            width: (paragraph.longest_line() * 64.0).ceil() / 64.0,
            height: layout_px(style.font_size() * style.height()),
            paragraph,
        }
    }

    fn draw(&mut self, ui: &mut Ui<'_>, x: f32, y: f32, max_w: f32, h: f32) {
        let w = self.width.min(max_w);
        if w <= 0.0 {
            return;
        }
        let paragraph = if w < self.width {
            Self::shape(ui, &self.text, w, &self.style)
        } else {
            self.paragraph.clone()
        };
        let dy = (h - self.height) * 0.5 + baseline_offset(&paragraph, self.height);
        ui.paint(x, y, w, h, |canvas| paragraph.paint(canvas, (0.0, dy)));
    }
}

// Rank is inline, so line two starts at the left edge of the caption and
// ellipsis applies to both runs together.
fn shape_caption(
    ui: &Ui<'_>,
    text: &str,
    w: f32,
    rank: Option<usize>,
    note: bool,
) -> (Rc<Paragraph>, f32, f32) {
    let _scope = lim_ui_core::profile::scope("TileCaption");
    let mobile = ui.w <= MOBILE;
    let (size, leading, weight, color) = if note {
        (11.84, 1.45, 400, muted(ui))
    } else if mobile {
        (13.44, 1.42, 500, ink(ui))
    } else {
        (14.0, 1.45, 500, ink(ui))
    };
    let rank_size = if mobile { 14. } else { 15. };
    let extra = if rank.is_some() {
        layout_px(rank_size * leading) - layout_px(size * leading)
    } else {
        0.
    };
    let paragraph =
        ui.scene
            .tile_captions
            .layout(text, w, &(mobile, rank, note, ink(ui), muted(ui)), || {
                let mut style = ParagraphStyle::new();
                style
                    .set_text_style(&text_style(size, leading, weight, color))
                    .set_max_lines(2)
                    .set_ellipsis("…")
                    .set_apply_rounding_hack(false);
                let mut builder = ParagraphBuilder::new(&style, ui.fonts.clone());
                if let Some(index) = rank {
                    let (weight, color) = if index <= 3 {
                        (650, ink(ui))
                    } else {
                        (500, muted(ui))
                    };
                    let numeral = numeric_style(rank_size, leading, weight, color);
                    builder
                        .push_style(&numeral)
                        .add_text(format!("{index:02}"))
                        .pop();
                    builder.add_placeholder(&PlaceholderStyle {
                        width: 6.0,
                        ..Default::default()
                    });
                }
                builder.add_text(text).build()
            });
    let line = layout_px(size * leading);
    let height = paragraph.line_number().min(2) as f32 * line + extra;
    (paragraph, height, line + extra)
}

// Remounts traverse the grid in the same order. Keep only measurements in
// the slots, never Skia objects, cards, image references or action payloads.
// Check every input that can change the line count on resize or replacement.
#[derive(Default)]
struct Measurement {
    text: Box<str>,
    width: f32,
    rank: Option<usize>,
    mobile: bool,
    height: f32,
}

thread_local! {
    static HEIGHTS: RefCell<Vec<Measurement>> = const { RefCell::new(Vec::new()) };
}

struct Wrapped<'a> {
    text: &'a str,
    rect: Rect,
    rank: Option<usize>,
    note: bool,
    shaped: Option<(Rc<Paragraph>, f32)>,
}

impl<'a> Wrapped<'a> {
    fn new(
        ui: &Ui<'_>,
        index: usize,
        text: &'a str,
        rect: Rect,
        rank: Option<usize>,
        note: bool,
    ) -> Self {
        let mut run = Self {
            text,
            rect,
            rank,
            note,
            shaped: None,
        };
        let width = rect.width();
        if width <= 0.0 || text.is_empty() {
            return run;
        }
        let mobile = ui.w <= MOBILE;
        // Even slots hold titles and odd slots hold editorial notes. Limit
        // retention for unbounded feeds and unusually large server strings.
        let slot = index * 2 + usize::from(note);
        let cached = slot < 16_384 && text.len() <= 1024;
        if cached
            && let Some(height) = HEIGHTS.with_borrow(|heights| {
                heights
                    .get(slot)
                    .filter(|m| {
                        m.width == width && m.mobile == mobile && m.rank == rank && &*m.text == text
                    })
                    .map(|m| m.height)
            })
        {
            run.rect.bottom += height;
            return run;
        }
        let (paragraph, height, first_line) = shape_caption(ui, text, width, rank, note);
        if cached {
            HEIGHTS.with_borrow_mut(|heights| {
                if heights.len() <= slot {
                    heights.resize_with(slot + 1, Measurement::default);
                }
                heights[slot] = Measurement {
                    text: text.into(),
                    width,
                    rank,
                    mobile,
                    height,
                };
            });
        }
        run.rect.bottom += height;
        run.shaped = Some((paragraph, first_line));
        run
    }

    fn draw(self, ui: &mut Ui<'_>, (dx, dy): (f32, f32)) {
        let rect = self.rect;
        if rect.height() <= 0.0 {
            return;
        }
        let (paragraph, first_line) = self.shaped.unwrap_or_else(|| {
            let (paragraph, _, first_line) =
                shape_caption(ui, self.text, rect.width(), self.rank, self.note);
            (paragraph, first_line)
        });
        let baseline = baseline_offset(&paragraph, first_line);
        ui.paint(
            rect.left + dx,
            rect.top + dy,
            rect.width(),
            rect.height(),
            |canvas| paragraph.paint(canvas, (0.0, baseline)),
        );
    }
}

fn draw_cover(ui: &mut Ui<'_>, card: &Card, item: &Value, cover: Rect) {
    let radius = 16.;
    let (x, y, w, h) = (cover.left, cover.top, cover.width(), cover.height());
    let prev_slots = ui.scene.cover_slots.len();
    ui.cover(card, x, y, w, h, radius);
    // Attach progress bar, duration badge, and 1px border inside the same
    // press/hover transform parent created by ui.cover so the entire cover
    // visual scales together without badge or border detachment.
    let cover_parent = (ui.scene.cover_slots.len() > prev_slots)
        .then(|| ui.scene.cover_slots.last().copied())
        .flatten()
        .and_then(|(idx, _)| ui.engine.parent(ui.scene.images[idx].node).ok().flatten());
    let saved_parent = ui.parent;
    let (ox, oy) = if let Some(node) = cover_parent {
        ui.parent = node;
        (0.0, 0.0)
    } else {
        (x, y)
    };
    let progress = item["progressPercent"]
        .as_f64()
        .unwrap_or_default()
        .clamp(0.0, 100.0) as f32;
    if progress > 0.0 {
        let accent = ui.p.accent;
        ui.paint(ox, oy, w, h, |canvas| {
            let bounds = Rect::from_xywh(0.0, 0.0, w, h);
            let mut paint = Paint::default();
            canvas.save();
            canvas.clip_rrect(RRect::new_rect_xy(bounds, radius, radius), None, true);
            paint.set_color(Color::from_argb(148, 14, 15, 18));
            canvas.draw_rect(Rect::from_xywh(0.0, h - 3.0, w, 3.0), &paint);
            paint.set_color(accent);
            canvas.draw_rect(
                Rect::from_xywh(0.0, h - 3.0, w * progress / 100.0, 3.0),
                &paint,
            );
            canvas.restore();
        });
    }
    let badge = duration(card, item, ui.route.name == "search");
    if !badge.is_empty() && w > 24.0 {
        let style = numeric_style(11.0, 1.35, 550, Color::from_rgb(242, 243, 245));
        let mut label = Label::new(ui, &badge, &style);
        let bw = label.width.min(w - 24.0) + 12.0;
        let bh = label.height + 4.0;
        let bx = ox + w - 6.0 - bw;
        let by = oy + h - if progress > 0.0 { 9.0 } else { 6.0 } - bh;
        ui.rect(bx, by, bw, bh, 6.0, Color::from_argb(199, 14, 15, 18));
        let (dx, dy) = text_offset(cover);
        label.draw(ui, bx + 6.0 + dx, by + dy, bw - 12.0, bh);
    }
    let border = if ui.p.dark {
        Color::WHITE
    } else {
        Color::from_rgb(15, 23, 42)
    };
    ui.border(ox, oy, w, h, radius, border.with_a(20));
    ui.parent = saved_parent;
}

struct Caption<'a> {
    author: &'a str,
    published: Option<DateTime<Utc>>,
    mid: Option<u64>,
    plays: Option<u64>,
    meta: &'a str,
}

impl<'a> Caption<'a> {
    fn from_card(route: &Route, card: &'a Card, item: &'a Value) -> Self {
        let space = route.name == "space" && matches!(string(&route.params["tab"]), "" | "videos");
        let following = route.name == "following";
        let selected =
            following && !route.params["hostMid"].is_null() && route.params["hostMid"] != 0;
        let mut published = None;
        let author = if !item.is_object() {
            card.meta.as_str()
        } else if space {
            let ts = item["pubdate"].as_i64().unwrap_or(0);
            let seconds = if ts > 1_000_000_000_000 {
                ts / 1000
            } else {
                ts
            };
            if seconds > 0 {
                published = DateTime::from_timestamp(seconds, 0);
            }
            string(&item["pubdateLabel"])
        } else if selected {
            ""
        } else {
            string(&item["creator"])
        };
        let mid = if space || selected {
            None
        } else {
            item["authorId"]
                .as_u64()
                .or_else(|| string(&item["authorId"]).parse().ok())
                .filter(|n| *n != 0)
        };
        let plays = item["playCount"].as_u64();
        let meta = if following {
            string(&item["pubTimeLabel"])
        } else {
            string(&item["metaLabel"])
        };
        Self {
            author,
            published,
            mid,
            plays,
            meta,
        }
    }

    fn height(&self, viewport: f32) -> f32 {
        if self.author.is_empty()
            && self.published.is_none()
            && self.plays.is_none()
            && self.meta.is_empty()
        {
            return 0.0;
        }
        let size = if viewport <= MOBILE { 12.0 } else { 13.0 };
        layout_px(size * 1.4)
    }

    fn draw(
        &self,
        ui: &mut Ui<'_>,
        rect: Rect,
        (dx, dy): (f32, f32),
        controls: &mut Vec<(Rect, Action)>,
    ) {
        let (x, y, w, height) = (rect.left, rect.top, rect.width(), rect.height());
        if w <= 0.0 || height <= 0.0 {
            return;
        }
        let size = if ui.w <= MOBILE { 11.5 } else { 13.0 };
        let date = self
            .published
            .map(|d| d.with_timezone(&Local).format("%Y-%m-%d").to_string());
        let author = date.as_deref().unwrap_or(self.author);
        let plays = self.plays.map(count_label);
        let stat_style = numeric_style(size, 1.4, 400, muted(ui));
        let stats = [plays.as_deref().unwrap_or(""), self.meta]
            .map(|text| (!text.is_empty()).then(|| Label::new(ui, text, &stat_style)));
        let mut dot = Label::new(ui, "·", &text_style(size, 1.4, 400, ui.p.tertiary));
        let meta_gap = if ui.w <= MOBILE { 3. } else { META_GAP };
        let separator = dot.width + 2.0 * meta_gap;
        let mut cursor = x;
        // Only the author flex item shrinks. Keep stats and separators at
        // intrinsic width even when a long author has to be ellipsized.
        if !author.is_empty() {
            let reserved = stats
                .iter()
                .flatten()
                .map(|s| separator + s.width)
                .sum::<f32>();
            let mut style = text_style(size, 1.4, 400, muted(ui));
            let mut name = Label::new(ui, author, &style);
            let aw = name.width.min((w - reserved).max(0.0));
            if let Some(mid) = self.mid
                && aw > 0.0
            {
                if !coarse_pointer(ui) && ui.hovered(x, y, aw, height) {
                    style.set_color(ink(ui));
                    style.set_decoration_type(TextDecoration::UNDERLINE);
                    style.set_decoration_color(ink(ui));
                    name = Label::new(ui, author, &style);
                }
                controls.push((
                    Rect::from_xywh(x, y, aw, height),
                    Action::Go(Route::new("space", json!({"mid":mid}))),
                ));
            }
            name.draw(ui, x + dx, y + dy, aw, height);
            cursor += aw;
        }
        for mut stat in stats.into_iter().flatten() {
            if cursor > x {
                dot.draw(ui, cursor + meta_gap + dx, y + dy, dot.width, height);
                cursor += separator;
            }
            stat.draw(ui, cursor + dx, y + dy, rect.right - cursor, height);
            cursor += stat.width;
        }
    }
}

fn menu_action(card: &Card, params: &Value, anchor: Rect) -> Action {
    let item = &params["tile"];
    let video_id = string(&params["videoId"]);
    let bvid = string(&item["bvid"]);
    let author_id = if item["authorId"].is_null() {
        &params["authorId"]
    } else {
        &item["authorId"]
    };
    let part_id = if item["partId"].is_null() {
        &params["partId"]
    } else {
        &item["partId"]
    };
    Action::Run(
        "ui.tile",
        json!({
            "videoId": video_id,
            "bvid": if bvid.is_empty() { video_id } else { bvid },
            "aid": item["aid"],
            "partId": part_id,
            "title": card.title,
            "authorName": item["creator"],
            "authorId": author_id,
            "coverUrl": card.cover,
            "durationMs": item["durationMs"].as_u64().unwrap_or_else(|| duration_ms(&card.badge)),
            "anchorRect": {
                "left":anchor.left, "top":anchor.top, "right":anchor.right, "bottom":anchor.bottom,
                "width":anchor.width(), "height":anchor.height()
            }
        }),
    )
}

struct Tile<'a> {
    card: &'a Card,
    params: &'a Value,
    cover: Rect,
    menu: Option<Rect>,
    title: Wrapped<'a>,
    caption: Caption<'a>,
    meta: Rect,
    note: Option<Wrapped<'a>>,
}

impl<'a> Tile<'a> {
    fn layout(ui: &Ui<'_>, index: usize, card: &'a Card, bounds: TileBox) -> Self {
        let rank = (ui.route.name == "ranking").then_some(index + 1);
        let params = match &card.action {
            Action::Go(route) | Action::Replace(route) if route.name == "detail" => &route.params,
            _ => &Value::Null,
        };
        let item = &params["tile"];
        let (x, y, w) = (bounds.caption_x, bounds.caption_y, bounds.caption_w);
        let menu = (w > 0.0 && !string(&params["videoId"]).is_empty())
            .then(|| bounds.menu(large_controls(ui)));
        let title_w = w;
        let title = Wrapped::new(
            ui,
            index,
            &card.title,
            Rect::from_xywh(x, y, title_w, 0.0),
            rank,
            false,
        );
        // Negative menu margins leave a 26px minimum head on both input types.
        let head = title
            .rect
            .height()
            .max(if menu.is_some() { 26.0 } else { 0.0 });
        let caption = Caption::from_card(ui.route, card, item);
        let meta_h = if w > 0.0 { caption.height(ui.w) } else { 0.0 };
        let meta_y = y + head + if meta_h > 0.0 { CAPTION_GAP } else { 0.0 };
        let meta = Rect::from_xywh(
            x,
            meta_y,
            (w - menu.map_or(0.0, |r| if r.width() >= 44.0 { 34.0 } else { 30.0 })).max(1.),
            meta_h,
        );
        // Preserve the pointer-sized menu geometry (44x44 touch, 30x30 desktop
        // with 40x40 safe hit area via menu_hit) bounded inside the card's right edge.
        let menu = menu.map(|rect| {
            let size = rect.width();
            let left = (x + w - size).max(x);
            Rect::from_xywh(left, meta_y + meta_h * 0.5 - size * 0.5, size, size)
        });
        let note = string(&item["editorialNote"]);
        let note = (w > 0.0 && rank.is_some() && !note.is_empty()).then(|| {
            let top = meta.bottom + CAPTION_GAP + layout_px(2.4);
            Wrapped::new(ui, index, note, Rect::from_xywh(x, top, w, 0.0), None, true)
        });
        Self {
            card,
            params,
            cover: bounds.cover,
            menu,
            title,
            caption,
            meta,
            note,
        }
    }

    fn bottom(&self) -> f32 {
        self.cover.bottom.max(
            self.note
                .as_ref()
                .map_or(self.meta.bottom, |note| note.rect.bottom),
        )
    }

    fn draw(self, ui: &mut Ui<'_>, article: Rect, controls: &mut Vec<(Rect, Action)>) {
        draw_cover(ui, self.card, &self.params["tile"], self.cover);
        let offset = text_offset(article);
        self.title.draw(ui, offset);
        self.caption.draw(ui, self.meta, offset, controls);
        if let Some(note) = self.note {
            note.draw(ui, offset);
        }
        if let Some(anchor) = self.menu {
            draw_menu(ui, article, anchor);
            controls.push((
                menu_hit(anchor),
                menu_action(self.card, self.params, anchor),
            ));
        }
        if !matches!(self.card.action, Action::None) {
            ui.hit(
                article.left,
                article.top,
                article.width(),
                article.height(),
                self.card.action.clone(),
            );
        }
    }
}

fn menu_hit(anchor: Rect) -> Rect {
    // The 30px version has a ::after hit area extending 5px on every side.
    if anchor.width() < 44.0 {
        anchor.with_outset((5.0, 5.0))
    } else {
        anchor
    }
}

fn draw_menu(ui: &mut Ui<'_>, article: Rect, anchor: Rect) {
    let hit = menu_hit(anchor);
    let color = if coarse_pointer(ui) {
        muted(ui).with_a(199)
    } else if ui.hovered(hit.left, hit.top, hit.width(), hit.height()) {
        ui.rect(
            anchor.left,
            anchor.top,
            anchor.width(),
            anchor.height(),
            anchor.width() * 0.5,
            ui.p.soft,
        );
        ink(ui)
    } else if ui.hovered(article.left, article.top, article.width(), article.height()) {
        muted(ui).with_a(217)
    } else {
        return;
    };
    ui.icon(
        "more",
        anchor.center_x() - 8.0,
        anchor.center_y() - 8.0,
        16.0,
        color,
    );
}

fn draw_grid<'a>(
    ui: &mut Ui<'_>,
    cards: impl Iterator<Item = &'a Card>,
    x: f32,
    y: f32,
    layout: Grid,
) -> f32 {
    let mut rows = cards.enumerate().peekable();
    let mut controls = Vec::new();
    let mut row = Vec::with_capacity(layout.columns);
    let mut bottom = y;
    while rows.peek().is_some() {
        let top = if bottom > y {
            bottom + layout.row_gap
        } else {
            y
        };
        // A long title or editorial note can make even a mobile row taller
        // than its cover. Measure every row, including across page boundaries,
        // before culling so both the scroll range and the next origin are exact.
        for (col, (index, card)) in rows.by_ref().take(layout.columns).enumerate() {
            let (left, width) = layout.column(x, col);
            let tile = Tile::layout(ui, index, card, TileBox::new(ui.w, left, top, width, false));
            bottom = bottom.max(tile.bottom());
            row.push((left, width, tile));
        }
        if !ui.visible_band(top, bottom - top) {
            row.clear();
            continue;
        }
        // Grid articles stretch to the tallest caption in the row. Child
        // targets follow the article so they win over the enclosing link.
        for (left, width, tile) in row.drain(..) {
            tile.draw(
                ui,
                Rect::from_xywh(left, top, width, bottom - top),
                &mut controls,
            );
        }
        for (rect, action) in controls.drain(..) {
            ui.hit(rect.left, rect.top, rect.width(), rect.height(), action);
        }
    }
    bottom - y
}

pub fn grid(ui: &mut Ui<'_>, cards: &[Card], x: f32, y: f32, w: f32) -> f32 {
    if w <= 0.0 || cards.is_empty() {
        return 0.0;
    }
    let layout = Grid::new(ui.route.name, ui.w, w);
    draw_grid(ui, cards.iter(), x, y, layout) + layout.row_gap
}

fn placeholder_count(columns: usize, count: usize) -> usize {
    let cols = columns.max(1);
    count.max(cols).div_ceil(cols) * cols
}

fn placeholder_caption_height(viewport: f32, ranking_style: bool) -> f32 {
    let base = if viewport <= MOBILE { 54.0 } else { 58.0 };
    if ranking_style { base + 32.0 } else { base }
}

fn draw_placeholders(
    ui: &mut Ui<'_>,
    x: f32,
    y: f32,
    layout: Grid,
    count: usize,
    ranking_style: bool,
) -> f32 {
    let total = placeholder_count(layout.columns, count);
    let caption_h = placeholder_caption_height(ui.w, ranking_style);
    let mut top = y;
    let mut bottom = y;
    for i in 0..total {
        let col = i % layout.columns;
        if col == 0 && i != 0 {
            top = bottom + layout.row_gap;
        }
        let (left, width) = layout.column(x, col);
        let bounds = TileBox::new(ui.w, left, top, width, true);
        let cover = bounds.cover;
        let (cx, cy, cw) = (bounds.caption_x, bounds.caption_y, bounds.caption_w);
        bottom = bottom.max(cover.bottom).max(cy + caption_h);
        if !ui.visible_band(top, bottom - top) {
            continue;
        }
        ui.rect(
            cover.left,
            top,
            cover.width(),
            cover.height(),
            16.0,
            ui.p.soft,
        );
        let title_line = layout_px(12.8);
        let meta_line = layout_px(11.2);
        ui.rect(cx, cy + 2.0, cw, title_line, 6.0, ui.p.soft);
        ui.rect(
            cx,
            cy + 20.0,
            layout_px(cw * 0.72),
            title_line,
            6.0,
            ui.p.soft,
        );
        ui.rect(
            cx,
            cy + 39.0,
            layout_px(cw * 0.48),
            meta_line,
            5.5,
            ui.p.soft,
        );
        if ranking_style {
            let note_top = cy + placeholder_caption_height(ui.w, false) + 4.0;
            ui.rect(cx, note_top, layout_px(cw * 0.90), 11.0, 5.5, ui.p.soft);
            ui.rect(
                cx,
                note_top + 15.0,
                layout_px(cw * 0.58),
                11.0,
                5.5,
                ui.p.soft,
            );
        }
    }
    bottom - y
}

pub fn placeholders(ui: &mut Ui<'_>, x: f32, y: f32, w: f32, count: usize) -> f32 {
    placeholders_for(ui, x, y, w, count, false)
}

pub fn placeholders_for(
    ui: &mut Ui<'_>,
    x: f32,
    y: f32,
    w: f32,
    count: usize,
    ranking_style: bool,
) -> f32 {
    if w <= 0.0 {
        return 0.0;
    }
    let layout = Grid::new(ui.route.name, ui.w, w);
    draw_placeholders(ui, x, y, layout, count, ranking_style) + layout.row_gap
}

// Only used before the catalog request resolves. Once loaded the catalog
// supplies both the labels and the exact Replace actions in the first block.
const HOME_TABS: &[(&str, &str)] = &[
    ("rcmd", "推荐"),
    ("popular", "热门"),
    ("rank_anime", "动画"),
    ("rank_game", "游戏"),
    ("rank_knowledge", "知识"),
    ("rank_tech", "科技"),
    ("music", "音乐"),
    ("rank_life", "生活"),
];
const RANK_TABS: &[(&str, &str)] = &[
    ("popular", "全站热门"),
    ("weekly", "每周必看"),
    ("precious", "入站必刷"),
    ("rank_all", "全站榜"),
    ("rank_anime", "动画"),
    ("rank_music", "音乐"),
    ("rank_game", "游戏"),
    ("rank_knowledge", "知识"),
    ("rank_tech", "科技"),
    ("rank_life", "生活"),
    ("rank_food", "美食"),
    ("rank_kichiku", "鬼畜"),
    ("rank_cinephile", "影视"),
    ("rank_doc", "纪录片"),
];

fn tabs<'a>(page: &'a Page, route: &Route, settings: &Value, ranked: bool) -> Cow<'a, [Button]> {
    if let Some(Block::Buttons(buttons)) = page.blocks.first() {
        return Cow::Borrowed(buttons.as_slice());
    }
    let (options, key) = if ranked {
        (RANK_TABS, "board")
    } else {
        (HOME_TABS, "category")
    };
    let mut selected = string(&route.params[key]);
    if !ranked && selected.is_empty() {
        selected = string(&settings["lastFeedCategory"]);
    }
    if !options.iter().any(|(id, _)| *id == selected) {
        selected = options[0].0;
    }
    Cow::Owned(
        options
            .iter()
            .map(|&(id, label)| {
                Button::new(
                    label,
                    Action::Replace(Route::new(route.name, json!({(key):id}))),
                )
                .active(id == selected)
            })
            .collect(),
    )
}

// Shared horizontal pill strip with 160 ms sliding active capsule and edge fades.
fn tab_strip(ui: &mut Ui<'_>, buttons: &[Button], bounds: Rect, ranked: bool) {
    let (x, y, w, h) = (bounds.left, bounds.top, bounds.width(), bounds.height());
    if w <= 0.0 {
        return;
    }
    let id = if ranked {
        "ranking.boards"
    } else {
        "home.categories"
    };
    let font = if !ranked {
        13.0
    } else if ui.w <= 640.0 {
        13.12
    } else {
        13.44
    };
    let entries: Vec<_> = buttons
        .iter()
        .map(|b| crate::tabs::Entry::new(&b.label, b.active, b.action.clone()))
        .collect();
    crate::tabs::pill_strip(ui, id, id, x, y, w, h, &entries, font);
}

fn home_header(ui: &mut Ui<'_>, page: &Page, x: f32, y: f32, w: f32, gap: f32) -> f32 {
    let show = page.extra["showHomeCategories"]
        .as_bool()
        .or_else(|| ui.settings["showHomeCategories"].as_bool())
        .unwrap_or(false);
    if !show {
        return 0.0;
    }
    let categories = tabs(page, ui.route, ui.settings, false);
    let height = if large_controls(ui) { 44.0 } else { 34.0 };
    let h = height + 2.0 * layout_px(2.4);
    tab_strip(
        ui,
        &categories,
        Rect::from_xywh(x, y + layout_px(2.4), w, height),
        false,
    );
    h + gap
}

fn ranking_bar(
    ui: &mut Ui<'_>,
    boards: &[Button],
    reserve_play: bool,
    play_enabled: bool,
    x: f32,
    y: f32,
    w: f32,
) -> f32 {
    let stacked = ui.w <= 640.0;
    let h = if stacked { 44.0 } else { 36.0 };
    let total = h + if stacked && reserve_play {
        8.0 + h
    } else {
        0.0
    };
    let mut strip = w;
    if reserve_play {
        let mut label = Label::new(ui, "播放榜单", &text_style(13.12, 1.25, 550, ui.p.on_cta));
        let icon = layout_px(17.6);
        let text_start = icon + layout_px(7.2);
        let content = text_start + label.width;
        let bw = if stacked {
            w
        } else {
            (content + 2.0 * layout_px(17.8)).min(w)
        };
        let bx = x + w - bw;
        let by = y + if stacked { h + 8.0 } else { 0.0 };
        if !stacked {
            strip = (strip - bw - 12.0).max(0.0);
        }
        let rect = Rect::from_xywh(bx, by, bw, h);
        if play_enabled {
            if !ui.p.dark {
                crate::components::panel_shadow(ui, bx, by, bw, h, h * 0.5, false);
            }
            crate::components::pill(ui, rect, ui.p.cta, None);
            let icon_x = bx + (bw - content) * 0.5;
            ui.icon("play", icon_x, by + (h - icon) * 0.5, icon, ui.p.on_cta);
            label.draw(ui, icon_x + text_start, by, label.width, h);
            ui.hit(bx, by, bw, h, Action::Run("ui.playChart", json!({})));
        } else {
            crate::components::pill(ui, rect, ui.p.soft, None);
        }
    }
    tab_strip(ui, boards, Rect::from_xywh(x, y, strip, h), true);
    total
}

fn weekly_span(name: &str) -> String {
    static DATES: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| {
        regex::Regex::new(r"([0-9]{2}\.[0-9]{2})\s*-\s*([0-9]{2}\.[0-9]{2})").unwrap()
    });
    DATES
        .captures(name)
        .map(|c| format!("{} - {}", &c[1], &c[2]))
        .unwrap_or_default()
}

fn summary(label: &str, count: usize) -> String {
    match (label.is_empty(), count) {
        (_, 0) => label.to_owned(),
        (true, _) => format!("共 {count} 个视频"),
        _ => format!("{label} · 共 {count} 个视频"),
    }
}

fn cached_weekly_choices(page: &Page, route: &Route) -> Option<(Vec<Button>, String)> {
    let issues = page.extra["weeklyIssues"].as_array()?;
    if issues.is_empty() {
        return None;
    }
    let selected = route.params["weeklyNumber"]
        .as_u64()
        .or_else(|| string(&route.params["weeklyNumber"]).parse().ok())
        .unwrap_or(0);
    let mut active_name = string(&page.extra["weeklyName"]).to_owned();
    let mut choices = Vec::with_capacity(issues.len());
    for (i, item) in issues.iter().enumerate() {
        let n = item["number"]
            .as_u64()
            .or_else(|| string(&item["number"]).parse().ok())
            .unwrap_or(0);
        let active = if selected == 0 { i == 0 } else { selected == n };
        let subject = {
            let s = string(&item["subject"]);
            if s.is_empty() {
                string(&item["name"])
            } else {
                s
            }
        };
        let label = if subject.is_empty() {
            format!("第 {n} 期")
        } else {
            format!("第 {n} 期 · {subject}")
        };
        if active && active_name.is_empty() {
            active_name = string(&item["name"]).to_owned();
        }
        choices.push(
            Button::new(
                label,
                Action::Replace(Route::new(
                    "ranking",
                    json!({"board":"weekly","weeklyNumber":n,"weeklyName":item["name"]}),
                )),
            )
            .active(active),
        );
    }
    Some((choices, active_name))
}

fn weekly_picker_height(viewport: f32) -> f32 {
    let mobile = viewport <= MOBILE;
    let h = 40.0;
    if mobile {
        h + META_GAP + layout_px(12.48 * 1.5)
    } else {
        h
    }
}

fn weekly_picker_skeleton(ui: &mut Ui<'_>, x: f32, y: f32, w: f32) -> f32 {
    let mobile = ui.w <= MOBILE;
    let h = 40.0;
    let bw = if mobile { w } else { w.min(260.0) };
    crate::components::pill(ui, Rect::from_xywh(x, y, bw, h), ui.p.soft, None);
    let meta_h = layout_px(12.48 * 1.5);
    if mobile {
        ui.rect(
            x,
            y + h + META_GAP + 2.0,
            w.min(180.0),
            14.0,
            6.0,
            ui.p.soft,
        );
        h + META_GAP + meta_h
    } else {
        let dx = bw + layout_px(10.4);
        let mw = (w - dx).clamp(0.0, 160.0);
        if mw > 24.0 {
            ui.rect(x + dx, y + (h - 14.0) * 0.5, mw, 14.0, 6.0, ui.p.soft);
        }
        h
    }
}

fn weekly_picker(ui: &mut Ui<'_>, choices: &[Button], meta: &str, x: f32, y: f32, w: f32) -> f32 {
    let label = choices
        .iter()
        .find(|b| b.active)
        .unwrap_or(&choices[0])
        .label
        .as_str();
    let mobile = ui.w <= MOBILE;
    // UiSelect trigger, including its 1px border, padding, gap and chevron.
    let inset = layout_px(13.8);
    let horizontal_gap = layout_px(10.4);
    let icon_size = 14.0;
    let decoration = 2.0 * inset + horizontal_gap + icon_size;
    let mut label = Label::new(ui, label, &numeric_style(13.0, 1.5, 500, ink(ui)));
    let bw = if mobile {
        w
    } else {
        (label.width + decoration).clamp(184.0, 352.0).min(w)
    };
    let h = 40.0;
    if !ui.p.dark {
        crate::components::panel_shadow(ui, x, y, bw, h, h * 0.5, false);
    }
    crate::components::pill(
        ui,
        Rect::from_xywh(x, y, bw, h),
        if ui.p.dark {
            ui.p.surface_elevated
        } else {
            ui.p.surface
        },
        Some(ui.p.line),
    );
    label.draw(ui, x + inset, y, (bw - decoration).max(0.0), h);
    ui.icon(
        "down",
        x + bw - inset - icon_size,
        y + (h - icon_size) * 0.5,
        icon_size,
        muted(ui),
    );
    ui.hit(x, y, bw, h, Action::Menu(choices.to_vec()));
    let total_h = weekly_picker_height(ui.w);
    if meta.is_empty() {
        return total_h;
    }
    let mut meta = Label::new(ui, meta, &numeric_style(12.48, 1.5, 400, muted(ui)));
    let meta_h = meta.height;
    let (dx, dy) = if mobile {
        (0.0, h + META_GAP)
    } else {
        (bw + horizontal_gap, (h - meta_h) * 0.5)
    };
    meta.draw(ui, x + dx, y + dy, (w - dx).max(0.0), meta_h);
    total_h
}

fn ranking_header(
    ui: &mut Ui<'_>,
    page: &Page,
    count: usize,
    x: f32,
    y: f32,
    w: f32,
    gap: f32,
) -> f32 {
    let boards = tabs(page, ui.route, ui.settings, true);
    let reserve_play =
        ui.settings["enablePlayQueue"] == true && (count > 0 || ui.loading || page.blocks.is_empty());
    let top = ranking_bar(ui, &boards, reserve_play, count > 0, x, y, w) + gap;
    let x = x + layout_px(3.2);
    let w = (w - 2.0 * layout_px(3.2)).max(0.0);
    let weekly = ui.route.params["board"] == "weekly";
    let h = if weekly {
        if let Some(Block::Buttons(choices)) = page.blocks.get(1)
            && !choices.is_empty()
            && choices.iter().any(|b| b.active)
        {
            let span = weekly_span(string(&page.extra["weeklyName"]));
            weekly_picker(ui, choices, &summary(&span, count), x, y + top, w)
        } else if let Some((choices, name)) = cached_weekly_choices(page, ui.route) {
            let span = weekly_span(&name);
            weekly_picker(ui, &choices, &summary(&span, count), x, y + top, w)
        } else if ui.loading || page.blocks.is_empty() {
            weekly_picker_skeleton(ui, x, y + top, w)
        } else {
            let mut label = Label::new(
                ui,
                &summary("每周必看", count),
                &numeric_style(12.8, 1.5, 400, muted(ui)),
            );
            label.draw(ui, x, y + top, w, label.height);
            label.height
        }
    } else {
        let mut label = string(&page.extra["chartLabel"]);
        if label.is_empty() {
            label = boards
                .iter()
                .find(|b| b.active)
                .map_or("全站热门", |b| b.label.as_str());
        }
        let text = summary(label, count);
        let mut label = Label::new(ui, &text, &numeric_style(12.8, 1.5, 400, muted(ui)));
        // Always stay single-line with ellipsis so loading -> loaded count
        // suffix never wraps onto a second line and shifts the video grid.
        label.draw(ui, x, y + top, w, label.height);
        label.height
    };
    top + h + gap
}

fn feed(ui: &mut Ui<'_>, page: &Page, x: f32, y: f32, w: f32, ranked: bool) -> f32 {
    if w <= 0.0 {
        return 0.0;
    }
    let layout = Grid::new(ui.route.name, ui.w, w);
    let gap = if ui.w <= MOBILE {
        16.0
    } else if ranked {
        18.0
    } else {
        20.0
    };
    // Pagination can append another block. Keep the same grid row and rank
    // sequence across page boundaries without copying the cards or images.
    let cards = page
        .blocks
        .iter()
        .filter_map(|block| match block {
            Block::Grid(cards) => Some(cards.as_slice()),
            _ => None,
        })
        .flatten();
    let count = cards.clone().count();
    let mut used = if ranked {
        ranking_header(ui, page, count, x, y, w, gap)
    } else {
        home_header(ui, page, x, y, w, gap)
    };
    let key = if ranked {
        "ranking.boards"
    } else {
        "home.categories"
    };
    crate::tabs::route_body(ui, key, |ui| {
        for block in &page.blocks {
            if let Block::Row { .. } = block {
                used += ui.block(block, x, y + used, w);
            }
        }
        if count == 0 {
            if ui.loading || page.blocks.is_empty() {
                used += draw_placeholders(ui, x, y + used, layout, 8, ranked) + gap;
                return;
            }
            let (message, h) = if ranked {
                ("该榜单暂无数据", 224.0)
            } else {
                ("当前暂无内容，下拉可刷新", 256.0)
            };
            ui.center(
                message,
                x + 16.0,
                y + used,
                (w - 32.0).max(0.0),
                h,
                13.76,
                false,
                muted(ui),
            );
            used += h + gap;
            return;
        }
        used += draw_grid(ui, cards, x, y + used, layout) + gap;
        // The shell owns pagination and pull-to-refresh. The ranking page always
        // includes its 1px sentinel, while Home swaps it for the end label.
        if ranked || page.next.is_some() {
            used += 1.0 + gap;
        }
        if page.next.is_none() {
            let top = y + used + 24.0;
            if ui.visible_band(top, 18.0) {
                let mut label =
                    Label::new(ui, "已浏览全部内容", &text_style(12.0, 1.5, 400, muted(ui)));
                label.draw(ui, x + (w - label.width).max(0.0) * 0.5, top, w, 18.0);
            }
            used += 24.0 + 18.0 + 8.0 + gap;
        }
    });
    used
}

pub fn home(ui: &mut Ui<'_>, page: &Page, x: f32, y: f32, w: f32) -> f32 {
    feed(ui, page, x, y, w, false)
}

pub fn ranking(ui: &mut Ui<'_>, page: &Page, x: f32, y: f32, w: f32) -> f32 {
    feed(ui, page, x, y, w, true)
}

pub fn skeleton(ui: &mut Ui<'_>, x: f32, y: f32, w: f32) -> f32 {
    if w <= 0.0 {
        return 0.0;
    }
    match ui.route.name {
        "home" => home(ui, &Page::default(), x, y, w),
        "ranking" => ranking(ui, &Page::default(), x, y, w),
        name => {
            let count = if name == "search" && ui.route.params["tab"] != "live" {
                6
            } else {
                8
            };
            placeholders_for(ui, x, y, w, count, false)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn desktop_tracks_and_row_pitch_keep_even_intervals() {
        // 1280 x 800, 47px side insets. A partial final row keeps five tracks.
        let home = Grid::new("home", 1280.0, 1186.0);
        assert_eq!(home.columns, 5);
        assert_eq!(home.column(47.0, 0), (47.0, 224.390625));
        assert_eq!(home.column(47.0, 1), (287.390625, 224.40625));
        let (x, w) = home.column(47.0, 4);
        let tile = TileBox::new(1280.0, x, 81.0, w, false);
        assert_eq!(tile.cover.left, 1008.59375);
        assert_eq!(tile.cover.height(), 126.21875);
        assert_eq!(tile.caption_y, 215.21875);
        let next = tile.caption_y + 26.0 + CAPTION_GAP + layout_px(13.0 * 1.4) + home.row_gap;
        assert_eq!(next, 287.40625);
        for route in ["search", "home", "ranking"] {
            assert_eq!(Grid::new(route, 800., 506.).columns, 2);
            assert_eq!(Grid::new(route, 390., 358.).columns, 2);
            assert_eq!(Grid::new(route, 300., 267.).columns, 1);
        }
    }
    #[test]
    fn phone_skeleton_and_loaded_cover_align_in_two_columns() {
        let grid = Grid::new("home", 390., 358.);
        assert_eq!(grid.column(16., 1), (201., 173.));
        for skeleton in [true, false] {
            let tile = TileBox::new(390., 16., 16., 173., skeleton);
            assert_eq!(tile.cover, Rect::from_xywh(16., 16., 173., 97.3125));
            assert_eq!(tile.caption_x, 16.);
            assert_eq!(tile.caption_y, 121.3125);
            assert_eq!(tile.menu(true), Rect::from_xywh(153., 111.3125, 44., 44.));
        }
    }

    #[test]
    fn tablet_menu_geometry_and_text_origin_follow_distinct_rules() {
        let tile = TileBox::new(1138.0, 32.0, 73.0, 256.5, false);
        let large = tile.menu(true);
        assert_eq!(large, Rect::from_xywh(252.5, 215.28125, 44.0, 44.0));
        assert_eq!(menu_hit(large), large);
        let fine = tile.menu(false);
        assert_eq!(fine, Rect::from_xywh(262.5, 221.28125, 30.0, 30.0));
        assert_eq!(
            menu_hit(fine),
            Rect::from_xywh(257.5, 216.28125, 40.0, 40.0)
        );
        let next = TileBox::new(1138.0, 304.5, 182.1875, 255.0, false);
        assert_eq!(text_offset(next.cover), (0.5, -0.1875));
        assert_eq!(next.caption_y, 333.625);
    }

    #[test]
    fn category_selection_and_weekly_summary() {
        let page = Page::default();
        let settings = json!({"showHomeCategories":true,"lastFeedCategory":"music"});
        let saved = tabs(&page, &Route::root("home"), &settings, false);
        assert_eq!(saved.iter().find(|b| b.active).unwrap().label, "音乐");
        let route = Route::new("home", json!({"category":"popular"}));
        let explicit = tabs(&page, &route, &settings, false);
        assert_eq!(explicit.iter().find(|b| b.active).unwrap().label, "热门");
        let span = weekly_span("每周必看第 371 期 05.01-05.07");
        assert_eq!(summary(&span, 12), "05.01 - 05.07 · 共 12 个视频");
        assert_eq!(summary("", 0), "");
        assert_eq!(summary("", 3), "共 3 个视频");
    }

    #[test]
    fn native_summary_fields_survive_the_tile_menu() {
        let params = json!({
            "videoId":"BV123", "partId":"42",
            "tile":{"aid":200,"creator":"音乐现场","authorId":"10001","playCount":1257000,
                    "durationMs":3901000, "editorialNote":"短评"}
        });
        let card = Card {
            title: "晴天 · 现场版".into(),
            meta: "display fallback".into(),
            cover: "proxy-url".into(),
            badge: "1:05:01".into(),
            action: Action::Go(Route::new("detail", params.clone())),
        };
        let caption = Caption::from_card(&Route::root("ranking"), &card, &params["tile"]);
        assert_eq!(caption.height(390.0), 16.796875);
        assert_eq!(caption.height(1138.0), 18.1875);
        let empty = Caption::from_card(&Route::root("ranking"), &card, &json!({})).height(390.0);
        assert_eq!(empty, 0.0);
        assert_eq!(caption.mid, Some(10001));
        assert_eq!(caption.author, "音乐现场");
        assert_eq!(
            caption.plays.map(count_label).as_deref(),
            Some("125.7万播放")
        );
        assert!(caption.meta.is_empty());
        assert_eq!(count_label(10000), "1.0万播放");
        assert_eq!(count_label(12500), "1.3万播放");
        assert_eq!(count_label(100000000), "1.0亿播放");
        assert_eq!(duration_ms(&card.badge), 3901000);
        assert_eq!(duration(&card, &params["tile"], true), "65:01");
        let anchor = Rect::from_xywh(340.0, 53.796875, 44.0, 44.0);
        let Action::Run("ui.tile", menu) = menu_action(&card, &params, anchor) else {
            panic!()
        };
        assert_eq!(menu["authorId"], "10001");
        assert_eq!(menu["partId"], "42");
        assert_eq!(menu["bvid"], "BV123");
        assert_eq!(menu["durationMs"], 3901000);
        assert_eq!(menu["anchorRect"]["right"].as_f64(), Some(384.0));
    }

    #[test]
    fn placeholders_round_to_full_rows_and_match_caption_heights() {
        assert_eq!(placeholder_count(2, 6), 6);
        assert_eq!(placeholder_count(4, 6), 8);
        assert_eq!(placeholder_count(5, 8), 10);
        assert_eq!(placeholder_count(5, 6), 10);
        assert_eq!(placeholder_count(4, 8), 8);
        let mobile_normal = placeholder_caption_height(390.0, false);
        let mobile_rank = placeholder_caption_height(390.0, true);
        let desktop_normal = placeholder_caption_height(1280.0, false);
        let desktop_rank = placeholder_caption_height(1280.0, true);
        assert!((52.0..=60.0).contains(&mobile_normal));
        assert!((82.0..=94.0).contains(&mobile_rank));
        assert!((54.0..=62.0).contains(&desktop_normal));
        assert!((86.0..=96.0).contains(&desktop_rank));
        assert_eq!(weekly_picker_height(1280.0), 40.0);
        assert!((weekly_picker_height(390.0) - 64.3).abs() < 0.5);
    }
}
