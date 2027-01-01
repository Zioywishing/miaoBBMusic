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
    Dependency, EngineError, NodeId, NodeShape, Reactive, ResolveError, Slot, UiEngine, ViewportId,
    skia_safe::{self as sk, Contains, Rect},
};

use crate::{
    image_view::{ImageFade, ImageRole, ImageStage, ImageTier},
    images::Images,
    scene::{CoverDecor, CoverDecorSpec, crop},
};

const MAX_ASSETS: usize = 4096;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct RenderParams {
    fit_contain: bool,
    nearest_sampling: bool,
}

fn max_tier_for_role(role: ImageRole) -> ImageTier {
    match role {
        ImageRole::Qr | ImageRole::Viewer | ImageRole::Scrub => ImageTier::Original,
        ImageRole::Emote | ImageRole::Avatar | ImageRole::Thumbnail => ImageTier::Small,
        ImageRole::Artwork => ImageTier::Medium,
        ImageRole::Cover | ImageRole::Photo => ImageTier::Large,
    }
}

struct MediaImageBinding {
    node: NodeId,
    asset_key: String,
    media_key: String,
    media_title: String,
    media_instance_key: String,
    cover_decor: Option<CoverDecorSpec>,
    radius: f32,
    role: ImageRole,
    fit_contain: bool,
    slot: Slot<Option<sk::Image>>,
    alpha: Slot<f32>,
    fade: ImageFade,
    tier: ImageTier,
    loaded_tier: Option<ImageTier>,
    last_eval_size: (f32, f32),
    last_eval_dpr: f32,
    stage: ImageStage,
    awaiting: bool,
    render_params: Rc<Cell<RenderParams>>,
}

impl MediaImageBinding {
    fn effective_loaded_tier(&self) -> Option<ImageTier> {
        self.loaded_tier
            .or_else(|| self.stage.is_full().then_some(self.tier))
    }

    fn is_satisfied_for(&self, bw: f32, bh: f32, dpr: f32) -> bool {
        if !self.stage.is_full() {
            return false;
        }
        let Some(loaded) = self.effective_loaded_tier() else {
            return false;
        };
        let grew = bw > self.last_eval_size.0 + 0.5
            || bh > self.last_eval_size.1 + 0.5
            || dpr > self.last_eval_dpr + 1e-4;
        if !grew
            && self.last_eval_dpr > 0.0
            && self
                .role
                .target_tier(self.last_eval_size.0, self.last_eval_size.1, self.last_eval_dpr)
                <= loaded
        {
            return true;
        }
        self.role.target_tier(bw, bh, dpr) <= loaded
    }
}

#[derive(Clone, Debug)]
struct BindOptions {
    fit_contain: bool,
    radius: f32,
    media_key: String,
    media_title: String,
    media_instance_key: String,
    cover_decor: Option<CoverDecorSpec>,
}

/// Owner-thread store of opaque media asset keys and Scope-managed reactive
/// image slot bindings.
#[derive(Default)]
pub(crate) struct MediaImageStore {
    fonts: RefCell<Option<sk::textlayout::FontCollection>>,
    url_to_key: HashMap<String, String>,
    key_to_url: HashMap<String, String>,
    asset_order: VecDeque<(String, u64)>,
    asset_touch: HashMap<String, u64>,
    touch_seq: u64,
    projection_leases: HashMap<String, HashSet<String>>,
    lease_scope_stack: Vec<String>,
    next_asset_id: u64,
    bindings: HashMap<u32, MediaImageBinding>,
    next_binding_id: u32,
    ready_assets: HashSet<String>,
    failed_assets: HashSet<String>,
    watched_status_keys: HashSet<String>,
    status_revision: u64,
    status_invalidation: bool,
    last_failure_stamp: u64,
}

impl MediaImageStore {
    #[must_use]
    pub(crate) fn new() -> Self {
        Self::default()
    }

    fn font_collection(&self) -> sk::textlayout::FontCollection {
        if let Some(fonts) = self.fonts.borrow().as_ref() {
            return fonts.clone();
        }
        let mut fonts = sk::textlayout::FontCollection::new();
        fonts.set_default_font_manager(sk::FontMgr::new(), None);
        crate::script::install_linux_sans_serif_alias_on(&mut fonts);
        *self.fonts.borrow_mut() = Some(fonts.clone());
        fonts
    }

    /// Begins a named projection lease scope (e.g. `"page"`, `"chrome"`, `"drawer"`).
    /// Clears any prior leases held by `scope` and marks it as the active scope so
    /// every subsequent `register_asset` call automatically pins its returned key
    /// until `end_lease_scope()` is called.
    #[cfg_attr(not(test), allow(dead_code))]
    pub(crate) fn begin_lease_scope(&mut self, scope: &str) {
        let scope = scope.trim();
        if scope.is_empty() {
            return;
        }
        self.projection_leases
            .entry(scope.to_owned())
            .or_default()
            .clear();
        self.lease_scope_stack.retain(|s| s != scope);
        self.lease_scope_stack.push(scope.to_owned());
    }

    /// Ends the currently active projection lease scope started by `begin_lease_scope`.
    #[cfg_attr(not(test), allow(dead_code))]
    pub(crate) fn end_lease_scope(&mut self) {
        if let Some(scope) = self.lease_scope_stack.pop() {
            if self
                .projection_leases
                .get(&scope)
                .is_some_and(HashSet::is_empty)
            {
                self.projection_leases.remove(&scope);
            }
            self.evict_unused_assets(MAX_ASSETS);
        }
    }

    /// Explicitly pins an already-registered opaque asset key under `scope`.
    #[cfg_attr(not(test), allow(dead_code))]
    pub(crate) fn pin_asset(&mut self, scope: &str, key: &str) {
        let scope = scope.trim();
        let key = key.trim();
        if scope.is_empty() || key.is_empty() || !self.key_to_url.contains_key(key) {
            return;
        }
        self.projection_leases
            .entry(scope.to_owned())
            .or_default()
            .insert(key.to_owned());
        self.touch_asset(key);
    }

    /// Releases all leases held by `scope`, allowing unprotected assets to be evicted.
    #[cfg_attr(not(test), allow(dead_code))]
    pub(crate) fn release_lease_scope(&mut self, scope: &str) {
        let scope = scope.trim();
        if scope.is_empty() {
            return;
        }
        self.projection_leases.remove(scope);
        self.lease_scope_stack.retain(|s| s != scope);
        self.evict_unused_assets(MAX_ASSETS);
    }

    /// Alias for [`Self::release_lease_scope`] clearing all leases associated with `scope`.
    #[cfg_attr(not(test), allow(dead_code))]
    pub(crate) fn clear_lease_scope(&mut self, scope: &str) {
        self.release_lease_scope(scope);
    }

    /// Retains only projection lease scopes listed in `keep`, releasing all others.
    #[cfg_attr(not(test), allow(dead_code))]
    pub(crate) fn retain_lease_scopes(&mut self, keep: &HashSet<String>) {
        self.projection_leases
            .retain(|scope, _| keep.contains(scope));
        self.lease_scope_stack
            .retain(|scope| keep.contains(scope));
        self.evict_unused_assets(MAX_ASSETS);
    }

    /// Number of opaque asset keys currently retained in the host table.
    #[cfg_attr(not(test), allow(dead_code))]
    #[must_use]
    pub(crate) fn asset_count(&self) -> usize {
        self.key_to_url.len()
    }

    /// Total number of pinned asset leases across all active projection lease scopes.
    #[cfg_attr(not(test), allow(dead_code))]
    #[must_use]
    pub(crate) fn lease_count(&self) -> usize {
        self.projection_leases.values().map(HashSet::len).sum()
    }

    /// Registers a host/proxy image URL and returns a stable opaque handle
    /// (`"m:<id>"`) safe to pass into TS Signals props. Empty/whitespace inputs
    /// return `""`.
    pub(crate) fn register_asset(&mut self, url: &str) -> String {
        let trimmed = url.trim();
        if trimmed.is_empty() {
            return String::new();
        }
        if let Some(existing) = self.url_to_key.get(trimmed).cloned() {
            self.record_active_lease(&existing);
            self.touch_asset(&existing);
            return existing;
        }
        self.evict_unused_assets(MAX_ASSETS.saturating_sub(1));
        self.next_asset_id = self.next_asset_id.saturating_add(1);
        let key = format!("m:{}", self.next_asset_id);
        self.url_to_key.insert(trimmed.to_owned(), key.clone());
        self.key_to_url.insert(key.clone(), trimmed.to_owned());
        self.record_active_lease(&key);
        self.touch_asset(&key);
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
        self.watched_status_keys.clear();
    }

