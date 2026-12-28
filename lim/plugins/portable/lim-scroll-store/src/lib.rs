//! Portable, VM-agnostic retained [`ScrollStore`] pairing [`lim_scroll::ScrollState`]
//! controllers with `lim-ui-core` `Slot<[f32; 2]>` handles and optional owning [`NodeId`]s.
//!
//! Strictly adheres to LIM's portable plugin boundaries:
//! - `#![forbid(unsafe_code)]`
//! - Depends ONLY on `lim-ui-core` and `lim-scroll` (zero platform or script VM dependencies).
//! - Shared across pure-Rust apps, script adapters (`lim-scroll-rquickjs`, `lim-scroll-mlua`),
//!   and optional app interaction layers (`lim-app-interaction`) so each view owns exactly one
//!   authoritative scroll state table.

#![forbid(unsafe_code)]

use std::collections::HashMap;

use lim_scroll::{ScrollConfig, ScrollDelta, ScrollError, ScrollState};
use lim_ui_core::{EngineError, NodeId, Slot, UiEngine};

/// Explicit failure returned by [`ScrollStore`] operations.
#[derive(Debug)]
pub enum ScrollStoreError {
    /// Underlying `lim-scroll` physics or validation error.
    Scroll(ScrollError),
    /// Underlying `lim-ui-core` engine or slot error.
    Engine(EngineError),
    /// Referenced scroll controller ID does not exist.
    UnknownId(u32),
    /// Scroll controller ID counter space was exhausted.
    IdSpaceExhausted,
}

impl std::fmt::Display for ScrollStoreError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Scroll(e) => write!(f, "ScrollError: {e}"),
            Self::Engine(e) => write!(f, "EngineError: {e}"),
            Self::UnknownId(id) => write!(f, "InvalidHandle: unknown scroll id {id}"),
            Self::IdSpaceExhausted => write!(f, "scroll controller id space exhausted"),
        }
    }
}

impl std::error::Error for ScrollStoreError {}

impl From<ScrollError> for ScrollStoreError {
    fn from(value: ScrollError) -> Self {
        Self::Scroll(value)
    }
}

impl From<EngineError> for ScrollStoreError {
    fn from(value: EngineError) -> Self {
        Self::Engine(value)
    }
}

/// Single scroll controller binding pairing a [`ScrollState`] with its target `Slot<[f32; 2]>`
/// and optional owning [`NodeId`] for hit-test ancestor resolution.
#[derive(Debug, Clone)]
pub struct ScrollBinding {
    /// Underlying portable scroll physics state machine.
    pub state: ScrollState,
    /// Target `lim-ui-core` vec2 offset slot updated on the 120Hz Rust fast path.
    pub slot: Slot<[f32; 2]>,
    /// Optional owning scroll container node for input-router lookup via
    /// [`ScrollStore::find_by_node`].
    pub node: Option<NodeId>,
    /// When `true` and [`Self::node`] is set, automatically synchronizes viewport and content
    /// bounds from Taffy's resolved layout of `node` and its children.
    pub auto_bounds: bool,
    last_auto_bounds: Option<([f32; 2], [f32; 2])>,
    /// Deferred target offset queued before the first valid bounds are observed.
    pending_offset: Option<[f32; 2]>,
}

fn sync_binding_layout_bounds(binding: &mut ScrollBinding, engine: &UiEngine) -> bool {
    if !binding.auto_bounds {
        return false;
    }
    let Some(node) = binding.node else {
        return false;
    };
    let Ok(vp_layout) = engine.layout(node) else {
        return false;
    };
    let vp_w = vp_layout.size.width;
    let vp_h = vp_layout.size.height;
    if !(vp_w.is_finite() && vp_h.is_finite() && vp_w > 0.0 && vp_h > 0.0) {
        return false;
    }
    let mut content_w = vp_w;
    let mut content_h = vp_h;
    if let Ok(children) = engine.children(node) {
        for &child in children {
            if let Ok(cl) = engine.layout(child) {
                let right = cl.location.x + cl.size.width;
                let bottom = cl.location.y + cl.size.height;
                if right.is_finite() {
                    content_w = content_w.max(right);
                }
                if bottom.is_finite() {
                    content_h = content_h.max(bottom);
                }
            }
        }
    }
    let prev_offset = binding.state.offset();
    let next = ([vp_w, vp_h], [content_w, content_h]);
    if binding.last_auto_bounds != Some(next) && binding.state.set_bounds(next.0, next.1).is_ok() {
        binding.last_auto_bounds = Some(next);
    }
    if let Some(pending) = binding.pending_offset.take() {
        let _ = binding.state.scroll_to(pending);
    }
    binding.state.offset() != prev_offset
}

