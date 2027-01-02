//! Scope-managed native image gallery surface adapter (`__lim_gallery_surface`)
//! bridging pure-TS `ImageViewerPanel` to `crate::gallery::Viewer` and
//! `crate::images::Images`.
//!
//! Security & lifecycle invariants:
//! - Accepts only opaque `assetKey` strings resolved via `MediaImageStore`.
//! - All `Slot` handles are owned by the caller's JS `Scope` and destroyed
//!   strictly after `removeNode` and `unbind`.
//! - Zero per-frame QuickJS re-entry AND zero `PictureRecorder` re-recording:
//!   each slide renders directly via native `DrawOp::Image` bound to
//!   `Slot<Option<sk::Image>>` (with a reactive `underlay_fade_slot`-alpha preview
//!   `underlay` `DrawOp::Image` during 160 ms Original upgrades),
//!   `transform: Prop::Slot(Slot<sk::Matrix>)`, and per-op alpha paints (zero `SaveLayer`).

#![forbid(unsafe_code)]

use std::{
    cell::{Cell, RefCell},
    collections::HashMap,
    rc::Rc,
    time::Instant,
};

use anyhow::Result;
use lim_rquickjs::{
    BindingError, EngineHandle,
    rquickjs::{self, Ctx, Exception, Function, Object, Value},
};
use lim_ui_core::{
    BoundsPolicy, ClipScope, Dependency, DrawOp, HitMode, ImageSource, NodeId, NodeShape, Prop,
    Reactive, Slot, UiEngine, VisualSpec,
    skia_safe::{self as sk, RRect, Rect},
};

use crate::{
    bindings::media_image::MediaImageStore,
    gallery::{Frame, Viewer},
    image_view::{ImageFade, ImageRole, ImageStage, ImageTier},
    images::Images,
};

const MAX_GALLERY_SLIDES: usize = 256;
const RELATIVE_OFFSETS: [isize; 3] = [-1, 0, 1];

#[derive(Clone, Debug, Default)]
struct SlideMeta {
    asset_key: String,
    intrinsic: [f32; 2],
}

#[derive(Clone, Debug, PartialEq)]
struct RenderSlideConfig {
    stage: Rect,
    anchor: Option<Rect>,
    /// Intrinsic sizes for `[prev, current, next]`, `None` when absent.
    slides: [Option<[f32; 2]>; 3],
}

struct SlideLoadState {
    asset_key: String,
    node: NodeId,
    slot: Slot<Option<sk::Image>>,
    underlay_slot: Slot<Option<sk::Image>>,
    fade_slot: Slot<f32>,
    underlay_fade_slot: Option<Slot<f32>>,
    transform_slot: Slot<sk::Matrix>,
    last_matrix: sk::Matrix,
    fade: ImageFade,
    stage: ImageStage,
    loaded_tier: Option<ImageTier>,
    awaiting: bool,
}

impl SlideLoadState {
    fn new(
        node: NodeId,
        slot: Slot<Option<sk::Image>>,
        underlay_slot: Slot<Option<sk::Image>>,
        fade_slot: Slot<f32>,
        underlay_fade_slot: Option<Slot<f32>>,
        transform_slot: Slot<sk::Matrix>,
    ) -> Self {
        let mut state = Self {
            asset_key: String::new(),
            node,
            slot,
            underlay_slot,
            fade_slot,
            underlay_fade_slot,
            transform_slot,
            last_matrix: sk::Matrix::scale((0.0, 0.0)),
            fade: ImageFade::default(),
            stage: ImageStage::Empty,
            loaded_tier: None,
            awaiting: false,
        };
        state.fade.underlay = Some(underlay_slot);
        state.fade.underlay_fade = underlay_fade_slot;
        state
    }

    fn reset(&mut self) {
        self.stage = ImageStage::Empty;
        self.loaded_tier = None;
        self.fade = ImageFade::default();
        self.fade.underlay = Some(self.underlay_slot);
        self.fade.underlay_fade = self.underlay_fade_slot;
        self.awaiting = false;
    }

    fn apply_resolved_frame(
        &mut self,
        engine: &mut UiEngine,
        image: sk::Image,
        stage: ImageStage,
        tier: Option<ImageTier>,
        cached: bool,
        effective_reduced: bool,
    ) -> Result<()> {
        let prev_image = engine
            .get_slot(self.slot)
            .ok()
            .and_then(|opt| opt.clone());
        let from_empty = prev_image.is_none();
        let is_upgrade = !from_empty
            && stage.is_full()
            && prev_image
                .as_ref()
                .is_some_and(|prev| prev.unique_id() != image.unique_id());
        if is_upgrade && !effective_reduced {
            engine.set_slot(self.underlay_slot, prev_image)?;
        } else if is_upgrade || from_empty {
            engine.set_slot(self.underlay_slot, None)?;
        }
        engine.set_slot(self.slot, Some(image))?;
        let _ = self.fade.reveal(
            engine,
            self.fade_slot,
            from_empty || is_upgrade,
            cached && !is_upgrade,
            true,
            effective_reduced,
        )?;
        self.stage = stage;
        if stage.is_full() {
            if let Some(t) = tier {
                self.loaded_tier = Some(t);
            }
            self.awaiting = false;
        } else {
            self.awaiting = true;
        }
        Ok(())
    }
}

struct GalleryBinding {
    node: NodeId,
    clip_node: NodeId,
    pose_slot: Slot<[f32; 4]>,
    alpha_slot: Slot<f32>,
    loaded_slot: Slot<f32>,
    cfg_slot: Slot<f32>,
    cfg_rev: f32,
    /// `[prev (rel -1), current (rel 0), next (rel +1)]`
    slots: [SlideLoadState; 3],
    slides: Vec<SlideMeta>,
    index: usize,
    stage: Rect,
    reduced: bool,
    render_cfg: Rc<RefCell<RenderSlideConfig>>,
    last_loaded: Cell<bool>,
}