    #[must_use]
    pub(crate) fn status_revision(&self) -> u64 {
        self.status_revision
    }

    #[must_use]
    pub(crate) fn take_status_invalidation(&mut self) -> bool {
        std::mem::take(&mut self.status_invalidation)
    }

    pub(crate) fn mark_ready(&mut self, asset_key: &str) {
        let key = asset_key.trim();
        if key.is_empty() {
            return;
        }
        let was_watched = self.watched_status_keys.remove(key);
        let removed_failed = self.failed_assets.remove(key);
        let inserted_ready = self.ready_assets.insert(key.to_owned());
        if inserted_ready || removed_failed {
            self.status_revision = self.status_revision.saturating_add(1);
            if was_watched {
                self.status_invalidation = true;
            }
        }
    }

    pub(crate) fn mark_failed(&mut self, asset_key: &str) {
        let key = asset_key.trim();
        if key.is_empty() {
            return;
        }
        let was_watched = self.watched_status_keys.remove(key);
        let removed_ready = self.ready_assets.remove(key);
        let inserted_failed = self.failed_assets.insert(key.to_owned());
        if inserted_failed || removed_ready {
            self.status_revision = self.status_revision.saturating_add(1);
            if was_watched {
                self.status_invalidation = true;
            }
        }
    }

