//! Scope-managed native media stage & high-frequency timeline surface adapter
//! (`__lim_stage_surface`) closing Wave 3.2 deferred item `A1`.
//!
//! Architecture invariants:
//! - Video / poster frames render directly via `DrawOp::Image { image: ImageSource::Slot(...) }`
//!   with `transform: Prop::Slot(Matrix)` and `paint: Reactive(color_rev_slot)`:
//!   **zero `PictureRecorder` allocations ever** on video frames or fullscreen flights.
//! - Danmaku / live-chat / controller-overlays and subtitle cues live on decoupled
//!   native layers whose signatures exclude `moving` rect, `radius`, and `bars_alpha`:
//!   during a paused 320 ms fullscreen transition or controls fade, **`picture_record_count`
//!   delta is strictly `+0`**.
//! - Playback timeline (`playedMatrixSlot`, `bufferedMatrixSlot`, `thumbMatrixSlot`,
//!   and second-granular `timeLabelNode`) updates purely via native slots in `sync_slots`
//!   with **zero QuickJS re-entry, zero JSON serialization, zero layout pass, and zero plan compile**.

#![forbid(unsafe_code)]

use std::{
    cell::{Cell, RefCell},
    collections::HashMap,
    rc::Rc,
};

use anyhow::Result;
use lim_rquickjs::{
    BindingError, EngineHandle,
    rquickjs::{self, Ctx, Exception, Function, Object, Value as JsValue},
};
use lim_ui_core::{
    BoundsPolicy, ClipScope, DrawOp, HitMode, ImageSource, NativeDraw, NodeId, NodeShape, Prop,
    Reactive, Slot, UiEngine, VisualSpec,
    skia_safe::{
        self as sk, Color, RRect, Rect,
        textlayout::{
            FontCollection, Paragraph, ParagraphBuilder, ParagraphStyle, TextAlign, TextStyle,
        },
    },
};
use serde_json::Value as JsonValue;

use crate::{live_chat::LiveChat, tracks::Tracks};

pub(crate) const FONT_FAMILIES: &[&str] = &["Noto Sans CJK SC", "Noto Sans", "sans-serif"];

fn fill_paint(color: Color) -> sk::Paint {
    let mut p = sk::Paint::default();
    p.set_color(color).set_anti_alias(true);
    p
}

fn crop_rect(w: f32, h: f32, img: &sk::Image, contain: bool) -> Rect {
    let (iw, ih) = (img.width().max(1) as f32, img.height().max(1) as f32);
    let scale = if contain {
        (w / iw).min(h / ih)
    } else {
        (w / iw).max(h / ih)
    };
    Rect::from_xywh(
        (w - iw * scale) * 0.5,
        (h - ih * scale) * 0.5,
        iw * scale,
        ih * scale,
    )
}

fn rect_to_unit_matrix(dst: Rect, mirror: bool, stage_x: f32, stage_w: f32) -> sk::Matrix {
    if dst.is_empty()
        || !dst.left.is_finite()
        || !dst.top.is_finite()
        || !dst.right.is_finite()
        || !dst.bottom.is_finite()
    {
        return sk::Matrix::scale((0.0, 0.0));
    }
    let unit = sk::Matrix::new_all(
        dst.width(),
        0.0,
        dst.left,
        0.0,
        dst.height(),
        dst.top,
        0.0,
        0.0,
        1.0,
    );
    if !mirror {
        return unit;
    }
    let flip = sk::Matrix::new_all(-1.0, 0.0, stage_x * 2.0 + stage_w, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0);
    sk::Matrix::concat(&flip, &unit)
}

/// Builds a lightweight single-style SkParagraph for native stage danmaku / subtitle cues.
pub(crate) fn stage_paragraph(
    fonts: &FontCollection,
    text: &str,
    size: f32,
    bold: bool,
    color: Color,
    lines: usize,
    center: bool,
) -> Paragraph {
    let mut style = ParagraphStyle::new();
    if lines > 0 {
        style.set_max_lines(lines);
        style.set_ellipsis("…");
    }
    if center {
        style.set_text_align(TextAlign::Center);
    }
    let mut ts = TextStyle::new();
    ts.set_font_families(FONT_FAMILIES)
        .set_font_size(size)
        .set_color(color);
    if bold {
        ts.set_font_style(sk::FontStyle::bold());
    }
    style.set_text_style(&ts);
    let mut builder = ParagraphBuilder::new(&style, fonts);
    builder.add_text(text);
    builder.build()
}

#[derive(Clone, Default)]
struct CachedPictureDraw(Rc<RefCell<Option<sk::Picture>>>);

impl CachedPictureDraw {
    fn set(&self, pic: Option<sk::Picture>) {
        *self.0.borrow_mut() = pic;
    }
}

