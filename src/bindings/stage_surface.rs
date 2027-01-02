//! Retained media textures, numeric host facts and reusable SkParagraph resources.
//! TS owns all stage chrome and timing. Native text runs are shaped at window
//! boundaries and replayed directly without recording a picture during playback.

#![forbid(unsafe_code)]

use std::{
    cell::RefCell,
    collections::{BTreeMap, HashMap},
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

#[derive(Clone, Eq, Hash, PartialEq)]
struct RunKey {
    text: String,
    font: String,
    weight: i32,
    size: u32,
    width: u32,
    lines: usize,
    color: u32,
    stroke: u32,
    outline: u32,
    center: bool,
}

impl RunKey {
    fn read(o: &Object<'_>) -> rquickjs::Result<Self> {
        let bounded = |k: &str, min: f32, max: f32| -> rquickjs::Result<u32> {
            let v: f64 = o.get(k)?;
            Ok((v as f32).max(min).min(max).to_bits())
        };
        Ok(Self {
            text: o.get("text")?,
            font: o.get("font")?,
            weight: o.get::<_, i32>("weight")?.clamp(1, 1000),
            size: bounded("size", 1., 256.)?,
            width: bounded("width", 1., 32768.)?,
            lines: o.get::<_, usize>("lines")?.min(256),
            color: o.get::<_, f64>("color")? as u32,
            stroke: bounded("stroke", 0., 32.)?,
            outline: o.get::<_, f64>("outline")? as u32,
            center: o.get("center")?,
        })
    }

    fn shape(&self, fonts: &FontCollection, stroke: bool) -> Paragraph {
        let mut paint = sk::Paint::default();
        paint.set_anti_alias(true).set_color(Color::from(if stroke {
            self.outline
        } else {
            self.color
        }));
        if stroke {
            paint
                .set_stroke(true)
                .set_stroke_join(sk::PaintJoin::Round)
                .set_stroke_width(f32::from_bits(self.stroke));
        }
        let mut ts = TextStyle::new();
        ts.set_font_families(&[self.font.as_str(), "Noto Sans", "sans-serif"])
            .set_font_style(sk::FontStyle::new(
                self.weight.into(),
                sk::font_style::Width::NORMAL,
                sk::font_style::Slant::Upright,
            ))
            .set_locale("zh-CN")
            .set_font_size(f32::from_bits(self.size))
            .set_foreground_paint(&paint);
        let mut style = ParagraphStyle::new();
        style.set_text_style(&ts).set_apply_rounding_hack(false);
        if self.lines > 0 {
            style.set_max_lines(self.lines).set_ellipsis("…");
        }
        if self.center {
            style.set_text_align(TextAlign::Center);
        }
        let mut paragraph = ParagraphBuilder::new(&style, fonts)
            .add_text(&self.text)
            .build();
        paragraph.layout(f32::from_bits(self.width));
        paragraph
    }
}

struct GlyphRun {
    fill: Paragraph,
    outline: Option<Paragraph>,
}

struct RunDraw(Rc<GlyphRun>);
impl NativeDraw for RunDraw {
    fn draw(&self, canvas: &sk::Canvas) {
        if let Some(outline) = &self.0.outline {
            outline.paint(canvas, (0., 0.));
        }
        self.0.fill.paint(canvas, (0., 0.));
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

#[derive(Clone, Copy, Debug)]
pub(crate) struct GesturePolicy {
    pub boost_speed: f64,
    pub rollback: bool,
    pub slop: f32,
}

struct Sample {
    slot: Slot<[f32; 4]>,
    value: [f32; 4],
}

struct StageBinding {
    clip_node: NodeId,
    video_node: NodeId,
    gesture_node: NodeId,
    playback_slot: Slot<[f32; 4]>,
    gesture_slot: Slot<[f32; 4]>,
    contact: Slot<[f32; 4]>,
    initial: Slot<[f32; 4]>,
    request: Slot<[f32; 4]>,
    origin_slot: Slot<[f32; 4]>,
    policy: GesturePolicy,
    window: [f32; 4],
    frame_slot: Slot<Option<sk::Image>>,
    video_matrix_slot: Slot<sk::Matrix>,
    color_rev_slot: Slot<f32>,
    poster_asset: String,
    resolved_poster: Option<sk::Image>,
    color_matrix_state: Rc<RefCell<Option<[f32; 20]>>>,
    brightness_state: Rc<RefCell<f32>>,
    color_rev: f32,
    resting_rect: [f32; 4],
    mirror: bool,
    active: bool,
    audio_only: bool,
    last_frame_id: Option<u32>,
    last_video_matrix: sk::Matrix,
}

/// Host snapshot fed into `StageSurfaceStore::sync_stage` each `sync_slots` pass.
pub(crate) struct StageSyncInput<'a> {
    pub stage_active: bool,
    pub video_ready: bool,
    pub live: bool,
    pub paused: bool,
    pub audio_only: bool,
    pub position_ms: u64,
    pub duration_ms: u64,
    pub buffered_ms: u64,
    pub frame: Option<&'a sk::Image>,
    pub poster: Option<&'a sk::Image>,
    pub aspect: &'a str,
    pub mirror: bool,
    pub brightness: f32,
    pub color_matrix: Option<[f32; 20]>,
    pub flight_rect: Option<[f32; 4]>,
}

#[derive(Default)]
pub(crate) struct StageSurfaceStore {
    fonts: Option<FontCollection>,
    stages: HashMap<u32, StageBinding>,
    drags: HashMap<u32, (NodeId, Slot<f32>)>,
    samples: BTreeMap<u32, Sample>,
    glyphs: HashMap<RunKey, Rc<GlyphRun>>,
    gesture: Option<[f32; 4]>,
    last_tick: Option<std::time::Instant>,
    live_ms: f64,
    next_id: u32,
    picture_records: usize,
    glyph_shapes: usize,
    scrub_override_ms: Option<u64>,
    last_flight_rect: Option<[f32; 4]>,
}

impl StageSurfaceStore {
    /// Share the engine's font manager, local aliases and paragraph caches.
    pub(crate) fn with_fonts(fonts: FontCollection) -> Self {
        Self {
            fonts: Some(fonts),
            ..Self::default()
        }
    }

    fn glyph(&mut self, key: RunKey) -> Rc<GlyphRun> {
        if let Some(run) = self.glyphs.get(&key) {
            return Rc::clone(run);
        }
        let fonts = self.font_collection();
        self.glyph_shapes += 1;
        let run = Rc::new(GlyphRun {
            fill: key.shape(&fonts, false),
            outline: (key.stroke != 0).then(|| key.shape(&fonts, true)),
        });
        // Active nodes retain their own references across cache eviction.
        if self.glyphs.len() >= 768 {
            self.glyphs.clear();
        }
        self.glyphs.insert(key, Rc::clone(&run));
        run
    }

    pub(crate) fn write_drag(&self, engine: &mut UiEngine, node: NodeId, local_x: f32) -> bool {
        if !local_x.is_finite() {
            return false;
        }
        self.drags
            .values()
            .any(|&(target, slot)| node == target && engine.set_slot(slot, local_x).is_ok())
    }

    fn current(&self) -> Option<&StageBinding> {
        self.stages
            .iter()
            .max_by_key(|(id, _)| **id)
            .map(|(_, b)| b)
    }

    pub(crate) fn gesture_policy(&self) -> Option<GesturePolicy> {
        self.current().map(|stage| stage.policy)
    }

    pub(crate) fn write_contact(
        &self,
        engine: &mut UiEngine,
        contact: [f32; 4],
        initial: [f32; 4],
    ) -> Option<Slot<[f32; 4]>> {
        let b = self.current()?;
        engine.set_slot(b.contact, contact).ok()?;
        engine.set_slot(b.initial, initial).ok()?;
        Some(b.request)
    }

    pub(crate) fn set_gesture(&mut self, sample: Option<[f32; 4]>) {
        self.gesture = sample.filter(|v| v.iter().all(|x| x.is_finite()));
    }

    pub(crate) fn gesture_kind(&self) -> u8 {
        self.gesture.map_or(0, |v| v[0] as u8)
    }

    pub(crate) fn needs_window(&self, pos: u64) -> bool {
        self.current().is_some_and(|b| {
            let [start, end, _, _] = b.window;
            end > start && ((pos as f32) < start || pos as f32 >= end)
        })
    }

    pub(crate) fn moving(&self, pos: u64, live: bool) -> bool {
        self.current().is_some_and(|b| {
            let t = if live {
                self.live_ms as f32
            } else {
                pos as f32
            };
            b.active && t >= b.window[2] && t < b.window[3]
        })
    }

    pub(crate) fn capture_positions(&mut self, engine: &UiEngine) {
        for sample in self.samples.values_mut() {
            sample.value = engine.get_slot(sample.slot).copied().unwrap_or_default();
        }
    }

    pub(crate) fn positions(&self) -> impl Iterator<Item = [f32; 4]> + '_ {
        self.samples.values().map(|s| s.value)
    }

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
    pub(crate) fn playback_len(&self) -> usize {
        self.drags.len()
    }

    #[must_use]
    pub(crate) fn is_empty(&self) -> bool {
        self.stages.is_empty() && self.samples.is_empty() && self.drags.is_empty()
    }

    #[cfg_attr(not(test), allow(dead_code))]
    #[must_use]
    pub(crate) fn glyph_shape_count(&self) -> usize {
        self.glyph_shapes
    }

    #[cfg_attr(not(test), allow(dead_code))]
    #[must_use]
    pub(crate) fn picture_record_count(&self) -> usize {
        self.picture_records
    }

    #[cfg_attr(not(test), allow(dead_code))]
    pub(crate) fn clear_bindings(&mut self) {
        self.stages.clear();
        self.samples.clear();
        self.drags.clear();
        self.scrub_override_ms = None;
        self.last_flight_rect = None;
        self.clear_media_caches();
    }

    pub(crate) fn clear_media_caches(&mut self) {
        self.glyphs.clear();
        for sample in self.samples.values_mut() {
            sample.value = [0.; 4];
        }
        self.gesture = None;
        self.last_tick = None;
        self.live_ms = 0.;
        self.scrub_override_ms = None;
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
        let now = crate::motion::now();
        if let Some(last) = self.last_tick.replace(now)
            && input.live
            && !input.paused
        {
            self.live_ms += now.saturating_duration_since(last).as_secs_f64().min(0.1) * 1000.;
        }

        for binding in self.stages.values_mut() {
            if !engine.contains_node(binding.clip_node)
                || !engine.contains_node(binding.video_node)
            {
                continue;
            }
            let origin = engine
                .spatial_snapshot(viewport)
                .ok()
                .and_then(|snap| {
                    snap.map_point(Some(binding.clip_node), None, sk::Point::new(0., 0.))
                        .ok()
                })
                .unwrap_or_default();
            dirty |= engine.set_slot(
                binding.origin_slot,
                [origin.x, origin.y, self.live_ms as f32, 0.],
            )?;
            dirty |= engine.set_slot(
                binding.playback_slot,
                [
                    input.position_ms as f32,
                    input.duration_ms as f32,
                    input.buffered_ms as f32,
                    self.scrub_override_ms.map_or(-1., |ms| ms as f32),
                ],
            )?;
            if let Some(sample) = self.gesture {
                dirty |= engine.set_slot(binding.gesture_slot, sample)?;
            }
            let [sx, sy, sw, sh] = input
                .flight_rect
                .map_or(binding.resting_rect, |[x, y, w, h]| {
                    [x - origin.x, y - origin.y, w, h]
                });
            if sw <= 0. || sh <= 0. {
                continue;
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

struct ParsedStageSpec {
    rect: [f32; 4],
    policy: GesturePolicy,
    window: [f32; 4],
    mirror: bool,
    active: bool,
    audio_only: bool,
    poster_asset: String,
}

fn parse_stage_spec(val: &JsValue<'_>) -> std::result::Result<ParsedStageSpec, String> {
    let obj = val.as_object().ok_or("expected stage spec")?;
    let policy: Object<'_> = obj
        .get("gesturePolicy")
        .map_err(|_| "expected gesture policy")?;
    let number = |k: &str| {
        let v = policy
            .get::<_, JsValue<'_>>(k)
            .map_err(|_| "expected gesture parameter")?;
        parse_f32(&v, k)
    };
    Ok(ParsedStageSpec {
        rect: parse_rect4(obj, "stageRect")?,
        window: parse_rect4(obj, "window")?,
        mirror: obj.get("mirror").unwrap_or(false),
        active: obj.get("active").unwrap_or(false),
        audio_only: obj.get("audioOnly").unwrap_or(false),
        poster_asset: obj.get("posterAsset").unwrap_or_default(),
        policy: GesturePolicy {
            boost_speed: f64::from(number("boostSpeed")?.clamp(0., 4.)),
            rollback: policy.get("rollback").unwrap_or(true),
            slop: number("slop")?.clamp(0., 100.),
        },
    })
}

#[allow(clippy::too_many_arguments)]
fn configure_stage_nodes(
    engine: &mut UiEngine,
    clip_node: NodeId,
    video_node: NodeId,
    stage_rect_slot: Slot<[f32; 4]>,
    stage_radius_slot: Slot<f32>,
    frame_slot: Slot<Option<sk::Image>>,
    video_matrix_slot: Slot<sk::Matrix>,
    color_rev_slot: Slot<f32>,
    color_matrix_state: Rc<RefCell<Option<[f32; 20]>>>,
    brightness_state: Rc<RefCell<f32>>,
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
                    let clip_node = to_js_binding(
                        &ctx,
                        eng.extract_node_id(&nobj.get::<_, JsValue<'_>>("clipNode")?),
                    )?;
                    let video_node = to_js_binding(
                        &ctx,
                        eng.extract_node_id(&nobj.get::<_, JsValue<'_>>("videoNode")?),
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
                    let slot = |key: &str| {
                        to_js_binding(
                            &ctx,
                            eng.extract_slot_vec4(&sobj.get::<_, JsValue<'_>>(key)?),
                        )
                    };
                    let playback_slot = slot("playbackSlot")?;
                    let gesture_slot = slot("gestureSlot")?;
                    let origin_slot = slot("originSlot")?;
                    let spec = parse_stage_spec(&spec_val).map_err(|e| throw_js(&ctx, e))?;
                    let color_matrix_state = Rc::new(RefCell::new(None));
                    let brightness_state = Rc::new(RefCell::new(1.0f32));
                    to_js_binding(
                        &ctx,
                        eng.with_engine(|engine| {
                            configure_stage_nodes(
                                engine,
                                clip_node,
                                video_node,
                                stage_rect_slot,
                                stage_radius_slot,
                                frame_slot,
                                video_matrix_slot,
                                color_rev_slot,
                                Rc::clone(&color_matrix_state),
                                Rc::clone(&brightness_state),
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
                            gesture_node,
                            playback_slot,
                            gesture_slot,
                            contact: slot("contact")?,
                            initial: slot("initial")?,
                            request: slot("request")?,
                            origin_slot,
                            policy: spec.policy,
                            window: spec.window,
                            frame_slot,
                            video_matrix_slot,
                            color_rev_slot,
                            poster_asset: spec.poster_asset,
                            resolved_poster: None,
                            color_matrix_state,
                            brightness_state,
                            color_rev: 0.0,
                            resting_rect: spec.rect,
                            mirror: spec.mirror,
                            active: spec.active,
                            audio_only: spec.audio_only,
                            last_frame_id: None,
                            last_video_matrix: sk::Matrix::scale((0.0, 0.0)),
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
                        binding.policy = spec.policy;
                        binding.window = spec.window;
                        binding.mirror = spec.mirror;
                        binding.active = spec.active;
                        binding.audio_only = spec.audio_only;
                        if binding.poster_asset != spec.poster_asset {
                            binding.poster_asset = spec.poster_asset;
                            binding.resolved_poster = None;
                        }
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

    {
        let st = Rc::clone(&store);
        let eng = engine.clone();
        ns.set(
            "bindDrag",
            Function::new(
                ctx.clone(),
                move |ctx: Ctx<'js>,
                      node: JsValue<'js>,
                      raw: JsValue<'js>|
                      -> rquickjs::Result<u32> {
                    let target = to_js_binding(&ctx, eng.extract_node_id(&node))?;
                    let slot = to_js_binding(&ctx, eng.extract_slot_scalar(&raw))?;
                    let mut s = st.borrow_mut();
                    s.next_id = s.next_id.wrapping_add(1).max(1);
                    let id = s.next_id;
                    s.drags.insert(id, (target, slot));
                    Ok(id)
                },
            )?,
        )?;
        let st = Rc::clone(&store);
        ns.set(
            "unbindDrag",
            Function::new(ctx.clone(), move |id: u32| {
                st.borrow_mut().drags.remove(&id).is_some()
            })?,
        )?;
        let st = Rc::clone(&store);
        ns.set(
            "measureRuns",
            Function::new(
                ctx.clone(),
                move |runs: Vec<Object<'js>>| -> rquickjs::Result<Vec<f32>> {
                    let mut metrics = Vec::with_capacity(runs.len() * 2);
                    let mut cache = st.borrow_mut();
                    for run in runs {
                        let glyph = cache.glyph(RunKey::read(&run)?);
                        metrics.extend([glyph.fill.longest_line(), glyph.fill.height()]);
                    }
                    Ok(metrics)
                },
            )?,
        )?;
    }
    {
        let eng = engine.clone();
        let st = Rc::clone(&store);
        ns.set(
            "attachRun",
            Function::new(
                ctx.clone(),
                move |ctx: Ctx<'js>,
                      node: JsValue<'js>,
                      run: Object<'js>|
                      -> rquickjs::Result<()> {
                    let id = to_js_binding(&ctx, eng.extract_node_id(&node))?;
                    let glyph = st.borrow_mut().glyph(RunKey::read(&run)?);
                    to_js_binding(
                        &ctx,
                        eng.with_engine(|engine| {
                            engine.set_visual(
                                id,
                                VisualSpec {
                                    hit: HitMode::IgnoreSubtree,
                                    content: vec![DrawOp::Custom {
                                        draw: Box::new(RunDraw(glyph)),
                                        bounds: BoundsPolicy::Unbounded,
                                    }],
                                    ..VisualSpec::default()
                                },
                            )
                        }),
                    )
                },
            )?,
        )?;
    }
    {
        let st = Rc::clone(&store);
        ns.set(
            "bindSample",
            Function::new(
                ctx.clone(),
                move |ctx: Ctx<'js>, raw: JsValue<'js>| -> rquickjs::Result<u32> {
                    let slot = to_js_binding(&ctx, engine.extract_slot_vec4(&raw))?;
                    let mut s = st.borrow_mut();
                    s.next_id = s.next_id.wrapping_add(1).max(1);
                    let id = s.next_id;
                    s.samples.insert(
                        id,
                        Sample {
                            slot,
                            value: [0.; 4],
                        },
                    );
                    Ok(id)
                },
            )?,
        )?;
    }
    ns.set(
        "unbindSample",
        Function::new(ctx.clone(), move |id: u32| {
            store.borrow_mut().samples.remove(&id).is_some()
        })?,
    )?;
    ctx.globals().set("__lim_stage_surface", ns)?;
    Ok(())
}
