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

/// Semantic cause of a [`ScrollStateEvent`] emission.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScrollChangeReason {
    /// Direct pointer/touch drag gesture update or completion.
    Drag,
    /// Discrete mouse wheel or trackpad scroll delta.
    Wheel,
    /// Physics-driven inertia, overscroll return, page-snap, or `animate_to` spring progression.
    Animation,
    /// Programmatic immediate jump via [`ScrollStore::scroll_to`] or [`ScrollStore::cancel`].
    Jump,
    /// Layout or explicit viewport/content bounds update and clamping.
    Bounds,
    /// Deferred initial offset restoration or initial subscription state synchronization.
    Restore,
}

impl ScrollChangeReason {
    /// Stable lowercase wire name for script bridges.
    #[inline]
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Drag => "drag",
            Self::Wheel => "wheel",
            Self::Animation => "animation",
            Self::Jump => "jump",
            Self::Bounds => "bounds",
            Self::Restore => "restore",
        }
    }
}

/// Coalesced scroll state notification emitted for subscribed controllers in [`ScrollStore`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ScrollStateEvent {
    /// Controller identifier returned by [`ScrollStore::create`].
    pub id: u32,
    /// Actual scroll offset `[x, y]` after physics integration and boundary clamping.
    pub offset: [f32; 2],
    /// Requested or animated target offset `[x, y]`, distinct from the clamped actual
    /// [`Self::offset`].
    pub target_offset: [f32; 2],
    /// Current viewport dimensions `[width, height]`.
    pub viewport: [f32; 2],
    /// Current content dimensions `[width, height]`.
    pub content: [f32; 2],
    /// Maximum scrollable offset `[max_x, max_y]` derived from bounds and enabled axes.
    pub max_offset: [f32; 2],
    /// Semantic cause of this state transition.
    pub reason: ScrollChangeReason,
    /// Whether the controller is currently dragging or running a physics animation.
    pub active: bool,
    /// Whether this event represents a settled terminal state (always `true` when animation or
    /// drag ends, or on jump, clamp, restore, or cancel).
    pub settled: bool,
}

/// Point-in-time snapshot of a scroll controller's offset, target, bounds, and activity flags.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ScrollStateSnapshot {
    /// Actual scroll offset `[x, y]` after physics integration and boundary clamping.
    pub offset: [f32; 2],
    /// Requested or animated target offset `[x, y]`.
    pub target_offset: [f32; 2],
    /// Current viewport dimensions `[width, height]`.
    pub viewport: [f32; 2],
    /// Current content dimensions `[width, height]`.
    pub content: [f32; 2],
    /// Maximum scrollable offset `[max_x, max_y]`.
    pub max_offset: [f32; 2],
    /// Whether the controller is currently dragging or running a physics animation.
    pub active: bool,
    /// Whether a pointer/touch drag gesture is currently active.
    pub dragging: bool,
    /// Whether an inertia, overscroll-return, page-snap, or spring animation is currently active.
    pub animating: bool,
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
    /// Whether valid viewport/content bounds have been applied at least once.
    has_bounds: bool,
    /// Deferred target offset queued before the first valid bounds are observed.
    pending_offset: Option<[f32; 2]>,
    /// Requested or animated target offset, separated from actual clamped `state.offset()`.
    target_offset: [f32; 2],
    /// Whether an `animate_to` spring owns `target_offset` until it settles.
    has_driven_target: bool,
    /// Whether the most recent state originated from consuming a deferred initial offset.
    restored_initial: bool,
    /// Whether `slot` has been explicitly synchronized from validated `state.offset()`.
    slot_synced: bool,
    /// Whether state change events are queued for this controller.
    subscribed: bool,
    /// Minimum per-axis displacement before emitting non-settled intermediate events.
    event_threshold: f32,
    /// Last offset recorded in a queued event for intermediate threshold throttling.
    last_emitted_offset: Option<[f32; 2]>,
    /// Last `(viewport, content)` recorded in a queued event.
    last_emitted_bounds: Option<([f32; 2], [f32; 2])>,
    /// Coalesced pending event awaiting [`ScrollStore::drain_events`].
    pending_event: Option<ScrollStateEvent>,
}

impl ScrollBinding {
    #[inline]
    fn is_active(&self) -> bool {
        self.state.is_dragging() || self.state.is_animating()
    }