impl NativeDraw for CachedPictureDraw {
    fn draw(&self, canvas: &sk::Canvas) {
        if let Some(pic) = self.0.borrow().as_ref() {
            canvas.draw_picture(pic, None, None);
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum StageAspect {
    Fit,
    Fill,
    Ratio16x9,
    Ratio4x3,
}

impl StageAspect {
    fn parse(raw: &str) -> Self {
        match raw {
            "fill" => Self::Fill,
            "16:9" => Self::Ratio16x9,
            "4:3" => Self::Ratio4x3,
            _ => Self::Fit,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
struct DanmakuSignature {
    danmaku_size: u32,
    danmaku: Vec<(String, u32, u32, u32)>,
    overlays: Vec<JsonValue>,
    live_paused_overlay: bool,
    reduced: bool,
}

#[derive(Clone, Debug, PartialEq)]
struct SubtitleSignature {
    cue: String,
}

#[derive(Clone, Copy, Debug, Default)]
struct StageFlightSyncSlots {
    flight_clip_rect: Option<Slot<[f32; 4]>>,
    flight_clip_radius: Option<Slot<f32>>,
    top_scrim_matrix: Option<Slot<sk::Matrix>>,
    bottom_scrim_matrix: Option<Slot<sk::Matrix>>,
    top_start_shift: Option<Slot<sk::Matrix>>,
    top_end_shift: Option<Slot<sk::Matrix>>,
    bottom_start_shift: Option<Slot<sk::Matrix>>,
    bottom_end_shift: Option<Slot<sk::Matrix>>,
    left_center_shift: Option<Slot<sk::Matrix>>,
    spinner_shift: Option<Slot<sk::Matrix>>,
    title_clip_rect: Option<Slot<[f32; 4]>>,
}

fn mix_f32(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

fn estimate_flight_progress(start: [f32; 4], current: [f32; 4], target: [f32; 4]) -> f32 {
    let mut best_span = 0.0_f32;
    let mut best_p = 1.0_f32;
    for ((&s, &c), &t) in start.iter().zip(current.iter()).zip(target.iter()) {
        let span = (t - s).abs();
        if span > best_span {
            best_span = span;
            best_p = ((c - s) / (t - s)).clamp(0.0, 1.0);
        }
    }
    if best_span < 0.5 { 1.0 } else { best_p }
}

struct StageBinding {
    clip_node: NodeId,
    video_node: NodeId,
    danmaku_node: NodeId,
    subtitle_node: NodeId,
    gesture_node: NodeId,
    stage_rect_slot: Slot<[f32; 4]>,
    stage_radius_slot: Slot<f32>,
    frame_slot: Slot<Option<sk::Image>>,
    video_matrix_slot: Slot<sk::Matrix>,
    color_rev_slot: Slot<f32>,
    danmaku_matrix_slot: Slot<sk::Matrix>,
    subtitle_matrix_slot: Slot<sk::Matrix>,
    bars_alpha_slot: Slot<f32>,
    flight_slots: StageFlightSyncSlots,
    from_safe: [f32; 4],
    to_safe: [f32; 4],
    stage_top_inset: f32,
    bottom_base_inset: f32,
    poster_asset: String,
    resolved_poster: Option<sk::Image>,
    top_scrim_height: f32,
    bottom_scrim_height: f32,
    top_right_tools_width: f32,
    top_left_reserve_width: f32,
    last_title_clip_rect: [f32; 4],
    color_matrix_state: Rc<RefCell<Option<[f32; 20]>>>,
    brightness_state: Rc<RefCell<f32>>,
    color_rev: f32,
    danmaku_draw: CachedPictureDraw,
    subtitle_draw: CachedPictureDraw,
    danmaku_sig: Option<DanmakuSignature>,
    danmaku_canvas: [f32; 2],
    subtitle_sig: Option<SubtitleSignature>,
    subtitle_base_w: f32,
    subtitle_text_h: f32,
    resting_rect: [f32; 4],
    resting_radius: f32,
    aspect: StageAspect,
    mirror: bool,
    active: bool,
    audio_only: bool,
    last_frame_id: Option<u32>,
    last_video_matrix: sk::Matrix,
    last_danmaku_matrix: sk::Matrix,
    last_subtitle_matrix: sk::Matrix,
    last_rect: [f32; 4],
    last_radius: f32,
    last_flight_active: bool,
    flight_start_rect: Option<[f32; 4]>,
    last_safe_delta: [f32; 4],
}

fn clock_seconds(total_secs: u64) -> String {
    if total_secs >= 3600 {
        format!(
            "{}:{:02}:{:02}",
            total_secs / 3600,
            (total_secs / 60) % 60,
            total_secs % 60
        )
    } else {
        format!("{}:{:02}", total_secs / 60, total_secs % 60)
    }
}

#[derive(Clone, Copy, PartialEq)]
struct TimeLabelFormat {
    width: f32,
    height: f32,
    font_size: f32,
    total_seconds: Option<u64>,
    pip: bool,
}

impl TimeLabelFormat {
    fn layout(self, fonts: &FontCollection, second: u64) -> Paragraph {
        let mut style = ParagraphStyle::new();
        style.set_max_lines(1);
        style.set_ellipsis("…");
        style.set_text_align(TextAlign::Left);
        let mut builder = ParagraphBuilder::new(&style, fonts);
        let mut primary = TextStyle::new();
        primary
            .set_font_families(FONT_FAMILIES)
            .set_font_size(self.font_size)
            .set_font_style(sk::FontStyle::new(
                sk::font_style::Weight::MEDIUM,
                sk::font_style::Width::NORMAL,
                sk::font_style::Slant::Upright,
            ))
            .set_color(Color::from_argb(224, 248, 250, 252));
        builder.push_style(&primary);
        builder.add_text(clock_seconds(second));
        builder.pop();
        if let Some(total) = self.total_seconds {
            let mut secondary = primary;
            secondary.set_color(Color::from_argb(
                if self.pip { 224 } else { 158 },
                248,
                250,
                252,
            ));
            builder.push_style(&secondary);
            builder.add_text(format!(" / {}", clock_seconds(total)));
            builder.pop();
        }
        let mut para = builder.build();
        para.layout(self.width.max(1.0));
        para
    }
}

struct TimeLabelDraw {
    fonts: FontCollection,
    format: RefCell<TimeLabelFormat>,
    second: Cell<u64>,
    paragraph: RefCell<Paragraph>,
}

impl TimeLabelDraw {
    fn new(fonts: FontCollection, format: TimeLabelFormat, second: u64) -> Self {
        let paragraph = format.layout(&fonts, second);
        Self {
            fonts,
            format: RefCell::new(format),
            second: Cell::new(second),
            paragraph: RefCell::new(paragraph),
        }
    }

    fn update(&self, format: TimeLabelFormat, second: u64) -> bool {
        let format_changed = {
            let mut cur = self.format.borrow_mut();
            if *cur != format {
                *cur = format;
                true
            } else {
                false
            }
        };
        let second_changed = self.second.replace(second) != second;
        if format_changed || second_changed {
            *self.paragraph.borrow_mut() = format.layout(&self.fonts, second);
            return true;
        }
        false
    }
}

impl NativeDraw for TimeLabelDraw {
    fn draw(&self, canvas: &sk::Canvas) {
        let para = self.paragraph.borrow();
        let h = self.format.borrow().height;
        para.paint(canvas, (0.0, ((h - para.height()) * 0.5).max(0.0)));
    }
}

struct TimelineBinding {
    played_node: NodeId,
    buffered_node: NodeId,
    thumb_node: NodeId,
    time_label_node: NodeId,
    played_matrix_slot: Slot<sk::Matrix>,
    buffered_matrix_slot: Slot<sk::Matrix>,
    thumb_matrix_slot: Slot<sk::Matrix>,
    track_matrix_slot: Option<Slot<sk::Matrix>>,
    last_track_matrix: sk::Matrix,
    time_draw: Rc<TimeLabelDraw>,
    track_width: f32,
    thumb_size: f32,
    label_width: f32,
    label_height: f32,
    font_size: f32,
    show_total: bool,
    pip: bool,
    duration_ms: u64,
    last_played_ratio: f32,
    last_buffered_ratio: f32,
}

/// Host snapshot fed into `StageSurfaceStore::sync_stage` each `sync_slots` pass.
pub(crate) struct StageSyncInput<'a> {
    pub fonts: &'a FontCollection,
    pub settings: &'a JsonValue,
    pub stage_active: bool,
    pub video_ready: bool,
    pub live: bool,
    pub paused: bool,
    pub audio_only: bool,
    pub position_ms: u64,
    pub reduced: bool,
    pub frame: Option<&'a sk::Image>,
    pub poster: Option<&'a sk::Image>,
    pub aspect: &'a str,
    pub mirror: bool,
    pub brightness: f32,
    pub color_matrix: Option<[f32; 20]>,
    pub flight_rect: Option<[f32; 4]>,
    pub flight_radius: Option<f32>,
    pub flight_progress: Option<f32>,
    pub tracks: &'a Tracks,
    pub live_chat: &'a LiveChat,
    pub controller_overlays: Vec<JsonValue>,
    pub show_live_danmaku: bool,
}

/// Owner-thread store of mounted TS `StageSurface` and `TimelineBinding` instances.
#[derive(Default)]
pub(crate) struct StageSurfaceStore {
    fonts: Option<FontCollection>,
    stages: HashMap<u32, StageBinding>,
    timelines: HashMap<u32, TimelineBinding>,
    next_id: u32,
    picture_records: usize,
    scrub_override_ms: Option<u64>,
    last_flight_rect: Option<[f32; 4]>,
    cached_danmaku: Option<(DanmakuSignature, [f32; 2], Option<sk::Picture>)>,
    cached_subtitle: Option<(SubtitleSignature, f32, f32, Option<sk::Picture>)>,
}

impl StageSurfaceStore {
    fn font_collection(&mut self) -> FontCollection {
        if let Some(fonts) = &self.fonts {
            return fonts.clone();
        }
        let mut fonts = FontCollection::new();
        fonts.set_default_font_manager(sk::FontMgr::new(), None);
        crate::script::install_linux_sans_serif_alias_on(&mut fonts);
        self.fonts = Some(fonts.clone());
        fonts
    }
    #[cfg_attr(not(test), allow(dead_code))]
    #[must_use]
    pub(crate) fn len(&self) -> usize {
        self.stages.len()
    }

    #[cfg_attr(not(test), allow(dead_code))]
    #[must_use]
    pub(crate) fn timeline_len(&self) -> usize {
        self.timelines.len()
    }

    #[must_use]
    pub(crate) fn is_empty(&self) -> bool {
        self.stages.is_empty() && self.timelines.is_empty()
    }

    #[cfg_attr(not(test), allow(dead_code))]
    #[must_use]
    pub(crate) fn picture_record_count(&self) -> usize {
        self.picture_records
    }

    #[cfg_attr(not(test), allow(dead_code))]
    pub(crate) fn clear_bindings(&mut self) {
        self.stages.clear();
        self.timelines.clear();
        self.scrub_override_ms = None;
        self.last_flight_rect = None;
        self.clear_media_caches();
    }

    pub(crate) fn clear_media_caches(&mut self) {
        self.cached_danmaku = None;
        self.cached_subtitle = None;
    }

    pub(crate) fn set_scrub_override(&mut self, ms: Option<u64>) {
        self.scrub_override_ms = ms;
    }

    #[allow(dead_code)]
    #[must_use]
    pub(crate) fn last_flight_rect(&self) -> Option<[f32; 4]> {
        self.last_flight_rect
    }

    /// Returns the most recently mounted live stage gesture `NodeId`, if any.
    #[must_use]
    pub(crate) fn active_gesture_node(&self, engine: &UiEngine) -> Option<NodeId> {
        self.stages
            .iter()
            .max_by_key(|(id, _)| **id)
            .map(|(_, b)| b.gesture_node)
            .filter(|&node| engine.contains_node(node))
    }

    /// Returns the most recently mounted stage's opaque `posterAsset` key, if any,
    /// so the host can resolve a decoded `sk::Image` for zero-seam native poster rendering.
    #[allow(dead_code)]
    #[must_use]
    pub(crate) fn active_poster_asset(&self) -> Option<&str> {
        self.stages
            .iter()
            .max_by_key(|(id, _)| **id)
            .map(|(_, b)| b.poster_asset.as_str())
            .filter(|k| !k.is_empty())
    }

    /// Binds a host-decoded poster `sk::Image` to every mounted stage whose `poster_asset`
    /// matches `asset_key`, keeping poster frames inside `video_node` + `flight_rect`.
    #[allow(dead_code)]
    pub(crate) fn set_resolved_poster(&mut self, asset_key: &str, image: Option<sk::Image>) {
        for binding in self.stages.values_mut() {
            if binding.poster_asset == asset_key {
                binding.resolved_poster = image.clone();
            }
        }
    }

    /// Returns the most recently mounted resting stage rectangle `[x, y, w, h]`
    /// mapped into viewport coordinates via `SpatialSnapshot`. Returns `None` if
    /// spatial mapping fails (never returns local resting coordinates as window coords).
    #[must_use]
    pub(crate) fn active_stage_rect(
        &self,
        engine: &mut UiEngine,
        viewport: lim_ui_core::ViewportId,
    ) -> Option<[f32; 4]> {
        let (_, b) = self
            .stages
            .iter()
            .max_by_key(|(id, _)| **id)
            .filter(|(_, b)| engine.contains_node(b.clip_node) && b.resting_rect[2] > 0.0)?;
        let [rx, ry, rw, rh] = b.resting_rect;
        let snap = engine.spatial_snapshot(viewport).ok()?;
        let mapped = snap
            .map_rect(Some(b.clip_node), None, Rect::from_xywh(rx, ry, rw, rh))
            .ok()?;
        if !mapped.is_finite() || mapped.width() <= 0.0 || mapped.height() <= 0.0 {
            return None;
        }
        Some([mapped.left, mapped.top, mapped.width(), mapped.height()])
    }

    /// Synchronizes video/poster image slot, fullscreen rect/radius clip, color matrix,
    /// decoupled danmaku canvas, and decoupled subtitle canvas with zero per-frame JS re-entry.
    pub(crate) fn sync_stage(
        &mut self,
        engine: &mut UiEngine,
        viewport: lim_ui_core::ViewportId,
        input: StageSyncInput<'_>,
    ) -> Result<bool> {
        self.last_flight_rect = input.flight_rect;
        if self.stages.is_empty() {
            return Ok(false);
        }
        let mut dirty = false;
        let aspect_override = StageAspect::parse(input.aspect);
        let subtitle_cue = input.tracks.subtitle(input.position_ms);
        let mut active_flight_widths: Option<(f32, f32, f32)> = None;

        for binding in self.stages.values_mut() {
            if !engine.contains_node(binding.clip_node)
                || !engine.contains_node(binding.video_node)
            {
                continue;
            }
            let flight_active = input.flight_rect.is_some();
            let rect = if let Some([fx, fy, fw, fh]) = input.flight_rect {
                let origin = engine
                    .spatial_snapshot(viewport)
                    .ok()
                    .and_then(|snap| {
                        snap.map_point(Some(binding.clip_node), None, sk::Point::new(0.0, 0.0))
                            .ok()
                    })
                    .unwrap_or_else(|| sk::Point::new(0.0, binding.stage_top_inset));
                [fx - origin.x, fy - origin.y, fw, fh]
            } else {
                binding.resting_rect
            };
            let radius = input.flight_radius.unwrap_or(binding.resting_radius).max(0.0);
            let [sx, sy, sw, sh] = rect;
            if sw <= 0.0 || sh <= 0.0 {
                continue;
            }

            if flight_active {
                if !binding.last_flight_active || binding.flight_start_rect.is_none() {
                    binding.flight_start_rect = Some(rect);
                }
            } else {
                binding.flight_start_rect = None;
            }

            let flight_p = if flight_active {
                input
                    .flight_progress
                    .filter(|p| p.is_finite())
                    .map(|p| p.clamp(0.0, 1.0))
                    .unwrap_or_else(|| {
                        binding
                            .flight_start_rect
                            .map_or(1.0, |start| estimate_flight_progress(start, rect, binding.resting_rect))
                    })
            } else {
                1.0
            };

            let (safe_dt, safe_dr, safe_db, safe_dl) = if flight_active {
                let cur_t = mix_f32(binding.from_safe[0], binding.to_safe[0], flight_p);
                let cur_r = mix_f32(binding.from_safe[1], binding.to_safe[1], flight_p);
                let eff_from_b = binding.from_safe[2].max(binding.bottom_base_inset);
                let eff_to_b = binding.to_safe[2].max(binding.bottom_base_inset);
                let cur_b = mix_f32(eff_from_b, eff_to_b, flight_p);
                let cur_l = mix_f32(binding.from_safe[3], binding.to_safe[3], flight_p);
                (
                    cur_t - binding.to_safe[0],
                    cur_r - binding.to_safe[1],
                    cur_b - eff_to_b,
                    cur_l - binding.to_safe[3],
                )
            } else {
                (0.0, 0.0, 0.0, 0.0)
            };
            let safe_delta = [safe_dt, safe_dr, safe_db, safe_dl];
            let safe_delta_changed = binding
                .last_safe_delta
                .iter()
                .zip(safe_delta.iter())
                .any(|(a, b)| (a - b).abs() > 1e-4);

            let rect_changed = binding.last_rect != rect;
            let radius_changed = (binding.last_radius - radius).abs() > 1e-4;
            let flight_state_changed = binding.last_flight_active != flight_active;
            if rect_changed {
                binding.last_rect = rect;
                engine.set_slot(binding.stage_rect_slot, rect)?;
                dirty = true;
            }
            if radius_changed {
                binding.last_radius = radius;
                engine.set_slot(binding.stage_radius_slot, radius)?;
                dirty = true;
            }
            if flight_active {
                let rw = binding.resting_rect[2].max(1.0);
                active_flight_widths = Some((sw, rw, safe_dl + safe_dr));
            }
            if rect_changed || radius_changed || flight_state_changed || safe_delta_changed {
                binding.last_flight_active = flight_active;
                binding.last_safe_delta = safe_delta;
                let fs = binding.flight_slots;
                if let Some(slot) = fs.flight_clip_rect {
                    engine.set_slot(slot, rect)?;
                    dirty = true;
                }
                if let Some(slot) = fs.flight_clip_radius {
                    engine.set_slot(slot, radius)?;
                    dirty = true;
                }
                if flight_active {
                    let [rx, ry, rw, rh] = binding.resting_rect;
                    let sx_w = if rw > 0.0 { (sw / rw).max(0.0001) } else { 1.0 };
                    let dx_start = sx - rx;
                    let dx_end = (sx + sw) - (rx + rw);
                    let dy_top = sy - ry;
                    let dy_bottom = (sy + sh) - (ry + rh);
                    let dy_center = (sy + sh * 0.5) - (ry + rh * 0.5);
                    if let Some(slot) = fs.top_scrim_matrix {
                        let sy_top = if binding.top_scrim_height > 0.0 {
                            let target_h = (binding.top_scrim_height + safe_dt).clamp(1.0, sh);
                            (target_h / binding.top_scrim_height).clamp(0.0001, 4.0)
                        } else {
                            1.0
                        };
                        let mut m = sk::Matrix::new_identity();
                        m.set_scale_translate((sx_w, sy_top), (dx_start, dy_top));
                        engine.set_slot(slot, m)?;
                        dirty = true;
                    }
                    if let Some(slot) = fs.bottom_scrim_matrix {
                        let sy_bot = if binding.bottom_scrim_height > 0.0 {
                            let target_h = (binding.bottom_scrim_height + safe_db).clamp(1.0, sh);
                            (target_h / binding.bottom_scrim_height).clamp(0.0001, 4.0)
                        } else {
                            1.0
                        };
                        let bot_ty = dy_bottom + binding.bottom_scrim_height * (1.0 - sy_bot);
                        let mut m = sk::Matrix::new_identity();
                        m.set_scale_translate((sx_w, sy_bot), (dx_start, bot_ty));
                        engine.set_slot(slot, m)?;
                        dirty = true;
                    }
                    let rest_spinner_cx = rx + rw * 0.5;
                    let rest_spinner_cy = ry + (rh * 0.10).clamp(12.0, 40.0);
                    let flight_spinner_cx = sx + sw * 0.5;
                    let flight_spinner_cy = sy + (sh * 0.10).clamp(12.0, 40.0);
                    for (slot, shift) in [
                        (fs.top_start_shift, (dx_start + safe_dl, dy_top + safe_dt)),
                        (fs.top_end_shift, (dx_end - safe_dr, dy_top + safe_dt)),
                        (fs.bottom_start_shift, (dx_start + safe_dl, dy_bottom - safe_db)),
                        (fs.bottom_end_shift, (dx_end - safe_dr, dy_bottom - safe_db)),
                        (fs.left_center_shift, (dx_start + safe_dl, dy_center)),
                        (
                            fs.spinner_shift,
                            (
                                flight_spinner_cx - rest_spinner_cx,
                                flight_spinner_cy - rest_spinner_cy,
                            ),
                        ),
                    ] {
                        if let Some(slot) = slot {
                            engine.set_slot(slot, sk::Matrix::translate(shift))?;
                            dirty = true;
                        }
                    }
                } else {
                    let id = sk::Matrix::new_identity();
                    for slot in [
                        fs.top_scrim_matrix,
                        fs.bottom_scrim_matrix,
                        fs.top_start_shift,
                        fs.top_end_shift,
                        fs.bottom_start_shift,
                        fs.bottom_end_shift,
                        fs.left_center_shift,
                        fs.spinner_shift,
                    ]
                    .into_iter()
                    .flatten()
                    {
                        engine.set_slot(slot, id)?;
                        dirty = true;
                    }
                }
            }
            if let Some(slot) = binding.flight_slots.title_clip_rect {
                let active_w = if flight_active {
                    sw
                } else {
                    binding.resting_rect[2]
                };
                let avail = (active_w
                    - binding.top_left_reserve_width
                    - binding.top_right_tools_width
                    - safe_dl
                    - safe_dr)
                    .max(0.0);
                let next_clip = [0.0, 0.0, avail, 64.0];
                if binding.last_title_clip_rect != next_clip {
                    binding.last_title_clip_rect = next_clip;
                    engine.set_slot(slot, next_clip)?;
                    dirty = true;
                }
            }

            let effective_active = input.stage_active && binding.active;
            let effective_brightness = if effective_active && input.brightness.is_finite() {
                input.brightness.clamp(0.0, 1.0)
            } else {
                1.0
            };

            // 1) Color matrix & brightness dim overlay update (bumps reactive paint slot only when changed).
            let color_changed = {
                let mut cur = binding.color_matrix_state.borrow_mut();
                let next_cm = if effective_active {
                    input.color_matrix
                } else {
                    None
                };
                if *cur != next_cm {
                    *cur = next_cm;
                    true
                } else {
                    false
                }
            };
            let brightness_changed = {
                let mut cur = binding.brightness_state.borrow_mut();
                if (*cur - effective_brightness).abs() > 1e-4 {
                    *cur = effective_brightness;
                    true
                } else {
                    false
                }
            };
            if color_changed || brightness_changed {
                binding.color_rev += 1.0;
                engine.set_slot(binding.color_rev_slot, binding.color_rev)?;
                dirty = true;
            }

            // 2) Video / Poster frame slot (ZERO PictureRecorder!):
            // Both live video frames and poster artwork (including `!video_ready` and `audio_only`)
            // render in `video_node` + `flight_rect` so fullscreen flights never snap or show black frames.
            let effective_audio_only = input.audio_only || binding.audio_only;
            let is_live_frame =
                effective_active && !effective_audio_only && input.video_ready && input.frame.is_some();
            let active_image = if is_live_frame {
                input.frame
            } else if effective_active {
                input.poster.or(binding.resolved_poster.as_ref())
            } else {
                binding.resolved_poster.as_ref()
            };
            let next_frame_id = active_image.map(sk::Image::unique_id);
            if binding.last_frame_id != next_frame_id {
                binding.last_frame_id = next_frame_id;
                engine.set_slot(binding.frame_slot, active_image.cloned())?;
                dirty = true;
            }

            let video_matrix = if let Some(img) = active_image {
                let effective_aspect = if is_live_frame {
                    aspect_override
                } else {
                    StageAspect::Fit
                };
                let dst = match effective_aspect {
                    StageAspect::Fit => crop_rect(sw, sh, img, true),
                    StageAspect::Fill => crop_rect(sw, sh, img, false),
                    StageAspect::Ratio16x9 | StageAspect::Ratio4x3 => {
                        let ratio = if effective_aspect == StageAspect::Ratio16x9 {
                            16.0 / 9.0
                        } else {
                            4.0 / 3.0
                        };
                        let width = sw.min(sh * ratio);
                        let height = width / ratio;
                        Rect::from_xywh((sw - width) * 0.5, (sh - height) * 0.5, width, height)
                    }
                }
                .with_offset((sx, sy));
                let mirror = is_live_frame && (input.mirror || binding.mirror);
                rect_to_unit_matrix(dst, mirror, sx, sw)
            } else {
                sk::Matrix::scale((0.0, 0.0))
            };
            if binding.last_video_matrix != video_matrix {
                binding.last_video_matrix = video_matrix;
                engine.set_slot(binding.video_matrix_slot, video_matrix)?;
                dirty = true;
            }

            // 3) Decoupled danmaku / live-chat / controller overlays layer.
            // Store-level cache preserves vector sk::Picture across fullscreen Show remounts
            // so fullscreen enter / flight / settle / exit incur strictly +0 PictureRecorder!
            let base_w = binding.resting_rect[2].max(1.0);
            let base_h = binding.resting_rect[3].max(1.0);

            if engine.contains_node(binding.danmaku_node) {
                if !effective_active {
                    if binding.danmaku_sig.is_some() {
                        binding.danmaku_draw.set(None);
                        binding.danmaku_sig = None;
                        engine.invalidate_node_visual(binding.danmaku_node, false)?;
                        dirty = true;
                    }
                } else {
                    let live_moving = input.live
                        && !input.paused
                        && input.show_live_danmaku
                        && input.live_chat.is_enabled();
                    let danmaku_rows = if input.live {
                        Vec::new()
                    } else {
                        input.tracks.danmaku(input.position_ms)
                    };
                    let has_danmaku_content = !danmaku_rows.is_empty()
                        || !input.controller_overlays.is_empty()
                        || (input.live && input.show_live_danmaku && input.live_chat.is_enabled());
                    let sig = (!live_moving).then(|| DanmakuSignature {
                        danmaku_size: input.tracks.danmaku_font_size().to_bits(),
                        danmaku: danmaku_rows
                            .iter()
                            .map(|(text, x, y, argb)| (text.clone(), x.to_bits(), y.to_bits(), *argb))
                            .collect(),
                        overlays: input.controller_overlays.clone(),
                        live_paused_overlay: input.live
                            && input.show_live_danmaku
                            && input.live_chat.is_enabled(),
                        reduced: input.reduced,
                    });
                    let need_update = match (&sig, &binding.danmaku_sig) {
                        (Some(next), Some(prev)) if next == prev => false,
                        _ => true,
                    };
                    if need_update {
                        if !has_danmaku_content {
                            binding.danmaku_draw.set(None);
                            binding.danmaku_canvas = [base_w, base_h];
                            if let Some(s) = sig.clone() {
                                self.cached_danmaku = Some((s, [base_w, base_h], None));
                            }
                        } else if let Some(s) = &sig
                            && let Some((cached_sig, cached_dim, cached_pic)) = &self.cached_danmaku
                            && cached_sig == s
                        {
                            binding.danmaku_draw.set(cached_pic.clone());
                            binding.danmaku_canvas = *cached_dim;
                        } else {
                            let mut recorder = sk::PictureRecorder::new();
                            let c = recorder.begin_recording(Rect::from_wh(base_w, base_h), false);
                            if input.live && input.show_live_danmaku {
                                input.live_chat.paint(
                                    c,
                                    input.fonts,
                                    base_w,
                                    base_h,
                                    input.settings,
                                    input.paused,
                                    input.reduced,
                                );
                            }
                            for (text, x, y, argb) in &danmaku_rows {
                                let mut para = stage_paragraph(
                                    input.fonts,
                                    text,
                                    input.tracks.danmaku_font_size(),
                                    true,
                                    Color::from(*argb),
                                    1,
                                    false,
                                );
                                para.layout(16384.0);
                                let at = (
                                    *x * base_w - para.longest_line() * 0.5,
                                    *y * base_h - para.height() * 0.5,
                                );
                                para.paint(c, at);
                            }
                            for overlay in &input.controller_overlays {
                                let text = overlay["text"].as_str().unwrap_or_default();
                                if text.is_empty() {
                                    continue;
                                }
                                let color = overlay["color"].as_u64().unwrap_or(0xffffffff) as u32;
                                let at = |key: &str, default: f32| {
                                    overlay[key]
                                        .as_f64()
                                        .map(|f| f as f32)
                                        .unwrap_or(default)
                                        .clamp(0.0, 1.0)
                                };
                                let width = (base_w * 0.92).ceil();
                                let mut para = stage_paragraph(
                                    input.fonts,
                                    text,
                                    (base_w / 45.0).clamp(14.0, 24.0),
                                    true,
                                    Color::from(color),
                                    3,
                                    true,
                                );
                                para.layout(width);
                                let height = para.height();
                                let size = (para.longest_line() + 14.0).min(base_w);
                                let ox = (at("x", 0.5) * base_w)
                                    .clamp(size * 0.5, (base_w - size * 0.5).max(size * 0.5));
                                let oy = (at("y", 0.72) * base_h - height * 0.5)
                                    .clamp(0.0, (base_h - height).max(0.0));
                                if overlay["kind"] != "danmaku" {
                                    c.draw_round_rect(
                                        Rect::from_xywh(ox - size * 0.5, oy - 2.0, size, height + 4.0),
                                        4.0,
                                        4.0,
                                        &fill_paint(Color::from(0x99000000)),
                                    );
                                }
                                para.paint(c, (ox - width * 0.5, oy));
                            }
                            let pic = recorder.finish_recording_as_picture(None);
                            binding.danmaku_draw.set(pic.clone());
                            binding.danmaku_canvas = [base_w, base_h];
                            self.picture_records += 1;
                            if let Some(s) = sig.clone() {
                                self.cached_danmaku = Some((s, [base_w, base_h], pic));
                            }
                        }
                        binding.danmaku_sig = sig;
                        engine.invalidate_node_visual(binding.danmaku_node, false)?;
                        dirty = true;
                    }
                }
                let [rec_w, rec_h] = [
                    binding.danmaku_canvas[0].max(1.0),
                    binding.danmaku_canvas[1].max(1.0),
                ];
                let overlay_matrix =
                    sk::Matrix::new_all(sw / rec_w, 0.0, sx, 0.0, sh / rec_h, sy, 0.0, 0.0, 1.0);
                if binding.last_danmaku_matrix != overlay_matrix {
                    binding.last_danmaku_matrix = overlay_matrix;
                    engine.set_slot(binding.danmaku_matrix_slot, overlay_matrix)?;
                    dirty = true;
                }
            }

            // 4) Decoupled subtitle cue layer: store-level vector SkPicture cache survives
            // fullscreen Show remounts with +0 PictureRecorder; scale/position via Matrix slot!
            if engine.contains_node(binding.subtitle_node) {
                let effective_cue = if effective_active {
                    subtitle_cue.clone()
                } else {
                    String::new()
                };
                let next_sub_sig = SubtitleSignature {
                    cue: effective_cue.clone(),
                };
                if binding.subtitle_sig.as_ref() != Some(&next_sub_sig) {
                    if effective_cue.is_empty() {
                        binding.subtitle_draw.set(None);
                        binding.subtitle_base_w = base_w;
                        binding.subtitle_text_h = 0.0;
                    } else if let Some((cached_sig, cached_w, cached_h, cached_pic)) =
                        &self.cached_subtitle
                        && cached_sig == &next_sub_sig
                    {
                        binding.subtitle_draw.set(cached_pic.clone());
                        binding.subtitle_base_w = *cached_w;
                        binding.subtitle_text_h = *cached_h;
                    } else {
                        let width = base_w * 0.91;
                        let mut para = stage_paragraph(
                            input.fonts,
                            &effective_cue,
                            (base_w / 43.0).clamp(15.0, 26.0),
                            true,
                            Color::WHITE,
                            0,
                            true,
                        );
                        para.layout(width.ceil());
                        let text_h = para.height();
                        let bw = (para.longest_line() + 16.0).min(base_w);
                        let mut recorder = sk::PictureRecorder::new();
                        let c = recorder.begin_recording(
                            Rect::from_xywh(0.0, -4.0, base_w, text_h + 8.0),
                            false,
                        );
                        c.draw_round_rect(
                            Rect::from_xywh((base_w - bw) * 0.5, -2.0, bw, text_h + 4.0),
                            5.0,
                            5.0,
                            &fill_paint(Color::from(0xa8000000)),
                        );
                        para.paint(c, ((base_w - width) * 0.5, 0.0));
                        let pic = recorder.finish_recording_as_picture(None);
                        binding.subtitle_draw.set(pic.clone());
                        binding.subtitle_base_w = base_w;
                        binding.subtitle_text_h = text_h;
                        self.picture_records += 1;
                        self.cached_subtitle = Some((next_sub_sig.clone(), base_w, text_h, pic));
                    }
                    binding.subtitle_sig = Some(next_sub_sig);
                    engine.invalidate_node_visual(binding.subtitle_node, false)?;
                    dirty = true;
                }
                let bars_alpha = engine
                    .get_slot(binding.bars_alpha_slot)
                    .ok()
                    .copied()
                    .unwrap_or(0.0)
                    .clamp(0.0, 1.0);
                let rec_sub_w = binding.subtitle_base_w.max(1.0);
                let sub_scale = (sw / rec_sub_w).clamp(0.65, 1.6);
                let scaled_w = rec_sub_w * sub_scale;
                let scaled_h = binding.subtitle_text_h * sub_scale;
                let low = sh * 0.06;
                let high = (sh * 0.22).clamp(42.0, 90.0);
                let lift = low + (high - low) * bars_alpha;
                let sub_y = sy + (sh - scaled_h - lift).max(0.0);
                let sub_x = sx + (sw - scaled_w) * 0.5;
                let sub_matrix = sk::Matrix::new_all(
                    sub_scale, 0.0, sub_x, 0.0, sub_scale, sub_y, 0.0, 0.0, 1.0,
                );
                if binding.last_subtitle_matrix != sub_matrix {
                    binding.last_subtitle_matrix = sub_matrix;
                    engine.set_slot(binding.subtitle_matrix_slot, sub_matrix)?;
                    dirty = true;
                }
            }
        }
        for tb in self.timelines.values_mut() {
            let target_track_mat = if let Some((flight_w, rest_w, safe_horiz_delta)) = active_flight_widths {
                let inset = (rest_w - tb.track_width).max(0.0);
                let avail = flight_w - inset - safe_horiz_delta;
                let sx = if tb.track_width > 1.0 && avail > 1.0 {
                    (avail / tb.track_width).max(0.0001)
                } else {
                    (flight_w / rest_w).max(0.0001)
                };
                sk::Matrix::scale((sx, 1.0))
            } else {
                sk::Matrix::new_identity()
            };
            if let Some(slot) = tb.track_matrix_slot
                && tb.last_track_matrix != target_track_mat
            {
                tb.last_track_matrix = target_track_mat;
                engine.set_slot(slot, target_track_mat)?;
                dirty = true;
            }
        }
        Ok(dirty)
    }

    /// Synchronizes high-frequency playback timeline slots and second-granular time label
    /// with ZERO QuickJS re-entry, ZERO layout pass, and ZERO plan compile.
    pub(crate) fn sync_timeline(
        &mut self,
        engine: &mut UiEngine,
        position_ms: u64,
        duration_ms: u64,
        buffered_ms: u64,
    ) -> Result<bool> {
        if self.timelines.is_empty() {
            return Ok(false);
        }
        let effective_pos = self.scrub_override_ms.unwrap_or(position_ms);
        let mut dirty = false;
        for tb in self.timelines.values_mut() {
            let dur = if duration_ms > 0 {
                duration_ms
            } else {
                tb.duration_ms
            };
            let played_ratio = if dur > 0 {
                (effective_pos as f64 / dur as f64).clamp(0.0, 1.0) as f32
            } else {
                0.0
            };
            let buffered_ratio = if dur > 0 {
                (buffered_ms as f64 / dur as f64).clamp(0.0, 1.0) as f32
            } else {
                0.0
            };
            if (tb.last_played_ratio - played_ratio).abs() > 1e-5 {
                tb.last_played_ratio = played_ratio;
                if engine.contains_node(tb.played_node) {
                    engine.set_slot(
                        tb.played_matrix_slot,
                        sk::Matrix::scale((played_ratio.max(0.0001), 1.0)),
                    )?;
                }
                if engine.contains_node(tb.thumb_node) {
                    let travel = (tb.track_width - tb.thumb_size).max(0.0);
                    engine.set_slot(
                        tb.thumb_matrix_slot,
                        sk::Matrix::translate((travel * played_ratio, 0.0)),
                    )?;
                }
                dirty = true;
            }
            if (tb.last_buffered_ratio - buffered_ratio).abs() > 1e-5 {
                tb.last_buffered_ratio = buffered_ratio;
                if engine.contains_node(tb.buffered_node) {
                    engine.set_slot(
                        tb.buffered_matrix_slot,
                        sk::Matrix::scale((buffered_ratio.max(0.0001), 1.0)),
                    )?;
                }
                dirty = true;
            }
            if engine.contains_node(tb.time_label_node) {
                let format = TimeLabelFormat {
                    width: tb.label_width,
                    height: tb.label_height,
                    font_size: tb.font_size,
                    total_seconds: tb.show_total.then_some(dur / 1000),
                    pip: tb.pip,
                };
                if tb.time_draw.update(format, effective_pos / 1000) {
                    engine.invalidate_node_visual(tb.time_label_node, false)?;
                    dirty = true;
                }
            }
        }
        Ok(dirty)
    }
}

fn throw_js<'js>(ctx: &Ctx<'js>, msg: impl AsRef<str>) -> rquickjs::Error {
    Exception::throw_message(ctx, msg.as_ref())
}

fn to_js_binding<'js, T>(ctx: &Ctx<'js>, res: Result<T, BindingError>) -> rquickjs::Result<T> {
    res.map_err(|e| throw_js(ctx, e.to_string()))
}

fn parse_f32(val: &JsValue<'_>, field: &str) -> std::result::Result<f32, String> {
    let raw = if let Some(i) = val.as_int() {
        i as f64
    } else if let Some(f) = val.as_float() {
        f
    } else {
        return Err(format!("TypeMismatch: expected number for '{field}'"));
    };
    if !raw.is_finite() {
        return Err(format!("InvalidSpec: '{field}' must be finite"));
    }
    Ok(raw as f32)
}

fn parse_u32(val: &JsValue<'_>, field: &str) -> std::result::Result<u32, String> {
    if let Some(i) = val.as_int()
        && i >= 0
    {
        return Ok(i as u32);
    }
    if let Some(f) = val.as_float()
        && f.is_finite()
        && f.fract() == 0.0
        && f >= 0.0
        && f <= f64::from(u32::MAX)
    {
        return Ok(f as u32);
    }
    Err(format!(
        "TypeMismatch: expected non-negative integer for '{field}'"
    ))
}

fn parse_rect4(obj: &Object<'_>, field: &str) -> std::result::Result<[f32; 4], String> {
    let val: JsValue<'_> = obj.get(field).map_err(|e| format!("JsError: {e}"))?;
    let Some(arr) = val.as_array() else {
        return Err(format!("TypeMismatch: expected 4-tuple for '{field}'"));
    };
    if arr.len() != 4 {
        return Err(format!("InvalidSpec: '{field}' must have length 4"));
    }
    let mut out = [0.0f32; 4];
    for (i, slot) in out.iter_mut().enumerate() {
        let item: JsValue<'_> = arr.get(i).map_err(|e| format!("JsError: {e}"))?;
        *slot = parse_f32(&item, field)?;
    }
    out[2] = out[2].max(0.0);
    out[3] = out[3].max(0.0);
    Ok(out)
}

fn parse_opt_safe4(obj: &Object<'_>, field: &str) -> [f32; 4] {
    let Ok(val) = obj.get::<_, JsValue<'_>>(field) else {
        return [0.0; 4];
    };
    let Some(arr) = val.as_array() else {
        return [0.0; 4];
    };
    if arr.len() != 4 {
        return [0.0; 4];
    }
    let mut out = [0.0_f32; 4];
    for (i, slot) in out.iter_mut().enumerate() {
        if let Ok(item) = arr.get::<JsValue<'_>>(i)
            && let Ok(v) = parse_f32(&item, field)
        {
            *slot = v.max(0.0);
        }
    }
    out
}

struct ParsedStageSpec {
    rect: [f32; 4],
    radius: f32,
    aspect: StageAspect,
    mirror: bool,
    active: bool,
    audio_only: bool,
    poster_asset: String,
    from_safe: [f32; 4],
    to_safe: [f32; 4],
    stage_top_inset: f32,
    bottom_base_inset: f32,
    top_scrim_height: f32,
    bottom_scrim_height: f32,
    top_right_tools_width: f32,
    top_left_reserve_width: f32,
}

fn parse_stage_spec(val: &JsValue<'_>) -> std::result::Result<ParsedStageSpec, String> {
    let Some(obj) = val.as_object() else {
        return Err("TypeMismatch: expected stage spec object".to_owned());
    };
    let rect = parse_rect4(&obj, "stageRect")?;
    let radius = obj
        .get::<_, JsValue<'_>>("radius")
        .ok()
        .and_then(|v| parse_f32(&v, "radius").ok())
        .unwrap_or(0.0)
        .max(0.0);
    let aspect_str = obj
        .get::<_, JsValue<'_>>("aspect")
        .ok()
        .and_then(|v| v.as_string()?.to_string().ok())
        .unwrap_or_default();
    let mirror = obj
        .get::<_, JsValue<'_>>("mirror")
        .ok()
        .and_then(|v| v.as_bool())
        .unwrap_or(false);
    let active = obj
        .get::<_, JsValue<'_>>("active")
        .ok()
        .and_then(|v| v.as_bool())
        .unwrap_or(true);
    let audio_only = obj
        .get::<_, JsValue<'_>>("audioOnly")
        .ok()
        .and_then(|v| v.as_bool())
        .unwrap_or(false);
    let poster_asset = obj
        .get::<_, JsValue<'_>>("posterAsset")
        .ok()
        .and_then(|v| v.as_string()?.to_string().ok())
        .map(|s| s.trim().to_owned())
        .unwrap_or_default();
    let from_safe = parse_opt_safe4(&obj, "fromSafe");
    let to_safe = parse_opt_safe4(&obj, "toSafe");
    let stage_top_inset = obj
        .get::<_, JsValue<'_>>("stageTopInset")
        .ok()
        .and_then(|v| parse_f32(&v, "stageTopInset").ok())
        .unwrap_or(0.0)
        .max(0.0);
    let bottom_base_inset = obj
        .get::<_, JsValue<'_>>("bottomBaseInset")
        .ok()
        .and_then(|v| parse_f32(&v, "bottomBaseInset").ok())
        .unwrap_or(0.0)
        .max(0.0);
    let top_scrim_height = obj
        .get::<_, JsValue<'_>>("topScrimHeight")
        .ok()
        .and_then(|v| parse_f32(&v, "topScrimHeight").ok())
        .unwrap_or(0.0)
        .max(0.0);
    let bottom_scrim_height = obj
        .get::<_, JsValue<'_>>("bottomScrimHeight")
        .ok()
        .and_then(|v| parse_f32(&v, "bottomScrimHeight").ok())
        .unwrap_or(0.0)
        .max(0.0);
    let top_right_tools_width = obj
        .get::<_, JsValue<'_>>("topRightToolsWidth")
        .ok()
        .and_then(|v| parse_f32(&v, "topRightToolsWidth").ok())
        .unwrap_or(0.0)
        .max(0.0);
    let top_left_reserve_width = obj
        .get::<_, JsValue<'_>>("topLeftReserveWidth")
        .ok()
        .and_then(|v| parse_f32(&v, "topLeftReserveWidth").ok())
        .unwrap_or(0.0)
        .max(0.0);
    Ok(ParsedStageSpec {
        rect,
        radius,
        aspect: StageAspect::parse(&aspect_str),
        mirror,
        active,
        audio_only,
        poster_asset,
        from_safe,
        to_safe,
        stage_top_inset,
        bottom_base_inset,
        top_scrim_height,
        bottom_scrim_height,
        top_right_tools_width,
        top_left_reserve_width,
    })
}

fn opt_slot_vec4<'js>(
    ctx: &Ctx<'js>,
    eng: &EngineHandle,
    obj: &Object<'js>,
    field: &str,
) -> rquickjs::Result<Option<Slot<[f32; 4]>>> {
    let val: JsValue<'_> = obj.get(field)?;
    if val.is_undefined() || val.is_null() {
        return Ok(None);
    }
    Ok(Some(to_js_binding(ctx, eng.extract_slot_vec4(&val))?))
}

fn opt_slot_scalar<'js>(
    ctx: &Ctx<'js>,
    eng: &EngineHandle,
    obj: &Object<'js>,
    field: &str,
) -> rquickjs::Result<Option<Slot<f32>>> {
    let val: JsValue<'_> = obj.get(field)?;
    if val.is_undefined() || val.is_null() {
        return Ok(None);
    }
    Ok(Some(to_js_binding(ctx, eng.extract_slot_scalar(&val))?))
}

fn opt_slot_matrix<'js>(
    ctx: &Ctx<'js>,
    eng: &EngineHandle,
    obj: &Object<'js>,
    field: &str,
) -> rquickjs::Result<Option<Slot<sk::Matrix>>> {
    let val: JsValue<'_> = obj.get(field)?;
    if val.is_undefined() || val.is_null() {
        return Ok(None);
    }
    Ok(Some(to_js_binding(ctx, eng.extract_slot_matrix(&val))?))
}