fn rect_to_unit_matrix(dst: Rect) -> sk::Matrix {
    if dst.is_empty()
        || !dst.left.is_finite()
        || !dst.top.is_finite()
        || !dst.right.is_finite()
        || !dst.bottom.is_finite()
    {
        return sk::Matrix::scale((0.0, 0.0));
    }
    sk::Matrix::new_all(
        dst.width(),
        0.0,
        dst.left,
        0.0,
        dst.height(),
        dst.top,
        0.0,
        0.0,
        1.0,
    )
}

impl GalleryBinding {
    fn sync_slide_transforms(
        &mut self,
        engine: &mut UiEngine,
        pose: [f32; 4],
        phase: f32,
    ) -> Result<bool> {
        let cfg = self.render_cfg.borrow().clone();
        let mut dirty = false;
        for (slot_idx, relative) in RELATIVE_OFFSETS.into_iter().enumerate() {
            let slide = &mut self.slots[slot_idx];
            if !engine.contains_node(slide.node) {
                continue;
            }
            let matrix = if let Some(intrinsic) = cfg.slides[slot_idx]
                && let Ok(img_opt) = engine.get_slot(slide.slot)
                && let Some(img) = img_opt.as_ref()
            {
                let frame = Frame {
                    stage: cfg.stage,
                    intrinsic,
                };
                let (clip, dst, _) = frame.layout(Some(img), pose, phase, relative, cfg.anchor);
                if clip.is_empty() || dst.is_empty() {
                    sk::Matrix::scale((0.0, 0.0))
                } else {
                    rect_to_unit_matrix(dst)
                }
            } else {
                sk::Matrix::scale((0.0, 0.0))
            };
            if slide.last_matrix != matrix {
                slide.last_matrix = matrix;
                engine.set_slot(slide.transform_slot, matrix)?;
                dirty = true;
            }
        }
        Ok(dirty)
    }

    fn bump_cfg_slot(&mut self, engine: &mut UiEngine) -> Result<()> {
        self.cfg_rev += 1.0;
        engine.set_slot(self.cfg_slot, self.cfg_rev)?;
        Ok(())
    }
}

/// Owner-thread store of mounted TS gallery surfaces synced with `Scene.viewer`.
#[derive(Default)]
pub(crate) struct GallerySurfaceStore {
    bindings: HashMap<u32, GalleryBinding>,
    next_id: u32,
    picture_records: usize,
}

impl GallerySurfaceStore {
    #[must_use]
    pub(crate) fn new() -> Self {
        Self::default()
    }

    #[cfg_attr(not(test), allow(dead_code))]
    #[must_use]
    pub(crate) fn len(&self) -> usize {
        self.bindings.len()
    }

    #[cfg_attr(not(test), allow(dead_code))]
    #[must_use]
    pub(crate) fn is_empty(&self) -> bool {
        self.bindings.is_empty()
    }

    #[cfg_attr(not(test), allow(dead_code))]
    #[must_use]
    pub(crate) fn picture_record_count(&self) -> usize {
        self.picture_records
    }

    #[cfg_attr(not(test), allow(dead_code))]
    pub(crate) fn clear_bindings(&mut self) {
        self.bindings.clear();
    }

    /// Returns the most recently mounted live gallery stage `NodeId`, if any.
    #[must_use]
    pub(crate) fn active_stage_node(&self, engine: &UiEngine) -> Option<NodeId> {
        self.bindings
            .iter()
            .max_by_key(|(id, _)| **id)
            .map(|(_, b)| b.node)
            .filter(|&node| engine.contains_node(node))
    }

    /// Returns the decoded `sk::Image` currently bound to the active center slide,
    /// used by `App::gallery_pointer` to compute exact fit bounds for zooming.
    #[must_use]
    pub(crate) fn active_image(&self, engine: &UiEngine) -> Option<sk::Image> {
        let (_, binding) = self.bindings.iter().max_by_key(|(id, _)| **id)?;
        if !engine.contains_node(binding.node) {
            return None;
        }
        engine
            .get_slot(binding.slots[1].slot)
            .ok()
            .and_then(|opt| opt.clone())
    }

    /// Mirrors `Viewer`'s native pose, alpha, slide transforms, and spatial anchor
    /// directly into native LIM slots (zero QuickJS re-entry, zero `PictureRecorder`).
    pub(crate) fn sync_viewer(&mut self, engine: &mut UiEngine, viewer: &Viewer) -> Result<bool> {
        if self.bindings.is_empty() {
            return Ok(false);
        }
        let pose = viewer.pose_value();
        let alpha = viewer.alpha_value().clamp(0.0, 1.0);
        let anchor = viewer.anchor_rect();
        let mut dirty = false;
        for binding in self.bindings.values_mut() {
            if !engine.contains_node(binding.node) {
                continue;
            }
            let anchor_changed = {
                let mut cfg = binding.render_cfg.borrow_mut();
                if cfg.anchor != anchor {
                    cfg.anchor = anchor;
                    true
                } else {
                    false
                }
            };
            if anchor_changed {
                binding.bump_cfg_slot(engine)?;
                dirty = true;
            }
            if engine.get_slot(binding.pose_slot).ok().copied() != Some(pose) {
                engine.set_slot(binding.pose_slot, pose)?;
                dirty = true;
            }
            if engine.get_slot(binding.alpha_slot).ok().copied() != Some(alpha) {
                engine.set_slot(binding.alpha_slot, alpha)?;
                dirty = true;
            }
            if binding.sync_slide_transforms(engine, pose, alpha)? {
                dirty = true;
            }
        }
        Ok(dirty)
    }

    /// Returns `true` if any active gallery slide fade-in clock is running.
    #[must_use]
    pub(crate) fn animating(&self) -> bool {
        self.bindings
            .values()
            .any(|b| b.slots.iter().any(|s| s.fade.active()))
    }