/// Retained scroll controller store shared between pure-Rust 120Hz loops, interaction coordinators,
/// and script adapters.
#[derive(Debug, Default)]
pub struct ScrollStore {
    bindings: HashMap<u32, ScrollBinding>,
    /// O(1) reverse lookup from owning scroll container [`NodeId`] to controller ID.
    node_to_id: HashMap<NodeId, u32>,
    next_id: u32,
}

impl ScrollStore {
    /// Creates an empty [`ScrollStore`].
    #[must_use]
    pub fn new() -> Self {
        Self {
            bindings: HashMap::new(),
            node_to_id: HashMap::new(),
            next_id: 1,
        }
    }

    /// Creates and registers a new scroll controller bound to `slot`, synchronizing initial
    /// auto-bounds and `initial_offset` when layout is already available.
    pub fn create(
        &mut self,
        engine: &mut UiEngine,
        slot: Slot<[f32; 2]>,
        config: ScrollConfig,
        node: Option<NodeId>,
        auto_bounds: bool,
        initial_offset: Option<[f32; 2]>,
    ) -> Result<u32, ScrollStoreError> {
        let state = ScrollState::new(config)?;
        let mut binding = ScrollBinding {
            state,
            slot,
            node,
            auto_bounds,
            last_auto_bounds: None,
            pending_offset: initial_offset,
        };
        let mut synced_offset = None;
        if binding.auto_bounds && binding.pending_offset.is_some()
            && sync_binding_layout_bounds(&mut binding, engine)
        {
            synced_offset = Some(binding.state.offset());
        }
        let id = self.allocate_id()?;
        if let Some(nid) = binding.node {
            self.node_to_id.insert(nid, id);
        }
        self.bindings.insert(id, binding);
        if let Some(off) = synced_offset {
            engine.set_slot(slot, off)?;
        }
        Ok(id)
    }

    /// Updates explicit viewport and content bounds for controller `id` and syncs its slot.
    pub fn set_bounds(
        &mut self,
        id: u32,
        engine: &mut UiEngine,
        viewport: [f32; 2],
        content: [f32; 2],
    ) -> Result<[f32; 2], ScrollStoreError> {
        let binding = self
            .bindings
            .get_mut(&id)
            .ok_or(ScrollStoreError::UnknownId(id))?;
        binding.state.set_bounds(viewport, content)?;
        binding.last_auto_bounds = None;
        if let Some(pending) = binding.pending_offset.take() {
            let _ = binding.state.scroll_to(pending);
        }
        let offset = binding.state.offset();
        engine.set_slot(binding.slot, offset)?;
        Ok(offset)
    }

    /// Jumps controller `id` to `target` (or queues `target` as a pending offset when
    /// `auto_bounds` has not yet observed valid layout) and syncs its slot.
    pub fn scroll_to(
        &mut self,
        id: u32,
        engine: &mut UiEngine,
        target: [f32; 2],
    ) -> Result<Option<[f32; 2]>, ScrollStoreError> {
        let binding = self
            .bindings
            .get_mut(&id)
            .ok_or(ScrollStoreError::UnknownId(id))?;
        if binding.auto_bounds {
            sync_binding_layout_bounds(binding, engine);
            if binding.last_auto_bounds.is_none() {
                binding.pending_offset = Some(target);
                return Ok(None);
            }
        }
        binding.pending_offset = None;
        let resolved = binding.state.scroll_to(target)?;
        engine.set_slot(binding.slot, resolved)?;
        Ok(Some(resolved))
    }

    /// Starts a spring animation toward `target` on controller `id` and syncs its slot.
    pub fn animate_to(
        &mut self,
        id: u32,
        engine: &mut UiEngine,
        target: [f32; 2],
        stiffness: f32,
        damping: f32,
    ) -> Result<(), ScrollStoreError> {
        let binding = self
            .bindings
            .get_mut(&id)
            .ok_or(ScrollStoreError::UnknownId(id))?;
        binding.pending_offset = None;
        sync_binding_layout_bounds(binding, engine);
        binding.state.animate_to(target, stiffness, damping)?;
        engine.set_slot(binding.slot, binding.state.offset())?;
        Ok(())
    }

