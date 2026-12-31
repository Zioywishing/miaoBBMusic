//! Scope-managed progressive image slot adapter bridging TS Signals nodes to
//! `crate::images::Images` and `crate::image_view::ImageFade` without ever
//! exposing proxy URLs or filesystem paths to QuickJS.

#![forbid(unsafe_code)]

use std::{
    cell::{Cell, RefCell},
    collections::{HashMap, HashSet, VecDeque},
    rc::Rc,
    time::Instant,
};

use anyhow::Result;
use lim_rquickjs::{
    BindingError, EngineHandle,
    rquickjs::{
        self, Ctx, Exception, Function, Object, Value,
        function::{Opt, Rest},
    },
};
use lim_ui_core::{
    Dependency, EngineError, NodeId, Reactive, ResolveError, Slot, UiEngine, ViewportId,
    skia_safe::{self as sk, Rect},
};

use crate::{
    image_view::{ImageFade, ImageRole, ImageStage, ImageTier},
    images::Images,
    scene::crop,
};

const MAX_ASSETS: usize = 4096;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct RenderParams {
    fit_contain: bool,
    nearest_sampling: bool,
}

struct MediaImageBinding {
    node: NodeId,
    asset_key: String,
    media_key: String,
    media_title: String,
    radius: f32,
    role: ImageRole,
    fit_contain: bool,
    slot: Slot<Option<sk::Image>>,
    alpha: Slot<f32>,
    fade: ImageFade,
    tier: ImageTier,
    stage: ImageStage,
    awaiting: bool,
    render_params: Rc<Cell<RenderParams>>,
}

#[derive(Clone, Debug)]
struct BindOptions {
    fit_contain: bool,
    radius: f32,
    media_key: String,
    media_title: String,
}

/// Owner-thread store of opaque media asset keys and Scope-managed reactive
/// image slot bindings.
#[derive(Default)]
pub(crate) struct MediaImageStore {
    url_to_key: HashMap<String, String>,
    key_to_url: HashMap<String, String>,
    asset_order: VecDeque<String>,
    next_asset_id: u64,
    bindings: HashMap<u32, MediaImageBinding>,
    next_binding_id: u32,
}

impl MediaImageStore {
    #[must_use]
    pub(crate) fn new() -> Self {
        Self::default()
    }

    /// Registers a host/proxy image URL and returns a stable opaque handle
    /// (`"m:<id>"`) safe to pass into TS Signals props. Empty/whitespace inputs
    /// return `""`.
    pub(crate) fn register_asset(&mut self, url: &str) -> String {
        let trimmed = url.trim();
        if trimmed.is_empty() {
            return String::new();
        }
        if let Some(existing) = self.url_to_key.get(trimmed) {
            return existing.clone();
        }
        self.evict_unused_assets();
        self.next_asset_id = self.next_asset_id.saturating_add(1);
        let key = format!("m:{}", self.next_asset_id);
        self.url_to_key.insert(trimmed.to_owned(), key.clone());
        self.key_to_url.insert(key.clone(), trimmed.to_owned());
        self.asset_order.push_back(key.clone());
        key
    }

    /// Resolves an opaque asset key back to its registered URL on the Rust host side.
    #[must_use]
    pub(crate) fn resolve_asset(&self, key: &str) -> Option<&str> {
        self.key_to_url.get(key).map(String::as_str)
    }

    /// Number of currently mounted Scope-managed image bindings.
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

    /// Drops all active node/slot bindings during `Script::unmount`.
    #[cfg_attr(not(test), allow(dead_code))]
    pub(crate) fn clear_bindings(&mut self) {
        self.bindings.clear();
    }

    /// Returns `true` if any active image binding has a running 160 ms fade-in.
    #[must_use]
    pub(crate) fn animating(&self) -> bool {
        self.bindings.values().any(|b| b.fade.active())
    }

    /// Advances all active fade-in clocks against the frame presentation instant.
    pub(crate) fn animate(
        &mut self,
        engine: &mut UiEngine,
        now: Instant,
        reduced: bool,
    ) -> Result<bool> {
        let mut dirty = false;
        for binding in self.bindings.values_mut() {
            if !binding.fade.active() {
                continue;
            }
            if !engine.contains_node(binding.node) {
                binding.fade = ImageFade::default();
                continue;
            }
            dirty |= binding.fade.tick(engine, binding.alpha, now, reduced)?;
        }
        Ok(dirty)
    }