struct ParsedTimelineSpec {
    track_width: f32,
    thumb_size: f32,
    label_width: f32,
    label_height: f32,
    font_size: f32,
    show_total: bool,
    pip: bool,
    duration_ms: u64,
}

fn parse_timeline_spec(val: &JsValue<'_>) -> std::result::Result<ParsedTimelineSpec, String> {
    let Some(obj) = val.as_object() else {
        return Err("TypeMismatch: expected timeline spec object".to_owned());
    };
    let track_width = parse_f32(
        &obj.get::<_, JsValue<'_>>("trackWidth")
            .map_err(|e| format!("JsError: {e}"))?,
        "trackWidth",
    )?
    .max(1.0);
    let thumb_size = obj
        .get::<_, JsValue<'_>>("thumbSize")
        .ok()
        .and_then(|v| parse_f32(&v, "thumbSize").ok())
        .unwrap_or(12.0)
        .max(0.0);
    let label_width = obj
        .get::<_, JsValue<'_>>("labelWidth")
        .ok()
        .and_then(|v| parse_f32(&v, "labelWidth").ok())
        .unwrap_or(120.0)
        .max(1.0);
    let label_height = obj
        .get::<_, JsValue<'_>>("labelHeight")
        .ok()
        .and_then(|v| parse_f32(&v, "labelHeight").ok())
        .unwrap_or(20.0)
        .max(1.0);
    let font_size = obj
        .get::<_, JsValue<'_>>("fontSize")
        .ok()
        .and_then(|v| parse_f32(&v, "fontSize").ok())
        .unwrap_or(12.0)
        .clamp(8.0, 24.0);
    let show_total = obj
        .get::<_, JsValue<'_>>("showTotal")
        .ok()
        .and_then(|v| v.as_bool())
        .unwrap_or(true);
    let pip = obj
        .get::<_, JsValue<'_>>("pip")
        .ok()
        .and_then(|v| v.as_bool())
        .unwrap_or(false);
    let duration_ms = obj
        .get::<_, JsValue<'_>>("durationMs")
        .ok()
        .and_then(|v| v.as_float().or_else(|| v.as_int().map(|i| i as f64)))
        .filter(|v| v.is_finite() && *v >= 0.0)
        .map(|v| v.round() as u64)
        .unwrap_or(0);
    Ok(ParsedTimelineSpec {
        track_width,
        thumb_size,
        label_width,
        label_height,
        font_size,
        show_total,
        pip,
        duration_ms,
    })
}

