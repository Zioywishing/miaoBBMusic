//! Shared per-view target registration table consumed by both [`crate::AppInteraction`] and
//! optional script adapters (`lim-app-interaction-rquickjs`, `lim-app-interaction-mlua`).

#![forbid(unsafe_code)]

use std::collections::{HashMap, HashSet};

use lim_ui_core::{NodeId, Slot};

use crate::sink::{DragAxis, NodeInteractionCapabilities, PointerObservationMask};

/// Per-node local-space pointer uniform binding maintained purely in Rust.
#[derive(Debug, Clone, Copy)]
pub(crate) struct LocalPointerSlotEntry {
    pub(crate) slot: Slot<[f32; 4]>,
    pub(crate) last_written: Option<[f32; 4]>,
}

/// Per-view interactive target registry shared between Rust interaction routing and script/UI code.
#[derive(Debug, Default)]
pub struct InteractionRegistry {
    /// Registered text-selection target nodes mapped to `editable: bool`.
    text_selection_targets: HashMap<NodeId, bool>,
    /// Explicitly registered custom drag-target nodes (zero script query on PointerDown).
    drag_targets: HashSet<NodeId>,
    /// Preferred drag arbitration axis per node (`DragAxis::Any` omitted to save memory).
    drag_axes: HashMap<NodeId, DragAxis>,
    /// Static per-node interaction capabilities mirrored from widget/app registrations.
    node_capabilities: HashMap<NodeId, NodeInteractionCapabilities>,
    /// Subscription bitmask gating passive [`crate::InteractionIntent::Pointer`] emissions.
    pointer_observation_mask: PointerObservationMask,
    /// Single active text target requesting edge auto-scroll during drag selection.
    auto_scroll_target: Option<NodeId>,
    /// Edge auto-scroll velocity in logical dp/sec for [`Self::auto_scroll_target`].
    auto_scroll_velocity: f32,
    /// Optional pure-Rust keyboard focus ring rect `Slot<[f32; 4]>` (`[x, y, w, h]`).
    focus_ring_rect_slot: Option<Slot<[f32; 4]>>,
    /// Optional pure-Rust viewport pointer uniform `Slot<[f32; 4]>` (`[x, y, vel_gain, contact]`).
    pointer_slot: Option<Slot<[f32; 4]>>,
    /// Per-node pure-Rust local-space pointer uniform `Slot<[f32; 4]>` (`[lx, ly, vel_gain, contact]`).
    local_pointer_slots: HashMap<NodeId, LocalPointerSlotEntry>,
    /// Tracks whether any read-only selectable text currently holds a non-empty selection.
    has_read_only_selection: bool,
    /// Set by script/host IME mutations to request a caret blink reset on the next tick.
    caret_blink_dirty: bool,
}

impl InteractionRegistry {
    /// Creates an empty [`InteractionRegistry`].
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Sets static interaction capabilities for `node`. Passing [`NodeInteractionCapabilities::NONE`]
    /// removes `node` from the capability table.
    pub fn set_node_capabilities(
        &mut self,
        node: NodeId,
        capabilities: NodeInteractionCapabilities,
    ) {
        if capabilities.is_empty() {
            self.node_capabilities.remove(&node);
        } else {
            self.node_capabilities.insert(node, capabilities);
        }
    }

    /// Removes all static interaction capability entries for `node`.
    pub fn remove_node_capabilities(&mut self, node: NodeId) {
        self.node_capabilities.remove(&node);
    }

    /// Returns static interaction capabilities registered on `node`, if any.
    #[inline]
    #[must_use]
    pub fn node_capabilities(&self, node: NodeId) -> NodeInteractionCapabilities {
        self.node_capabilities
            .get(&node)
            .copied()
            .unwrap_or(NodeInteractionCapabilities::NONE)
    }

    /// Returns `true` when at least one node has static capabilities registered.
    #[inline]
    #[must_use]
    pub fn has_any_node_capabilities(&self) -> bool {
        !self.node_capabilities.is_empty()
    }

    /// Returns the number of nodes with registered static interaction capabilities.
    #[inline]
    #[must_use]
    pub fn capability_count(&self) -> usize {
        self.node_capabilities.len()
    }

    /// Returns the number of explicitly registered custom drag target nodes.
    #[inline]
    #[must_use]
    pub fn drag_target_count(&self) -> usize {
        self.drag_targets.len()
    }

    /// Returns the number of registered text-selection target nodes.
    #[inline]
    #[must_use]
    pub fn text_selection_target_count(&self) -> usize {
        self.text_selection_targets.len()
    }

    /// Returns the number of registered per-node local pointer uniform slots.
    #[inline]
    #[must_use]
    pub fn local_pointer_slot_count(&self) -> usize {
        self.local_pointer_slots.len()
    }