    /// Advances active 160 ms fade-in clocks on gallery slides.
    pub(crate) fn animate(
        &mut self,
        engine: &mut UiEngine,
        now: Instant,
        reduced: bool,
    ) -> Result<bool> {
        let mut dirty = false;
        for binding in self.bindings.values_mut() {
            if !engine.contains_node(binding.node) {
                continue;
            }
            let effective_reduced = reduced || binding.reduced;
            for slide in &mut binding.slots {
                if slide.fade.active() {
                    dirty |= slide
                        .fade
                        .tick(engine, slide.fade_slot, now, effective_reduced)?;
                }
            }
        }
        Ok(dirty)
    }

    /// Commit the current measured stage once after the TS layout transaction.
    /// Texture scans and upgrades never own or reinitialize input state.
    pub(crate) fn mount_active(&self, engine: &UiEngine, viewer: &mut Viewer, reduced: bool) {
        if let Some((_, b)) = self
            .bindings
            .iter()
            .filter(|(_, b)| engine.contains_node(b.node) && engine.contains_node(b.clip_node))
            .max_by_key(|(id, _)| **id)
            && let Some(slide) = b.slides.get(b.index)
            && !b.stage.is_empty()
        {
            viewer.mount(
                b.stage,
                b.index,
                b.slides.len(),
                reduced || b.reduced,
                slide.intrinsic,
            );
        }
    }