#[allow(clippy::too_many_arguments)]
fn configure_stage_nodes(
    engine: &mut UiEngine,
    clip_node: NodeId,
    video_node: NodeId,
    danmaku_node: NodeId,
    subtitle_node: NodeId,
    stage_rect_slot: Slot<[f32; 4]>,
    stage_radius_slot: Slot<f32>,
    frame_slot: Slot<Option<sk::Image>>,
    video_matrix_slot: Slot<sk::Matrix>,
    color_rev_slot: Slot<f32>,
    danmaku_matrix_slot: Slot<sk::Matrix>,
    subtitle_matrix_slot: Slot<sk::Matrix>,
    color_matrix_state: Rc<RefCell<Option<[f32; 20]>>>,
    brightness_state: Rc<RefCell<f32>>,
    danmaku_draw: CachedPictureDraw,
    subtitle_draw: CachedPictureDraw,
) -> std::result::Result<(), lim_ui_core::EngineError> {
    let shape_deps = [stage_rect_slot.into(), stage_radius_slot.into()];
    engine.set_visual(
        clip_node,
        VisualSpec {
            shape: Reactive::dynamic(shape_deps, move |ctx| {
                let [x, y, w, h] = *ctx.read(stage_rect_slot)?;
                let r = (*ctx.read(stage_radius_slot)?).max(0.0);
                let rect = Rect::from_xywh(x, y, w.max(0.0), h.max(0.0));
                if r > 0.05 {
                    Ok(NodeShape::RRect(RRect::new_rect_xy(rect, r, r)))
                } else {
                    Ok(NodeShape::Rect(rect))
                }
            }),
            clip: ClipScope::Children,
            hit: HitMode::IgnoreSubtree,
            underlay: vec![DrawOp::Shape {
                geometry: None,
                paint: Reactive::Static(fill_paint(Color::BLACK)),
                bounds: BoundsPolicy::Auto,
            }],
            overlay: vec![DrawOp::Shape {
                geometry: None,
                paint: Reactive::dynamic([color_rev_slot.into()], move |ctx| {
                    let _ = ctx.read(color_rev_slot)?;
                    let b = (*brightness_state.borrow()).clamp(0.0, 1.0);
                    let dim_a = (((1.0 - b) * 0.78).clamp(0.0, 0.78) * 255.0).round() as u8;
                    Ok(fill_paint(Color::from_argb(dim_a, 0, 0, 0)))
                }),
                bounds: BoundsPolicy::Auto,
            }],
            ..VisualSpec::default()
        },
    )?;

    let sampling = sk::SamplingOptions::new(sk::FilterMode::Linear, sk::MipmapMode::None);
    engine.set_visual(
        video_node,
        VisualSpec {
            shape: Reactive::Static(NodeShape::SelfBox),
            clip: ClipScope::None,
            hit: HitMode::IgnoreSubtree,
            transform: Prop::Slot(video_matrix_slot),
            transform_bounds: BoundsPolicy::Auto,
            scroll: None,
            layer: None,
            z_index: 0,
            portal: None,
            underlay: Vec::new(),
            content: vec![DrawOp::Image {
                image: ImageSource::Slot(frame_slot),
                src: None,
                dst: Some(Reactive::Static(Rect::from_wh(1.0, 1.0))),
                sampling,
                paint: Some(Reactive::dynamic([color_rev_slot.into()], move |ctx| {
                    let _ = ctx.read(color_rev_slot)?;
                    let mut paint = fill_paint(Color::WHITE);
                    if let Some(mut matrix) = *color_matrix_state.borrow() {
                        matrix[4] /= 255.0;
                        matrix[9] /= 255.0;
                        matrix[14] /= 255.0;
                        matrix[19] /= 255.0;
                        paint.set_color_filter(sk::color_filters::matrix_row_major(&matrix, None));
                    }
                    Ok(paint)
                })),
                bounds: BoundsPolicy::Auto,
            }],
            overlay: Vec::new(),
        },
    )?;

    engine.set_visual(
        danmaku_node,
        VisualSpec {
            shape: Reactive::Static(NodeShape::SelfBox),
            clip: ClipScope::None,
            hit: HitMode::IgnoreSubtree,
            transform: Prop::Slot(danmaku_matrix_slot),
            transform_bounds: BoundsPolicy::Unbounded,
            content: vec![DrawOp::Custom {
                draw: Box::new(danmaku_draw),
                bounds: BoundsPolicy::Unbounded,
            }],
            ..VisualSpec::default()
        },
    )?;

    engine.set_visual(
        subtitle_node,
        VisualSpec {
            shape: Reactive::Static(NodeShape::SelfBox),
            clip: ClipScope::None,
            hit: HitMode::IgnoreSubtree,
            transform: Prop::Slot(subtitle_matrix_slot),
            transform_bounds: BoundsPolicy::Unbounded,
            content: vec![DrawOp::Custom {
                draw: Box::new(subtitle_draw),
                bounds: BoundsPolicy::Unbounded,
            }],
            ..VisualSpec::default()
        },
    )?;
    Ok(())
}