    /// Returns the current `[x, y]` offset of controller `id`.
    pub fn offset(&self, id: u32) -> Result<[f32; 2], ScrollStoreError> {
        let binding = self
            .bindings
            .get(&id)
            .ok_or(ScrollStoreError::UnknownId(id))?;
        Ok(binding.state.offset())
    }

    /// Removes controller `id`, returning `Ok(())` if present or [`ScrollStoreError::UnknownId`].
    pub fn destroy(&mut self, id: u32) -> Result<(), ScrollStoreError> {
        let Some(removed) = self.bindings.remove(&id) else {
            return Err(ScrollStoreError::UnknownId(id));
        };
        if let Some(nid) = removed.node
            && self.node_to_id.get(&nid) == Some(&id)
        {
            self.node_to_id.remove(&nid);
            if let Some((&other_id, _)) = self
                .bindings
                .iter()
                .find(|(_, binding)| binding.node == Some(nid))
            {
                self.node_to_id.insert(nid, other_id);
            }
        }
        Ok(())
    }

    /// Advances all active scroll physics controllers by `dt` seconds and synchronizes each
    /// controller's offset directly into its `Slot<[f32; 2]>` on `engine` (zero script calls,
    /// zero layout, zero `RenderPlan` recompile).
    ///
    /// Returns `Ok(true)` if at least one controller is still actively animating.
    pub fn step_all(&mut self, engine: &mut UiEngine, dt: f32) -> Result<bool, ScrollError> {
        if !dt.is_finite() || dt < 0.0 {
            return Err(ScrollError::InvalidDelta("dt must be finite and >= 0"));
        }
        let mut any_active = false;
        for binding in self.bindings.values_mut() {
            let bounds_changed_offset = sync_binding_layout_bounds(binding, engine);
            let was_animating = binding.state.is_animating();
            let still_animating = binding.state.step(dt)?;
            if bounds_changed_offset || was_animating || still_animating {
                binding.state.sync_slot(engine, binding.slot)?;
            }
            any_active |= still_animating;
        }
        Ok(any_active)
    }

    /// Synchronizes layout-derived bounds and any deferred pre-layout offsets for all
    /// `auto_bounds` controllers, updating `Slot<[f32; 2]>` immediately whenever any offset
    /// changed.
    pub fn sync_all_bounds(&mut self, engine: &mut UiEngine) -> Result<bool, ScrollError> {
        let mut any_changed = false;
        for binding in self.bindings.values_mut() {
            if sync_binding_layout_bounds(binding, engine) {
                binding.state.sync_slot(engine, binding.slot)?;
                any_changed = true;
            }
        }
        Ok(any_changed)
    }

    /// Cancels any active drag, inertia, overscroll bounce, or spring animation on controller
    /// `id`, clamping any overscroll back into bounds and synchronizing its `Slot<[f32; 2]>`.
    pub fn cancel(&mut self, id: u32, engine: &mut UiEngine) -> Result<(), ScrollError> {
        let binding = self
            .bindings
            .get_mut(&id)
            .ok_or(ScrollError::InvalidConfig("unknown scroll controller id"))?;
        binding.pending_offset = None;
        binding.state.cancel();
        binding.state.sync_slot(engine, binding.slot)?;
        Ok(())
    }

    /// Applies a discrete wheel/trackpad delta to controller `id`, immediately synchronizing its
    /// `Slot<[f32; 2]>` and returning the `(consumed, remainder)` [`ScrollDelta`].
    pub fn apply_wheel(
        &mut self,
        id: u32,
        engine: &mut UiEngine,
        delta: [f32; 2],
    ) -> Result<ScrollDelta, ScrollError> {
        let binding = self
            .bindings
            .get_mut(&id)
            .ok_or(ScrollError::InvalidConfig("unknown scroll controller id"))?;
        binding.pending_offset = None;
        sync_binding_layout_bounds(binding, engine);
        let res = binding.state.apply_delta(delta)?;
        binding.state.sync_slot(engine, binding.slot)?;
        Ok(res)
    }

    /// Begins a pointer/touch drag gesture on controller `id`.
    pub fn begin_drag(&mut self, id: u32) -> Result<(), ScrollError> {
        let binding = self
            .bindings
            .get_mut(&id)
            .ok_or(ScrollError::InvalidConfig("unknown scroll controller id"))?;
        binding.pending_offset = None;
        binding.state.begin_drag();
        Ok(())
    }

