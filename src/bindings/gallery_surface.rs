//! Scope-managed native image gallery surface adapter (`__lim_gallery_surface`)
//! for TS-owned transforms and crops over progressive textures.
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

use std::{cell::RefCell, collections::HashMap, rc::Rc, time::Instant};

use anyhow::Result;
use lim_rquickjs::{
    BindingError, EngineHandle,
    rquickjs::{self, Ctx, Exception, Function, Object, Value},
};
use lim_ui_core::{
    BoundsPolicy, ClipScope, DrawOp, HitMode, ImageSource, NodeId, NodeShape, Prop, Reactive, Slot,
    UiEngine, VisualSpec,
    skia_safe::{self as sk, RRect, Rect},
};

use crate::{
    bindings::media_image::MediaImageStore,
    image_view::{ImageFade, ImageRole, ImageStage, ImageTier, RevealSpec},
    images::Images,
};

struct TextureRequest {
    slot: usize,
    asset_key: String,
    role: ImageRole,
}

struct SlideLoadState {
    asset_key: String,
    size_slot: Slot<[f32; 2]>,
    slot: Slot<Option<sk::Image>>,
    underlay_slot: Slot<Option<sk::Image>>,
    fade_slot: Slot<f32>,
    underlay_fade_slot: Option<Slot<f32>>,
    fade: ImageFade,
    stage: ImageStage,
    loaded_tier: Option<ImageTier>,
    awaiting: bool,
}

impl SlideLoadState {
    fn new(
        size_slot: Slot<[f32; 2]>,
        slot: Slot<Option<sk::Image>>,
        underlay_slot: Slot<Option<sk::Image>>,
        fade_slot: Slot<f32>,
        underlay_fade_slot: Option<Slot<f32>>,
        reveal: Option<RevealSpec>,
    ) -> Self {
        let mut state = Self {
            asset_key: String::new(),
            size_slot,
            slot,
            underlay_slot,
            fade_slot,
            underlay_fade_slot,
            fade: ImageFade::new(reveal),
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
        self.fade.cancel();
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
        engine.set_slot(
            self.size_slot,
            [image.width() as f32, image.height() as f32],
        )?;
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
    #[cfg(any(test, all(target_os = "android", feature = "fixtures")))]
    pose_slot: Slot<[f32; 4]>,
    alpha_slot: Slot<f32>,
    loaded_slot: Slot<f32>,
    input_slot: Slot<[f32; 4]>,
    slots: [SlideLoadState; 3],
    textures: Vec<TextureRequest>,
    stage: Rect,
    reduced: bool,
}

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
        self.active(engine).map(|binding| binding.node)
    }

    fn active(&self, engine: &UiEngine) -> Option<&GalleryBinding> {
        self.bindings
            .iter()
            .filter(|(_, binding)| engine.contains_node(binding.node))
            .max_by_key(|(id, _)| **id)
            .map(|(_, binding)| binding)
    }

    pub(crate) fn stage(&self, engine: &UiEngine) -> Option<Rect> {
        Some(self.active(engine)?.stage)
    }

    #[cfg(any(test, all(target_os = "android", feature = "fixtures")))]
    pub(crate) fn pose(&self, engine: &UiEngine) -> Option<[f32; 4]> {
        engine
            .get_slot(self.active(engine)?.pose_slot)
            .ok()
            .copied()
    }

    pub(crate) fn alpha(&self, engine: &UiEngine) -> Option<f32> {
        engine
            .get_slot(self.active(engine)?.alpha_slot)
            .ok()
            .copied()
    }