    fn snapshot(&self) -> ScrollStateSnapshot {
        let dragging = self.state.is_dragging();
        let animating = self.state.is_animating();
        ScrollStateSnapshot {
            offset: self.state.offset(),
            target_offset: self.target_offset,
            viewport: self.state.viewport_size(),
            content: self.state.content_size(),
            max_offset: self.state.max_offset(),
            active: dragging || animating,
            dragging,
            animating,
        }
    }

    fn exceeds_threshold(&self, offset: [f32; 2]) -> bool {
        let Some(last) = self.last_emitted_offset else {
            return true;
        };
        let dx = (offset[0] - last[0]).abs();
        let dy = (offset[1] - last[1]).abs();
        if self.event_threshold <= 0.0 {
            dx > 0.0 || dy > 0.0
        } else {
            dx >= self.event_threshold || dy >= self.event_threshold
        }
    }

    fn reached_boundary(&self, offset: [f32; 2]) -> bool {
        let Some(last) = self.last_emitted_offset else {
            return false;
        };
        let max = self.state.max_offset();
        let axes = self.state.config().axes;
        let check_axis = |axis: usize| {
            let moved = (offset[axis] - last[axis]).abs() > 0.0;
            let at_edge = offset[axis] <= 0.0 || offset[axis] >= max[axis];
            moved && at_edge
        };
        (axes.allows_x() && check_axis(0)) || (axes.allows_y() && check_axis(1))
    }

    fn queue_event(
        &mut self,
        id: u32,
        reason: ScrollChangeReason,
        active: bool,
        settled: bool,
        force: bool,
    ) {
        if !self.subscribed {
            return;
        }
        let offset = self.state.offset();
        let viewport = self.state.viewport_size();
        let content = self.state.content_size();
        let max_offset = self.state.max_offset();
        let bounds = (viewport, content);

        if !force && !settled {
            let bounds_changed = self.last_emitted_bounds != Some(bounds);
            if !bounds_changed && !self.exceeds_threshold(offset) && !self.reached_boundary(offset)
            {
                return;
            }
        }

        let merged_settled = if active {
            false
        } else {
            settled || self.pending_event.is_some_and(|prev| prev.settled)
        };
        self.last_emitted_offset = Some(offset);
        self.last_emitted_bounds = Some(bounds);
        self.pending_event = Some(ScrollStateEvent {
            id,
            offset,
            target_offset: self.target_offset,
            viewport,
            content,
            max_offset,
            reason,
            active,
            settled: merged_settled,
        });
    }
}

#[derive(Debug, Clone, Copy, Default)]
struct BoundsSyncOutcome {
    bounds_changed: bool,
    offset_changed: bool,
    consumed_pending: bool,
    slot_needs_sync: bool,
}