    /// Scans visible and preload-band bindings using one synchronized spatial
    /// snapshot, requests progressive images, updates image slots, and triggers
    /// cache-hit zero-flash or async 160 ms fade-in reveals.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn scan_visible(
        &mut self,
        engine: &mut UiEngine,
        viewport: ViewportId,
        images: &mut Images,
        w: f32,
        h: f32,
        dpr: f32,
        reduced: bool,
    ) -> Result<bool> {
        let _scope = lim_ui_core::profile::scope("MediaImages");
        if w <= 0.0 || h <= 0.0 || !w.is_finite() || !h.is_finite() {
            return Ok(false);
        }
        if self
            .bindings
            .values()
            .all(|b| b.stage.is_full() || b.asset_key.is_empty())
        {
            return Ok(false);
        }

        // Synchronize Taffy layouts and spatial matrices before reading node sizes.
        {
            let _ = engine.spatial_snapshot(viewport)?;
        }

        let mut candidates: Vec<(u32, NodeId, f32, f32)> = Vec::new();
        for (&id, binding) in &self.bindings {
            if binding.stage.is_full()
                || binding.asset_key.is_empty()
                || !engine.contains_node(binding.node)
            {
                continue;
            }
            let Ok(layout) = engine.layout(binding.node) else {
                continue;
            };
            let bw = layout.size.width;
            let bh = layout.size.height;
            if bw <= 0.0 || bh <= 0.0 || !bw.is_finite() || !bh.is_finite() {
                continue;
            }
            candidates.push((id, binding.node, bw, bh));
        }
        if candidates.is_empty() {
            return Ok(false);
        }
        candidates.sort_unstable_by_key(|&(id, _, _, _)| id);

        let viewport_rect = Rect::from_wh(w, h);
        let preload_rect = Rect::from_xywh(0.0, -h * 0.6, w, h * 2.2);
        let mut onscreen: Vec<(u32, f32, f32)> = Vec::new();
        let mut preload: Vec<(u32, f32, f32)> = Vec::new();
        {
            // Viewport was just synchronized above; this snapshot borrow is O(1).
            let snapshot = engine.spatial_snapshot(viewport)?;
            for (id, node, bw, bh) in candidates {
                let Ok(rect) = snapshot.map_rect(Some(node), None, Rect::from_wh(bw, bh)) else {
                    continue;
                };
                if viewport_rect.intersects(rect) {
                    onscreen.push((id, bw, bh));
                } else if preload_rect.intersects(rect) {
                    preload.push((id, bw, bh));
                }
            }
        }

        let mut ready = Vec::new();
        let mut awaiting_ids = Vec::new();
        for (id, bw, bh) in onscreen.into_iter().chain(preload) {
            let Some(binding) = self.bindings.get(&id) else {
                continue;
            };
            let Some(url) = self.resolve_asset(&binding.asset_key) else {
                if !binding.stage.has_visual() {
                    awaiting_ids.push(id);
                }
                continue;
            };
            let tier = binding.role.target_tier(bw, bh, dpr);
            if let Some(resolved) =
                images.request_progressive(url, binding.role, tier, binding.stage)
            {
                ready.push((id, resolved));
            } else if !binding.stage.has_visual() {
                awaiting_ids.push(id);
            }
        }

        for id in awaiting_ids {
            if let Some(binding) = self.bindings.get_mut(&id) {
                binding.awaiting = true;
            }
        }

        let changed = !ready.is_empty();
        for (id, resolved) in ready {
            let Some(binding) = self.bindings.get_mut(&id) else {
                continue;
            };
            let from_empty = !binding.stage.has_visual();
            // Synchronous cache/remount hits on first visibility pass snap to
            // alpha = 1.0 with zero flash; async arrivals fade in over 160 ms.
            let cached = !binding.awaiting;
            engine.set_slot(binding.slot, Some(resolved.image))?;
            binding.tier = resolved.tier;
            binding.stage = resolved.stage;
            binding.fade.reveal(
                engine,
                binding.alpha,
                from_empty,
                cached,
                binding.role.policy().fade_in,
                reduced,
            )?;
            if binding.stage.is_full() {
                binding.awaiting = false;
            }
        }
        Ok(changed)
    }

    /// Extracts currently visible non-QR images to feed `Images::retain_for_remount`
    /// across TS subtree rebuilds.
    #[must_use]
    pub(crate) fn retain_entries(
        &self,
        engine: &UiEngine,
    ) -> Vec<(String, ImageRole, ImageTier, ImageStage, sk::Image)> {
        let mut out = Vec::new();
        for binding in self.bindings.values() {
            if binding.role.policy().is_qr || !binding.stage.has_visual() {
                continue;
            }
            let Some(url) = self.resolve_asset(&binding.asset_key) else {
                continue;
            };
            let Ok(Some(image)) = engine.get_slot(binding.slot).map(|opt| opt.as_ref()) else {
                continue;
            };
            out.push((
                url.to_owned(),
                binding.role,
                binding.tier,
                binding.stage,
                image.clone(),
            ));
        }
        out
    }

    /// Resolves the first mounted, viewport-visible TS cover binding matching
    /// opaque `media_key` so shared cover transitions (`cover-in` / `cover-out`)
    /// and fixture hit queries anchor seamlessly onto pure TS `<VideoCard>` covers.
    pub(crate) fn visible_media(
        &self,
        engine: &mut UiEngine,
        viewport_id: ViewportId,
        key: &str,
        viewport: Rect,
    ) -> Option<crate::scene::MediaHit> {
        if key.is_empty() || self.bindings.is_empty() {
            return None;
        }
        let mut candidates: Vec<(u32, NodeId, f32, f32)> = self
            .bindings
            .iter()
            .filter_map(|(&id, b)| {
                if b.media_key != key || !engine.contains_node(b.node) {
                    return None;
                }
                let layout = engine.layout(b.node).ok()?;
                let bw = layout.size.width;
                let bh = layout.size.height;
                if !bw.is_finite() || !bh.is_finite() || bw <= 0.5 || bh <= 0.5 {
                    return None;
                }
                Some((id, b.node, bw, bh))
            })
            .collect();
        if candidates.is_empty() {
            return None;
        }
        candidates.sort_unstable_by_key(|(id, _, _, _)| *id);
        let matched = {
            let snapshot = engine.spatial_snapshot(viewport_id).ok()?;
            candidates.into_iter().find_map(|(id, node, bw, bh)| {
                let bounds = snapshot
                    .map_rect(Some(node), None, Rect::from_wh(bw, bh))
                    .ok()?;
                if bounds.width() <= 0.5 || bounds.height() <= 0.5 {
                    return None;
                }
                let scale = (bounds.width() / bw).clamp(0.5, 2.0);
                let mut rect = bounds;
                if (scale - 1.0).abs() > 0.001 {
                    let inset = (1.0 - scale.recip()) * 0.5;
                    rect.inset((bounds.width() * inset, bounds.height() * inset));
                }
                viewport.intersects(rect).then_some((id, rect, scale))
            })
        };
        let (id, rect, scale) = matched?;
        let binding = self.bindings.get(&id)?;
        let image = engine.get_slot(binding.slot).ok().and_then(|opt| opt.clone());
        let cover = self
            .resolve_asset(&binding.asset_key)
            .unwrap_or_default()
            .to_owned();
        let card = crate::model::Card {
            title: binding.media_title.clone(),
            meta: String::new(),
            cover,
            badge: String::new(),
            action: crate::model::Action::Go(crate::model::Route::new(
                "detail",
                serde_json::json!({ "videoId": key }),
            )),
        };
        Some(crate::scene::MediaHit {
            decor: None,
            anchor: crate::scene::CoverAnchor {
                rect,
                radius: binding.radius,
            },
            scale,
            image,
            card,
        })
    }

    /// Returns all mounted non-empty `media_key` values for diagnostic / test inspection.
    #[cfg(test)]
    #[must_use]
    pub(crate) fn media_keys(&self) -> Vec<String> {
        self.bindings
            .values()
            .filter_map(|b| (!b.media_key.is_empty()).then(|| b.media_key.clone()))
            .collect()
    }

    /// Returns the first non-empty mounted `media_key` (ordered by binding id)
    /// for diagnostic / test inspection.
    #[cfg(test)]
    #[must_use]
    pub(crate) fn first_media_key(&self) -> Option<String> {
        let mut ids: Vec<u32> = self
            .bindings
            .iter()
            .filter_map(|(&id, b)| (!b.media_key.is_empty()).then_some(id))
            .collect();
        ids.sort_unstable();
        ids.into_iter()
            .find_map(|id| self.bindings.get(&id).map(|b| b.media_key.clone()))
    }

    fn allocate_binding_id(&mut self) -> Result<u32, String> {
        let id = self
            .next_binding_id
            .checked_add(1)
            .ok_or_else(|| "media image binding id space exhausted".to_string())?;
        self.next_binding_id = id;
        Ok(id)
    }

    fn evict_unused_assets(&mut self) {
        if self.key_to_url.len() < MAX_ASSETS {
            return;
        }
        let active_keys: HashSet<&str> = self
            .bindings
            .values()
            .filter(|b| !b.asset_key.is_empty())
            .map(|b| b.asset_key.as_str())
            .collect();
        let mut remaining = self.asset_order.len();
        while self.key_to_url.len() >= MAX_ASSETS && remaining > 0 {
            remaining -= 1;
            let Some(candidate) = self.asset_order.pop_front() else {
                break;
            };
            if active_keys.contains(candidate.as_str()) {
                self.asset_order.push_back(candidate);
                continue;
            }
            if let Some(url) = self.key_to_url.remove(&candidate) {
                self.url_to_key.remove(&url);
            }
        }
    }
}