/// Installs global `__lim_stage_surface` into the QuickJS context.
pub(crate) fn install<'js>(
    ctx: &Ctx<'js>,
    engine: EngineHandle,
    store: Rc<RefCell<StageSurfaceStore>>,
) -> rquickjs::Result<()> {
    let ns = Object::new(ctx.clone())?;

    // bindStage(nodes, slots, spec) -> { id }
    {
        let eng = engine.clone();
        let st = Rc::clone(&store);
        ns.set(
            "bindStage",
            Function::new(
                ctx.clone(),
                move |ctx: Ctx<'js>,
                      nodes_val: JsValue<'js>,
                      slots_val: JsValue<'js>,
                      spec_val: JsValue<'js>|
                      -> rquickjs::Result<Object<'js>> {
                    let Some(nobj) = nodes_val.as_object() else {
                        return Err(throw_js(&ctx, "TypeMismatch: expected nodes object"));
                    };
                    let clip_node =
                        to_js_binding(&ctx, eng.extract_node_id(&nobj.get::<_, JsValue<'_>>("clipNode")?))?;
                    let video_node =
                        to_js_binding(&ctx, eng.extract_node_id(&nobj.get::<_, JsValue<'_>>("videoNode")?))?;
                    let danmaku_node = to_js_binding(
                        &ctx,
                        eng.extract_node_id(&nobj.get::<_, JsValue<'_>>("danmakuNode")?),
                    )?;
                    let subtitle_node = to_js_binding(
                        &ctx,
                        eng.extract_node_id(&nobj.get::<_, JsValue<'_>>("subtitleNode")?),
                    )?;
                    let gesture_node = to_js_binding(
                        &ctx,
                        eng.extract_node_id(&nobj.get::<_, JsValue<'_>>("gestureNode")?),
                    )?;

                    let Some(sobj) = slots_val.as_object() else {
                        return Err(throw_js(&ctx, "TypeMismatch: expected slots object"));
                    };
                    let stage_rect_slot = to_js_binding(
                        &ctx,
                        eng.extract_slot_vec4(&sobj.get::<_, JsValue<'_>>("stageRectSlot")?),
                    )?;
                    let stage_radius_slot = to_js_binding(
                        &ctx,
                        eng.extract_slot_scalar(&sobj.get::<_, JsValue<'_>>("stageRadiusSlot")?),
                    )?;
                    let frame_slot = to_js_binding(
                        &ctx,
                        eng.extract_slot_image(&sobj.get::<_, JsValue<'_>>("frameSlot")?),
                    )?;
                    let video_matrix_slot = to_js_binding(
                        &ctx,
                        eng.extract_slot_matrix(&sobj.get::<_, JsValue<'_>>("videoMatrixSlot")?),
                    )?;
                    let color_rev_slot = to_js_binding(
                        &ctx,
                        eng.extract_slot_scalar(&sobj.get::<_, JsValue<'_>>("colorRevSlot")?),
                    )?;
                    let danmaku_matrix_slot = to_js_binding(
                        &ctx,
                        eng.extract_slot_matrix(&sobj.get::<_, JsValue<'_>>("danmakuMatrixSlot")?),
                    )?;
                    let subtitle_matrix_slot = to_js_binding(
                        &ctx,
                        eng.extract_slot_matrix(&sobj.get::<_, JsValue<'_>>("subtitleMatrixSlot")?),
                    )?;
                    let bars_alpha_slot = to_js_binding(
                        &ctx,
                        eng.extract_slot_scalar(&sobj.get::<_, JsValue<'_>>("barsAlphaSlot")?),
                    )?;
                    let flight_slots = StageFlightSyncSlots {
                        flight_clip_rect: opt_slot_vec4(&ctx, &eng, &sobj, "flightClipRectSlot")?,
                        flight_clip_radius: opt_slot_scalar(
                            &ctx,
                            &eng,
                            &sobj,
                            "flightClipRadiusSlot",
                        )?,
                        top_scrim_matrix: opt_slot_matrix(&ctx, &eng, &sobj, "topScrimMatrixSlot")?,
                        bottom_scrim_matrix: opt_slot_matrix(
                            &ctx,
                            &eng,
                            &sobj,
                            "bottomScrimMatrixSlot",
                        )?,
                        top_start_shift: opt_slot_matrix(&ctx, &eng, &sobj, "topStartShiftSlot")?,
                        top_end_shift: opt_slot_matrix(&ctx, &eng, &sobj, "topEndShiftSlot")?,
                        bottom_start_shift: opt_slot_matrix(
                            &ctx,
                            &eng,
                            &sobj,
                            "bottomStartShiftSlot",
                        )?,
                        bottom_end_shift: opt_slot_matrix(&ctx, &eng, &sobj, "bottomEndShiftSlot")?,
                        left_center_shift: opt_slot_matrix(
                            &ctx,
                            &eng,
                            &sobj,
                            "leftCenterShiftSlot",
                        )?,
                        spinner_shift: opt_slot_matrix(&ctx, &eng, &sobj, "spinnerShiftSlot")?,
                        title_clip_rect: opt_slot_vec4(&ctx, &eng, &sobj, "titleClipRectSlot")?,
                    };

                    let spec = parse_stage_spec(&spec_val).map_err(|e| throw_js(&ctx, e))?;
                    let init_title_clip = [
                        0.0,
                        0.0,
                        (spec.rect[2] - spec.top_left_reserve_width - spec.top_right_tools_width)
                            .max(0.0),
                        64.0,
                    ];
                    let color_matrix_state = Rc::new(RefCell::new(None));
                    let brightness_state = Rc::new(RefCell::new(1.0f32));
                    let danmaku_draw = CachedPictureDraw::default();
                    let subtitle_draw = CachedPictureDraw::default();

                    to_js_binding(
                        &ctx,
                        eng.with_engine(|engine| {
                            let _ = engine.set_slot(stage_rect_slot, spec.rect);
                            let _ = engine.set_slot(stage_radius_slot, spec.radius);
                            let _ = engine.set_slot(video_matrix_slot, sk::Matrix::scale((0.0, 0.0)));
                            if let Some(slot) = flight_slots.flight_clip_rect {
                                let _ = engine.set_slot(slot, spec.rect);
                            }
                            if let Some(slot) = flight_slots.flight_clip_radius {
                                let _ = engine.set_slot(slot, spec.radius);
                            }
                            if let Some(slot) = flight_slots.spinner_shift {
                                let _ = engine.set_slot(slot, sk::Matrix::new_identity());
                            }
                            if let Some(slot) = flight_slots.title_clip_rect {
                                let _ = engine.set_slot(slot, init_title_clip);
                            }
                            configure_stage_nodes(
                                engine,
                                clip_node,
                                video_node,
                                danmaku_node,
                                subtitle_node,
                                stage_rect_slot,
                                stage_radius_slot,
                                frame_slot,
                                video_matrix_slot,
                                color_rev_slot,
                                danmaku_matrix_slot,
                                subtitle_matrix_slot,
                                Rc::clone(&color_matrix_state),
                                Rc::clone(&brightness_state),
                                danmaku_draw.clone(),
                                subtitle_draw.clone(),
                            )
                        }),
                    )?;

                    let mut store_mut = st.borrow_mut();
                    store_mut.next_id = store_mut.next_id.wrapping_add(1).max(1);
                    let id = store_mut.next_id;
                    store_mut.stages.insert(
                        id,
                        StageBinding {
                            clip_node,
                            video_node,
                            danmaku_node,
                            subtitle_node,
                            gesture_node,
                            stage_rect_slot,
                            stage_radius_slot,
                            frame_slot,
                            video_matrix_slot,
                            color_rev_slot,
                            danmaku_matrix_slot,
                            subtitle_matrix_slot,
                            bars_alpha_slot,
                            flight_slots,
                            from_safe: spec.from_safe,
                            to_safe: spec.to_safe,
                            stage_top_inset: spec.stage_top_inset,
                            bottom_base_inset: spec.bottom_base_inset,
                            poster_asset: spec.poster_asset,
                            resolved_poster: None,
                            top_scrim_height: spec.top_scrim_height,
                            bottom_scrim_height: spec.bottom_scrim_height,
                            top_right_tools_width: spec.top_right_tools_width,
                            top_left_reserve_width: spec.top_left_reserve_width,
                            last_title_clip_rect: init_title_clip,
                            color_matrix_state,
                            brightness_state,
                            color_rev: 0.0,
                            danmaku_draw,
                            subtitle_draw,
                            danmaku_sig: None,
                            danmaku_canvas: [spec.rect[2].max(1.0), spec.rect[3].max(1.0)],
                            subtitle_sig: None,
                            subtitle_base_w: spec.rect[2].max(1.0),
                            subtitle_text_h: 0.0,
                            resting_rect: spec.rect,
                            resting_radius: spec.radius,
                            aspect: spec.aspect,
                            mirror: spec.mirror,
                            active: spec.active,
                            audio_only: spec.audio_only,
                            last_frame_id: None,
                            last_video_matrix: sk::Matrix::scale((0.0, 0.0)),
                            last_danmaku_matrix: sk::Matrix::new_identity(),
                            last_subtitle_matrix: sk::Matrix::new_identity(),
                            last_rect: spec.rect,
                            last_radius: spec.radius,
                            last_flight_active: false,
                            flight_start_rect: None,
                            last_safe_delta: [0.0; 4],
                        },
                    );
                    let res = Object::new(ctx.clone())?;
                    res.set("id", id)?;
                    Ok(res)
                },
            )?,
        )?;
    }

    // updateStage(id, spec)
    {
        let st = Rc::clone(&store);
        ns.set(
            "updateStage",
            Function::new(
                ctx.clone(),
                move |ctx: Ctx<'js>, id_val: JsValue<'js>, spec_val: JsValue<'js>| -> rquickjs::Result<()> {
                    let id = parse_u32(&id_val, "id").map_err(|e| throw_js(&ctx, e))?;
                    let spec = parse_stage_spec(&spec_val).map_err(|e| throw_js(&ctx, e))?;
                    let mut store_mut = st.borrow_mut();
                    if let Some(binding) = store_mut.stages.get_mut(&id) {
                        binding.resting_rect = spec.rect;
                        binding.resting_radius = spec.radius;
                        binding.aspect = spec.aspect;
                        binding.mirror = spec.mirror;
                        binding.active = spec.active;
                        binding.audio_only = spec.audio_only;
                        if binding.poster_asset != spec.poster_asset {
                            binding.poster_asset = spec.poster_asset;
                            binding.resolved_poster = None;
                        }
                        binding.from_safe = spec.from_safe;
                        binding.to_safe = spec.to_safe;
                        binding.stage_top_inset = spec.stage_top_inset;
                        binding.bottom_base_inset = spec.bottom_base_inset;
                        binding.top_scrim_height = spec.top_scrim_height;
                        binding.bottom_scrim_height = spec.bottom_scrim_height;
                        binding.top_right_tools_width = spec.top_right_tools_width;
                        binding.top_left_reserve_width = spec.top_left_reserve_width;
                    }
                    Ok(())
                },
            )?,
        )?;
    }

    // unbindStage(id) -> bool
    {
        let st = Rc::clone(&store);
        ns.set(
            "unbindStage",
            Function::new(
                ctx.clone(),
                move |ctx: Ctx<'js>, id_val: JsValue<'js>| -> rquickjs::Result<bool> {
                    let id = parse_u32(&id_val, "id").map_err(|e| throw_js(&ctx, e))?;
                    Ok(st.borrow_mut().stages.remove(&id).is_some())
                },
            )?,
        )?;
    }

    // bindTimeline(nodes, slots, spec) -> { id }
    {
        let eng = engine.clone();
        let st = Rc::clone(&store);
        ns.set(
            "bindTimeline",
            Function::new(
                ctx.clone(),
                move |ctx: Ctx<'js>,
                      nodes_val: JsValue<'js>,
                      slots_val: JsValue<'js>,
                      spec_val: JsValue<'js>|
                      -> rquickjs::Result<Object<'js>> {
                    let Some(nobj) = nodes_val.as_object() else {
                        return Err(throw_js(&ctx, "TypeMismatch: expected timeline nodes object"));
                    };
                    let played_node = to_js_binding(
                        &ctx,
                        eng.extract_node_id(&nobj.get::<_, JsValue<'_>>("playedNode")?),
                    )?;
                    let buffered_node = to_js_binding(
                        &ctx,
                        eng.extract_node_id(&nobj.get::<_, JsValue<'_>>("bufferedNode")?),
                    )?;
                    let thumb_node = to_js_binding(
                        &ctx,
                        eng.extract_node_id(&nobj.get::<_, JsValue<'_>>("thumbNode")?),
                    )?;
                    let time_label_node = to_js_binding(
                        &ctx,
                        eng.extract_node_id(&nobj.get::<_, JsValue<'_>>("timeLabelNode")?),
                    )?;

                    let Some(sobj) = slots_val.as_object() else {
                        return Err(throw_js(&ctx, "TypeMismatch: expected timeline slots object"));
                    };
                    let played_matrix_slot = to_js_binding(
                        &ctx,
                        eng.extract_slot_matrix(&sobj.get::<_, JsValue<'_>>("playedMatrixSlot")?),
                    )?;
                    let buffered_matrix_slot = to_js_binding(
                        &ctx,
                        eng.extract_slot_matrix(&sobj.get::<_, JsValue<'_>>("bufferedMatrixSlot")?),
                    )?;
                    let thumb_matrix_slot = to_js_binding(
                        &ctx,
                        eng.extract_slot_matrix(&sobj.get::<_, JsValue<'_>>("thumbMatrixSlot")?),
                    )?;
                    let track_matrix_slot =
                        opt_slot_matrix(&ctx, &eng, &sobj, "trackMatrixSlot")?;

                    let spec = parse_timeline_spec(&spec_val).map_err(|e| throw_js(&ctx, e))?;
                    let fonts = st.borrow_mut().font_collection();
                    let label_fmt = TimeLabelFormat {
                        width: spec.label_width,
                        height: spec.label_height,
                        font_size: spec.font_size,
                        total_seconds: spec.show_total.then_some(spec.duration_ms / 1000),
                        pip: spec.pip,
                    };
                    let time_draw = Rc::new(TimeLabelDraw::new(fonts, label_fmt, 0));
                    let time_draw_clone = Rc::clone(&time_draw);

                    to_js_binding(
                        &ctx,
                        eng.with_engine(|engine| {
                            engine.set_visual(
                                time_label_node,
                                VisualSpec {
                                    shape: Reactive::Static(NodeShape::SelfBox),
                                    hit: HitMode::IgnoreSubtree,
                                    content: vec![DrawOp::Custom {
                                        draw: Box::new(TimeLabelDrawWrapper(time_draw_clone)),
                                        bounds: BoundsPolicy::Envelope(Rect::from_wh(
                                            spec.label_width,
                                            spec.label_height,
                                        )),
                                    }],
                                    ..VisualSpec::default()
                                },
                            )
                        }),
                    )?;

                    let mut store_mut = st.borrow_mut();
                    store_mut.next_id = store_mut.next_id.wrapping_add(1).max(1);
                    let id = store_mut.next_id;
                    store_mut.timelines.insert(
                        id,
                        TimelineBinding {
                            played_node,
                            buffered_node,
                            thumb_node,
                            time_label_node,
                            played_matrix_slot,
                            buffered_matrix_slot,
                            thumb_matrix_slot,
                            track_matrix_slot,
                            last_track_matrix: sk::Matrix::new_identity(),
                            time_draw,
                            track_width: spec.track_width,
                            thumb_size: spec.thumb_size,
                            label_width: spec.label_width,
                            label_height: spec.label_height,
                            font_size: spec.font_size,
                            show_total: spec.show_total,
                            pip: spec.pip,
                            duration_ms: spec.duration_ms,
                            last_played_ratio: -1.0,
                            last_buffered_ratio: -1.0,
                        },
                    );
                    let res = Object::new(ctx.clone())?;
                    res.set("id", id)?;
                    Ok(res)
                },
            )?,
        )?;
    }

    // updateTimeline(id, spec)
    {
        let st = Rc::clone(&store);
        ns.set(
            "updateTimeline",
            Function::new(
                ctx.clone(),
                move |ctx: Ctx<'js>, id_val: JsValue<'js>, spec_val: JsValue<'js>| -> rquickjs::Result<()> {
                    let id = parse_u32(&id_val, "id").map_err(|e| throw_js(&ctx, e))?;
                    let spec = parse_timeline_spec(&spec_val).map_err(|e| throw_js(&ctx, e))?;
                    let mut store_mut = st.borrow_mut();
                    if let Some(tb) = store_mut.timelines.get_mut(&id) {
                        if (tb.track_width - spec.track_width).abs() > 0.5
                            || tb.duration_ms != spec.duration_ms
                        {
                            tb.last_played_ratio = -1.0;
                            tb.last_buffered_ratio = -1.0;
                        }
                        tb.track_width = spec.track_width;
                        tb.thumb_size = spec.thumb_size;
                        tb.label_width = spec.label_width;
                        tb.label_height = spec.label_height;
                        tb.font_size = spec.font_size;
                        tb.show_total = spec.show_total;
                        tb.pip = spec.pip;
                        tb.duration_ms = spec.duration_ms;
                    }
                    Ok(())
                },
            )?,
        )?;
    }

    // unbindTimeline(id) -> bool
    {
        let st = Rc::clone(&store);
        ns.set(
            "unbindTimeline",
            Function::new(
                ctx.clone(),
                move |ctx: Ctx<'js>, id_val: JsValue<'js>| -> rquickjs::Result<bool> {
                    let id = parse_u32(&id_val, "id").map_err(|e| throw_js(&ctx, e))?;
                    Ok(st.borrow_mut().timelines.remove(&id).is_some())
                },
            )?,
        )?;
    }

    ctx.globals().set("__lim_stage_surface", ns)?;
    Ok(())
}

struct TimeLabelDrawWrapper(Rc<TimeLabelDraw>);

impl NativeDraw for TimeLabelDrawWrapper {
    fn draw(&self, canvas: &sk::Canvas) {
        self.0.draw(canvas);
    }
}