    /// Resolve the current full image and adjacent previews.
    pub(crate) fn scan_slides(
        &mut self,
        engine: &mut UiEngine,
        media_images: &MediaImageStore,
        images: &mut Images,
        viewer: &Viewer,
        dpr: f32,
        reduced: bool,
    ) -> Result<bool> {
        if self.bindings.is_empty() {
            return Ok(false);
        }
        let mut dirty = false;
        for binding in self.bindings.values_mut() {
            if !engine.contains_node(binding.node) || !engine.contains_node(binding.clip_node) {
                continue;
            }
            let anchor = viewer.anchor_rect();
            let prev_idx = binding.index.checked_sub(1);
            let cur_idx = (binding.index < binding.slides.len()).then_some(binding.index);
            let next_idx = (binding.index + 1 < binding.slides.len()).then_some(binding.index + 1);
            let indices = [prev_idx, cur_idx, next_idx];

            let mut next_slides = [None, None, None];
            for (slot_idx, slide_idx) in indices.iter().enumerate() {
                next_slides[slot_idx] = slide_idx
                    .and_then(|i| binding.slides.get(i))
                    .map(|m| m.intrinsic);
            }
            let next_cfg = RenderSlideConfig {
                stage: binding.stage,
                anchor,
                slides: next_slides,
            };
            let cfg_changed = {
                let mut cfg = binding.render_cfg.borrow_mut();
                if *cfg != next_cfg {
                    *cfg = next_cfg;
                    true
                } else {
                    false
                }
            };
            if cfg_changed {
                binding.bump_cfg_slot(engine)?;
                dirty = true;
            }

            let effective_reduced = reduced || binding.reduced;
            // Order center slide first in the fetch queue, then neighbours.
            for slot_idx in [1usize, 0, 2] {
                let target_key = indices[slot_idx]
                    .and_then(|i| binding.slides.get(i))
                    .map(|m| m.asset_key.as_str())
                    .unwrap_or("");
                let slot_state = &mut binding.slots[slot_idx];
                if slot_state.asset_key != target_key {
                    slot_state.asset_key = target_key.to_owned();
                    slot_state.reset();
                    engine.set_slot(slot_state.slot, None)?;
                    engine.set_slot(slot_state.underlay_slot, None)?;
                    engine.set_slot(slot_state.fade_slot, 1.0)?;
                    if let Some(u_fade) = slot_state.underlay_fade_slot {
                        engine.set_slot(u_fade, 1.0)?;
                    }
                    dirty = true;
                }
                if target_key.is_empty() {
                    continue;
                }
                let Some(url) = media_images.resolve_asset(target_key) else {
                    continue;
                };
                let role = if slot_idx == 1 {
                    ImageRole::Viewer
                } else {
                    ImageRole::Thumbnail
                };
                let target_tier = role.target_tier(
                    binding.stage.width().max(1.0),
                    binding.stage.height().max(1.0),
                    dpr,
                );
                if slot_state.stage.is_full()
                    && slot_state
                        .loaded_tier
                        .is_some_and(|loaded| loaded >= target_tier)
                {
                    continue;
                }
                let previous = slot_state.stage;
                if let Some(frame) = images.request_progressive(url, role, target_tier, previous) {
                    let cached = !slot_state.awaiting;
                    slot_state.apply_resolved_frame(
                        engine,
                        frame.image,
                        frame.stage,
                        Some(frame.tier),
                        cached,
                        effective_reduced,
                    )?;
                    dirty = true;
                } else if !slot_state.stage.is_full() {
                    slot_state.awaiting = true;
                }
            }

            let has_center_pixels = engine
                .get_slot(binding.slots[1].slot)
                .ok()
                .is_some_and(Option::is_some);
            if binding.last_loaded.get() != has_center_pixels {
                binding.last_loaded.set(has_center_pixels);
                engine.set_slot(
                    binding.loaded_slot,
                    if has_center_pixels { 1.0 } else { 0.0 },
                )?;
                dirty = true;
            }
            let pose = viewer.pose_value();
            let alpha = viewer.alpha_value().clamp(0.0, 1.0);
            if engine.get_slot(binding.pose_slot).ok().copied() != Some(pose) {
                engine.set_slot(binding.pose_slot, pose)?;
                dirty = true;
            }
            if engine.get_slot(binding.alpha_slot).ok().copied() != Some(alpha) {
                engine.set_slot(binding.alpha_slot, alpha)?;
                dirty = true;
            }
            if binding.sync_slide_transforms(engine, pose, alpha)? {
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

fn parse_f32(val: &Value<'_>, field: &str) -> std::result::Result<f32, String> {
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

fn parse_u32(val: &Value<'_>, field: &str) -> std::result::Result<u32, String> {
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

struct ParsedBindSpec {
    slides: Vec<SlideMeta>,
    index: usize,
    stage: Rect,
    reduced: bool,
}

fn parse_bind_spec(val: &Value<'_>) -> std::result::Result<ParsedBindSpec, String> {
    let Some(obj) = val.as_object() else {
        return Err("TypeMismatch: expected gallery spec object".to_owned());
    };
    let slides_val: Value<'_> = obj.get("slides").map_err(|e| format!("JsError: {e}"))?;
    let Some(arr) = slides_val.as_array() else {
        return Err("TypeMismatch: expected slides array".to_owned());
    };
    if arr.len() > MAX_GALLERY_SLIDES {
        return Err("InvalidSpec: too many gallery slides".to_owned());
    }
    let mut slides = Vec::with_capacity(arr.len());
    for i in 0..arr.len() {
        let item: Value<'_> = arr.get(i).map_err(|e| format!("JsError: {e}"))?;
        let Some(sobj) = item.as_object() else {
            return Err("TypeMismatch: expected slide object".to_owned());
        };
        let key_val: Value<'_> = sobj.get("assetKey").map_err(|e| format!("JsError: {e}"))?;
        let asset_key = key_val
            .as_string()
            .and_then(|s| s.to_string().ok())
            .unwrap_or_default();
        let w = sobj
            .get::<_, Value<'_>>("width")
            .ok()
            .and_then(|v| parse_f32(&v, "width").ok())
            .unwrap_or(0.0)
            .max(0.0);
        let h = sobj
            .get::<_, Value<'_>>("height")
            .ok()
            .and_then(|v| parse_f32(&v, "height").ok())
            .unwrap_or(0.0)
            .max(0.0);
        slides.push(SlideMeta {
            asset_key,
            intrinsic: [w, h],
        });
    }
    let index_val: Value<'_> = obj.get("index").map_err(|e| format!("JsError: {e}"))?;
    let raw_index = parse_u32(&index_val, "index")? as usize;
    let index = if slides.is_empty() {
        0
    } else {
        raw_index.min(slides.len() - 1)
    };
    let rect_val: Value<'_> = obj.get("stageRect").map_err(|e| format!("JsError: {e}"))?;
    let Some(rarr) = rect_val.as_array() else {
        return Err("TypeMismatch: expected stageRect tuple".to_owned());
    };
    if rarr.len() != 4 {
        return Err("InvalidSpec: stageRect must have length 4".to_owned());
    }
    let sx = parse_f32(
        &rarr
            .get::<Value<'_>>(0)
            .map_err(|e| format!("JsError: {e}"))?,
        "stageRect[0]",
    )?;
    let sy = parse_f32(
        &rarr
            .get::<Value<'_>>(1)
            .map_err(|e| format!("JsError: {e}"))?,
        "stageRect[1]",
    )?;
    let sw = parse_f32(
        &rarr
            .get::<Value<'_>>(2)
            .map_err(|e| format!("JsError: {e}"))?,
        "stageRect[2]",
    )?
    .max(1.0);
    let sh = parse_f32(
        &rarr
            .get::<Value<'_>>(3)
            .map_err(|e| format!("JsError: {e}"))?,
        "stageRect[3]",
    )?
    .max(1.0);
    let reduced = obj
        .get::<_, Value<'_>>("reduced")
        .ok()
        .and_then(|v| v.as_bool())
        .unwrap_or(false);
    Ok(ParsedBindSpec {
        slides,
        index,
        stage: Rect::from_xywh(sx, sy, sw, sh),
        reduced,
    })
}

#[derive(Clone, Copy)]
struct SlideBindSlots {
    pose: Slot<[f32; 4]>,
    alpha: Slot<f32>,
    cfg: Slot<f32>,
    images: [Slot<Option<sk::Image>>; 3],
    underlays: [Slot<Option<sk::Image>>; 3],
    fades: [Slot<f32>; 3],
    underlay_fades: [Option<Slot<f32>>; 3],
    transforms: [Slot<sk::Matrix>; 3],
}

fn configure_slide_nodes(
    engine: &mut UiEngine,
    slide_nodes: [NodeId; 3],
    clip_node: NodeId,
    slots: SlideBindSlots,
    render_cfg: Rc<RefCell<RenderSlideConfig>>,
) -> std::result::Result<(), lim_ui_core::EngineError> {
    let sampling = sk::SamplingOptions::new(sk::FilterMode::Linear, sk::MipmapMode::Linear);
    let unit_rect = Rect::from_wh(1.0, 1.0);
    for slot_idx in 0..3 {
        let fade_slot = slots.fades[slot_idx];
        let underlay_paint = slots.underlay_fades[slot_idx].map(|underlay_fade_slot| {
            Reactive::dynamic([underlay_fade_slot.into()], move |ctx| {
                let alpha = ctx.read(underlay_fade_slot)?.clamp(0.0, 1.0);
                let mut paint = sk::Paint::default();
                paint.set_alpha_f(alpha);
                Ok(paint)
            })
        });
        engine.set_visual(
            slide_nodes[slot_idx],
            VisualSpec {
                shape: Reactive::Static(NodeShape::SelfBox),
                clip: ClipScope::None,
                hit: HitMode::IgnoreSubtree,
                transform: Prop::Slot(slots.transforms[slot_idx]),
                transform_bounds: BoundsPolicy::Auto,
                scroll: None,
                layer: None,
                z_index: 0,
                portal: None,
                underlay: vec![DrawOp::Image {
                    image: ImageSource::Slot(slots.underlays[slot_idx]),
                    src: None,
                    dst: Some(Reactive::Static(unit_rect)),
                    sampling,
                    paint: underlay_paint,
                    bounds: BoundsPolicy::Envelope(unit_rect),
                }],
                content: vec![DrawOp::Image {
                    image: ImageSource::Slot(slots.images[slot_idx]),
                    src: None,
                    dst: Some(Reactive::Static(unit_rect)),
                    sampling,
                    paint: Some(Reactive::dynamic([fade_slot.into()], move |ctx| {
                        let alpha = ctx.read(fade_slot)?.clamp(0.0, 1.0);
                        let mut paint = sk::Paint::default();
                        paint.set_alpha_f(alpha);
                        Ok(paint)
                    })),
                    bounds: BoundsPolicy::Envelope(unit_rect),
                }],
                overlay: Vec::new(),
            },
        )?;
    }

    let pose_slot = slots.pose;
    let alpha_slot = slots.alpha;
    let center_image_slot = slots.images[1];
    let cfg_slot = slots.cfg;
    let clip_deps: [Dependency; 4] = [
        pose_slot.into(),
        alpha_slot.into(),
        center_image_slot.into(),
        cfg_slot.into(),
    ];
    engine.set_visual(
        clip_node,
        VisualSpec {
            shape: Reactive::dynamic(clip_deps, move |ctx| {
                let pose = *ctx.read(pose_slot)?;
                let phase = ctx.read(alpha_slot)?.clamp(0.0, 1.0);
                let _ = ctx.read(cfg_slot)?;
                let cfg = render_cfg.borrow();
                let Some(intrinsic) = cfg.slides[1] else {
                    return Ok(NodeShape::SelfBox);
                };
                let img = ctx.read(center_image_slot)?;
                let frame = Frame {
                    stage: cfg.stage,
                    intrinsic,
                };
                let (clip, _, radius) = frame.layout(img.as_ref(), pose, phase, 0, cfg.anchor);
                if radius > 0.05 {
                    Ok(NodeShape::RRect(RRect::new_rect_xy(clip, radius, radius)))
                } else {
                    Ok(NodeShape::Rect(clip))
                }
            }),
            clip: ClipScope::Children,
            hit: HitMode::IgnoreSubtree,
            ..VisualSpec::default()
        },
    )?;

    Ok(())
}

/// Installs global `__lim_gallery_surface` into the QuickJS context.
pub(crate) fn install<'js>(
    ctx: &Ctx<'js>,
    engine: EngineHandle,
    store: Rc<RefCell<GallerySurfaceStore>>,
) -> rquickjs::Result<()> {
    let ns = Object::new(ctx.clone())?;

    // bind(node, slideNodes, clipNode, slots, spec) -> { id }
    {
        let eng = engine.clone();
        let st = Rc::clone(&store);
        ns.set(
            "bind",
            Function::new(
                ctx.clone(),
                move |ctx: Ctx<'js>,
                      node_val: Value<'js>,
                      slide_nodes_val: Value<'js>,
                      clip_node_val: Value<'js>,
                      slots_val: Value<'js>,
                      spec_val: Value<'js>|
                      -> rquickjs::Result<Object<'js>> {
                    let node = to_js_binding(&ctx, eng.extract_node_id(&node_val))?;
                    let clip_node = to_js_binding(&ctx, eng.extract_node_id(&clip_node_val))?;
                    let Some(slide_arr) = slide_nodes_val.as_array() else {
                        return Err(throw_js(&ctx, "TypeMismatch: expected slideNodes array"));
                    };
                    if slide_arr.len() != 3 {
                        return Err(throw_js(
                            &ctx,
                            "InvalidSpec: slideNodes must have length 3",
                        ));
                    }
                    let slide_nodes = [
                        to_js_binding(
                            &ctx,
                            eng.extract_node_id(&slide_arr.get::<Value<'_>>(0)?),
                        )?,
                        to_js_binding(
                            &ctx,
                            eng.extract_node_id(&slide_arr.get::<Value<'_>>(1)?),
                        )?,
                        to_js_binding(
                            &ctx,
                            eng.extract_node_id(&slide_arr.get::<Value<'_>>(2)?),
                        )?,
                    ];

                    let Some(slots_obj) = slots_val.as_object() else {
                        return Err(throw_js(&ctx, "TypeMismatch: expected slots object"));
                    };
                    let pose_slot = to_js_binding(
                        &ctx,
                        eng.extract_slot_vec4(&slots_obj.get::<_, Value<'_>>("poseSlot")?),
                    )?;
                    let alpha_slot = to_js_binding(
                        &ctx,
                        eng.extract_slot_scalar(&slots_obj.get::<_, Value<'_>>("alphaSlot")?),
                    )?;
                    let loaded_slot = to_js_binding(
                        &ctx,
                        eng.extract_slot_scalar(&slots_obj.get::<_, Value<'_>>("loadedSlot")?),
                    )?;
                    let cfg_slot = to_js_binding(
                        &ctx,
                        eng.extract_slot_scalar(&slots_obj.get::<_, Value<'_>>("cfgSlot")?),
                    )?;
                    let img_arr_val: Value<'_> = slots_obj.get("imageSlots")?;
                    let Some(img_arr) = img_arr_val.as_array() else {
                        return Err(throw_js(&ctx, "TypeMismatch: expected imageSlots array"));
                    };
                    let underlay_arr_val: Value<'_> = slots_obj.get("underlaySlots")?;
                    let Some(underlay_arr) = underlay_arr_val.as_array() else {
                        return Err(throw_js(
                            &ctx,
                            "TypeMismatch: expected underlaySlots array",
                        ));
                    };
                    let fade_arr_val: Value<'_> = slots_obj.get("fadeSlots")?;
                    let Some(fade_arr) = fade_arr_val.as_array() else {
                        return Err(throw_js(&ctx, "TypeMismatch: expected fadeSlots array"));
                    };
                    let xform_arr_val: Value<'_> = slots_obj.get("transformSlots")?;
                    let Some(xform_arr) = xform_arr_val.as_array() else {
                        return Err(throw_js(
                            &ctx,
                            "TypeMismatch: expected transformSlots array",
                        ));
                    };
                    if img_arr.len() != 3
                        || underlay_arr.len() != 3
                        || fade_arr.len() != 3
                        || xform_arr.len() != 3
                    {
                        return Err(throw_js(
                            &ctx,
                            "InvalidSpec: imageSlots, underlaySlots, fadeSlots, and transformSlots must have length 3",
                        ));
                    }
                    let image_slots = [
                        to_js_binding(&ctx, eng.extract_slot_image(&img_arr.get::<Value<'_>>(0)?))?,
                        to_js_binding(&ctx, eng.extract_slot_image(&img_arr.get::<Value<'_>>(1)?))?,
                        to_js_binding(&ctx, eng.extract_slot_image(&img_arr.get::<Value<'_>>(2)?))?,
                    ];
                    let underlay_slots = [
                        to_js_binding(
                            &ctx,
                            eng.extract_slot_image(&underlay_arr.get::<Value<'_>>(0)?),
                        )?,
                        to_js_binding(
                            &ctx,
                            eng.extract_slot_image(&underlay_arr.get::<Value<'_>>(1)?),
                        )?,
                        to_js_binding(
                            &ctx,
                            eng.extract_slot_image(&underlay_arr.get::<Value<'_>>(2)?),
                        )?,
                    ];
                    let fade_slots = [
                        to_js_binding(
                            &ctx,
                            eng.extract_slot_scalar(&fade_arr.get::<Value<'_>>(0)?),
                        )?,
                        to_js_binding(
                            &ctx,
                            eng.extract_slot_scalar(&fade_arr.get::<Value<'_>>(1)?),
                        )?,
                        to_js_binding(
                            &ctx,
                            eng.extract_slot_scalar(&fade_arr.get::<Value<'_>>(2)?),
                        )?,
                    ];
                    let underlay_fade_slots = match slots_obj.get::<_, Value<'_>>("underlayFadeSlots")
                    {
                        Ok(val) if !val.is_undefined() && !val.is_null() => {
                            let Some(uf_arr) = val.as_array() else {
                                return Err(throw_js(
                                    &ctx,
                                    "TypeMismatch: expected underlayFadeSlots array",
                                ));
                            };
                            if uf_arr.len() != 3 {
                                return Err(throw_js(
                                    &ctx,
                                    "InvalidSpec: underlayFadeSlots must have length 3",
                                ));
                            }
                            [
                                Some(to_js_binding(
                                    &ctx,
                                    eng.extract_slot_scalar(&uf_arr.get::<Value<'_>>(0)?),
                                )?),
                                Some(to_js_binding(
                                    &ctx,
                                    eng.extract_slot_scalar(&uf_arr.get::<Value<'_>>(1)?),
                                )?),
                                Some(to_js_binding(
                                    &ctx,
                                    eng.extract_slot_scalar(&uf_arr.get::<Value<'_>>(2)?),
                                )?),
                            ]
                        }
                        _ => [None, None, None],
                    };
                    let transform_slots = [
                        to_js_binding(
                            &ctx,
                            eng.extract_slot_matrix(&xform_arr.get::<Value<'_>>(0)?),
                        )?,
                        to_js_binding(
                            &ctx,
                            eng.extract_slot_matrix(&xform_arr.get::<Value<'_>>(1)?),
                        )?,
                        to_js_binding(
                            &ctx,
                            eng.extract_slot_matrix(&xform_arr.get::<Value<'_>>(2)?),
                        )?,
                    ];
                    let parsed = parse_bind_spec(&spec_val).map_err(|m| throw_js(&ctx, m))?;

                    let render_cfg = Rc::new(RefCell::new(RenderSlideConfig {
                        stage: parsed.stage,
                        anchor: None,
                        slides: [None, None, None],
                    }));
                    let cfg_clone = Rc::clone(&render_cfg);
                    let bind_slots = SlideBindSlots {
                        pose: pose_slot,
                        alpha: alpha_slot,
                        cfg: cfg_slot,
                        images: image_slots,
                        underlays: underlay_slots,
                        fades: fade_slots,
                        underlay_fades: underlay_fade_slots,
                        transforms: transform_slots,
                    };
                    to_js_binding(
                        &ctx,
                        eng.with_engine(|engine| {
                            configure_slide_nodes(
                                engine,
                                slide_nodes,
                                clip_node,
                                bind_slots,
                                cfg_clone,
                            )
                        }),
                    )?;

                    let mut guard = st
                        .try_borrow_mut()
                        .map_err(|_| throw_js(&ctx, "ReentrantBorrow: GallerySurfaceStore"))?;
                    guard.next_id = guard.next_id.wrapping_add(1).max(1);
                    let id = guard.next_id;
                    guard.bindings.insert(
                        id,
                        GalleryBinding {
                            node,
                            clip_node,
                            pose_slot,
                            alpha_slot,
                            loaded_slot,
                            cfg_slot,
                            cfg_rev: 0.0,
                            slots: [
                                SlideLoadState::new(
                                    slide_nodes[0],
                                    image_slots[0],
                                    underlay_slots[0],
                                    fade_slots[0],
                                    underlay_fade_slots[0],
                                    transform_slots[0],
                                ),
                                SlideLoadState::new(
                                    slide_nodes[1],
                                    image_slots[1],
                                    underlay_slots[1],
                                    fade_slots[1],
                                    underlay_fade_slots[1],
                                    transform_slots[1],
                                ),
                                SlideLoadState::new(
                                    slide_nodes[2],
                                    image_slots[2],
                                    underlay_slots[2],
                                    fade_slots[2],
                                    underlay_fade_slots[2],
                                    transform_slots[2],
                                ),
                            ],
                            slides: parsed.slides,
                            index: parsed.index,
                            stage: parsed.stage,
                            reduced: parsed.reduced,
                            render_cfg,
                            last_loaded: Cell::new(false),
                        },
                    );
                    let out = Object::new(ctx.clone())?;
                    out.set("id", id)?;
                    Ok(out)
                },
            )?,
        )?;
    }

    // update(id, spec) -> void
    {
        let st = Rc::clone(&store);
        ns.set(
            "update",
            Function::new(
                ctx.clone(),
                move |ctx: Ctx<'js>,
                      id_val: Value<'js>,
                      spec_val: Value<'js>|
                      -> rquickjs::Result<()> {
                    let id = parse_u32(&id_val, "id").map_err(|m| throw_js(&ctx, m))?;
                    let parsed = parse_bind_spec(&spec_val).map_err(|m| throw_js(&ctx, m))?;
                    let mut guard = st
                        .try_borrow_mut()
                        .map_err(|_| throw_js(&ctx, "ReentrantBorrow: GallerySurfaceStore"))?;
                    if let Some(binding) = guard.bindings.get_mut(&id) {
                        binding.slides = parsed.slides;
                        binding.index = parsed.index;
                        binding.stage = parsed.stage;
                        binding.reduced = parsed.reduced;
                    }
                    Ok(())
                },
            )?,
        )?;
    }

    // unbind(id) -> boolean
    {
        let st = store;
        ns.set(
            "unbind",
            Function::new(
                ctx.clone(),
                move |ctx: Ctx<'js>, id_val: Value<'js>| -> rquickjs::Result<bool> {
                    let id = parse_u32(&id_val, "id").map_err(|m| throw_js(&ctx, m))?;
                    let mut guard = st
                        .try_borrow_mut()
                        .map_err(|_| throw_js(&ctx, "ReentrantBorrow: GallerySurfaceStore"))?;
                    Ok(guard.bindings.remove(&id).is_some())
                },
            )?,
        )?;
    }

    ctx.globals().set("__lim_gallery_surface", ns)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use lim_rquickjs::{EnginePhase, LimJsRuntime};
    use lim_ui_core::{Background, RepaintRegion, ReplayRequest, ViewportId};
    use std::time::Duration;

    fn solid_rgba(width: u32, height: u32, rgba: [u8; 4]) -> sk::Image {
        let mut bytes = Vec::with_capacity((width * height * 4) as usize);
        for _ in 0..(width * height) {
            bytes.extend_from_slice(&rgba);
        }
        lim_image::image_from_rgba8888(width, height, true, &bytes).unwrap()
    }

    fn render_center_color(
        handle: &EngineHandle,
        surface: &mut sk::Surface,
    ) -> Result<sk::Color> {
        handle.with_prepare_frame(|engine| {
            let frame = engine.prepare_frame(ViewportId(0))?;
            frame.replay_frame(
                surface.canvas(),
                ReplayRequest {
                    repaint: RepaintRegion::Full,
                    background: Background::Clear(sk::Color4f::new(0.0, 0.0, 0.0, 1.0)),
                },
            )?;
            frame.commit_frame();
            Ok(())
        })?;
        Ok(surface
            .image_snapshot()
            .peek_pixels()
            .unwrap()
            .get_color((100, 100)))
    }

    #[test]
    fn c2_16_mid_fade_full_arrival_has_zero_brightness_jump_dual_blend_and_zero_picture_records()
    -> Result<()> {
        let handle = EngineHandle::new(UiEngine::new());
        let vm = LimJsRuntime::new(handle.clone())?;
        let store = Rc::new(RefCell::new(GallerySurfaceStore::new()));
        {
            let _phase = handle.enter_phase(EnginePhase::Script)?;
            vm.with_ctx(|ctx| install(&ctx, handle.clone(), Rc::clone(&store)))
                .map_err(|e| anyhow::anyhow!("install gallery_surface failed: {e}"))?;
        }

        let mut media_images = MediaImageStore::new();
        let asset_key =
            media_images.register_asset("http://127.0.0.1:18080/media/c216-gallery-mid-fade");

        let bind_js = format!(
            r#"(() => {{
                const e = __lim_core.engine;
                const t = __lim_core.taffy;
                const root = e.createViewport(0, {{ width: 200, height: 200 }}, 1);
                function fullBox() {{
                    const st = t.Style.default();
                    st.position = t.Position.Absolute;
                    st.inset = {{
                        left: t.LengthPercentageAuto.length(0),
                        top: t.LengthPercentageAuto.length(0),
                        right: t.LengthPercentageAuto.AUTO,
                        bottom: t.LengthPercentageAuto.AUTO,
                    }};
                    st.size = {{ width: t.Dimension.length(200), height: t.Dimension.length(200) }};
                    return st;
                }}
                const canvas = e.createNode(0, fullBox());
                const clip = e.createNode(0, fullBox());
                const s0 = e.createNode(0, fullBox());
                const s1 = e.createNode(0, fullBox());
                const s2 = e.createNode(0, fullBox());
                e.appendChild(root, canvas);
                e.appendChild(canvas, s0);
                e.appendChild(canvas, s2);
                e.appendChild(canvas, clip);
                e.appendChild(clip, s1);

                const zero = [0, 0, 0, 0, 0, 0, 0, 0, 1];
                const slots = {{
                    poseSlot: e.createSlot('vec4', [1, 0, 0, 0]),
                    alphaSlot: e.createSlot('scalar', 1),
                    loadedSlot: e.createSlot('scalar', 0),
                    cfgSlot: e.createSlot('scalar', 0),
                    imageSlots: [
                        e.createSlot('image', null),
                        e.createSlot('image', null),
                        e.createSlot('image', null),
                    ],
                    underlaySlots: [
                        e.createSlot('image', null),
                        e.createSlot('image', null),
                        e.createSlot('image', null),
                    ],
                    fadeSlots: [
                        e.createSlot('scalar', 1),
                        e.createSlot('scalar', 1),
                        e.createSlot('scalar', 1),
                    ],
                    underlayFadeSlots: [
                        e.createSlot('scalar', 1),
                        e.createSlot('scalar', 1),
                        e.createSlot('scalar', 1),
                    ],
                    transformSlots: [
                        e.createSlot('matrix', zero),
                        e.createSlot('matrix', zero),
                        e.createSlot('matrix', zero),
                    ],
                }};
                const res = __lim_gallery_surface.bind(
                    canvas,
                    [s0, s1, s2],
                    clip,
                    slots,
                    {{
                        slides: [{{ assetKey: {asset_key:?}, width: 200, height: 200 }}],
                        index: 0,
                        stageRect: [0, 0, 200, 200],
                        reduced: false,
                    }},
                );
                globalThis.__c216 = {{ res, slots }};
                return res.id > 0;
            }})()"#
        );
        assert!(vm.eval::<bool>(&bind_js)?);

        let rt = tokio::runtime::Builder::new_current_thread().build()?;
        let mut images = Images::new(rt.handle().clone())?;
        let viewer = handle.with_engine(|engine| Ok(Viewer::new(engine)))?;

        // Run production `scan_slides` once to initialize `render_cfg`, viewer mount, and awaiting state.
        let _ = handle.with_engine(|engine| {
            Ok(store.borrow_mut().scan_slides(
                engine,
                &media_images,
                &mut images,
                &viewer,
                1.0,
                false,
            ))
        })??;
        assert_eq!(store.borrow().picture_record_count(), 0);

        let preview_red = solid_rgba(200, 200, [240, 40, 40, 255]);
        let full_green = solid_rgba(200, 200, [40, 220, 60, 255]);
        let mut surface = sk::surfaces::raster_n32_premul((200, 200)).unwrap();

        // 1. Async preview arrives and advances to t=40ms (mid-fade, progress=0.25, eased=0.4375).
        let t0 = Instant::now();
        handle.with_engine(|engine| {
            let res: Result<()> = (|| {
                let mut st = store.borrow_mut();
                let binding = st.bindings.values_mut().next().unwrap();
                binding.slots[1].apply_resolved_frame(
                    engine,
                    preview_red,
                    ImageStage::Lqip,
                    Some(ImageTier::Small),
                    false,
                    false,
                )?;
                binding.sync_slide_transforms(engine, viewer.pose_value(), viewer.alpha_value())?;
                Ok(())
            })();
            Ok(res)
        })??;
        for ms in [0u64, 20, 40] {
            let _ = handle.with_engine(|engine| {
                Ok(store
                    .borrow_mut()
                    .animate(engine, t0 + Duration::from_millis(ms), false))
            })??;
        }
        let pre_color = render_center_color(&handle, &mut surface)?;
        assert!(
            pre_color.r() > 80 && pre_color.r() < 130,
            "preview at 40ms must be mid-fade red (~105), got {pre_color:?}"
        );

        // 2. Full original arrives while preview is mid-fade: 0ms composite brightness MUST NOT jump!
        handle.with_engine(|engine| {
            let res: Result<()> = (|| {
                let mut st = store.borrow_mut();
                let binding = st.bindings.values_mut().next().unwrap();
                binding.slots[1].apply_resolved_frame(
                    engine,
                    full_green,
                    ImageStage::Full,
                    Some(ImageTier::Original),
                    false,
                    false,
                )?;
                binding.sync_slide_transforms(engine, viewer.pose_value(), viewer.alpha_value())?;
                Ok(())
            })();
            Ok(res)
        })??;
        let at_0ms = render_center_color(&handle, &mut surface)?;
        assert!(
            (i32::from(at_0ms.r()) - i32::from(pre_color.r())).abs() <= 2
                && (i32::from(at_0ms.g()) - i32::from(pre_color.g())).abs() <= 2
                && (i32::from(at_0ms.b()) - i32::from(pre_color.b())).abs() <= 2,
            "0ms after Full arrival must have zero brightness jump: before={pre_color:?} after={at_0ms:?}"
        );

        // 3. Advance 80ms into Full fade (+20ms anchor + 4x20ms steps): true dual-channel blend!
        let mut t = t0 + Duration::from_millis(40);
        for _ in 0..5 {
            t += Duration::from_millis(20);
            let _ = handle.with_engine(|engine| Ok(store.borrow_mut().animate(engine, t, false)))??;
        }
        let at_80ms = render_center_color(&handle, &mut surface)?;
        assert!(
            at_80ms.r() > 65 && at_80ms.g() > 140,
            "80ms must show true dual-channel blend of red preview + green full, got {at_80ms:?}"
        );

        // 4. Complete full 160ms fade: lands 100% green, clears underlay, resets underlay_fade = 1.0,
        //    and maintains picture_record_count() == 0 throughout.
        for _ in 0..5 {
            t += Duration::from_millis(20);
            let _ = handle.with_engine(|engine| Ok(store.borrow_mut().animate(engine, t, false)))??;
        }
        assert!(!store.borrow().animating());
        let at_end = render_center_color(&handle, &mut surface)?;
        assert!(
            (i32::from(at_end.r()) - 40).abs() <= 2
                && (i32::from(at_end.g()) - 220).abs() <= 2
                && (i32::from(at_end.b()) - 60).abs() <= 2,
            "160ms end must settle to crisp green original, got {at_end:?}"
        );
        handle.with_engine_ref(|engine| {
            let st = store.borrow();
            let slide = &st.bindings.values().next().unwrap().slots[1];
            assert!(engine.get_slot(slide.underlay_slot)?.is_none());
            assert_eq!(*engine.get_slot(slide.fade_slot)?, 1.0);
            assert_eq!(*engine.get_slot(slide.underlay_fade_slot.unwrap())?, 1.0);
            Ok(())
        })?;
        assert_eq!(store.borrow().picture_record_count(), 0);

        handle.with_engine(|engine| Ok(viewer.teardown(engine)))??;
        store.borrow_mut().clear_bindings();
        Ok(())
    }
}