fn build_reactive_picture(
    image_slot: Slot<Option<sk::Image>>,
    alpha_slot: Slot<f32>,
    render_params: Rc<Cell<RenderParams>>,
) -> Reactive<sk::Picture> {
    Reactive::dynamic(
        [Dependency::SelfSize, image_slot.into(), alpha_slot.into()],
        move |ctx| {
            let size = ctx.self_size();
            let img_opt = ctx.read(image_slot)?;
            let raw_alpha = *ctx.read(alpha_slot)?;
            let alpha = if raw_alpha.is_finite() {
                raw_alpha.clamp(0.0, 1.0)
            } else {
                0.0
            };

            let valid_size = size.width.is_finite()
                && size.height.is_finite()
                && size.width > 0.0
                && size.height > 0.0;
            let bounds = if valid_size {
                Rect::from_wh(size.width, size.height)
            } else {
                let bw = if size.width.is_finite() {
                    size.width.max(1.0)
                } else {
                    1.0
                };
                let bh = if size.height.is_finite() {
                    size.height.max(1.0)
                } else {
                    1.0
                };
                Rect::from_wh(bw, bh)
            };

            let mut recorder = sk::PictureRecorder::new();
            let canvas = recorder.begin_recording(bounds, false);
            if valid_size
                && alpha > 0.001
                && let Some(img) = img_opt.as_ref()
                && img.width() > 0
                && img.height() > 0
            {
                let params = render_params.get();
                let dst = crop(size.width, size.height, img, params.fit_contain);
                let filter = if params.nearest_sampling {
                    sk::FilterMode::Nearest
                } else {
                    sk::FilterMode::Linear
                };
                let mut paint = sk::Paint::default();
                paint.set_alpha_f(alpha);
                if !params.fit_contain {
                    canvas.save();
                    canvas.clip_rect(bounds, sk::ClipOp::Intersect, false);
                }
                canvas.draw_image_rect_with_sampling_options(
                    img,
                    None,
                    dst,
                    sk::SamplingOptions::new(filter, sk::MipmapMode::None),
                    &paint,
                );
                if !params.fit_contain {
                    canvas.restore();
                }
            }
            recorder
                .finish_recording_as_picture(None)
                .ok_or(ResolveError::InvalidSkiaObject("media_image"))
        },
    )
}

fn throw_js<'js>(ctx: &Ctx<'js>, msg: impl AsRef<str>) -> rquickjs::Error {
    Exception::throw_message(ctx, msg.as_ref())
}

fn to_js_binding<'js, T>(ctx: &Ctx<'js>, res: Result<T, BindingError>) -> rquickjs::Result<T> {
    res.map_err(|e| throw_js(ctx, e.to_string()))
}

fn req_arg<'a, 'js>(
    args: &'a [Value<'js>],
    index: usize,
    name: &str,
) -> Result<&'a Value<'js>, String> {
    args.get(index)
        .ok_or_else(|| format!("TypeMismatch: missing required argument '{name}'"))
}

fn parse_u32(val: &Value<'_>, field: &str) -> Result<u32, String> {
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
        "TypeMismatch: expected non-negative integer for '{field}', got {:?}",
        val.type_of()
    ))
}

fn parse_asset_key(val: &Value<'_>) -> Result<String, String> {
    if val.is_undefined() || val.is_null() {
        return Ok(String::new());
    }
    let Some(s) = val.as_string() else {
        return Err(format!(
            "TypeMismatch: expected string for 'assetKey', got {:?}",
            val.type_of()
        ));
    };
    s.to_string().map_err(|e| format!("JsError: {e}"))
}

fn parse_role(val: &Value<'_>) -> Result<ImageRole, String> {
    let Some(s) = val.as_string() else {
        return Err(format!(
            "TypeMismatch: expected string for 'role', got {:?}",
            val.type_of()
        ));
    };
    let role = s.to_string().map_err(|e| format!("JsError: {e}"))?;
    match role.as_str() {
        "cover" => Ok(ImageRole::Cover),
        "photo" => Ok(ImageRole::Photo),
        "thumbnail" => Ok(ImageRole::Thumbnail),
        "viewer" => Ok(ImageRole::Viewer),
        "avatar" => Ok(ImageRole::Avatar),
        "emote" => Ok(ImageRole::Emote),
        "scrub" => Ok(ImageRole::Scrub),
        "qr" => Ok(ImageRole::Qr),
        other => Err(format!(
            "InvalidSpec: unsupported media image role '{other}'"
        )),
    }
}