    /// Finds the deepest node along `visual_path` (`[deepest, ..., root]`) whose capabilities
    /// intersect `mask`.
    #[must_use]
    pub fn find_capable_node(
        &self,
        visual_path: &[NodeId],
        mask: NodeInteractionCapabilities,
    ) -> Option<(NodeId, NodeInteractionCapabilities)> {
        if self.node_capabilities.is_empty() || mask.is_empty() {
            return None;
        }
        visual_path.iter().copied().find_map(|nid| {
            let caps = self.node_capabilities.get(&nid).copied()?;
            caps.intersects(mask).then_some((nid, caps))
        })
    }

    /// Sets the 3-bit passive pointer observation subscription mask.
    ///
    /// When [`PointerObservationMask::NONE`], passive observation incurs zero sink callbacks.
    #[inline]
    pub fn set_pointer_observation_mask(&mut self, mask: PointerObservationMask) {
        self.pointer_observation_mask = mask;
    }

    /// Returns the active passive pointer observation mask.
    #[inline]
    #[must_use]
    pub const fn pointer_observation_mask(&self) -> PointerObservationMask {
        self.pointer_observation_mask
    }

    /// Registers `node` as an editable (`true`) or read-only (`false`) text-selection target.
    pub fn register_text_selection_target(&mut self, node: NodeId, editable: bool) {
        self.text_selection_targets.insert(node, editable);
    }

    /// Unregisters `node` from text-selection routing and clears edge auto-scroll if it was owned
    /// by `node`.
    pub fn unregister_text_selection_target(&mut self, node: NodeId) {
        self.text_selection_targets.remove(&node);
        if self.auto_scroll_target == Some(node) {
            self.auto_scroll_target = None;
            self.auto_scroll_velocity = 0.0;
        }
    }

    /// Looks up the deepest registered text-selection target along `visual_path` (`deepest -> root`).
    #[must_use]
    pub fn find_text_selection_target(&self, visual_path: &[NodeId]) -> Option<(NodeId, bool)> {
        if self.text_selection_targets.is_empty() {
            return None;
        }
        visual_path.iter().copied().find_map(|nid| {
            self.text_selection_targets
                .get(&nid)
                .copied()
                .map(|editable| (nid, editable))
        })
    }

    /// Returns `true` if any read-only text-selection target is currently registered.
    #[inline]
    #[must_use]
    pub fn has_registered_read_only_text_target(&self) -> bool {
        self.text_selection_targets.values().any(|&ed| !ed)
    }

    /// Explicitly registers `node` as a custom drag target (avoids per-Down script queries).
    pub fn register_drag_target(&mut self, node: NodeId) {
        self.drag_targets.insert(node);
    }

    /// Unregisters `node` as a custom drag target and resets its drag axis to [`DragAxis::Any`].
    pub fn unregister_drag_target(&mut self, node: NodeId) {
        self.drag_targets.remove(&node);
        self.drag_axes.remove(&node);
    }

    /// Sets the preferred [`DragAxis`] for `node`. Passing [`DragAxis::Any`] removes `node`
    /// from the axis table.
    pub fn set_node_drag_axis(&mut self, node: NodeId, axis: DragAxis) {
        if axis == DragAxis::Any {
            self.drag_axes.remove(&node);
        } else {
            self.drag_axes.insert(node, axis);
        }
    }

    /// Returns the preferred [`DragAxis`] registered on `node` (defaults to [`DragAxis::Any`]).
    #[inline]
    #[must_use]
    pub fn node_drag_axis(&self, node: NodeId) -> DragAxis {
        self.drag_axes.get(&node).copied().unwrap_or(DragAxis::Any)
    }

    /// Looks up the deepest explicitly registered drag target along `visual_path`
    /// (checks both [`Self::register_drag_target`] and [`NodeInteractionCapabilities::DRAG`]).
    #[must_use]
    pub fn find_drag_target(&self, visual_path: &[NodeId]) -> Option<NodeId> {
        if self.drag_targets.is_empty() && self.node_capabilities.is_empty() {
            return None;
        }
        visual_path.iter().copied().find(|nid| {
            self.drag_targets.contains(nid)
                || self
                    .node_capabilities
                    .get(nid)
                    .is_some_and(|c| c.contains(NodeInteractionCapabilities::DRAG))
        })
    }

    /// Sets or clears edge auto-scroll velocity for `node`.
    ///
    /// Enforces single active target ownership: passing `Some(other)` with `velocity == 0` will
    /// NOT clobber an active auto-scroll owned by a different node. Passing `None` always clears.
    pub fn set_auto_scroll_velocity(&mut self, node: Option<NodeId>, velocity_px_per_sec: f32) {
        let vel = if velocity_px_per_sec.is_finite() {
            velocity_px_per_sec
        } else {
            0.0
        };
        match node {
            Some(nid) if vel.abs() > 0.01 => {
                self.auto_scroll_target = Some(nid);
                self.auto_scroll_velocity = vel;
            }
            Some(nid) => {
                if self.auto_scroll_target == Some(nid) {
                    self.auto_scroll_target = None;
                    self.auto_scroll_velocity = 0.0;
                }
            }
            None => {
                self.auto_scroll_target = None;
                self.auto_scroll_velocity = 0.0;
            }
        }
    }