fn sync_binding_layout_bounds(binding: &mut ScrollBinding, engine: &UiEngine) -> BoundsSyncOutcome {
    if !binding.auto_bounds {
        return BoundsSyncOutcome::default();
    }
    let Some(node) = binding.node else {
        return BoundsSyncOutcome::default();
    };
    let Ok(vp_layout) = engine.layout(node) else {
        return BoundsSyncOutcome::default();
    };
    let vp_w = vp_layout.size.width;
    let vp_h = vp_layout.size.height;
    if !(vp_w.is_finite() && vp_h.is_finite() && vp_w > 0.0 && vp_h > 0.0) {
        return BoundsSyncOutcome::default();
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
    let mut bounds_changed = false;
    if binding.last_auto_bounds != Some(next) && binding.state.set_bounds(next.0, next.1).is_ok() {
        binding.last_auto_bounds = Some(next);
        binding.has_bounds = true;
        bounds_changed = true;
    }
    if !binding.state.is_animating() {
        binding.has_driven_target = false;
    }
    let mut consumed_pending = false;
    if let Some(pending) = binding.pending_offset.take() {
        let _ = binding.state.scroll_to(pending);
        binding.target_offset = pending;
        binding.has_driven_target = false;
        binding.restored_initial = true;
        consumed_pending = true;
    } else if bounds_changed {
        if binding.state.is_animating() && binding.has_driven_target {
            let max = binding.state.max_offset();
            binding.target_offset = [
                binding.target_offset[0].clamp(0.0, max[0]),
                binding.target_offset[1].clamp(0.0, max[1]),
            ];
        } else {
            binding.target_offset = binding.state.offset();
        }
    }
    let offset_changed = binding.state.offset() != prev_offset;
    let slot_needs_sync = consumed_pending || !binding.slot_synced || offset_changed;
    BoundsSyncOutcome {
        bounds_changed,
        offset_changed,
        consumed_pending,
        slot_needs_sync,
    }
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
            has_bounds: false,
            pending_offset: initial_offset,
            target_offset: initial_offset.unwrap_or([0.0, 0.0]),
            has_driven_target: false,
            restored_initial: false,
            slot_synced: false,
            subscribed: false,
            event_threshold: 0.0,
            last_emitted_offset: None,
            last_emitted_bounds: None,
            pending_event: None,
        };
        let mut synced_offset = None;
        if binding.auto_bounds && binding.pending_offset.is_some() {
            let outcome = sync_binding_layout_bounds(&mut binding, engine);
            if outcome.slot_needs_sync {
                binding.slot_synced = true;
                synced_offset = Some(binding.state.offset());
            }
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

    /// Subscribes controller `id` to coalesced [`ScrollStateEvent`] notifications with per-axis
    /// intermediate throttling `threshold` (in logical pixels; settled terminal events bypass
    /// `threshold`).
    ///
    /// When bounds are already known or the slot has already been synchronized, immediately queues
    /// a settled initial state synchronization event.
    pub fn subscribe(&mut self, id: u32, threshold: f32) -> Result<(), ScrollStoreError> {
        if !threshold.is_finite() || threshold < 0.0 {
            return Err(ScrollStoreError::Scroll(ScrollError::InvalidConfig(
                "event threshold must be finite and >= 0",
            )));
        }
        let binding = self
            .bindings
            .get_mut(&id)
            .ok_or(ScrollStoreError::UnknownId(id))?;
        binding.subscribed = true;
        binding.event_threshold = threshold;
        if binding.has_bounds || binding.slot_synced {
            let active = binding.is_active();
            let reason = if binding.restored_initial {
                ScrollChangeReason::Restore
            } else {
                ScrollChangeReason::Bounds
            };
            binding.queue_event(id, reason, active, !active, true);
        }
        Ok(())
    }

    /// Unsubscribes controller `id` from [`ScrollStateEvent`] notifications and discards any
    /// queued pending event for it.
    pub fn unsubscribe(&mut self, id: u32) -> Result<(), ScrollStoreError> {
        let binding = self
            .bindings
            .get_mut(&id)
            .ok_or(ScrollStoreError::UnknownId(id))?;
        binding.subscribed = false;
        binding.pending_event = None;
        binding.last_emitted_offset = None;
        binding.last_emitted_bounds = None;
        Ok(())
    }

    /// Updates the non-settled per-axis displacement throttling threshold (in logical pixels) for
    /// controller `id`.
    pub fn set_event_threshold(&mut self, id: u32, threshold: f32) -> Result<(), ScrollStoreError> {
        if !threshold.is_finite() || threshold < 0.0 {
            return Err(ScrollStoreError::Scroll(ScrollError::InvalidConfig(
                "event threshold must be finite and >= 0",
            )));
        }
        let binding = self
            .bindings
            .get_mut(&id)
            .ok_or(ScrollStoreError::UnknownId(id))?;
        binding.event_threshold = threshold;
        Ok(())
    }

    /// Returns a complete point-in-time [`ScrollStateSnapshot`] for controller `id`.
    pub fn state_snapshot(&self, id: u32) -> Result<ScrollStateSnapshot, ScrollStoreError> {
        let binding = self
            .bindings
            .get(&id)
            .ok_or(ScrollStoreError::UnknownId(id))?;
        Ok(binding.snapshot())
    }

    /// Drains all queued coalesced [`ScrollStateEvent`]s in stable ascending controller-ID order.
    pub fn drain_events(&mut self) -> Vec<ScrollStateEvent> {
        let mut events = Vec::new();
        for binding in self.bindings.values_mut() {
            if let Some(ev) = binding.pending_event.take() {
                events.push(ev);
            }
        }
        events.sort_unstable_by_key(|ev| ev.id);
        events
    }

    /// Returns `true` if at least one subscribed controller has a queued [`ScrollStateEvent`]
    /// waiting to be drained.
    #[inline]
    #[must_use]
    pub fn has_pending_events(&self) -> bool {
        self.bindings.values().any(|b| b.pending_event.is_some())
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
        binding.has_bounds = true;
        if !binding.state.is_animating() {
            binding.has_driven_target = false;
        }
        let consumed_pending = if let Some(pending) = binding.pending_offset.take() {
            let _ = binding.state.scroll_to(pending);
            binding.target_offset = pending;
            binding.has_driven_target = false;
            binding.restored_initial = true;
            true
        } else {
            if binding.state.is_animating() && binding.has_driven_target {
                let max = binding.state.max_offset();
                binding.target_offset = [
                    binding.target_offset[0].clamp(0.0, max[0]),
                    binding.target_offset[1].clamp(0.0, max[1]),
                ];
            } else {
                binding.target_offset = binding.state.offset();
            }
            false
        };
        let offset = binding.state.offset();
        engine.set_slot(binding.slot, offset)?;
        binding.slot_synced = true;
        let active = binding.is_active();
        let reason = if consumed_pending {
            ScrollChangeReason::Restore
        } else {
            ScrollChangeReason::Bounds
        };
        binding.queue_event(id, reason, active, !active, true);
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
        if !target[0].is_finite() || !target[1].is_finite() {
            return Err(ScrollStoreError::Scroll(ScrollError::InvalidDelta(
                "target offset must be finite",
            )));
        }
        let binding = self
            .bindings
            .get_mut(&id)
            .ok_or(ScrollStoreError::UnknownId(id))?;
        if binding.auto_bounds {
            binding.pending_offset = None;
            let _ = sync_binding_layout_bounds(binding, engine);
            if binding.last_auto_bounds.is_none() {
                binding.pending_offset = Some(target);
                binding.target_offset = target;
                binding.has_driven_target = false;
                return Ok(None);
            }
        }
        binding.pending_offset = None;
        binding.has_driven_target = false;
        binding.restored_initial = false;
        let resolved = binding.state.scroll_to(target)?;
        binding.target_offset = target;
        engine.set_slot(binding.slot, resolved)?;
        binding.slot_synced = true;
        binding.queue_event(id, ScrollChangeReason::Jump, false, true, true);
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
        binding.restored_initial = false;
        let _ = sync_binding_layout_bounds(binding, engine);
        binding.state.animate_to(target, stiffness, damping)?;
        let max = binding.state.max_offset();
        let clamped_target = [target[0].clamp(0.0, max[0]), target[1].clamp(0.0, max[1])];
        binding.target_offset = clamped_target;
        binding.has_driven_target = binding.state.is_animating();
        engine.set_slot(binding.slot, binding.state.offset())?;
        binding.slot_synced = true;
        if !binding.state.is_animating() {
            binding.queue_event(id, ScrollChangeReason::Animation, false, true, true);
        }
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
    ///
    /// Automatically removes reverse node lookup, subscription state, and any queued events.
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
        for (&id, binding) in &mut self.bindings {
            let was_animating = binding.state.is_animating();
            let bounds_outcome = sync_binding_layout_bounds(binding, engine);
            let still_animating = binding.state.step(dt)?;
            if !still_animating && was_animating {
                binding.has_driven_target = false;
                binding.target_offset = binding.state.offset();
            } else if still_animating && !binding.has_driven_target {
                binding.target_offset = binding.state.offset();
            }

            if bounds_outcome.slot_needs_sync || was_animating || still_animating {
                binding.state.sync_slot(engine, binding.slot)?;
                binding.slot_synced = true;
            }

            if was_animating && !still_animating {
                binding.queue_event(id, ScrollChangeReason::Animation, false, true, true);
            } else if still_animating {
                binding.queue_event(
                    id,
                    ScrollChangeReason::Animation,
                    true,
                    false,
                    bounds_outcome.bounds_changed,
                );
            } else if bounds_outcome.consumed_pending {
                let active = binding.is_active();
                binding.queue_event(id, ScrollChangeReason::Restore, active, !active, true);
            } else if bounds_outcome.bounds_changed || bounds_outcome.offset_changed {
                let active = binding.is_active();
                binding.queue_event(id, ScrollChangeReason::Bounds, active, !active, true);
            }

            any_active |= still_animating;
        }
        Ok(any_active)
    }

    /// Synchronizes layout-derived bounds and any deferred pre-layout offsets for all
    /// `auto_bounds` controllers, updating `Slot<[f32; 2]>` immediately whenever any slot needs
    /// synchronization and queueing [`ScrollStateEvent`] updates for subscribed controllers.
    pub fn sync_all_bounds(&mut self, engine: &mut UiEngine) -> Result<bool, ScrollError> {
        let mut any_changed = false;
        for (&id, binding) in &mut self.bindings {
            let outcome = sync_binding_layout_bounds(binding, engine);
            if outcome.slot_needs_sync {
                binding.state.sync_slot(engine, binding.slot)?;
                binding.slot_synced = true;
                any_changed = true;
            }
            if outcome.consumed_pending {
                let active = binding.is_active();
                binding.queue_event(id, ScrollChangeReason::Restore, active, !active, true);
            } else if outcome.bounds_changed || outcome.offset_changed {
                let active = binding.is_active();
                binding.queue_event(id, ScrollChangeReason::Bounds, active, !active, true);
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
        let reason = if binding.state.is_dragging() {
            ScrollChangeReason::Drag
        } else if binding.state.is_animating() {
            ScrollChangeReason::Animation
        } else {
            ScrollChangeReason::Jump
        };
        binding.pending_offset = None;
        binding.has_driven_target = false;
        binding.restored_initial = false;
        binding.state.cancel();
        binding.target_offset = binding.state.offset();
        binding.state.sync_slot(engine, binding.slot)?;
        binding.slot_synced = true;
        binding.queue_event(id, reason, false, true, true);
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
        binding.has_driven_target = false;
        binding.restored_initial = false;
        let _ = sync_binding_layout_bounds(binding, engine);
        let res = binding.state.apply_delta(delta)?;
        binding.target_offset = binding.state.offset();
        binding.state.sync_slot(engine, binding.slot)?;
        binding.slot_synced = true;
        binding.queue_event(id, ScrollChangeReason::Wheel, false, true, true);
        Ok(res)
    }

    /// Begins a pointer/touch drag gesture on controller `id`.
    pub fn begin_drag(&mut self, id: u32) -> Result<(), ScrollError> {
        let binding = self
            .bindings
            .get_mut(&id)
            .ok_or(ScrollError::InvalidConfig("unknown scroll controller id"))?;
        binding.pending_offset = None;
        binding.has_driven_target = false;
        binding.restored_initial = false;
        binding.state.begin_drag();
        binding.target_offset = binding.state.offset();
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
        let bounds_outcome = sync_binding_layout_bounds(binding, engine);
        let offset = binding.state.drag_by(delta, dt)?;
        binding.has_driven_target = false;
        binding.restored_initial = false;
        binding.target_offset = offset;
        binding.state.sync_slot(engine, binding.slot)?;
        binding.slot_synced = true;
        binding.queue_event(
            id,
            ScrollChangeReason::Drag,
            true,
            false,
            bounds_outcome.bounds_changed,
        );
        Ok(offset)
    }

    /// Ends the active drag gesture on controller `id`, engaging its configured inertia / snap /
    /// overscroll-return physics.
    pub fn end_drag(&mut self, id: u32) -> Result<(), ScrollError> {
        let binding = self
            .bindings
            .get_mut(&id)
            .ok_or(ScrollError::InvalidConfig("unknown scroll controller id"))?;
        binding.state.end_drag()?;
        binding.has_driven_target = false;
        binding.target_offset = binding.state.offset();
        if !binding.state.is_animating() {
            binding.queue_event(id, ScrollChangeReason::Drag, false, true, true);
        }
        Ok(())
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
    use lim_ui_core::{ViewportId, VisualSpec, skia_safe as sk, taffy};

    use super::*;

    fn fixed_size_style(w: f32, h: f32) -> taffy::Style {
        taffy::Style {
            flex_direction: taffy::FlexDirection::Column,
            size: taffy::Size {
                width: taffy::Dimension::length(w),
                height: taffy::Dimension::length(h),
            },
            flex_shrink: 0.0,
            ..Default::default()
        }
    }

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

    #[test]
    fn initial_offset_clamps_slot_state_and_event_to_zero_when_non_scrollable() {
        let mut engine = UiEngine::new();
        let vp = ViewportId(0);
        let root = engine
            .create_viewport(
                vp,
                sk::Size::new(400.0, 600.0),
                1.0,
                fixed_size_style(400.0, 600.0),
            )
            .expect("viewport");
        let child = engine
            .create_node(vp, fixed_size_style(400.0, 200.0), VisualSpec::default())
            .expect("child");
        engine.append_child(root, child).expect("append");

        // Caller pre-populates the vec2 slot with restored Y=3000 before first layout.
        let slot = engine.create_slot([0.0f32, 3000.0]);
        let mut store = ScrollStore::new();
        let id = store
            .create(
                &mut engine,
                slot,
                ScrollConfig::default(),
                Some(root),
                true,
                Some([0.0, 3000.0]),
            )
            .expect("create");
        store.subscribe(id, 0.0).expect("subscribe");
        assert!(!store.has_pending_events());

        engine.prepare_frame(vp).expect("layout").abort_frame();

        // Non-scrollable container (content 200 <= viewport 600): sync_all_bounds MUST report true
        // and synchronize Slot, State, and Event all to actual offset [0, 0].
        assert!(store.sync_all_bounds(&mut engine).expect("sync"));
        assert_eq!(*engine.get_slot(slot).expect("slot"), [0.0, 0.0]);
        assert_eq!(store.offset(id).expect("offset"), [0.0, 0.0]);

        let events = store.drain_events();
        assert_eq!(events.len(), 1);
        let ev = events[0];
        assert_eq!(ev.id, id);
        assert_eq!(ev.offset, [0.0, 0.0]);
        assert_eq!(ev.target_offset, [0.0, 3000.0]);
        assert_eq!(ev.viewport, [400.0, 600.0]);
        assert_eq!(ev.content, [400.0, 600.0]);
        assert_eq!(ev.max_offset, [0.0, 0.0]);
        assert_eq!(ev.reason, ScrollChangeReason::Restore);
        assert!(!ev.active);
        assert!(ev.settled);

        // Steady-state second sync performs no slot write and emits no duplicate event.
        assert!(!store.sync_all_bounds(&mut engine).expect("steady sync"));
        assert!(!store.has_pending_events());

        // Growing content updates bounds and notifies subscribers even while offset stays at 0.
        engine
            .set_style(child, fixed_size_style(400.0, 1200.0))
            .expect("grow child");
        engine.prepare_frame(vp).expect("relayout").abort_frame();
        assert!(!store.sync_all_bounds(&mut engine).expect("bounds grow sync"));
        let bounds_events = store.drain_events();
        assert_eq!(bounds_events.len(), 1);
        assert_eq!(bounds_events[0].reason, ScrollChangeReason::Bounds);
        assert_eq!(bounds_events[0].offset, [0.0, 0.0]);
        assert_eq!(bounds_events[0].content, [400.0, 1200.0]);
        assert_eq!(bounds_events[0].max_offset, [0.0, 600.0]);
        assert!(bounds_events[0].settled);
        assert!(!bounds_events[0].active);
    }

    #[test]
    fn animate_to_separates_offset_from_target_and_always_emits_settled_even_for_tiny_delta() {
        let mut engine = UiEngine::new();
        let vp = ViewportId(0);
        let root = engine
            .create_viewport(vp, sk::Size::new(400.0, 600.0), 1.0, taffy::Style::default())
            .expect("viewport");
        let slot = engine.create_slot([0.0f32, 0.0]);
        let mut store = ScrollStore::new();
        let id = store
            .create(
                &mut engine,
                slot,
                ScrollConfig::default(),
                Some(root),
                false,
                None,
            )
            .expect("create");
        store
            .set_bounds(id, &mut engine, [400.0, 600.0], [400.0, 2000.0])
            .expect("bounds");
        store.subscribe(id, 40.0).expect("subscribe");
        let initial = store.drain_events();
        assert_eq!(initial.len(), 1);
        assert!(initial[0].settled);

        store
            .animate_to(id, &mut engine, [0.0, 200.0], 200.0, 28.0)
            .expect("animate_to");
        let snap = store.state_snapshot(id).expect("snapshot");
        assert_eq!(snap.offset, [0.0, 0.0]);
        assert_eq!(snap.target_offset, [0.0, 200.0]);
        assert!(snap.active);
        assert!(snap.animating);
        assert!(!snap.dragging);

        let mut saw_midway = false;
        let mut terminal = None;
        for _ in 0..240 {
            let active = store.step_all(&mut engine, 1.0 / 60.0).expect("step");
            for ev in store.drain_events() {
                if ev.settled {
                    terminal = Some(ev);
                } else {
                    assert!(ev.active);
                    assert_eq!(ev.reason, ScrollChangeReason::Animation);
                    assert_eq!(ev.target_offset, [0.0, 200.0]);
                    if (ev.offset[1] - ev.target_offset[1]).abs() > 1.0 {
                        saw_midway = true;
                    }
                }
            }
            if !active {
                break;
            }
        }
        assert!(
            saw_midway,
            "expected at least one intermediate animation event with offset != target_offset"
        );
        let done = terminal.expect("terminal settled animation event");
        assert_eq!(done.reason, ScrollChangeReason::Animation);
        assert!(!done.active);
        assert!(done.settled);
        assert_eq!(done.offset, [0.0, 200.0]);
        assert_eq!(done.target_offset, [0.0, 200.0]);

        // Even a tiny 0.1dp animation far below the 40dp threshold MUST emit a settled terminal
        // event upon completion.
        store
            .animate_to(id, &mut engine, [0.0, 200.1], 200.0, 28.0)
            .expect("tiny animate_to");
        let mut tiny_terminal = None;
        for _ in 0..240 {
            let active = store.step_all(&mut engine, 1.0 / 60.0).expect("tiny step");
            for ev in store.drain_events() {
                if ev.settled {
                    tiny_terminal = Some(ev);
                }
            }
            if !active {
                break;
            }
        }
        let tiny_done = tiny_terminal.expect("settled event for 0.1dp animation");
        assert_eq!(tiny_done.reason, ScrollChangeReason::Animation);
        assert!(!tiny_done.active);
        assert!(tiny_done.settled);
        assert!((tiny_done.offset[1] - 200.1).abs() < 1e-4);
    }

    #[test]
    fn destroy_and_unsubscribe_clear_pending_events_and_drag_end_emits_settled() {
        let mut engine = UiEngine::new();
        let vp = ViewportId(0);
        let _root = engine
            .create_viewport(vp, sk::Size::new(400.0, 600.0), 1.0, taffy::Style::default())
            .expect("viewport");
        let slot_a = engine.create_slot([0.0f32, 0.0]);
        let slot_b = engine.create_slot([0.0f32, 0.0]);
        let mut store = ScrollStore::new();

        let id_a = store
            .create(&mut engine, slot_a, ScrollConfig::default(), None, false, None)
            .expect("create a");
        let id_b = store
            .create(&mut engine, slot_b, ScrollConfig::default(), None, false, None)
            .expect("create b");
        store
            .set_bounds(id_a, &mut engine, [400.0, 600.0], [400.0, 1800.0])
            .expect("bounds a");
        store
            .set_bounds(id_b, &mut engine, [400.0, 600.0], [400.0, 1800.0])
            .expect("bounds b");
        store.subscribe(id_a, 0.0).expect("sub a");
        store.subscribe(id_b, 25.0).expect("sub b");
        let _ = store.drain_events();

        // Queue pending events on both controllers, then destroy id_a before draining.
        store
            .scroll_to(id_a, &mut engine, [0.0, 100.0])
            .expect("jump a");
        store
            .scroll_to(id_b, &mut engine, [0.0, 200.0])
            .expect("jump b");
        assert!(store.has_pending_events());
        store.destroy(id_a).expect("destroy a");

        let events = store.drain_events();
        assert_eq!(events.len(), 1);
        assert_eq!(events[0].id, id_b);
        assert_eq!(events[0].reason, ScrollChangeReason::Jump);
        assert_eq!(events[0].offset, [0.0, 200.0]);
        assert!(events[0].settled);
        assert!(!store.has_pending_events());

        // Dragging below threshold is throttled, but end_drag without inertia MUST emit settled.
        store.begin_drag(id_b).expect("begin_drag");
        store
            .drag_by(id_b, &mut engine, [0.0, 5.0], 1.0 / 60.0)
            .expect("small drag");
        assert!(!store.has_pending_events());
        store.end_drag(id_b).expect("end_drag");
        let drag_events = store.drain_events();
        assert_eq!(drag_events.len(), 1);
        assert_eq!(drag_events[0].reason, ScrollChangeReason::Drag);
        assert_eq!(drag_events[0].offset, [0.0, 205.0]);
        assert!(!drag_events[0].active);
        assert!(drag_events[0].settled);

        // Unsubscribe discards any queued event immediately.
        store
            .apply_wheel(id_b, &mut engine, [0.0, 40.0])
            .expect("wheel");
        assert!(store.has_pending_events());
        store.unsubscribe(id_b).expect("unsubscribe");
        assert!(!store.has_pending_events());
        assert!(store.drain_events().is_empty());
    }
}