    pub(crate) fn asset_status(&mut self, asset_key: &str) -> &'static str {
        let key = asset_key.trim();
        if key.is_empty() {
            return "failed";
        }
        if self.ready_assets.contains(key) {
            return "ready";
        }
        if self.failed_assets.contains(key) {
            return "failed";
        }
        if !self.key_to_url.contains_key(key) {
            return "failed";
        }
        self.watched_status_keys.insert(key.to_owned());
        "pending"
    }

    fn sync_watched_statuses(&mut self, images: &mut Images) -> bool {
        if self.watched_status_keys.is_empty() {
            return false;
        }
        let keys: Vec<String> = self.watched_status_keys.iter().cloned().collect();
        let mut changed = false;
        for key in keys {
            if self.ready_assets.contains(&key) {
                self.watched_status_keys.remove(&key);
                continue;
            }
            if self.failed_assets.contains(&key) {
                self.watched_status_keys.remove(&key);
                continue;
            }
            let Some(url) = self.key_to_url.get(&key).cloned() else {
                self.mark_failed(&key);
                changed = true;
                continue;
            };
            if images
                .request_for_role(&url, ImageRole::Emote, ImageTier::Small)
                .is_some()
            {
                self.mark_ready(&key);
                changed = true;
            } else if is_image_failed(images, &url) {
                self.mark_failed(&key);
                changed = true;
            }
        }
        changed
    }

    #[cfg(test)]
    pub(crate) fn bind_loaded_for_test(
        &mut self,
        node: NodeId,
        url: &str,
        role: ImageRole,
        slot: Slot<Option<sk::Image>>,
        alpha: Slot<f32>,
        tier: ImageTier,
        stage: ImageStage,
    ) {
        let asset_key = self.register_asset(url);
        if stage.has_visual() {
            self.mark_ready(&asset_key);
        }
        let id = self.next_binding_id;
        self.next_binding_id = self.next_binding_id.wrapping_add(1).max(1);
        self.bindings.insert(
            id,
            MediaImageBinding {
                node,
                asset_key,
                media_key: String::new(),
                media_title: String::new(),
                media_instance_key: String::new(),
                cover_decor: None,
                radius: 0.0,
                role,
                fit_contain: false,
                slot,
                alpha,
                fade: ImageFade::default(),
                tier,
                loaded_tier: Some(tier),
                last_eval_size: (1.0, 1.0),
                last_eval_dpr: 1.0,
                stage,
                awaiting: false,
                render_params: Rc::new(Cell::new(RenderParams {
                    fit_contain: false,
                    nearest_sampling: false,
                })),
            },
        );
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
        let failure_stamp = images.failure_stamp();
        if failure_stamp < self.last_failure_stamp {
            self.failed_assets.clear();
        }
        self.last_failure_stamp = failure_stamp;
        let watched_changed = self.sync_watched_statuses(images);

        if w <= 0.0 || h <= 0.0 || !w.is_finite() || !h.is_finite() {
            return Ok(watched_changed);
        }
        if self.bindings.values().all(|b| {
            b.asset_key.is_empty()
                || (b.stage.is_full()
                    && b.effective_loaded_tier()
                        .is_some_and(|loaded| loaded >= max_tier_for_role(b.role)))
        }) {
            return Ok(watched_changed);
        }

        // Synchronize Taffy layouts and spatial matrices before reading node sizes.
        {
            let _ = engine.spatial_snapshot(viewport)?;
        }

        let mut candidates: Vec<(u32, NodeId, f32, f32)> = Vec::new();
        for (&id, binding) in &self.bindings {
            if binding.asset_key.is_empty() || !engine.contains_node(binding.node) {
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
            if binding.is_satisfied_for(bw, bh, dpr) {
                continue;
            }
            candidates.push((id, binding.node, bw, bh));
        }
        if candidates.is_empty() {
            return Ok(watched_changed);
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
        let mut failed_keys: Vec<String> = Vec::new();
        let mut evaluated: Vec<(u32, f32, f32)> = Vec::new();
        for (id, bw, bh) in onscreen.into_iter().chain(preload) {
            evaluated.push((id, bw, bh));
            let Some(binding) = self.bindings.get(&id) else {
                continue;
            };
            let Some(url) = self.resolve_asset(&binding.asset_key) else {
                if !binding.stage.has_visual() {
                    awaiting_ids.push(id);
                    if !binding.asset_key.is_empty() {
                        failed_keys.push(binding.asset_key.clone());
                    }
                }
                continue;
            };
            let required_tier = binding.role.target_tier(bw, bh, dpr);
            let loaded_tier = binding.effective_loaded_tier();
            let upgrading_full = binding.stage.is_full()
                && loaded_tier.is_none_or(|loaded| required_tier > loaded);
            let query_stage = if upgrading_full {
                // Request higher-tier clarity without scheduling a redundant LQIP
                // fetch or dropping the already-displayed full visual.
                ImageStage::ThumbHash
            } else {
                binding.stage
            };
            if let Some(resolved) =
                images.request_progressive(url, binding.role, required_tier, query_stage)
            {
                if upgrading_full {
                    if loaded_tier.is_none_or(|loaded| resolved.tier > loaded) {
                        ready.push((id, required_tier, true, resolved));
                    }
                } else {
                    ready.push((id, required_tier, false, resolved));
                }
            } else if !binding.stage.has_visual() {
                awaiting_ids.push(id);
                if !binding.role.policy().is_qr && is_image_failed(images, url) {
                    failed_keys.push(binding.asset_key.clone());
                }
            }
        }

        for (id, bw, bh) in evaluated {
            if let Some(binding) = self.bindings.get_mut(&id) {
                binding.last_eval_size = (bw, bh);
                binding.last_eval_dpr = dpr;
            }
        }

        for id in awaiting_ids {
            if let Some(binding) = self.bindings.get_mut(&id) {
                binding.awaiting = true;
            }
        }

        for key in failed_keys {
            self.mark_failed(&key);
        }

        let changed = watched_changed || !ready.is_empty();
        let mut newly_ready_keys: Vec<String> = Vec::new();
        for (id, required_tier, upgrading_full, resolved) in ready {
            let Some(binding) = self.bindings.get_mut(&id) else {
                continue;
            };
            let from_empty = !binding.stage.has_visual();
            // Synchronous cache/remount hits on first visibility pass snap to
            // alpha = 1.0 with zero flash; async arrivals fade in over 160 ms.
            let cached = !binding.awaiting;
            engine.set_slot(binding.slot, Some(resolved.image))?;
            binding.tier = resolved.tier;
            if upgrading_full {
                // Preserve Full stage & current alpha so upgrading clarity never
                // regresses or flashes back to alpha = 0.
                binding.stage = ImageStage::Full;
                binding.loaded_tier = Some(resolved.tier);
                if resolved.tier >= required_tier {
                    binding.awaiting = false;
                }
                newly_ready_keys.push(binding.asset_key.clone());
            } else {
                binding.stage = resolved.stage;
                if resolved.stage.is_full() {
                    binding.loaded_tier = Some(resolved.tier);
                    if resolved.tier >= required_tier {
                        binding.awaiting = false;
                    }
                    newly_ready_keys.push(binding.asset_key.clone());
                }
                binding.fade.reveal(
                    engine,
                    binding.alpha,
                    from_empty,
                    cached,
                    binding.role.policy().fade_in,
                    reduced,
                )?;
            }
        }
        for key in newly_ready_keys {
            self.mark_ready(&key);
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

    /// Resolves the best mounted, clipped-visible TS cover binding matching
    /// opaque `media_key` so shared cover transitions (`cover-in` / `cover-out`)
    /// and fixture hit queries anchor seamlessly onto pure TS `<VideoCard>` covers.
    #[cfg_attr(not(test), allow(dead_code))]
    pub(crate) fn visible_media(
        &self,
        engine: &mut UiEngine,
        viewport_id: ViewportId,
        key: &str,
        viewport: Rect,
    ) -> Option<crate::scene::MediaHit> {
        self.visible_media_with_preference(engine, viewport_id, key, viewport, None)
    }

    /// Resolves the best clipped-visible TS cover binding matching `key`,
    /// preferring a candidate whose visual subtree matches `preferred_node`
    /// (the clicked card/cover/overlay), then larger visible area ratio, then
    /// lower binding id. Preserves un-distorted card `anchor.rect` proportions
    /// while strictly excluding completely clipped-out covers.
    pub(crate) fn visible_media_with_preference(
        &self,
        engine: &mut UiEngine,
        viewport_id: ViewportId,
        key: &str,
        viewport: Rect,
        preferred_node: Option<NodeId>,
    ) -> Option<crate::scene::MediaHit> {
        self.visible_media_with_instance_preference(
            engine,
            viewport_id,
            key,
            viewport,
            preferred_node,
            None,
        )
    }

    /// Resolves the best clipped-visible TS cover binding matching `key`,
    /// preferring an exact `preferred_instance` key when returning to lists
    /// with duplicate video IDs, then `preferred_node`, then visible area ratio.
    pub(crate) fn visible_media_with_instance_preference(
        &self,
        engine: &mut UiEngine,
        viewport_id: ViewportId,
        key: &str,
        viewport: Rect,
        preferred_node: Option<NodeId>,
        preferred_instance: Option<&str>,
    ) -> Option<crate::scene::MediaHit> {
        self.visible_media_clipped_with_instance(
            engine,
            viewport_id,
            key,
            viewport,
            preferred_node,
            preferred_instance,
        )
        .map(|(hit, _)| hit)
    }

    /// Same as [`Self::visible_media_with_preference`], also returning the
    /// candidate's viewport- and ancestor-clipped visible rectangle.
    #[cfg_attr(not(test), allow(dead_code))]
    pub(crate) fn visible_media_clipped(
        &self,
        engine: &mut UiEngine,
        viewport_id: ViewportId,
        key: &str,
        viewport: Rect,
        preferred_node: Option<NodeId>,
    ) -> Option<(crate::scene::MediaHit, Rect)> {
        self.visible_media_clipped_with_instance(
            engine,
            viewport_id,
            key,
            viewport,
            preferred_node,
            None,
        )
    }

    /// Same as [`Self::visible_media_with_instance_preference`], also returning
    /// the candidate's viewport- and ancestor-clipped visible rectangle.
    pub(crate) fn visible_media_clipped_with_instance(
        &self,
        engine: &mut UiEngine,
        viewport_id: ViewportId,
        key: &str,
        viewport: Rect,
        preferred_node: Option<NodeId>,
        preferred_instance: Option<&str>,
    ) -> Option<(crate::scene::MediaHit, Rect)> {
        if key.is_empty()
            || self.bindings.is_empty()
            || !viewport.is_finite()
            || viewport.is_empty()
        {
            return None;
        }
        // Synchronize Taffy layouts and spatial matrices before querying bounds.
        {
            let _ = engine.spatial_snapshot(viewport_id).ok()?;
        }

        let mut raw_candidates: Vec<(u32, NodeId, f32, f32)> = self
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
        if raw_candidates.is_empty() {
            return None;
        }
        raw_candidates.sort_unstable_by_key(|(id, _, _, _)| *id);

        struct CandidateGeom {
            id: u32,
            node: NodeId,
            rect: Rect,
            scale: f32,
            path: Vec<NodeId>,
        }

        let (preferred_path, candidates, unique_ancestors): (
            Option<Vec<NodeId>>,
            Vec<CandidateGeom>,
            HashSet<NodeId>,
        ) = {
            let snapshot = engine.spatial_snapshot(viewport_id).ok()?;
            let pref_path = preferred_node
                .and_then(|pref| snapshot.visual_path(pref).ok().map(|v| v.to_vec()));
            let mut geoms = Vec::with_capacity(raw_candidates.len());
            let mut ancestors = HashSet::new();
            for (id, node, bw, bh) in raw_candidates {
                let Ok(bounds) = snapshot.map_rect(Some(node), None, Rect::from_wh(bw, bh)) else {
                    continue;
                };
                if !bounds.is_finite() || bounds.width() <= 0.5 || bounds.height() <= 0.5 {
                    continue;
                }
                let Ok(path) = snapshot.visual_path(node).map(|v| v.to_vec()) else {
                    continue;
                };
                let scale = (bounds.width() / bw).clamp(0.5, 2.0);
                let mut rect = bounds;
                if (scale - 1.0).abs() > 0.001 {
                    let inset = (1.0 - scale.recip()) * 0.5;
                    rect.inset((bounds.width() * inset, bounds.height() * inset));
                }
                for &anc in &path[..path.len().saturating_sub(1)] {
                    ancestors.insert(anc);
                }
                geoms.push(CandidateGeom {
                    id,
                    node,
                    rect,
                    scale,
                    path,
                });
            }
            (pref_path, geoms, ancestors)
        };

        if candidates.is_empty() {
            return None;
        }

        // Read ancestor clip scopes and local clip geometry with engine unlocked.
        let mut local_clips: HashMap<NodeId, Rect> = HashMap::new();
        for anc in unique_ancestors {
            let Ok(vis) = engine.visual(anc) else {
                continue;
            };
            if !vis.clip.clips_children() {
                continue;
            }
            let local_clip = match &vis.shape {
                Reactive::Static(NodeShape::Rect(r)) => *r,
                Reactive::Static(NodeShape::RRect(rr)) => *rr.bounds(),
                Reactive::Static(NodeShape::Path(p)) => {
                    if p.is_inverse_fill_type() {
                        continue;
                    }
                    *p.bounds()
                }
                _ => {
                    let Ok(layout) = engine.layout(anc) else {
                        continue;
                    };
                    Rect::from_wh(layout.size.width, layout.size.height)
                }
            };
            if local_clip.is_finite() {
                local_clips.insert(anc, local_clip);
            }
        }

        // Project ancestor clips into viewport space (O(1) synced snapshot) and
        // select the highest-priority visible candidate.
        let matched = {
            let snapshot = engine.spatial_snapshot(viewport_id).ok()?;
            let mut world_clips: HashMap<NodeId, Rect> = HashMap::with_capacity(local_clips.len());
            for (anc, local_rect) in local_clips {
                if local_rect.is_empty() {
                    world_clips.insert(anc, Rect::new_empty());
                } else if let Ok(mapped) = snapshot.map_rect(Some(anc), None, local_rect)
                    && mapped.is_finite()
                {
                    world_clips.insert(anc, mapped);
                }
            }

            let mut best: Option<(bool, bool, bool, f32, u32, Rect, Rect, f32)> = None;
            let pref_inst = preferred_instance.map(str::trim).filter(|s| !s.is_empty());
            for cand in candidates {
                let mut clipped = cand.rect;
                if !clipped.intersect(viewport) {
                    continue;
                }
                let mut fully_clipped = false;
                for &anc in &cand.path[..cand.path.len().saturating_sub(1)] {
                    if let Some(&anc_clip) = world_clips.get(&anc)
                        && !clipped.intersect(anc_clip)
                    {
                        fully_clipped = true;
                        break;
                    }
                }
                if fully_clipped
                    || !clipped.is_finite()
                    || clipped.width() <= 0.5
                    || clipped.height() <= 0.5
                {
                    continue;
                }

                let full_area = (cand.rect.width() * cand.rect.height()).max(f32::EPSILON);
                let visible_ratio =
                    ((clipped.width() * clipped.height()) / full_area).clamp(0.0, 1.0);
                let instance_pref = pref_inst.is_some_and(|inst| {
                    self.bindings
                        .get(&cand.id)
                        .is_some_and(|b| b.media_instance_key == inst)
                });
                let exact_pref = preferred_node.is_some_and(|pref| cand.node == pref);
                let subtree_pref = exact_pref
                    || preferred_node.is_some_and(|pref| {
                        cand.path.contains(&pref)
                            || preferred_path
                                .as_ref()
                                .is_some_and(|p_path| p_path.contains(&cand.node))
                    });

                let better = match best {
                    None => true,
                    Some((best_inst, best_sub, best_exact, best_ratio, best_id, _, _, _)) => {
                        match instance_pref.cmp(&best_inst) {
                            std::cmp::Ordering::Greater => true,
                            std::cmp::Ordering::Less => false,
                            std::cmp::Ordering::Equal => match subtree_pref.cmp(&best_sub) {
                                std::cmp::Ordering::Greater => true,
                                std::cmp::Ordering::Less => false,
                                std::cmp::Ordering::Equal => match exact_pref.cmp(&best_exact) {
                                    std::cmp::Ordering::Greater => true,
                                    std::cmp::Ordering::Less => false,
                                    std::cmp::Ordering::Equal => {
                                        match visible_ratio.total_cmp(&best_ratio) {
                                            std::cmp::Ordering::Greater => true,
                                            std::cmp::Ordering::Less => false,
                                            std::cmp::Ordering::Equal => cand.id < best_id,
                                        }
                                    }
                                },
                            },
                        }
                    }
                };
                if better {
                    best = Some((
                        instance_pref,
                        subtree_pref,
                        exact_pref,
                        visible_ratio,
                        cand.id,
                        cand.rect,
                        clipped,
                        cand.scale,
                    ));
                }
            }
            best.map(|(_, _, _, _, id, rect, clipped, scale)| (id, rect, clipped, scale))
        };

        let (id, rect, clipped, scale) = matched?;
        let binding = self.bindings.get(&id)?;
        let image = engine.get_slot(binding.slot).ok().and_then(|opt| opt.clone());
        let cover = self
            .resolve_asset(&binding.asset_key)
            .unwrap_or_default()
            .to_owned();
        let decor = binding.cover_decor.as_ref().map(|spec| {
            let fonts = self.font_collection();
            Rc::new(CoverDecor::from_spec(&fonts, spec))
        });
        let instance_key = (!binding.media_instance_key.is_empty())
            .then(|| binding.media_instance_key.clone());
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
        Some((
            crate::scene::MediaHit {
                decor,
                anchor: crate::scene::CoverAnchor {
                    rect,
                    radius: binding.radius,
                },
                scale,
                image,
                card,
                instance_key,
            },
            clipped,
        ))
    }

    /// Resolves the best visible TS photo/thumbnail binding matching `url` so
    /// anchored full-screen gallery transitions originate from pure TS
    /// `<ThumbnailStrip>` / `<Image>` nodes without relying on legacy `Scene.images`.
    pub(crate) fn thumbnail_bounds(
        &self,
        engine: &mut UiEngine,
        viewport_id: ViewportId,
        url: &str,
        viewport: Rect,
        point: (f32, f32),
    ) -> Option<Rect> {
        if url.is_empty()
            || self.bindings.is_empty()
            || !viewport.is_finite()
            || viewport.is_empty()
        {
            return None;
        }
        {
            let _ = engine.spatial_snapshot(viewport_id).ok()?;
        }

        let mut raw_candidates: Vec<(u32, NodeId, f32, f32)> = self
            .bindings
            .iter()
            .filter_map(|(&id, b)| {
                if !matches!(b.role, ImageRole::Photo | ImageRole::Thumbnail) {
                    return None;
                }
                if self.resolve_asset(&b.asset_key) != Some(url) || !engine.contains_node(b.node) {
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
        if raw_candidates.is_empty() {
            return None;
        }
        raw_candidates.sort_unstable_by_key(|(id, _, _, _)| *id);

        struct ThumbGeom {
            id: u32,
            rect: Rect,
            path: Vec<NodeId>,
        }

        let (candidates, unique_ancestors): (Vec<ThumbGeom>, HashSet<NodeId>) = {
            let snapshot = engine.spatial_snapshot(viewport_id).ok()?;
            let mut geoms = Vec::with_capacity(raw_candidates.len());
            let mut ancestors = HashSet::new();
            for (id, node, bw, bh) in raw_candidates {
                let Ok(bounds) = snapshot.map_rect(Some(node), None, Rect::from_wh(bw, bh)) else {
                    continue;
                };
                if !bounds.is_finite() || bounds.width() <= 0.5 || bounds.height() <= 0.5 {
                    continue;
                }
                let Ok(path) = snapshot.visual_path(node).map(|v| v.to_vec()) else {
                    continue;
                };
                for &anc in &path[..path.len().saturating_sub(1)] {
                    ancestors.insert(anc);
                }
                geoms.push(ThumbGeom {
                    id,
                    rect: bounds,
                    path,
                });
            }
            (geoms, ancestors)
        };

        if candidates.is_empty() {
            return None;
        }

        let mut local_clips: HashMap<NodeId, Rect> = HashMap::new();
        for anc in unique_ancestors {
            let Ok(vis) = engine.visual(anc) else {
                continue;
            };
            if !vis.clip.clips_children() {
                continue;
            }
            let local_clip = match &vis.shape {
                Reactive::Static(NodeShape::Rect(r)) => *r,
                Reactive::Static(NodeShape::RRect(rr)) => *rr.bounds(),
                Reactive::Static(NodeShape::Path(p)) => {
                    if p.is_inverse_fill_type() {
                        continue;
                    }
                    *p.bounds()
                }
                _ => {
                    let Ok(layout) = engine.layout(anc) else {
                        continue;
                    };
                    Rect::from_wh(layout.size.width, layout.size.height)
                }
            };
            if local_clip.is_finite() {
                local_clips.insert(anc, local_clip);
            }
        }

        let snapshot = engine.spatial_snapshot(viewport_id).ok()?;
        let mut world_clips: HashMap<NodeId, Rect> = HashMap::with_capacity(local_clips.len());
        for (anc, local_rect) in local_clips {
            if local_rect.is_empty() {
                world_clips.insert(anc, Rect::new_empty());
            } else if let Ok(mapped) = snapshot.map_rect(Some(anc), None, local_rect)
                && mapped.is_finite()
            {
                world_clips.insert(anc, mapped);
            }
        }

        let mut best: Option<(bool, f32, u32, Rect)> = None;
        for cand in candidates {
            let mut clipped = cand.rect;
            if !clipped.intersect(viewport) {
                continue;
            }
            let mut fully_clipped = false;
            for &anc in &cand.path[..cand.path.len().saturating_sub(1)] {
                if let Some(&anc_clip) = world_clips.get(&anc)
                    && !clipped.intersect(anc_clip)
                {
                    fully_clipped = true;
                    break;
                }
            }
            if fully_clipped
                || !clipped.is_finite()
                || clipped.width() <= 0.5
                || clipped.height() <= 0.5
            {
                continue;
            }
            let contains = clipped.contains(sk::Point::new(point.0, point.1));
            let cx = cand.rect.center_x() - point.0;
            let cy = cand.rect.center_y() - point.1;
            let dist_sq = cx * cx + cy * cy;
            let better = match best {
                None => true,
                Some((best_contains, best_dist, best_id, _)) => match contains.cmp(&best_contains) {
                    std::cmp::Ordering::Greater => true,
                    std::cmp::Ordering::Less => false,
                    std::cmp::Ordering::Equal => match dist_sq.total_cmp(&best_dist) {
                        std::cmp::Ordering::Less => true,
                        std::cmp::Ordering::Greater => false,
                        std::cmp::Ordering::Equal => cand.id < best_id,
                    },
                },
            };
            if better {
                best = Some((contains, dist_sq, cand.id, cand.rect));
            }
        }
        best.map(|(_, _, _, rect)| rect)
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

    fn record_active_lease(&mut self, key: &str) {
        if let Some(scope) = self.lease_scope_stack.last().cloned() {
            self.projection_leases
                .entry(scope)
                .or_default()
                .insert(key.to_owned());
        }
    }

    fn touch_asset(&mut self, key: &str) {
        self.touch_seq = self.touch_seq.saturating_add(1);
        let seq = self.touch_seq;
        self.asset_touch.insert(key.to_owned(), seq);
        self.asset_order.push_back((key.to_owned(), seq));
        if self.asset_order.len() > self.key_to_url.len().saturating_mul(2).max(MAX_ASSETS) {
            let touch = &self.asset_touch;
            self.asset_order.retain(|(k, s)| touch.get(k) == Some(s));
        }
    }

    fn evict_unused_assets(&mut self, max_remaining: usize) {
        if self.key_to_url.len() <= max_remaining {
            return;
        }
        let mut protected_keys: HashSet<&str> = self
            .bindings
            .values()
            .filter(|b| !b.asset_key.is_empty())
            .map(|b| b.asset_key.as_str())
            .collect();
        for keys in self.projection_leases.values() {
            protected_keys.extend(keys.iter().map(String::as_str));
        }
        let mut remaining = self.asset_order.len();
        while self.key_to_url.len() > max_remaining && remaining > 0 {
            remaining -= 1;
            let Some((candidate, seq)) = self.asset_order.pop_front() else {
                break;
            };
            if self.asset_touch.get(&candidate).copied() != Some(seq) {
                continue;
            }
            if protected_keys.contains(candidate.as_str()) {
                self.asset_order.push_back((candidate, seq));
                continue;
            }
            if let Some(url) = self.key_to_url.remove(&candidate) {
                self.url_to_key.remove(&url);
            }
            self.asset_touch.remove(&candidate);
            self.ready_assets.remove(&candidate);
            self.failed_assets.remove(&candidate);
            self.watched_status_keys.remove(&candidate);
        }
    }
}

fn is_image_failed(images: &Images, url: &str) -> bool {
    #[cfg(test)]
    {
        if images.failed(url) {
            return true;
        }
    }
    !images.pending() || images.original_failed(url)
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

fn parse_hex_color(raw: &str) -> Option<sk::Color> {
    let hex = raw.trim().strip_prefix('#')?;
    match hex.len() {
        6 => {
            let v = u32::from_str_radix(hex, 16).ok()?;
            Some(sk::Color::from_rgb(
                ((v >> 16) & 0xff) as u8,
                ((v >> 8) & 0xff) as u8,
                (v & 0xff) as u8,
            ))
        }
        8 => {
            let v = u32::from_str_radix(hex, 16).ok()?;
            Some(sk::Color::from_argb(
                (v & 0xff) as u8,
                ((v >> 24) & 0xff) as u8,
                ((v >> 16) & 0xff) as u8,
                ((v >> 8) & 0xff) as u8,
            ))
        }
        _ => None,
    }
}

fn parse_js_color(val: &Value<'_>) -> Option<sk::Color> {
    if val.is_undefined() || val.is_null() {
        return None;
    }
    if let Some(s) = val.as_string().and_then(|s| s.to_string().ok()) {
        return parse_hex_color(&s);
    }
    if let Some(arr) = val.as_array()
        && arr.len() == 4
    {
        let r: f64 = arr.get(0).ok()?;
        let g: f64 = arr.get(1).ok()?;
        let b: f64 = arr.get(2).ok()?;
        let a: f64 = arr.get(3).ok()?;
        if [r, g, b, a].iter().all(|v| v.is_finite()) {
            return Some(sk::Color::from_argb(
                (a.clamp(0.0, 1.0) * 255.0).round() as u8,
                (r.clamp(0.0, 1.0) * 255.0).round() as u8,
                (g.clamp(0.0, 1.0) * 255.0).round() as u8,
                (b.clamp(0.0, 1.0) * 255.0).round() as u8,
            ));
        }
    }
    if let Some(obj) = val.as_object() {
        let r: f64 = obj.get("r").ok()?;
        let g: f64 = obj.get("g").ok()?;
        let b: f64 = obj.get("b").ok()?;
        let a: f64 = obj.get("a").unwrap_or(1.0);
        if [r, g, b, a].iter().all(|v| v.is_finite()) {
            return Some(sk::Color::from_argb(
                (a.clamp(0.0, 1.0) * 255.0).round() as u8,
                (r.clamp(0.0, 1.0) * 255.0).round() as u8,
                (g.clamp(0.0, 1.0) * 255.0).round() as u8,
                (b.clamp(0.0, 1.0) * 255.0).round() as u8,
            ));
        }
    }
    if let Some(n) = val
        .as_int()
        .map(|i| i as u32)
        .or_else(|| val.as_float().filter(|f| f.is_finite() && *f >= 0.0).map(|f| f as u32))
    {
        return Some(sk::Color::new(n));
    }
    None
}

fn parse_opt_decor_text(obj: &Object<'_>, keys: &[&str]) -> Option<String> {
    for &key in keys {
        if let Ok(val) = obj.get::<_, Value<'_>>(key)
            && let Some(s) = val.as_string().and_then(|s| s.to_string().ok())
        {
            let trimmed = s.trim();
            if !trimmed.is_empty() {
                return Some(trimmed.chars().take(64).collect());
            }
        }
    }
    None
}

fn parse_opt_decor_f32(obj: &Object<'_>, keys: &[&str]) -> Option<f32> {
    for &key in keys {
        if let Ok(val) = obj.get::<_, Value<'_>>(key)
            && let Some(n) = val.as_float().or_else(|| val.as_int().map(f64::from))
            && n.is_finite()
        {
            return Some(n as f32);
        }
    }
    None
}

fn parse_cover_decor(val: &Value<'_>) -> Result<Option<CoverDecorSpec>, String> {
    if val.is_undefined() || val.is_null() {
        return Ok(None);
    }
    if val.is_array() || val.is_function() {
        return Err(format!(
            "TypeMismatch: expected object for 'opts.coverDecor', got {:?}",
            val.type_of()
        ));
    }
    let Some(obj) = val.as_object() else {
        return Err(format!(
            "TypeMismatch: expected object for 'opts.coverDecor', got {:?}",
            val.type_of()
        ));
    };
    let mut spec = CoverDecorSpec::default();
    spec.left_text = parse_opt_decor_text(&obj, &["leftText", "playCountText", "left"]);
    if let Ok(v) = obj.get::<_, Value<'_>>("leftIcon") {
        if let Some(b) = v.as_bool() {
            spec.left_icon = b;
        } else if let Some(icon_name) = v.as_string().and_then(|s| s.to_string().ok()) {
            spec.left_icon = icon_name.trim() == "play";
        }
    }
    spec.right_text = parse_opt_decor_text(&obj, &["rightText", "durationText", "right"]);
    spec.top_left_text = parse_opt_decor_text(&obj, &["topLeftText", "badgeText", "topLeft"]);
    if let Some(v) = parse_opt_decor_f32(&obj, &["badgeInset"]) {
        spec.badge_inset = v.clamp(0.0, 32.0);
    }
    if let Some(v) = parse_opt_decor_f32(&obj, &["badgeRadius"]) {
        spec.badge_radius = v.clamp(0.0, 32.0);
    }
    if let Some(v) = parse_opt_decor_f32(&obj, &["badgeFontSize"]) {
        spec.badge_font_size = v.clamp(8.0, 24.0);
    }
    if let Ok(v) = obj.get::<_, Value<'_>>("badgeShade")
        && let Some(c) = parse_js_color(&v)
    {
        spec.badge_shade = c;
    }
    if let Some(p) = parse_opt_decor_f32(&obj, &["progress"])
        && p > 0.0
    {
        spec.progress = Some(p.clamp(0.0, 1.0));
    }
    for key in ["progressColor", "accentColor"] {
        if let Ok(v) = obj.get::<_, Value<'_>>(key)
            && let Some(c) = parse_js_color(&v)
        {
            spec.progress_color = c;
            break;
        }
    }
    for key in ["progressTrackColor", "progressTrack"] {
        if let Ok(v) = obj.get::<_, Value<'_>>(key)
            && let Some(c) = parse_js_color(&v)
        {
            spec.progress_track = Some(c);
            break;
        }
    }
    if let Some(v) = parse_opt_decor_f32(&obj, &["progressHeight"]) {
        spec.progress_height = v.clamp(1.0, 16.0);
    }
    if let Some(v) = parse_opt_decor_f32(&obj, &["progressInsetX"]) {
        spec.progress_inset_x = v.clamp(0.0, 32.0);
    }
    if let Some(v) = parse_opt_decor_f32(&obj, &["progressBottom"]) {
        spec.progress_bottom = v.clamp(0.0, 32.0);
    }
    if let Some(v) = parse_opt_decor_f32(&obj, &["progressRadius"]) {
        spec.progress_radius = v.clamp(0.0, 16.0);
    }
    for key in ["borderColor", "border"] {
        if let Ok(v) = obj.get::<_, Value<'_>>(key)
            && let Some(c) = parse_js_color(&v)
        {
            spec.border = c;
            break;
        }
    }
    for key in ["tintColor", "tint", "watchedTint"] {
        if let Ok(v) = obj.get::<_, Value<'_>>(key)
            && let Some(c) = parse_js_color(&v)
        {
            spec.tint = Some(c);
            break;
        }
    }
    Ok(Some(spec))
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
        media_instance_key: String::new(),
        cover_decor: None,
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
    let mi_val: Value<'_> = obj
        .get("mediaInstanceKey")
        .map_err(|e| format!("JsError: {e}"))?;
    if !mi_val.is_undefined() && !mi_val.is_null() {
        let Some(s) = mi_val.as_string() else {
            return Err(format!(
                "TypeMismatch: expected string for 'opts.mediaInstanceKey', got {:?}",
                mi_val.type_of()
            ));
        };
        let text = s.to_string().map_err(|e| format!("JsError: {e}"))?;
        let trimmed = text.trim();
        if trimmed.len() > 128 {
            return Err("InvalidSpec: opts.mediaInstanceKey exceeds 128 bytes".into());
        }
        out.media_instance_key = trimmed.to_owned();
    }
    let cd_val: Value<'_> = obj.get("coverDecor").map_err(|e| format!("JsError: {e}"))?;
    out.cover_decor = parse_cover_decor(&cd_val)?;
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
                            media_instance_key: opts.media_instance_key,
                            cover_decor: opts.cover_decor,
                            radius: opts.radius,
                            role,
                            fit_contain,
                            slot: image_slot,
                            alpha: alpha_slot,
                            fade: ImageFade::default(),
                            tier: ImageTier::Lqip,
                            loaded_tier: None,
                            last_eval_size: (0.0, 0.0),
                            last_eval_dpr: 0.0,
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
                    binding.media_instance_key = opts.media_instance_key;
                    binding.cover_decor = opts.cover_decor;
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
                        binding.loaded_tier = None;
                        binding.last_eval_size = (0.0, 0.0);
                        binding.last_eval_dpr = 0.0;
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
                            binding.loaded_tier = None;
                            binding.last_eval_size = (0.0, 0.0);
                            binding.last_eval_dpr = 0.0;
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
        let st = Rc::clone(&store);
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

    // status(assetKey) -> "pending" | "ready" | "failed"
    {
        let st = Rc::clone(&store);
        ns.set(
            "status",
            Function::new(
                ctx.clone(),
                move |asset_key_val: Opt<Value<'js>>| -> rquickjs::Result<&'static str> {
                    let Some(key) = asset_key_val
                        .0
                        .and_then(|v| v.as_string().and_then(|s| s.to_string().ok()))
                    else {
                        return Ok("failed");
                    };
                    let Ok(mut guard) = st.try_borrow_mut() else {
                        return Ok("pending");
                    };
                    Ok(guard.asset_status(&key))
                },
            )?,
        )?;
    }

    // statusRevision() -> number
    {
        let st = store;
        ns.set(
            "statusRevision",
            Function::new(ctx.clone(), move || -> rquickjs::Result<f64> {
                let Ok(guard) = st.try_borrow() else {
                    return Ok(0.0);
                };
                Ok(guard.status_revision() as f64)
            })?,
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
                media_instance_key: String::new(),
                cover_decor: None,
                radius: 16.0,
                role: ImageRole::Cover,
                fit_contain: false,
                slot,
                alpha,
                fade: ImageFade::default(),
                tier: ImageTier::Lqip,
                loaded_tier: None,
                last_eval_size: (0.0, 0.0),
                last_eval_dpr: 0.0,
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

    #[test]
    fn projection_leases_protect_assets_past_max_assets_and_evict_after_release() {
        let mut store = MediaImageStore::new();
        let url_a = "http://127.0.0.1:18080/media/aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
        let url_b = "http://127.0.0.1:18080/media/bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb";

        store.begin_lease_scope("page");
        let key_a = store.register_asset(url_a);
        store.end_lease_scope();

        let key_b = store.register_asset(url_b);
        store.pin_asset("drawer", &key_b);

        // Register 4,500 unleased assets (> MAX_ASSETS) — leased virtual-list keys must survive.
        for idx in 0..4500usize {
            let url = format!("http://127.0.0.1:18080/media/{idx:032x}");
            let _ = store.register_asset(&url);
        }
        assert_eq!(store.resolve_asset(&key_a), Some(url_a));
        assert_eq!(store.resolve_asset(&key_b), Some(url_b));
        assert!(store.asset_count() <= MAX_ASSETS);
        assert_eq!(store.key_to_url.len(), store.url_to_key.len());

        // Temporary overflow when > MAX_ASSETS keys are all leased must not loop or evict leased keys.
        store.begin_lease_scope("huge_page");
        let mut huge_keys = Vec::with_capacity(MAX_ASSETS + 16);
        for idx in 0..(MAX_ASSETS + 16) {
            let url = format!("http://127.0.0.1:18080/media/f{idx:031x}");
            huge_keys.push(store.register_asset(&url));
        }
        store.end_lease_scope();
        assert!(store.asset_count() >= MAX_ASSETS + 16);
        assert_eq!(store.resolve_asset(&key_a), Some(url_a));
        assert!(store.resolve_asset(&huge_keys[0]).is_some());

        // Releasing the overflow lease reclaims unprotected keys back down to MAX_ASSETS.
        store.release_lease_scope("huge_page");
        assert!(store.asset_count() <= MAX_ASSETS);
        assert_eq!(store.resolve_asset(&key_a), Some(url_a));
        assert_eq!(store.resolve_asset(&key_b), Some(url_b));

        // Retaining only `"drawer"` drops `"page"`, and clearing all leases lets old assets evict.
        let keep_drawer: HashSet<String> = ["drawer".to_owned()].into_iter().collect();
        store.retain_lease_scopes(&keep_drawer);
        for idx in 10_000..(10_000 + MAX_ASSETS + 64) {
            let url = format!("http://127.0.0.1:18080/media/{idx:032x}");
            let _ = store.register_asset(&url);
        }
        assert!(store.resolve_asset(&key_a).is_none());
        assert_eq!(store.resolve_asset(&key_b), Some(url_b));

        store.clear_lease_scope("drawer");
        for idx in 20_000..(20_000 + MAX_ASSETS + 64) {
            let url = format!("http://127.0.0.1:18080/media/{idx:032x}");
            let _ = store.register_asset(&url);
        }
        assert!(store.resolve_asset(&key_b).is_none());
        assert!(store.asset_count() <= MAX_ASSETS);
    }

    #[test]
    fn scan_visible_upgrades_full_tier_when_size_or_dpr_grows() -> Result<()> {
        let rt = tokio::runtime::Builder::new_current_thread().build()?;
        let mut images = Images::new(rt.handle().clone())?;
        let dir = tempfile::tempdir()?;
        let png_path = dir.path().join("upgrade.png");
        let png = solid_raster(32, 18, [20, 140, 220, 255])
            .encode(None, sk::EncodedImageFormat::PNG, 100)
            .unwrap();
        std::fs::write(&png_path, png.as_bytes())?;
        images.set_fixture_cover(&png_path)?;

        let (handle, vm, store) = setup_runtime()?;
        let url = "http://127.0.0.1:18080/media/33333333333333333333333333333333";
        let key = store.borrow_mut().register_asset(url);

        let mount_js = format!(
            r#"(() => {{
                const e = __lim_core.engine;
                const t = __lim_core.taffy;
                const root = e.createViewport(0, {{ width: 800, height: 600 }}, 1);
                const st = t.Style.default();
                st.size = {{ width: t.Dimension.length(160), height: t.Dimension.length(90) }};
                const node = e.createNode(0, st);
                e.appendChild(root, node);
                const imgSlot = e.createSlot('image', null);
                const alphaSlot = e.createSlot('scalar', 1.0);
                const bound = __lim_media_image.bind(node, {key:?}, 'cover', imgSlot, alphaSlot);
                e.setVisual(node, {{
                    content: [{{ op: 'picture', handle: bound.picture, bounds: {{ kind: 'Auto' }} }}],
                }});
                globalThis.__tierNode = {{ node, imgSlot, alphaSlot, bound }};
                return bound.id;
            }})()"#
        );
        let binding_id: u32 = vm.eval(&mount_js)?;

        // Pass 1: 160x90 @ 1x DPR -> Full(Small).
        let mut scan_res = Ok(false);
        handle.with_engine(|engine| {
            scan_res = store.borrow_mut().scan_visible(
                engine,
                ViewportId(0),
                &mut images,
                800.0,
                600.0,
                1.0,
                false,
            );
            Ok(())
        })?;
        assert!(scan_res?);
        let small_img_id = handle.with_engine_ref(|engine| {
            let guard = store.borrow();
            let b = &guard.bindings[&binding_id];
            assert_eq!(b.stage, ImageStage::Full);
            assert_eq!(b.tier, ImageTier::Small);
            assert_eq!(b.loaded_tier, Some(ImageTier::Small));
            assert_eq!(b.last_eval_size, (160.0, 90.0));
            assert_eq!(b.last_eval_dpr, 1.0);
            assert_eq!(*engine.get_slot(b.alpha)?, 1.0);
            Ok(engine.get_slot(b.slot)?.as_ref().unwrap().unique_id())
        })?;
        assert!(!store.borrow().animating());

        // Pass 2: unchanged size & DPR -> satisfied, no redundant fetch.
        let mut scan_res = Ok(false);
        handle.with_engine(|engine| {
            scan_res = store.borrow_mut().scan_visible(
                engine,
                ViewportId(0),
                &mut images,
                800.0,
                600.0,
                1.0,
                false,
            );
            Ok(())
        })?;
        assert!(!scan_res?);

        // Pass 3: DPR jumps to 2.5x (160 * 2.5 = 400 -> Medium) -> upgrades without re-fading.
        let mut scan_res = Ok(false);
        handle.with_engine(|engine| {
            scan_res = store.borrow_mut().scan_visible(
                engine,
                ViewportId(0),
                &mut images,
                800.0,
                600.0,
                2.5,
                false,
            );
            Ok(())
        })?;
        assert!(scan_res?);
        let medium_img_id = handle.with_engine_ref(|engine| {
            let guard = store.borrow();
            let b = &guard.bindings[&binding_id];
            assert_eq!(b.stage, ImageStage::Full);
            assert_eq!(b.tier, ImageTier::Medium);
            assert_eq!(b.loaded_tier, Some(ImageTier::Medium));
            assert_eq!(b.last_eval_dpr, 2.5);
            assert_eq!(*engine.get_slot(b.alpha)?, 1.0);
            Ok(engine.get_slot(b.slot)?.as_ref().unwrap().unique_id())
        })?;
        assert_ne!(medium_img_id, small_img_id);
        assert!(!store.borrow().animating());

        // Pass 4: layout grows to 400x225 @ 2.5x DPR (1000 px -> Large) -> upgrades to Large.
        vm.eval::<()>(
            r#"(() => {
                const e = __lim_core.engine;
                const t = __lim_core.taffy;
                const st = t.Style.default();
                st.size = { width: t.Dimension.length(400), height: t.Dimension.length(225) };
                e.setStyle(globalThis.__tierNode.node, st);
            })()"#,
        )?;
        let mut scan_res = Ok(false);
        handle.with_engine(|engine| {
            scan_res = store.borrow_mut().scan_visible(
                engine,
                ViewportId(0),
                &mut images,
                800.0,
                600.0,
                2.5,
                false,
            );
            Ok(())
        })?;
        assert!(scan_res?);
        let large_img_id = handle.with_engine_ref(|engine| {
            let guard = store.borrow();
            let b = &guard.bindings[&binding_id];
            assert_eq!(b.stage, ImageStage::Full);
            assert_eq!(b.tier, ImageTier::Large);
            assert_eq!(b.loaded_tier, Some(ImageTier::Large));
            assert_eq!(b.last_eval_size, (400.0, 225.0));
            assert_eq!(*engine.get_slot(b.alpha)?, 1.0);
            Ok(engine.get_slot(b.slot)?.as_ref().unwrap().unique_id())
        })?;
        assert_ne!(large_img_id, medium_img_id);
        assert!(!store.borrow().animating());

        // Pass 5: shrinking back must never downgrade loaded tier.
        vm.eval::<()>(
            r#"(() => {
                const e = __lim_core.engine;
                const t = __lim_core.taffy;
                const st = t.Style.default();
                st.size = { width: t.Dimension.length(160), height: t.Dimension.length(90) };
                e.setStyle(globalThis.__tierNode.node, st);
            })()"#,
        )?;
        let mut scan_res = Ok(false);
        handle.with_engine(|engine| {
            scan_res = store.borrow_mut().scan_visible(
                engine,
                ViewportId(0),
                &mut images,
                800.0,
                600.0,
                1.0,
                false,
            );
            Ok(())
        })?;
        assert!(!scan_res?);
        assert_eq!(
            store.borrow().bindings[&binding_id].loaded_tier,
            Some(ImageTier::Large)
        );

        // Pass 6: async upgrade (cold Images without fixture) preserves existing visual while fetching.
        let mut cold_images = Images::new(rt.handle().clone())?;
        let preserved_id = handle.with_engine_ref(|engine| {
            let slot = store.borrow().bindings[&binding_id].slot;
            Ok(engine.get_slot(slot)?.as_ref().unwrap().unique_id())
        })?;
        {
            let mut guard = store.borrow_mut();
            let b = guard.bindings.get_mut(&binding_id).unwrap();
            b.tier = ImageTier::Small;
            b.loaded_tier = Some(ImageTier::Small);
            b.last_eval_size = (160.0, 90.0);
            b.last_eval_dpr = 1.0;
        }
        vm.eval::<()>(
            r#"(() => {
                const e = __lim_core.engine;
                const t = __lim_core.taffy;
                const st = t.Style.default();
                st.size = { width: t.Dimension.length(400), height: t.Dimension.length(225) };
                e.setStyle(globalThis.__tierNode.node, st);
            })()"#,
        )?;
        let mut scan_res = Ok(false);
        handle.with_engine(|engine| {
            scan_res = store.borrow_mut().scan_visible(
                engine,
                ViewportId(0),
                &mut cold_images,
                800.0,
                600.0,
                2.5,
                false,
            );
            Ok(())
        })?;
        assert!(!scan_res?);
        assert!(cold_images.pending());
        handle.with_engine_ref(|engine| {
            let guard = store.borrow();
            let b = &guard.bindings[&binding_id];
            assert_eq!(b.stage, ImageStage::Full);
            assert_eq!(b.loaded_tier, Some(ImageTier::Small));
            assert_eq!(*engine.get_slot(b.alpha)?, 1.0);
            assert_eq!(
                engine.get_slot(b.slot)?.as_ref().unwrap().unique_id(),
                preserved_id
            );
            Ok(())
        })?;

        Ok(())
    }

    #[test]
    fn visible_media_filters_clipped_nodes_and_prefers_triggered_subtree() -> Result<()> {
        let (handle, vm, store) = setup_runtime()?;
        let url = "https://i0.hdslb.com/bfs/archive/dup-cover.jpg";
        let key = store.borrow_mut().register_asset(url);

        let script = format!(
            r#"(() => {{
                const e = __lim_core.engine;
                const t = __lim_core.taffy;
                const root = e.createViewport(0, {{ width: 400, height: 600 }}, 1);
                function absBox(x, y, w, h) {{
                    const st = t.Style.default();
                    st.position = t.Position.Absolute;
                    st.inset = {{
                        left: t.LengthPercentageAuto.length(x),
                        top: t.LengthPercentageAuto.length(y),
                        right: t.LengthPercentageAuto.AUTO,
                        bottom: t.LengthPercentageAuto.AUTO,
                    }};
                    st.size = {{ width: t.Dimension.length(w), height: t.Dimension.length(h) }};
                    return st;
                }}

                // 1) Completely clipped out by parent ClipScope::Children [0, 0, 400, 200]
                //    even though its world rect [0, 260, 240, 135] lies inside the window viewport.
                const topClip = e.createNode(0, absBox(0, 0, 400, 200));
                e.setVisual(topClip, {{ clip: 'Children' }});
                e.appendChild(root, topClip);
                const clippedCover = e.createNode(0, absBox(0, 260, 240, 135));
                e.appendChild(topClip, clippedCover);
                const s1 = e.createSlot('image', null);
                const a1 = e.createSlot('scalar', 1.0);
                const b1 = __lim_media_image.bind(clippedCover, {key:?}, 'cover', s1, a1, {{
                    radius: 12,
                    mediaKey: 'BV1DUP000001',
                    mediaTitle: 'Clipped Out',
                }});

                // 2) List container clipped to [0, 80, 400, 520] containing two visible cards
                //    with the same mediaKey:
                //    - partialCard at local y = -60 -> world y = 20..155 (clipped to 80..155, ~55% visible)
                //    - fullCard at local y = 180 -> world y = 260..395 (100% visible)
                const listClip = e.createNode(0, absBox(0, 80, 400, 520));
                e.setVisual(listClip, {{ clip: 'Children' }});
                e.appendChild(root, listClip);

                const cardA = e.createNode(0, absBox(0, -60, 240, 135));
                e.appendChild(listClip, cardA);
                const partialCover = e.createNode(0, absBox(0, 0, 240, 135));
                e.appendChild(cardA, partialCover);
                const badgeA = e.createNode(0, absBox(8, 8, 40, 20));
                e.appendChild(partialCover, badgeA);
                const s2 = e.createSlot('image', null);
                const a2 = e.createSlot('scalar', 1.0);
                const b2 = __lim_media_image.bind(partialCover, {key:?}, 'cover', s2, a2, {{
                    radius: 14,
                    mediaKey: 'BV1DUP000001',
                    mediaTitle: 'Partial Card',
                }});

                const cardB = e.createNode(0, absBox(0, 180, 240, 135));
                e.appendChild(listClip, cardB);
                const fullCover = e.createNode(0, absBox(0, 0, 240, 135));
                e.appendChild(cardB, fullCover);
                const s3 = e.createSlot('image', null);
                const a3 = e.createSlot('scalar', 1.0);
                const b3 = __lim_media_image.bind(fullCover, {key:?}, 'cover', s3, a3, {{
                    radius: 16,
                    mediaKey: 'BV1DUP000001',
                    mediaTitle: 'Full Card',
                }});

                globalThis.__dupAnchor = {{ b1, b2, b3 }};
                return true;
            }})()"#
        );
        assert!(vm.eval::<bool>(&script)?);
        let id_clipped: u32 = vm.eval("globalThis.__dupAnchor.b1.id")?;
        let id_partial: u32 = vm.eval("globalThis.__dupAnchor.b2.id")?;
        let id_full: u32 = vm.eval("globalThis.__dupAnchor.b3.id")?;
        let (clipped_node, partial_node, full_node) = {
            let guard = store.borrow();
            (
                guard.bindings[&id_clipped].node,
                guard.bindings[&id_partial].node,
                guard.bindings[&id_full].node,
            )
        };
        let (card_a_node, badge_a_node) = handle.with_engine_ref(|engine| {
            Ok((
                engine.parent(partial_node)?.unwrap(),
                engine.first_child(partial_node)?.unwrap(),
            ))
        })?;
        let viewport = Rect::from_wh(400.0, 600.0);

        // No preference: clipped-out id=1 is excluded; 100%-visible Full Card beats 55%-visible Partial Card.
        let hit_default = handle.with_engine(|engine| {
            Ok(store
                .borrow()
                .visible_media(engine, ViewportId(0), "BV1DUP000001", viewport))
        })?;
        assert_eq!(hit_default.unwrap().card.title, "Full Card");

        // Even when the clipped-out node is explicitly preferred, it is invisible and skipped.
        let hit_clipped_pref = handle.with_engine(|engine| {
            Ok(store.borrow().visible_media_with_preference(
                engine,
                ViewportId(0),
                "BV1DUP000001",
                viewport,
                Some(clipped_node),
            ))
        })?;
        assert_eq!(hit_clipped_pref.unwrap().card.title, "Full Card");

        // Direct preference on partialCover picks Partial Card and keeps un-distorted 16:9 anchor rect.
        let hit_direct = handle.with_engine(|engine| {
            Ok(store.borrow().visible_media_with_preference(
                engine,
                ViewportId(0),
                "BV1DUP000001",
                viewport,
                Some(partial_node),
            ))
        })?;
        let direct = hit_direct.unwrap();
        assert_eq!(direct.card.title, "Partial Card");
        assert!((direct.anchor.rect.top - 20.0).abs() < 0.5);
        assert!((direct.anchor.rect.width() - 240.0).abs() < 0.5);
        assert!((direct.anchor.rect.height() - 135.0).abs() < 0.5);

        // Ancestor preference (clicked card container) matches Partial Card and reports clipped rect.
        let (anc_hit, clipped_rect) = handle
            .with_engine(|engine| {
                Ok(store.borrow().visible_media_clipped(
                    engine,
                    ViewportId(0),
                    "BV1DUP000001",
                    viewport,
                    Some(card_a_node),
                ))
            })?
            .unwrap();
        assert_eq!(anc_hit.card.title, "Partial Card");
        assert!((clipped_rect.top - 80.0).abs() < 0.5);
        assert!((clipped_rect.height() - 75.0).abs() < 0.5);

        // Descendant preference (clicked badge inside cover) also matches Partial Card.
        let desc_hit = handle.with_engine(|engine| {
            Ok(store.borrow().visible_media_with_preference(
                engine,
                ViewportId(0),
                "BV1DUP000001",
                viewport,
                Some(badge_a_node),
            ))
        })?;
        assert_eq!(desc_hit.unwrap().card.title, "Partial Card");

        // Direct preference on fullCover picks Full Card.
        let full_hit = handle.with_engine(|engine| {
            Ok(store.borrow().visible_media_with_preference(
                engine,
                ViewportId(0),
                "BV1DUP000001",
                viewport,
                Some(full_node),
            ))
        })?;
        assert_eq!(full_hit.unwrap().card.title, "Full Card");

        // Unbinding both visible cards leaves only the completely clipped-out card -> returns None.
        vm.eval::<()>(
            "__lim_media_image.unbind(globalThis.__dupAnchor.b2.id); __lim_media_image.unbind(globalThis.__dupAnchor.b3.id);",
        )?;
        let none_left = handle.with_engine(|engine| {
            Ok(store
                .borrow()
                .visible_media(engine, ViewportId(0), "BV1DUP000001", viewport))
        })?;
        assert!(none_left.is_none());
        Ok(())
    }
}