    /// Returns the active `(target, velocity_px_per_sec)` when edge auto-scroll is active.
    #[inline]
    #[must_use]
    pub fn auto_scroll(&self) -> Option<(NodeId, f32)> {
        let target = self.auto_scroll_target?;
        (self.auto_scroll_velocity.abs() > 0.01).then_some((target, self.auto_scroll_velocity))
    }

    /// Clears any active edge auto-scroll state unconditionally.
    pub fn clear_auto_scroll(&mut self) {
        self.auto_scroll_target = None;
        self.auto_scroll_velocity = 0.0;
    }

    /// Installs or clears the pure-Rust focus ring rect `Slot<[f32; 4]>`.
    pub fn set_focus_ring_slot(&mut self, slot: Option<Slot<[f32; 4]>>) {
        self.focus_ring_rect_slot = slot;
    }

    /// Returns the installed focus ring rect `Slot<[f32; 4]>`, if any.
    #[inline]
    #[must_use]
    pub const fn focus_ring_slot(&self) -> Option<Slot<[f32; 4]>> {
        self.focus_ring_rect_slot
    }

    /// Installs or clears the pure-Rust viewport pointer `Slot<[f32; 4]>`
    /// (`[viewport_x, viewport_y, vel_gain, contact]`).
    pub fn set_pointer_slot(&mut self, slot: Option<Slot<[f32; 4]>>) {
        self.pointer_slot = slot;
    }

    /// Returns the installed viewport pointer `Slot<[f32; 4]>`, if any.
    #[inline]
    #[must_use]
    pub const fn pointer_slot(&self) -> Option<Slot<[f32; 4]>> {
        self.pointer_slot
    }

    /// Registers a per-node local-space pointer `Slot<[f32; 4]>` (`[local_x, local_y, vel_gain,
    /// contact]`) updated purely in Rust whenever pointer state or `SpatialSnapshot::version()`
    /// changes.
    ///
    /// **Contract**: Intended strictly for surface-space visual uniforms (such as
    /// `lim-liquid-glass` `pointerLight` specular highlights with `viewportMeta.xy = [0, 0]`).
    /// Never feed a local pointer slot back into a transform driving the same `node`.
    pub fn register_local_pointer_slot(&mut self, node: NodeId, slot: Slot<[f32; 4]>) {
        self.local_pointer_slots.insert(
            node,
            LocalPointerSlotEntry {
                slot,
                last_written: None,
            },
        );
    }

    /// Unregisters the per-node local-space pointer slot for `node`.
    pub fn unregister_local_pointer_slot(&mut self, node: NodeId) {
        self.local_pointer_slots.remove(&node);
    }

    /// Returns `true` when at least one local-space pointer slot is registered.
    #[inline]
    #[must_use]
    pub fn has_local_pointer_slots(&self) -> bool {
        !self.local_pointer_slots.is_empty()
    }

    pub(crate) fn local_pointer_slots_mut(
        &mut self,
    ) -> &mut HashMap<NodeId, LocalPointerSlotEntry> {
        &mut self.local_pointer_slots
    }

    /// Removes all registrations associated with `removed` nodes (safe because `NodeId` is
    /// generational).
    pub(crate) fn prune_removed_nodes(&mut self, removed: &[NodeId]) {
        for &nid in removed {
            self.text_selection_targets.remove(&nid);
            self.drag_targets.remove(&nid);
            self.drag_axes.remove(&nid);
            self.node_capabilities.remove(&nid);
            self.local_pointer_slots.remove(&nid);
            if self.auto_scroll_target == Some(nid) {
                self.auto_scroll_target = None;
                self.auto_scroll_velocity = 0.0;
            }
        }
    }

    /// Updates whether any read-only prose selection is currently active.
    #[inline]
    pub fn set_has_read_only_selection(&mut self, active: bool) {
        self.has_read_only_selection = active;
    }

    /// Returns whether any read-only prose selection is currently active.
    #[inline]
    #[must_use]
    pub const fn has_read_only_selection(&self) -> bool {
        self.has_read_only_selection
    }

    /// Marks the caret blink clock as needing a reset to visible.
    #[inline]
    pub fn mark_caret_blink_dirty(&mut self) {
        self.caret_blink_dirty = true;
    }

    /// Takes and clears the caret blink dirty flag.
    #[inline]
    pub fn take_caret_blink_dirty(&mut self) -> bool {
        std::mem::take(&mut self.caret_blink_dirty)
    }

    /// Clears all dynamic target registrations and transient slots (e.g. on app unmount).
    pub fn clear(&mut self) {
        self.text_selection_targets.clear();
        self.drag_targets.clear();
        self.drag_axes.clear();
        self.node_capabilities.clear();
        self.pointer_observation_mask = PointerObservationMask::NONE;
        self.auto_scroll_target = None;
        self.auto_scroll_velocity = 0.0;
        self.focus_ring_rect_slot = None;
        self.pointer_slot = None;
        self.local_pointer_slots.clear();
        self.has_read_only_selection = false;
        self.caret_blink_dirty = false;
    }
}