fn parse_bind_options(
    opts_val: Option<&Value<'_>>,
    default_contain: bool,
) -> Result<BindOptions, String> {
    let mut out = BindOptions {
        fit_contain: default_contain,
        radius: 0.0,
        media_key: String::new(),
        media_title: String::new(),
    };
    let Some(val) = opts_val else {
        return Ok(out);
    };
    if val.is_undefined() || val.is_null() {
        return Ok(out);
    }
    if val.is_array() || val.is_function() {
        return Err(format!(
            "TypeMismatch: expected options object, got {:?}",
            val.type_of()
        ));
    }
    let Some(obj) = val.as_object() else {
        return Err(format!(
            "TypeMismatch: expected options object, got {:?}",
            val.type_of()
        ));
    };
    let fit_val: Value<'_> = obj.get("fit").map_err(|e| format!("JsError: {e}"))?;
    if !fit_val.is_undefined() && !fit_val.is_null() {
        let Some(s) = fit_val.as_string() else {
            return Err(format!(
                "TypeMismatch: expected string for 'opts.fit', got {:?}",
                fit_val.type_of()
            ));
        };
        let fit = s.to_string().map_err(|e| format!("JsError: {e}"))?;
        out.fit_contain = match fit.as_str() {
            "cover" => false,
            "contain" => true,
            other => {
                return Err(format!(
                    "InvalidSpec: unsupported opts.fit '{other}'; expected 'cover' or 'contain'"
                ));
            }
        };
    }
    let radius_val: Value<'_> = obj.get("radius").map_err(|e| format!("JsError: {e}"))?;
    if !radius_val.is_undefined() && !radius_val.is_null() {
        let r = radius_val
            .as_float()
            .or_else(|| radius_val.as_int().map(f64::from))
            .ok_or_else(|| {
                format!(
                    "TypeMismatch: expected number for 'opts.radius', got {:?}",
                    radius_val.type_of()
                )
            })?;
        if !r.is_finite() || !(0.0..=64.0).contains(&r) {
            return Err("InvalidSpec: opts.radius must be finite in [0, 64]".into());
        }
        out.radius = r as f32;
    }
    let mk_val: Value<'_> = obj.get("mediaKey").map_err(|e| format!("JsError: {e}"))?;
    if !mk_val.is_undefined() && !mk_val.is_null() {
        let Some(s) = mk_val.as_string() else {
            return Err(format!(
                "TypeMismatch: expected string for 'opts.mediaKey', got {:?}",
                mk_val.type_of()
            ));
        };
        let text = s.to_string().map_err(|e| format!("JsError: {e}"))?;
        let trimmed = text.trim();
        if trimmed.len() > 64 {
            return Err("InvalidSpec: opts.mediaKey exceeds 64 bytes".into());
        }
        if !trimmed.is_empty()
            && !trimmed
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
        {
            return Err("InvalidSpec: opts.mediaKey contains invalid characters".into());
        }
        out.media_key = trimmed.to_owned();
    }
    let mt_val: Value<'_> = obj.get("mediaTitle").map_err(|e| format!("JsError: {e}"))?;
    if !mt_val.is_undefined() && !mt_val.is_null() {
        let Some(s) = mt_val.as_string() else {
            return Err(format!(
                "TypeMismatch: expected string for 'opts.mediaTitle', got {:?}",
                mt_val.type_of()
            ));
        };
        let text = s.to_string().map_err(|e| format!("JsError: {e}"))?;
        out.media_title = text.chars().take(256).collect();
    }
    Ok(out)
}

