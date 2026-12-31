//! Scope-managed native image gallery surface adapter (`__lim_gallery_surface`)
//! bridging pure-TS `ImageViewerPanel` to `crate::gallery::Viewer` and
//! `crate::images::Images`.
//!
//! Security & lifecycle invariants:
//! - Accepts only opaque `assetKey` strings resolved via `MediaImageStore`.
//! - All `Slot` handles are owned by the caller's JS `Scope` and destroyed
//!   strictly after `unbind` and `destroyPicture`.
//! - Zero per-frame QuickJS re-entry: `Viewer` pose/alpha updates write directly
//!   into bound `Slot`s on the Rust owner thread.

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
    Dependency, NodeId, Reactive, ResolveError, Slot, UiEngine,
    skia_safe::{self as sk, RRect, Rect},
};

use crate::{
    bindings::media_image::MediaImageStore,
    gallery::{Frame, Viewer},
    image_view::{ImageFade, ImageRole, ImageStage, ImageTier},
    images::Images,
};

const MAX_GALLERY_SLIDES: usize = 256;

#[derive(Clone, Debug, Default)]
struct SlideMeta {
    asset_key: String,
    intrinsic: [f32; 2],
}

#[derive(Clone, Debug)]
struct RenderSlideConfig {
    stage: Rect,
    anchor: Option<Rect>,
    /// Intrinsic sizes for `[prev, current, next]`, `None` when absent.
    slides: [Option<[f32; 2]>; 3],
}

struct SlideLoadState {
    asset_key: String,
    slot: Slot<Option<sk::Image>>,
    fade_slot: Slot<f32>,
    fade: ImageFade,
    stage: ImageStage,
    loaded_tier: Option<ImageTier>,
    awaiting: bool,
}

impl SlideLoadState {
    fn new(slot: Slot<Option<sk::Image>>, fade_slot: Slot<f32>) -> Self {
        Self {
            asset_key: String::new(),
            slot,
            fade_slot,
            fade: ImageFade::default(),
            stage: ImageStage::Empty,
            loaded_tier: None,
            awaiting: false,
        }
    }

    fn reset(&mut self) {
        self.stage = ImageStage::Empty;
        self.loaded_tier = None;
        self.fade = ImageFade::default();
        self.awaiting = false;
    }
}

struct GalleryBinding {
    node: NodeId,
    pose_slot: Slot<[f32; 4]>,
    alpha_slot: Slot<f32>,
    loaded_slot: Slot<f32>,
    /// `[prev (rel -1), current (rel 0), next (rel +1)]`
    slots: [SlideLoadState; 3],
    slides: Vec<SlideMeta>,
    index: usize,
    stage: Rect,
    reduced: bool,
    render_cfg: Rc<RefCell<RenderSlideConfig>>,
    last_loaded: Cell<bool>,
}

/// Owner-thread store of mounted TS gallery surfaces synced with `Scene.viewer`.
#[derive(Default)]
pub(crate) struct GallerySurfaceStore {
    bindings: HashMap<u32, GalleryBinding>,
    next_id: u32,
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