    pub(crate) fn set_input(&self, engine: &mut UiEngine, input: [f32; 4]) -> Result<()> {
        if let Some(binding) = self.active(engine) {
            engine.set_slot(binding.input_slot, input)?;
        }
        Ok(())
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
            if !engine.contains_node(binding.node) || !engine.contains_node(binding.clip_node) {
                for slide in &mut binding.slots {
                    slide.fade.cancel();
                }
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

    /// Resolve only the texture requests declared by TS, in priority order.
    pub(crate) fn scan_slides(
        &mut self,
        engine: &mut UiEngine,
        media_images: &MediaImageStore,
        images: &mut Images,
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
            let effective_reduced = reduced || binding.reduced;
            for request in &binding.textures {
                let target_key = request.asset_key.as_str();
                let slot_state = &mut binding.slots[request.slot];
                if slot_state.asset_key != target_key {
                    slot_state.asset_key = target_key.to_owned();
                    slot_state.reset();
                    engine.set_slot(slot_state.size_slot, [0.0, 0.0])?;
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
                let role = request.role;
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

            // The first request is the TS-selected primary texture. Any decoded
            // tier is sufficient to hide its loading indicator.
            let primary = binding.textures[0].slot;
            let loaded = engine.get_slot(binding.slots[primary].slot)?.is_some();
            dirty |= engine.set_slot(binding.loaded_slot, if loaded { 1.0 } else { 0.0 })?;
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
    reveal: Option<RevealSpec>,
    textures: Vec<TextureRequest>,
    stage: Rect,
    reduced: bool,
}

fn parse_bind_spec(val: &Value<'_>) -> std::result::Result<ParsedBindSpec, String> {
    let Some(obj) = val.as_object() else {
        return Err("TypeMismatch: expected gallery spec object".to_owned());
    };
    let textures_val: Value<'_> = obj.get("textures").map_err(|e| format!("JsError: {e}"))?;
    let Some(arr) = textures_val.as_array().filter(|arr| arr.len() == 3) else {
        return Err("InvalidSpec: expected three texture requests".to_owned());
    };
    let mut textures = Vec::with_capacity(3);
    let mut seen = [false; 3];
    for request in arr.iter::<Object<'_>>() {
        let request = request.map_err(|e| format!("JsError: {e}"))?;
        let raw_slot = request.get("slot").map_err(|e| format!("JsError: {e}"))?;
        let slot = parse_u32(&raw_slot, "slot")? as usize;
        if slot >= seen.len() || seen[slot] {
            return Err("InvalidSpec: invalid or duplicate texture slot".to_owned());
        }
        seen[slot] = true;
        let asset_key = request
            .get("assetKey")
            .map_err(|e| format!("JsError: {e}"))?;
        let original = request
            .get("original")
            .map_err(|e| format!("JsError: {e}"))?;
        textures.push(TextureRequest {
            slot,
            asset_key,
            role: if original {
                ImageRole::Viewer
            } else {
                ImageRole::Thumbnail
            },
        });
    }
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
        reveal: super::media_image::parse_reveal(Some(obj))?,
        textures,
        stage: Rect::from_xywh(sx, sy, sw, sh),
        reduced,
    })
}

#[derive(Clone, Copy)]
struct SlideBindSlots {
    clip: Slot<[f32; 4]>,
    radius: Slot<f32>,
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

    let clip_slot = slots.clip;
    let radius_slot = slots.radius;
    engine.set_visual(
        clip_node,
        VisualSpec {
            shape: Reactive::dynamic([clip_slot.into(), radius_slot.into()], move |ctx| {
                let [x, y, w, h] = *ctx.read(clip_slot)?;
                let clip = Rect::from_xywh(x, y, w, h);
                let radius = *ctx.read(radius_slot)?;
                if radius > 0.0 {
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
                    // All builds validate the transform handle. Only inspection
                    // endpoints need a second reference after registration.
                    let _pose_slot = to_js_binding(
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
                    let input_slot = to_js_binding(
                        &ctx,
                        eng.extract_slot_vec4(&slots_obj.get::<_, Value<'_>>("inputSlot")?),
                    )?;
                    let clip_slot = to_js_binding(
                        &ctx,
                        eng.extract_slot_vec4(&slots_obj.get::<_, Value<'_>>("clipSlot")?),
                    )?;
                    let radius_slot = to_js_binding(
                        &ctx,
                        eng.extract_slot_scalar(&slots_obj.get::<_, Value<'_>>("radiusSlot")?),
                    )?;
                    let sizes: rquickjs::Array<'_> = slots_obj.get("sizeSlots")?;
                    let size_slots = [
                        to_js_binding(&ctx, eng.extract_slot_vec2(&sizes.get::<Value<'_>>(0)?))?,
                        to_js_binding(&ctx, eng.extract_slot_vec2(&sizes.get::<Value<'_>>(1)?))?,
                        to_js_binding(&ctx, eng.extract_slot_vec2(&sizes.get::<Value<'_>>(2)?))?,
                    ];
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

                    let bind_slots = SlideBindSlots {
                        clip: clip_slot,
                        radius: radius_slot,
                        images: image_slots,
                        underlays: underlay_slots,
                        fades: fade_slots,
                        underlay_fades: underlay_fade_slots,
                        transforms: transform_slots,
                    };
                    to_js_binding(
                        &ctx,
                        eng.with_engine(|engine| {
                            configure_slide_nodes(engine, slide_nodes, clip_node, bind_slots)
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
                            #[cfg(any(test, all(target_os = "android", feature = "fixtures")))]
                            pose_slot: _pose_slot,
                            alpha_slot,
                            loaded_slot,
                            input_slot,
                            slots: [
                                SlideLoadState::new(
                                    size_slots[0],
                                    image_slots[0],
                                    underlay_slots[0],
                                    fade_slots[0],
                                    underlay_fade_slots[0],
                                    parsed.reveal,
                                ),
                                SlideLoadState::new(
                                    size_slots[1],
                                    image_slots[1],
                                    underlay_slots[1],
                                    fade_slots[1],
                                    underlay_fade_slots[1],
                                    parsed.reveal,
                                ),
                                SlideLoadState::new(
                                    size_slots[2],
                                    image_slots[2],
                                    underlay_slots[2],
                                    fade_slots[2],
                                    underlay_fade_slots[2],
                                    parsed.reveal,
                                ),
                            ],
                            textures: parsed.textures,
                            stage: parsed.stage,
                            reduced: parsed.reduced,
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
                        binding.textures = parsed.textures;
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
                    inputSlot: e.createSlot('vec4', [0, 0, 0, 0]),
                    clipSlot: e.createSlot('vec4', [0, 0, 200, 200]),
                    radiusSlot: e.createSlot('scalar', 0),
                    sizeSlots: [0, 1, 2].map(() => e.createSlot('vec2', [0, 0])),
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
                        e.createSlot('matrix', [200, 0, 0, 0, 200, 0, 0, 0, 1]),
                        e.createSlot('matrix', zero),
                    ],
                }};
                const res = __lim_gallery_surface.bind(
                    canvas,
                    [s0, s1, s2],
                    clip,
                    slots,
                    {{
                        textures: [
                            {{slot: 1, assetKey: {asset_key:?}, original: true}},
                            {{slot: 0, assetKey: "", original: false}},
                            {{slot: 2, assetKey: "", original: false}},
                        ],
                        stageRect: [0, 0, 200, 200],
                        reveal: {{durationMs: 160, curve: [1/3, 2/3, 2/3, 1]}},
                        reduced: false,
                    }},
                );
                globalThis.__c216 = {{ res, slots }};
                return res.id > 0;
            }})()"#
        );
        assert!(vm.eval::<bool>(&bind_js)?);
        handle.with_engine_ref(|engine| {
            let st = store.borrow();
            assert_eq!(st.pose(engine), Some([1.0, 0.0, 0.0, 0.0]));
            assert_eq!(st.alpha(engine), Some(1.0));
            assert_eq!(st.stage(engine), Some(Rect::from_wh(200.0, 200.0)));
            Ok(())
        })?;

        let rt = tokio::runtime::Builder::new_current_thread().build()?;
        let mut images = Images::new(rt.handle().clone())?;
        // Initialize the production texture requests and awaiting state.
        let _ = handle.with_engine(|engine| {
            Ok(store
                .borrow_mut()
                .scan_slides(engine, &media_images, &mut images, 1.0, false))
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
                assert_eq!(
                    *engine.get_slot(binding.slots[1].size_slot)?,
                    [200.0, 200.0]
                );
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
                assert_eq!(
                    *engine.get_slot(binding.slots[1].size_slot)?,
                    [200.0, 200.0]
                );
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

        store.borrow_mut().clear_bindings();
        Ok(())
    }
}