    /// Applies an incremental drag delta (`scroll_delta = -pointer_delta`) over `dt` seconds to
    /// controller `id` and synchronizes its `Slot<[f32; 2]>` immediately.
    pub fn drag_by(
        &mut self,
        id: u32,
        engine: &mut UiEngine,
        delta: [f32; 2],
        dt: f32,
    ) -> Result<[f32; 2], ScrollError> {
        let binding = self
            .bindings
            .get_mut(&id)
            .ok_or(ScrollError::InvalidConfig("unknown scroll controller id"))?;
        sync_binding_layout_bounds(binding, engine);
        let offset = binding.state.drag_by(delta, dt)?;
        binding.state.sync_slot(engine, binding.slot)?;
        Ok(offset)
    }

    /// Ends the active drag gesture on controller `id`, engaging its configured inertia / snap /
    /// overscroll-return physics.
    pub fn end_drag(&mut self, id: u32) -> Result<(), ScrollError> {
        let binding = self
            .bindings
            .get_mut(&id)
            .ok_or(ScrollError::InvalidConfig("unknown scroll controller id"))?;
        binding.state.end_drag()
    }

    /// Finds the scroll controller ID registered for `node` in O(1) time.
    #[inline]
    #[must_use]
    pub fn find_by_node(&self, node: NodeId) -> Option<u32> {
        self.node_to_id.get(&node).copied()
    }

    /// Returns whether `id` is currently registered.
    #[inline]
    #[must_use]
    pub fn contains(&self, id: u32) -> bool {
        self.bindings.contains_key(&id)
    }

    /// Returns a shared reference to the [`ScrollBinding`] for `id`, if present.
    #[must_use]
    pub fn get(&self, id: u32) -> Option<&ScrollBinding> {
        self.bindings.get(&id)
    }

    /// Returns a mutable reference to the [`ScrollBinding`] for `id`, if present.
    #[must_use]
    pub fn get_mut(&mut self, id: u32) -> Option<&mut ScrollBinding> {
        self.bindings.get_mut(&id)
    }

    /// Returns the number of active scroll controllers.
    #[inline]
    #[must_use]
    pub fn len(&self) -> usize {
        self.bindings.len()
    }

    /// Returns `true` if no scroll controllers are registered.
    #[inline]
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.bindings.is_empty()
    }

    fn allocate_id(&mut self) -> Result<u32, ScrollStoreError> {
        if self.next_id == 0 {
            self.next_id = 1;
        }
        let id = self.next_id;
        self.next_id = self
            .next_id
            .checked_add(1)
            .ok_or(ScrollStoreError::IdSpaceExhausted)?;
        Ok(id)
    }
}

#[cfg(test)]
mod tests {
    use lim_scroll::{OverscrollBehavior, ScrollAxes, ScrollPhysics};
    use lim_ui_core::{ViewportId, skia_safe as sk, taffy};

    use super::*;

    #[test]
    fn scroll_store_lifecycle_wheel_drag_cancel_and_find() {
        let mut engine = UiEngine::new();
        let vp = ViewportId(0);
        let root = engine
            .create_viewport(vp, sk::Size::new(400.0, 600.0), 1.0, taffy::Style::default())
            .expect("viewport");
        let slot = engine.create_slot([0.0f32, 0.0]);
        let mut store = ScrollStore::new();

        let cfg = ScrollConfig {
            axes: ScrollAxes::Vertical,
            overscroll: OverscrollBehavior::Clamp,
            physics: ScrollPhysics::Inertia {
                deceleration: 1800.0,
                min_velocity: 10.0,
            },
        };
        let id = store
            .create(&mut engine, slot, cfg, Some(root), false, None)
            .expect("create");
        assert_eq!(store.find_by_node(root), Some(id));
        assert_eq!(store.len(), 1);

        store
            .set_bounds(id, &mut engine, [400.0, 600.0], [400.0, 1800.0])
            .expect("bounds");
        let delta = store
            .apply_wheel(id, &mut engine, [0.0, 120.0])
            .expect("wheel");
        assert_eq!(delta.consumed, [0.0, 120.0]);
        assert_eq!(store.offset(id).unwrap(), [0.0, 120.0]);

        store.begin_drag(id).unwrap();
        let off = store
            .drag_by(id, &mut engine, [0.0, 60.0], 1.0 / 60.0)
            .unwrap();
        assert_eq!(off, [0.0, 180.0]);

        // Cancel must terminate drag without starting fling inertia.
        store.cancel(id, &mut engine).unwrap();
        assert!(!store.step_all(&mut engine, 1.0 / 60.0).unwrap());

        store.destroy(id).unwrap();
        assert!(store.is_empty());
        assert_eq!(store.find_by_node(root), None);
    }
}