    /// Mirrors `Viewer`'s native pose, alpha, and spatial anchor into all mounted
    /// gallery surface slots (zero QuickJS re-entry).
    pub(crate) fn sync_viewer(&mut self, engine: &mut UiEngine, viewer: &Viewer) -> Result<bool> {
        if self.bindings.is_empty() {
            return Ok(false);
        }
        let pose = viewer.pose_value();
        let alpha = viewer.alpha_value();
        let anchor = viewer.anchor_rect();
        let mut dirty = false;
        for binding in self.bindings.values() {
            if !engine.contains_node(binding.node) {
                continue;
            }
            {
                let mut cfg = binding.render_cfg.borrow_mut();
                if cfg.anchor != anchor {
                    cfg.anchor = anchor;
                    dirty = true;
                }
            }
            if engine.get_slot(binding.pose_slot).ok().copied() != Some(pose) {
                engine.set_slot(binding.pose_slot, pose)?;
                dirty = true;
            }
            if engine.get_slot(binding.alpha_slot).ok().copied() != Some(alpha) {
                engine.set_slot(binding.alpha_slot, alpha)?;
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
            for slide in &mut binding.slots {
                if slide.fade.active() {
                    dirty |= slide.fade.tick(engine, slide.fade_slot, now, reduced)?;
                }
            }
        }
        Ok(dirty)
    }

    /// Mounts the active gallery binding into `viewer` and drives progressive
    /// image decoding (center = `ImageRole::Viewer` original; ±1 = `Thumbnail`).
    pub(crate) fn scan_slides(
        &mut self,
        engine: &mut UiEngine,
        media_images: &MediaImageStore,
        images: &mut Images,
        viewer: &mut Viewer,
        dpr: f32,
        reduced: bool,
    ) -> Result<bool> {
        if self.bindings.is_empty() {
            return Ok(false);
        }
        let active_id = self.bindings.keys().copied().max();
        let mut dirty = false;
        for (&id, binding) in &mut self.bindings {
            if !engine.contains_node(binding.node) {
                continue;
            }
            let is_active = Some(id) == active_id;
            if is_active && !binding.slides.is_empty() {
                viewer.mount(
                    binding.stage,
                    binding.index,
                    binding.slides.len(),
                    reduced || binding.reduced,
                );
            }
            let anchor = viewer.anchor_rect();
            let prev_idx = binding.index.checked_sub(1);
            let cur_idx = (binding.index < binding.slides.len()).then_some(binding.index);
            let next_idx = (binding.index + 1 < binding.slides.len()).then_some(binding.index + 1);
            let indices = [prev_idx, cur_idx, next_idx];

            {
                let mut cfg = binding.render_cfg.borrow_mut();
                cfg.stage = binding.stage;
                cfg.anchor = anchor;
                for (slot_idx, slide_idx) in indices.iter().enumerate() {
                    cfg.slides[slot_idx] = slide_idx
                        .and_then(|i| binding.slides.get(i))
                        .map(|m| m.intrinsic);
                }
            }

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
                    engine.set_slot(slot_state.fade_slot, 1.0)?;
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
                    let from_empty = engine
                        .get_slot(slot_state.slot)
                        .ok()
                        .is_none_or(Option::is_none);
                    let cached = !slot_state.awaiting;
                    let _ = slot_state.fade.reveal(
                        engine,
                        slot_state.fade_slot,
                        from_empty,
                        cached,
                        true,
                        reduced,
                    )?;
                    engine.set_slot(slot_state.slot, Some(frame.image))?;
                    slot_state.stage = frame.stage;
                    if frame.stage.is_full() {
                        slot_state.loaded_tier = Some(frame.tier);
                        slot_state.awaiting = false;
                    } else {
                        slot_state.awaiting = true;
                    }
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
            let alpha = viewer.alpha_value();
            if engine.get_slot(binding.pose_slot).ok().copied() != Some(pose) {
                engine.set_slot(binding.pose_slot, pose)?;
                dirty = true;
            }
            if engine.get_slot(binding.alpha_slot).ok().copied() != Some(alpha) {
                engine.set_slot(binding.alpha_slot, alpha)?;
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

fn build_gallery_picture(
    pose_slot: Slot<[f32; 4]>,
    alpha_slot: Slot<f32>,
    image_slots: [Slot<Option<sk::Image>>; 3],
    fade_slots: [Slot<f32>; 3],
    render_cfg: Rc<RefCell<RenderSlideConfig>>,
) -> Reactive<sk::Picture> {
    let deps: [Dependency; 8] = [
        pose_slot.into(),
        alpha_slot.into(),
        image_slots[0].into(),
        fade_slots[0].into(),
        image_slots[1].into(),
        fade_slots[1].into(),
        image_slots[2].into(),
        fade_slots[2].into(),
    ];
    Reactive::dynamic(deps, move |ctx| {
        let pose = *ctx.read(pose_slot)?;
        let phase = ctx.read(alpha_slot)?.clamp(0.0, 1.0);
        let cfg = render_cfg.borrow();
        let bounds = Rect::from_wh(
            (cfg.stage.right).max(1.0),
            (cfg.stage.bottom + cfg.stage.top).max(1.0),
        );
        let mut recorder = sk::PictureRecorder::new();
        let canvas = recorder.begin_recording(bounds, false);
        let sampling = sk::SamplingOptions::new(sk::FilterMode::Linear, sk::MipmapMode::Linear);

        // Paint neighbours first (rel -1, +1), then center slide (rel 0) on top.
        for (slot_idx, relative) in [(0usize, -1isize), (2usize, 1isize), (1usize, 0isize)] {
            let Some(intrinsic) = cfg.slides[slot_idx] else {
                continue;
            };
            let Some(img) = ctx.read(image_slots[slot_idx])?.as_ref() else {
                continue;
            };
            let fade = ctx.read(fade_slots[slot_idx])?.clamp(0.0, 1.0);
            if fade <= 0.001 {
                continue;
            }
            let frame = Frame {
                stage: cfg.stage,
                intrinsic,
            };
            let (clip, dst, radius) = frame.layout(Some(img), pose, phase, relative, cfg.anchor);
            if clip.is_empty() || dst.is_empty() {
                continue;
            }
            let mut paint = sk::Paint::default();
            paint.set_anti_alias(true);
            paint.set_alpha_f(fade);
            canvas.save();
            if radius > 0.05 {
                canvas.clip_rrect(
                    RRect::new_rect_xy(clip, radius, radius),
                    sk::ClipOp::Intersect,
                    true,
                );
            } else {
                canvas.clip_rect(clip, sk::ClipOp::Intersect, true);
            }
            canvas.draw_image_rect_with_sampling_options(img, None, dst, sampling, &paint);
            canvas.restore();
        }
        recorder
            .finish_recording_as_picture(None)
            .ok_or(ResolveError::InvalidSkiaObject("gallery_surface"))
    })
}

/// Installs global `__lim_gallery_surface` into the QuickJS context.
pub(crate) fn install<'js>(
    ctx: &Ctx<'js>,
    engine: EngineHandle,
    store: Rc<RefCell<GallerySurfaceStore>>,
) -> rquickjs::Result<()> {
    let ns = Object::new(ctx.clone())?;

    // bind(node, slots, spec) -> { id, picture }
    {
        let eng = engine.clone();
        let st = Rc::clone(&store);
        ns.set(
            "bind",
            Function::new(
                ctx.clone(),
                move |ctx: Ctx<'js>,
                      node_val: Value<'js>,
                      slots_val: Value<'js>,
                      spec_val: Value<'js>|
                      -> rquickjs::Result<Object<'js>> {
                    let node = to_js_binding(&ctx, eng.extract_node_id(&node_val))?;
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
                    let img_arr_val: Value<'_> = slots_obj.get("imageSlots")?;
                    let Some(img_arr) = img_arr_val.as_array() else {
                        return Err(throw_js(&ctx, "TypeMismatch: expected imageSlots array"));
                    };
                    let fade_arr_val: Value<'_> = slots_obj.get("fadeSlots")?;
                    let Some(fade_arr) = fade_arr_val.as_array() else {
                        return Err(throw_js(&ctx, "TypeMismatch: expected fadeSlots array"));
                    };
                    if img_arr.len() != 3 || fade_arr.len() != 3 {
                        return Err(throw_js(
                            &ctx,
                            "InvalidSpec: imageSlots and fadeSlots must have length 3",
                        ));
                    }
                    let image_slots = [
                        to_js_binding(&ctx, eng.extract_slot_image(&img_arr.get::<Value<'_>>(0)?))?,
                        to_js_binding(&ctx, eng.extract_slot_image(&img_arr.get::<Value<'_>>(1)?))?,
                        to_js_binding(&ctx, eng.extract_slot_image(&img_arr.get::<Value<'_>>(2)?))?,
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
                    let parsed = parse_bind_spec(&spec_val).map_err(|m| throw_js(&ctx, m))?;

                    let render_cfg = Rc::new(RefCell::new(RenderSlideConfig {
                        stage: parsed.stage,
                        anchor: None,
                        slides: [None, None, None],
                    }));
                    let cfg_clone = Rc::clone(&render_cfg);
                    let pic_handle = eng.register_reactive_picture(&ctx, move || {
                        build_gallery_picture(
                            pose_slot,
                            alpha_slot,
                            image_slots,
                            fade_slots,
                            Rc::clone(&cfg_clone),
                        )
                    })?;

                    let mut guard = match st.try_borrow_mut() {
                        Ok(g) => g,
                        Err(_) => {
                            let _ = eng.unregister_reactive_picture(&pic_handle);
                            return Err(throw_js(&ctx, "ReentrantBorrow: GallerySurfaceStore"));
                        }
                    };
                    guard.next_id = guard.next_id.wrapping_add(1).max(1);
                    let id = guard.next_id;
                    guard.bindings.insert(
                        id,
                        GalleryBinding {
                            node,
                            pose_slot,
                            alpha_slot,
                            loaded_slot,
                            slots: [
                                SlideLoadState::new(image_slots[0], fade_slots[0]),
                                SlideLoadState::new(image_slots[1], fade_slots[1]),
                                SlideLoadState::new(image_slots[2], fade_slots[2]),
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
                    out.set("picture", pic_handle)?;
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