/// Installs the global `__lim_media_image` adapter into QuickJS.
///
/// Caller-owned `Slot` handles are strictly borrowed and never created or
/// destroyed by this adapter; `ReactivePictureHandle` lifecycle belongs to the
/// caller's TS `Scope`.
pub(crate) fn install<'js>(
    ctx: &Ctx<'js>,
    engine: EngineHandle,
    store: Rc<RefCell<MediaImageStore>>,
) -> rquickjs::Result<()> {
    let ns = Object::new(ctx.clone())?;

    // bind(node, assetKey, role, imageSlot, alphaSlot, opts?) -> { id, picture }
    {
        let eng = engine.clone();
        let st = Rc::clone(&store);
        ns.set(
            "bind",
            Function::new(
                ctx.clone(),
                move |ctx: Ctx<'js>, args: Rest<Value<'js>>| -> rquickjs::Result<Object<'js>> {
                    let node_val = req_arg(&args.0, 0, "node").map_err(|m| throw_js(&ctx, m))?;
                    let asset_key_val =
                        req_arg(&args.0, 1, "assetKey").map_err(|m| throw_js(&ctx, m))?;
                    let role_val = req_arg(&args.0, 2, "role").map_err(|m| throw_js(&ctx, m))?;
                    let image_slot_val =
                        req_arg(&args.0, 3, "imageSlot").map_err(|m| throw_js(&ctx, m))?;
                    let alpha_slot_val =
                        req_arg(&args.0, 4, "alphaSlot").map_err(|m| throw_js(&ctx, m))?;
                    let opts_val = args.0.get(5);

                    let node = to_js_binding(&ctx, eng.extract_node_id(node_val))?;
                    let asset_key =
                        parse_asset_key(asset_key_val).map_err(|m| throw_js(&ctx, m))?;
                    let role = parse_role(role_val).map_err(|m| throw_js(&ctx, m))?;
                    let image_slot = to_js_binding(&ctx, eng.extract_slot_image(image_slot_val))?;
                    let alpha_slot = to_js_binding(&ctx, eng.extract_slot_scalar(alpha_slot_val))?;
                    let opts = parse_bind_options(opts_val, role.policy().contain)
                        .map_err(|m| throw_js(&ctx, m))?;
                    let fit_contain = opts.fit_contain;

                    to_js_binding(
                        &ctx,
                        eng.with_engine_ref(|e| {
                            if !e.contains_node(node) {
                                Err(EngineError::InvalidNode(node))
                            } else {
                                Ok(())
                            }
                        }),
                    )?;

                    let mut guard = st
                        .try_borrow_mut()
                        .map_err(|_| throw_js(&ctx, "ReentrantBorrow: MediaImageStore"))?;
                    let id = guard.allocate_binding_id().map_err(|m| throw_js(&ctx, m))?;

                    let render_params = Rc::new(Cell::new(RenderParams {
                        fit_contain,
                        nearest_sampling: role.policy().nearest_sampling,
                    }));
                    let params_for_factory = Rc::clone(&render_params);
                    let pic_handle = eng.register_reactive_picture(&ctx, move || {
                        build_reactive_picture(
                            image_slot,
                            alpha_slot,
                            Rc::clone(&params_for_factory),
                        )
                    })?;

                    let build_out = (|| -> rquickjs::Result<Object<'js>> {
                        let out = Object::new(ctx.clone())?;
                        out.set("id", id)?;
                        out.set("picture", pic_handle.clone())?;
                        Ok(out)
                    })();
                    let out = match build_out {
                        Ok(obj) => obj,
                        Err(err) => {
                            let _ = eng.unregister_reactive_picture(&pic_handle);
                            return Err(err);
                        }
                    };

                    guard.bindings.insert(
                        id,
                        MediaImageBinding {
                            node,
                            asset_key,
                            media_key: opts.media_key,
                            media_title: opts.media_title,
                            radius: opts.radius,
                            role,
                            fit_contain,
                            slot: image_slot,
                            alpha: alpha_slot,
                            fade: ImageFade::default(),
                            tier: ImageTier::Lqip,
                            stage: ImageStage::Empty,
                            awaiting: false,
                            render_params,
                        },
                    );
                    Ok(out)
                },
            )?,
        )?;
    }

    // update(id, assetKey, role, opts?) -> boolean
    {
        let eng = engine;
        let st = Rc::clone(&store);
        ns.set(
            "update",
            Function::new(
                ctx.clone(),
                move |ctx: Ctx<'js>,
                      id_val: Value<'js>,
                      asset_key_val: Value<'js>,
                      role_val: Value<'js>,
                      opts_val: Opt<Value<'js>>|
                      -> rquickjs::Result<bool> {
                    let id = parse_u32(&id_val, "id").map_err(|m| throw_js(&ctx, m))?;
                    let asset_key =
                        parse_asset_key(&asset_key_val).map_err(|m| throw_js(&ctx, m))?;
                    let role = parse_role(&role_val).map_err(|m| throw_js(&ctx, m))?;
                    let opts = parse_bind_options(opts_val.0.as_ref(), role.policy().contain)
                        .map_err(|m| throw_js(&ctx, m))?;
                    let fit_contain = opts.fit_contain;

                    let mut guard = st
                        .try_borrow_mut()
                        .map_err(|_| throw_js(&ctx, "ReentrantBorrow: MediaImageStore"))?;
                    let Some(binding) = guard.bindings.get_mut(&id) else {
                        return Ok(false);
                    };

                    binding.media_key = opts.media_key;
                    binding.media_title = opts.media_title;
                    binding.radius = opts.radius;

                    let asset_changed = binding.asset_key != asset_key;
                    let role_changed = binding.role != role;
                    let qr_changed = binding.role.policy().is_qr != role.policy().is_qr;
                    let new_params = RenderParams {
                        fit_contain,
                        nearest_sampling: role.policy().nearest_sampling,
                    };
                    let params_changed = binding.fit_contain != fit_contain
                        || binding.render_params.get() != new_params;

                    if asset_changed || qr_changed {
                        let slot = binding.slot;
                        to_js_binding(
                            &ctx,
                            eng.with_engine(|e| {
                                let _ = e.set_slot(slot, None)?;
                                Ok(())
                            }),
                        )?;
                        binding.asset_key = asset_key;
                        binding.role = role;
                        binding.fit_contain = fit_contain;
                        binding.render_params.set(new_params);
                        binding.stage = ImageStage::Empty;
                        binding.tier = ImageTier::Lqip;
                        binding.awaiting = false;
                        binding.fade = ImageFade::default();
                    } else if role_changed || params_changed {
                        let slot = binding.slot;
                        if params_changed {
                            // Refresh cached reactive picture if an image is already loaded.
                            to_js_binding(
                                &ctx,
                                eng.with_engine(|e| {
                                    if let Some(current) = e.get_slot(slot)?.clone() {
                                        e.set_slot(slot, None)?;
                                        e.set_slot(slot, Some(current))?;
                                    }
                                    Ok(())
                                }),
                            )?;
                        }
                        binding.role = role;
                        binding.fit_contain = fit_contain;
                        binding.render_params.set(new_params);
                        if role_changed {
                            binding.stage = ImageStage::Empty;
                            binding.tier = ImageTier::Lqip;
                            binding.awaiting = false;
                        }
                    }

                    Ok(true)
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
                        .map_err(|_| throw_js(&ctx, "ReentrantBorrow: MediaImageStore"))?;
                    Ok(guard.bindings.remove(&id).is_some())
                },
            )?,
        )?;
    }

    ctx.globals().set("__lim_media_image", ns)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use lim_rquickjs::{EnginePhase, LimJsRuntime};
    use lim_ui_core::{Background, RepaintRegion, ReplayRequest};
    use std::time::Duration;

    fn solid_raster(width: u32, height: u32, rgba: [u8; 4]) -> sk::Image {
        let mut bytes = Vec::with_capacity((width * height * 4) as usize);
        for _ in 0..(width * height) {
            bytes.extend_from_slice(&rgba);
        }
        lim_image::image_from_rgba8888(width, height, true, &bytes).unwrap()
    }

    fn setup_runtime() -> Result<(EngineHandle, LimJsRuntime, Rc<RefCell<MediaImageStore>>)> {
        let handle = EngineHandle::new(UiEngine::new());
        let vm = LimJsRuntime::new(handle.clone())?;
        let store = Rc::new(RefCell::new(MediaImageStore::new()));
        {
            let _phase = handle.enter_phase(EnginePhase::Script)?;
            vm.with_ctx(|ctx| install(&ctx, handle.clone(), Rc::clone(&store)))
                .map_err(|e| anyhow::anyhow!("install media_image failed: {e}"))?;
        }
        Ok((handle, vm, store))
    }

    #[test]
    fn opaque_asset_table_is_stable_and_bounded_while_preserving_active_bindings() -> Result<()> {
        let mut store = MediaImageStore::new();
        assert_eq!(store.register_asset(""), "");
        assert_eq!(store.register_asset("   \t\n "), "");
        assert!(store.resolve_asset("").is_none());

        let url1 = "http://127.0.0.1:18080/media/0123456789abcdef0123456789abcdef";
        let k1 = store.register_asset(url1);
        assert!(k1.starts_with("m:"));
        assert!(!k1.contains("127.0.0.1"));
        assert!(!k1.contains("/media/"));
        assert_eq!(store.register_asset(&format!("  {url1}  ")), k1);
        assert_eq!(store.resolve_asset(&k1), Some(url1));

        let url2 = "http://127.0.0.1:18080/media/fedcba9876543210fedcba9876543210";
        let k2 = store.register_asset(url2);
        assert_ne!(k1, k2);

        // Attach an active binding referencing `k1` so eviction must keep `k1`.
        let mut engine = UiEngine::new();
        let vp = ViewportId(0);
        let root =
            engine.create_viewport(vp, sk::Size::new(200.0, 200.0), 1.0, Default::default())?;
        let slot = engine.create_slot(None::<sk::Image>);
        let alpha = engine.create_slot(1.0_f32);
        store.bindings.insert(
            1,
            MediaImageBinding {
                node: root,
                asset_key: k1.clone(),
                media_key: String::new(),
                media_title: String::new(),
                radius: 16.0,
                role: ImageRole::Cover,
                fit_contain: false,
                slot,
                alpha,
                fade: ImageFade::default(),
                tier: ImageTier::Lqip,
                stage: ImageStage::Empty,
                awaiting: false,
                render_params: Rc::new(Cell::new(RenderParams {
                    fit_contain: false,
                    nearest_sampling: false,
                })),
            },
        );

        for idx in 0..(MAX_ASSETS + 32) {
            let url = format!("http://127.0.0.1:18080/media/{idx:032x}");
            let _ = store.register_asset(&url);
        }

        assert!(store.key_to_url.len() <= MAX_ASSETS);
        assert_eq!(store.key_to_url.len(), store.url_to_key.len());
        assert_eq!(store.resolve_asset(&k1), Some(url1));
        assert!(store.resolve_asset(&k2).is_none());

        store.clear_bindings();
        assert_eq!(store.len(), 0);
        assert!(store.is_empty());
        engine.destroy_slot(slot)?;
        engine.destroy_slot(alpha)?;
        Ok(())
    }

    #[test]
    fn js_bind_update_unbind_and_reactive_picture_lifecycle() -> Result<()> {
        let (handle, vm, store) = setup_runtime()?;
        let k1 = store
            .borrow_mut()
            .register_asset("http://127.0.0.1:18080/media/0123456789abcdef0123456789abcdef");
        let k2 = store
            .borrow_mut()
            .register_asset("http://127.0.0.1:18080/media/fedcba9876543210fedcba9876543210");

        let bind_js = format!(
            r#"(() => {{
                const e = __lim_core.engine;
                const t = __lim_core.taffy;
                const root = e.createViewport(0, {{ width: 200, height: 120 }}, 1);
                const st = t.Style.default();
                st.size = {{ width: t.Dimension.length(160), height: t.Dimension.length(90) }};
                const node = e.createNode(0, st);
                e.appendChild(root, node);
                const imgSlot = e.createSlot('image', null);
                const alphaSlot = e.createSlot('scalar', 1.0);
                const bound = __lim_media_image.bind(node, {k1:?}, 'cover', imgSlot, alphaSlot, {{ fit: 'cover' }});
                e.setVisual(node, {{
                    content: [{{ op: 'picture', handle: bound.picture, bounds: {{ kind: 'Auto' }} }}],
                }});
                globalThis.__testState = {{ node, imgSlot, alphaSlot, bound }};
                return bound.id > 0;
            }})()"#
        );
        assert!(vm.eval::<bool>(&bind_js)?);
        assert_eq!(store.borrow().len(), 1);

        // Render with empty slot -> clean transparent replay.
        let mut surface = sk::surfaces::raster_n32_premul((200, 120)).unwrap();
        handle.with_prepare_frame(|engine| {
            let frame = engine.prepare_frame(ViewportId(0))?;
            frame.replay_frame(
                surface.canvas(),
                ReplayRequest {
                    repaint: RepaintRegion::Full,
                    background: Background::Clear(sk::Color4f::new(0.0, 0.0, 0.0, 0.0)),
                },
            )?;
            frame.commit_frame();
            Ok(())
        })?;
        assert_eq!(
            surface
                .image_snapshot()
                .peek_pixels()
                .unwrap()
                .get_color((40, 40)),
            sk::Color::TRANSPARENT
        );

        // Populate image slot from host -> reactive picture redraws solid red cover.
        let red = solid_raster(16, 9, [255, 0, 0, 255]);
        let img_slot = store.borrow().bindings.values().next().unwrap().slot;
        handle.with_engine(|engine| {
            engine.set_slot(img_slot, Some(red.clone()))?;
            Ok(())
        })?;
        handle.with_prepare_frame(|engine| {
            let frame = engine.prepare_frame(ViewportId(0))?;
            frame.replay_frame(
                surface.canvas(),
                ReplayRequest {
                    repaint: RepaintRegion::Full,
                    background: Background::Clear(sk::Color4f::new(0.0, 0.0, 0.0, 0.0)),
                },
            )?;
            frame.commit_frame();
            Ok(())
        })?;
        assert_eq!(
            surface
                .image_snapshot()
                .peek_pixels()
                .unwrap()
                .get_color((40, 40)),
            sk::Color::from_argb(255, 255, 0, 0)
        );

        // Update assetKey + role + fit -> clears slot & resets progressive stage.
        {
            let mut guard = store.borrow_mut();
            let b = guard.bindings.values_mut().next().unwrap();
            b.stage = ImageStage::Full;
            b.tier = ImageTier::Medium;
            b.awaiting = true;
        }
        let update_js = format!(
            r#"(() => {{
                const st = globalThis.__testState;
                const ok = __lim_media_image.update(st.bound.id, {k2:?}, 'viewer', {{ fit: 'contain' }});
                return ok && __lim_core.engine.getSlot(st.imgSlot) === null;
            }})()"#
        );
        assert!(vm.eval::<bool>(&update_js)?);
        {
            let guard = store.borrow();
            let b = guard.bindings.values().next().unwrap();
            assert_eq!(b.asset_key, k2);
            assert_eq!(b.role, ImageRole::Viewer);
            assert!(b.fit_contain);
            assert_eq!(b.stage, ImageStage::Empty);
            assert_eq!(b.tier, ImageTier::Lqip);
            assert!(!b.awaiting);
        }

        // Invalid role or fit must throw without leaking bindings or reactive pictures.
        let before_stats = handle.resource_stats()?;
        let bad_role_err = vm
            .eval::<bool>(
                r#"(() => {
                    const st = globalThis.__testState;
                    __lim_media_image.bind(st.node, '', 'invalid_role', st.imgSlot, st.alphaSlot);
                    return true;
                })()"#,
            )
            .unwrap_err()
            .to_string();
        assert!(bad_role_err.contains("InvalidSpec"), "{bad_role_err}");
        let bad_fit_err = vm
            .eval::<bool>(
                r#"(() => {
                    const st = globalThis.__testState;
                    __lim_media_image.bind(st.node, '', 'cover', st.imgSlot, st.alphaSlot, { fit: 'stretch' });
                    return true;
                })()"#,
            )
            .unwrap_err()
            .to_string();
        assert!(bad_fit_err.contains("InvalidSpec"), "{bad_fit_err}");
        assert_eq!(store.borrow().len(), 1);
        assert_eq!(handle.resource_stats()?, before_stats);

        // Unbind + Scope-ordered disposal: unbind must NOT destroy caller slots.
        let cleanup_js = r#"(() => {
            const e = __lim_core.engine;
            const sk = __lim_core.skia;
            const st = globalThis.__testState;
            const first = __lim_media_image.unbind(st.bound.id);
            const second = __lim_media_image.unbind(st.bound.id);
            const missingUpdate = __lim_media_image.update(st.bound.id, '', 'cover');
            e.removeNode(st.node);
            sk.destroyPicture(st.bound.picture);
            e.destroySlot(st.imgSlot);
            e.destroySlot(st.alphaSlot);
            return first && !second && !missingUpdate;
        })()"#;
        assert!(vm.eval::<bool>(cleanup_js)?);
        assert_eq!(store.borrow().len(), 0);
        let after_stats = handle.resource_stats()?;
        assert_eq!(after_stats.slots, 0);
        assert_eq!(after_stats.js_slots, 0);
        assert_eq!(after_stats.reactive_pictures, 0);
        Ok(())
    }

    #[test]
    fn scan_visible_handles_cache_hit_async_fade_in_and_retain_entries() -> Result<()> {
        let rt = tokio::runtime::Builder::new_current_thread().build()?;
        let mut images = Images::new(rt.handle().clone())?;
        let (handle, vm, store) = setup_runtime()?;

        let url_async = "http://127.0.0.1:18080/media/0123456789abcdef0123456789abcdef";
        let url_cached = "http://127.0.0.1:18080/media/fedcba9876543210fedcba9876543210";
        let url_offscreen = "http://127.0.0.1:18080/media/11111111111111111111111111111111";
        let url_qr = "http://127.0.0.1:18080/media/22222222222222222222222222222222";

        let (k_async, k_cached, k_offscreen, k_qr) = {
            let mut guard = store.borrow_mut();
            (
                guard.register_asset(url_async),
                guard.register_asset(url_cached),
                guard.register_asset(url_offscreen),
                guard.register_asset(url_qr),
            )
        };

        let mount_js = format!(
            r#"(() => {{
                const e = __lim_core.engine;
                const t = __lim_core.taffy;
                const root = e.createViewport(0, {{ width: 400, height: 600 }}, 1);
                function mountBox(x, y, w, h, key, role) {{
                    const st = t.Style.default();
                    st.position = t.Position.Absolute;
                    st.inset = {{
                        left: t.LengthPercentageAuto.length(x),
                        top: t.LengthPercentageAuto.length(y),
                        right: t.LengthPercentageAuto.AUTO,
                        bottom: t.LengthPercentageAuto.AUTO,
                    }};
                    st.size = {{ width: t.Dimension.length(w), height: t.Dimension.length(h) }};
                    const node = e.createNode(0, st);
                    e.appendChild(root, node);
                    const imgSlot = e.createSlot('image', null);
                    const alphaSlot = e.createSlot('scalar', 1.0);
                    const bound = __lim_media_image.bind(node, key, role, imgSlot, alphaSlot);
                    e.setVisual(node, {{
                        content: [{{ op: 'picture', handle: bound.picture, bounds: {{ kind: 'Auto' }} }}],
                    }});
                    return {{ node, imgSlot, alphaSlot, bound }};
                }}
                globalThis.__asyncItem = mountBox(0, 0, 160, 90, {k_async:?}, 'cover');
                globalThis.__offscreenItem = mountBox(0, 3000, 160, 90, {k_offscreen:?}, 'cover');
                globalThis.__qrItem = mountBox(0, 200, 120, 120, {k_qr:?}, 'qr');
                return true;
            }})()"#
        );
        assert!(vm.eval::<bool>(&mount_js)?);

        // Pass 1: no fixture cover yet -> visible async cover misses and sets awaiting = true;
        // far offscreen node is skipped and remains awaiting = false.
        let mut scan_res = Ok(false);
        handle.with_engine(|engine| {
            scan_res = store.borrow_mut().scan_visible(
                engine,
                ViewportId(0),
                &mut images,
                400.0,
                600.0,
                1.0,
                false,
            );
            Ok(())
        })?;
        assert!(!scan_res?);
        let async_id: u32 = vm.eval("globalThis.__asyncItem.bound.id")?;
        let offscreen_id: u32 = vm.eval("globalThis.__offscreenItem.bound.id")?;
        {
            let guard = store.borrow();
            assert!(guard.bindings[&async_id].awaiting);
            assert!(!guard.bindings[&offscreen_id].awaiting);
        }

        // Attach a local fixture PNG so subsequent progressive requests resolve synchronously.
        let dir = tempfile::tempdir()?;
        let png_path = dir.path().join("cover.png");
        let png = solid_raster(32, 18, [0, 180, 255, 255])
            .encode(None, sk::EncodedImageFormat::PNG, 100)
            .unwrap();
        std::fs::write(&png_path, png.as_bytes())?;
        images.set_fixture_cover(&png_path)?;

        // Mount a second visible item AFTER cache is warm to verify zero-flash synchronous hit.
        let mount_cached_js = format!(
            r#"(() => {{
                const e = __lim_core.engine;
                const t = __lim_core.taffy;
                const root = e.viewportRoot(0);
                const st = t.Style.default();
                st.position = t.Position.Absolute;
                st.inset = {{
                    left: t.LengthPercentageAuto.length(0),
                    top: t.LengthPercentageAuto.length(100),
                    right: t.LengthPercentageAuto.AUTO,
                    bottom: t.LengthPercentageAuto.AUTO,
                }};
                st.size = {{ width: t.Dimension.length(48), height: t.Dimension.length(48) }};
                const node = e.createNode(0, st);
                e.appendChild(root, node);
                const imgSlot = e.createSlot('image', null);
                const alphaSlot = e.createSlot('scalar', 1.0);
                const bound = __lim_media_image.bind(node, {k_cached:?}, 'avatar', imgSlot, alphaSlot);
                e.setVisual(node, {{
                    content: [{{ op: 'picture', handle: bound.picture, bounds: {{ kind: 'Auto' }} }}],
                }});
                globalThis.__cachedItem = {{ node, imgSlot, alphaSlot, bound }};
                return true;
            }})()"#
        );
        assert!(vm.eval::<bool>(&mount_cached_js)?);

        // Pass 2: async item starts 160 ms fade at alpha = 0.0; cached item snaps to alpha = 1.0.
        let mut scan_res = Ok(false);
        handle.with_engine(|engine| {
            scan_res = store.borrow_mut().scan_visible(
                engine,
                ViewportId(0),
                &mut images,
                400.0,
                600.0,
                1.0,
                false,
            );
            Ok(())
        })?;
        assert!(scan_res?);
        assert!(store.borrow().animating());

        let async_alpha: f64 =
            vm.eval("__lim_core.engine.getSlot(globalThis.__asyncItem.alphaSlot)")?;
        let cached_alpha: f64 =
            vm.eval("__lim_core.engine.getSlot(globalThis.__cachedItem.alphaSlot)")?;
        assert_eq!(async_alpha, 0.0);
        assert_eq!(cached_alpha, 1.0);

        // Advance fade clock to completion.
        let t0 = Instant::now();
        for step in 0..=12 {
            let mut anim_res = Ok(false);
            handle.with_engine(|engine| {
                anim_res = store.borrow_mut().animate(
                    engine,
                    t0 + Duration::from_millis(20 * step),
                    false,
                );
                Ok(())
            })?;
            let _ = anim_res?;
        }
        assert!(!store.borrow().animating());
        let final_alpha: f64 =
            vm.eval("__lim_core.engine.getSlot(globalThis.__asyncItem.alphaSlot)")?;
        assert_eq!(final_alpha, 1.0);

        // Manually populate QR slot to prove `retain_entries` excludes QR and keeps non-QR URLs.
        let qr_id: u32 = vm.eval("globalThis.__qrItem.bound.id")?;
        let qr_slot = store.borrow().bindings[&qr_id].slot;
        let qr_img = solid_raster(8, 8, [0, 0, 0, 255]);
        handle.with_engine(|engine| {
            engine.set_slot(qr_slot, Some(qr_img))?;
            Ok(())
        })?;
        {
            let mut guard = store.borrow_mut();
            let qr = guard.bindings.get_mut(&qr_id).unwrap();
            qr.stage = ImageStage::Full;
            qr.tier = ImageTier::Original;
        }

        let retained =
            handle.with_engine_ref(|engine| Ok(store.borrow().retain_entries(engine)))?;
        assert_eq!(retained.len(), 2);
        let retained_urls: HashSet<&str> =
            retained.iter().map(|(u, _, _, _, _)| u.as_str()).collect();
        assert!(retained_urls.contains(url_async));
        assert!(retained_urls.contains(url_cached));
        assert!(!retained_urls.contains(url_qr));
        assert!(!retained_urls.contains(url_offscreen));

        store.borrow_mut().clear_bindings();
        assert_eq!(store.borrow().len(), 0);
        assert!(!store.borrow().animating());
        Ok(())
    }

    #[test]
    fn visible_media_resolves_cover_anchor_and_unbind_clears() -> Result<()> {
        let (handle, vm, store) = setup_runtime()?;
        let url = "https://i0.hdslb.com/bfs/archive/cover-anchor-test.jpg";
        let key = store.borrow_mut().register_asset(url);

        let script = format!(
            r#"(() => {{
                const e = __lim_core.engine;
                const t = __lim_core.taffy;
                const root = e.createViewport(0, {{ width: 400, height: 600 }}, 1);
                const st = t.Style.default();
                st.size = {{ width: t.Dimension.length(240), height: t.Dimension.length(135) }};
                st.margin = {{
                    left: t.LengthPercentageAuto.length(24),
                    top: t.LengthPercentageAuto.length(48),
                    right: t.LengthPercentageAuto.length(0),
                    bottom: t.LengthPercentageAuto.length(0),
                }};
                const node = e.createNode(0, st);
                e.appendChild(root, node);
                const imgSlot = e.createSlot('image', null);
                const alphaSlot = e.createSlot('scalar', 1.0);
                const bound = __lim_media_image.bind(node, {key:?}, 'cover', imgSlot, alphaSlot, {{
                    fit: 'cover',
                    width: 240,
                    height: 135,
                    radius: 16,
                    mediaKey: 'BV1ANCHOR0001',
                    mediaTitle: 'Shared Cover Anchor',
                }});
                globalThis.__anchorTest = {{ bound, imgSlot }};
                return bound.id > 0;
            }})()"#
        );
        assert!(vm.eval::<bool>(&script)?);
        let slot_id: u32 = vm.eval("globalThis.__anchorTest.bound.id")?;
        let img_slot = store.borrow().bindings[&slot_id].slot;
        let test_img = solid_raster(16, 9, [20, 40, 60, 255]);
        let hit = handle.with_engine(|engine| {
            engine.set_slot(img_slot, Some(test_img))?;
            let _ = engine.spatial_snapshot(ViewportId(0))?;
            Ok(store.borrow().visible_media(
                engine,
                ViewportId(0),
                "BV1ANCHOR0001",
                Rect::from_wh(400.0, 600.0),
            ))
        })?;
        let hit = hit.expect("mounted mediaKey must resolve visible_media hit");
        assert_eq!(hit.anchor.radius, 16.0);
        assert!((hit.anchor.rect.left - 24.0).abs() < 0.5);
        assert!((hit.anchor.rect.top - 48.0).abs() < 0.5);
        assert!((hit.anchor.rect.width() - 240.0).abs() < 0.5);
        assert!((hit.anchor.rect.height() - 135.0).abs() < 0.5);
        assert_eq!(hit.card.title, "Shared Cover Anchor");
        assert_eq!(hit.card.cover, url);
        assert!(hit.image.is_some());
        assert_eq!(store.borrow().first_media_key().as_deref(), Some("BV1ANCHOR0001"));

        // Unbinding releases the anchor immediately so no stale cover can match after unmount.
        let unbound: bool = vm.eval("__lim_media_image.unbind(globalThis.__anchorTest.bound.id)")?;
        assert!(unbound);
        let after = handle.with_engine(|engine| {
            Ok(store.borrow().visible_media(
                engine,
                ViewportId(0),
                "BV1ANCHOR0001",
                Rect::from_wh(400.0, 600.0),
            ))
        })?;
        assert!(after.is_none());
        assert_eq!(store.borrow().first_media_key(), None);
        Ok(())
    }
}
