//! Portable LIM input topology router built strictly on `lim-ui-core`'s public
//! `SpatialSnapshot`, `spatial_version`, and removal notifications.
//!
//! # Architectural Contracts
//! - One [`TopologyRouter`] serves a single `UiEngine` instance.
//! - Snapshot-bearing methods derive [`ViewportId`] exclusively from `snapshot.viewport()`
//!   (single source of truth; impossible to mix a viewport with another viewport's snapshot).
//! - Four orthogonal interaction states are maintained cleanly per `(ViewportId, PointerId)`:
//!   1. **Hover Path**: current visual ancestor chain under a hover-capable pointer (frozen while
//!      explicitly captured; never persisted for [`PointerDeviceKind::Touch`]).
//!   2. **Active Sequence (`HitTestResult`)**: Flutter-style hit-test path captured on `Down` or
//!      `PanZoomStart` (ordered deepest target -> visual root) together with each target's
//!      `global_to_local` matrix. Subsequent `Move`/`Up`/`Cancel` and `PanZoomUpdate`/`PanZoomEnd`
//!      dispatch to this initial path even after the pointer leaves the target node.
//!   3. **Capture Target**: explicit pointer capture target set via
//!      [`TopologyRouter::set_pointer_capture`]. Uses live `SpatialSnapshot` coordinate mapping and
//!      auto-releases only when the last pressed button (`pressed_buttons == 0`) is released.
//!   4. **Focus Target**: per-viewport focused node managed via [`TopologyRouter::set_focus`].
//! - **Zero silent error swallowing**: out-of-range button indices (`>= 64`), invalid event
//!   sequences, unknown pointers, and `SpatialError` failures (missing nodes, singular matrices,
//!   perspective singularities) return `Err(RouterError)` atomically without leaving partially
//!   mutated router state.
//! - **Wheel/signal isolation**: [`PointerEvent::Wheel`] never modifies stored hover positions or
//!   registers phantom stationary pointers.
//! - **Deterministic cleanup**: `Captured -> LeaveViewport -> ReleaseCapture` emits `PointerLeave`
//!   (target -> root), clears hover, and prunes idle pointer state. Touch pointers leave zero
//!   persistent hover state after `Up` or `Cancel`.

#![forbid(unsafe_code)]

use std::collections::{HashMap, HashSet};
use std::fmt;

use lim_ui_core::error::SpatialError;
use lim_ui_core::skia_safe as sk;
use lim_ui_core::spatial::SpatialSnapshot;
use lim_ui_core::types::{NodeId, ViewportId};
use smallvec::SmallVec;

/// Logical pointer identifier scoped to a single [`ViewportId`].
pub type PointerId = u32;

/// Maximum valid button index supported by the 64-bit pressed-button bitmask (`0..=63`).
pub const MAX_BUTTON_INDEX: u8 = 63;

/// Input device modality for a pointer event or sequence.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum PointerDeviceKind {
    /// Mouse pointer (maintains persistent hover state).
    #[default]
    Mouse,
    /// Direct touch contact (never leaves persistent hover state).
    Touch,
    /// Stylus / pen tip (supports hover).
    Stylus,
    /// Inverted stylus / eraser end (supports hover).
    InvertedStylus,
    /// Trackpad pointer / gesture device (supports hover).
    Trackpad,
    /// Unclassified pointing device.
    Unknown,
}

impl PointerDeviceKind {
    /// Returns `true` if this device kind maintains persistent hover state between gestures.
    ///
    /// [`PointerDeviceKind::Touch`] always returns `false`.
    #[inline]
    pub const fn supports_hover(self) -> bool {
        !matches!(self, Self::Touch)
    }
}

/// Explicit failure returned by [`TopologyRouter`] operations.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RouterError {
    /// Underlying [`SpatialSnapshot`] query or coordinate-mapping error.
    Spatial(SpatialError),
    /// Button index exceeds [`MAX_BUTTON_INDEX`] (`0..=63`).
    InvalidButton(u8),
    /// Event violated the pointer interaction state machine.
    InvalidSequence(&'static str),
    /// Event referenced a [`PointerId`] with no tracked state where an active pointer was required.
    UnknownPointer(PointerId),
}

impl fmt::Display for RouterError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Spatial(err) => write!(f, "spatial query failed: {err}"),
            Self::InvalidButton(btn) => {
                write!(
                    f,
                    "invalid button index {btn}: must be in 0..={MAX_BUTTON_INDEX}"
                )
            }
            Self::InvalidSequence(reason) => write!(f, "invalid pointer sequence: {reason}"),
            Self::UnknownPointer(pid) => write!(f, "unknown pointer id {pid}"),
        }
    }
}

impl std::error::Error for RouterError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Spatial(err) => Some(err),
            Self::InvalidButton(_) | Self::InvalidSequence(_) | Self::UnknownPointer(_) => None,
        }
    }
}

impl From<SpatialError> for RouterError {
    fn from(value: SpatialError) -> Self {
        Self::Spatial(value)
    }
}

/// Single entry in a [`HitTestResult`], pairing a visual target node with its
/// viewport-to-local transform matrix captured at sequence start (`Down` / `PanZoomStart`).
#[derive(Debug, Clone, PartialEq)]
pub struct HitTestEntry {
    /// Visual target node participating in the hit path.
    pub target: NodeId,
    /// Inverse of `SpatialSnapshot::world_matrix(target)` captured when the sequence started.
    pub global_to_local: sk::Matrix,
}

impl HitTestEntry {
    /// Maps a viewport-space point into `self.target`'s captured local coordinate space,
    /// rejecting perspective singularities and non-finite coordinates.
    pub fn map_point(&self, global_pos: sk::Point) -> Result<sk::Point, SpatialError> {
        checked_map_point(&self.global_to_local, global_pos)
    }
}

/// Flutter-style hit-test result ordered from deepest hit target to visual root
/// (the reverse of `SpatialSnapshot::visual_path()`).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct HitTestResult {
    /// Ordered entries from deepest hit target (`entries[0]`) to visual root.
    pub entries: SmallVec<[HitTestEntry; 8]>,
}

impl HitTestResult {
    /// Builds a [`HitTestResult`] for `target` from `snapshot`, ordered from `target` up to its
    /// visual root. Returns `Err(RouterError::Spatial(SpatialError::NonInvertibleMatrix))` if any
    /// node in the visual path has a singular world matrix.
    pub fn from_node(
        snapshot: &SpatialSnapshot<'_>,
        target: NodeId,
    ) -> Result<Self, RouterError> {
        let visual_path = snapshot.visual_path(target)?;
        Self::from_visual_path(snapshot, &visual_path)
    }

    fn from_visual_path(
        snapshot: &SpatialSnapshot<'_>,
        visual_path: &[NodeId],
    ) -> Result<Self, RouterError> {
        let mut entries = SmallVec::with_capacity(visual_path.len());
        for &node in visual_path.iter().rev() {
            let world = snapshot.world_matrix(node)?;
            let global_to_local = world
                .invert()
                .ok_or(SpatialError::NonInvertibleMatrix)?;
            entries.push(HitTestEntry {
                target: node,
                global_to_local,
            });
        }
        Ok(Self { entries })
    }

    /// Returns `true` if no visual nodes were hit.
    #[inline]
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// Returns the number of entries in this hit path.
    #[inline]
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// Returns the deepest hit target node, if any.
    #[inline]
    pub fn target(&self) -> Option<NodeId> {
        self.entries.first().map(|e| e.target)
    }

    /// Returns `true` if `node` appears anywhere in this hit path.
    #[inline]
    pub fn contains(&self, node: NodeId) -> bool {
        self.entries.iter().any(|e| e.target == node)
    }

    /// Returns the visual path ordered from root down to deepest target.
    pub fn visual_path(&self) -> SmallVec<[NodeId; 8]> {
        self.entries.iter().rev().map(|e| e.target).collect()
    }

    fn all_in_snapshot(&self, snapshot: &SpatialSnapshot<'_>) -> bool {
        self.entries.iter().all(|e| snapshot.contains(e.target))
    }

    fn map_target_point(&self, global_pos: sk::Point) -> Result<Option<sk::Point>, SpatialError> {
        match self.entries.first() {
            Some(first) => first.map_point(global_pos).map(Some),
            None => Ok(None),
        }
    }
}

/// Lightweight topology input events consumed by [`TopologyRouter::route_pointer`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum PointerEvent {
    /// Explicit hover update (only valid when no `Down` or `PanZoom` sequence is active).
    Hover {
        pointer_id: PointerId,
        pos: sk::Point,
        kind: PointerDeviceKind,
    },
    /// Pointer movement: routes to the active `Down` sequence if pressed, otherwise acts as hover.
    Move {
        pointer_id: PointerId,
        pos: sk::Point,
        kind: PointerDeviceKind,
    },
    /// Button or touch contact press; captures a [`HitTestResult`] on the first pressed button.
    Down {
        pointer_id: PointerId,
        pos: sk::Point,
        button: u8,
        kind: PointerDeviceKind,
    },
    /// Button or touch contact release; ends the `Down` sequence when the last button releases.
    Up {
        pointer_id: PointerId,
        pos: sk::Point,
        button: u8,
        kind: PointerDeviceKind,
    },
    /// Scroll wheel / pointer signal; routes to explicit capture or live hit without mutating hover.
    Wheel {
        pointer_id: PointerId,
        pos: sk::Point,
        delta: sk::Vector,
    },
    /// Trackpad pan/zoom sequence start; captures a [`HitTestResult`] sequence path.
    PanZoomStart {
        pointer_id: PointerId,
        pos: sk::Point,
        kind: PointerDeviceKind,
    },
    /// Trackpad pan/zoom sequence update; routes to the `PanZoomStart`-captured [`HitTestResult`].
    PanZoomUpdate {
        pointer_id: PointerId,
        pos: sk::Point,
    },
    /// Trackpad pan/zoom sequence end; routes to the captured [`HitTestResult`] and ends sequence.
    PanZoomEnd {
        pointer_id: PointerId,
        pos: sk::Point,
    },
    /// Cancels any active sequence, explicit capture, and hover state for `pointer_id`.
    Cancel { pointer_id: PointerId },
    /// Pointer exited the viewport bounds; clears stored hover position.
    LeaveViewport { pointer_id: PointerId },
}

impl PointerEvent {
    /// Convenience constructor for a [`PointerDeviceKind::Mouse`] hover event.
    #[inline]
    pub const fn hover(pointer_id: PointerId, pos: sk::Point) -> Self {
        Self::Hover {
            pointer_id,
            pos,
            kind: PointerDeviceKind::Mouse,
        }
    }

    /// Convenience constructor for a [`PointerDeviceKind::Mouse`] move event.
    #[inline]
    pub const fn mouse_move(pointer_id: PointerId, pos: sk::Point) -> Self {
        Self::Move {
            pointer_id,
            pos,
            kind: PointerDeviceKind::Mouse,
        }
    }

    /// Convenience constructor for a [`PointerDeviceKind::Mouse`] button press event.
    #[inline]
    pub const fn mouse_down(pointer_id: PointerId, pos: sk::Point, button: u8) -> Self {
        Self::Down {
            pointer_id,
            pos,
            button,
            kind: PointerDeviceKind::Mouse,
        }
    }

    /// Convenience constructor for a [`PointerDeviceKind::Mouse`] button release event.
    #[inline]
    pub const fn mouse_up(pointer_id: PointerId, pos: sk::Point, button: u8) -> Self {
        Self::Up {
            pointer_id,
            pos,
            button,
            kind: PointerDeviceKind::Mouse,
        }
    }

    /// Convenience constructor for a [`PointerDeviceKind::Touch`] contact press (`button = 0`).
    #[inline]
    pub const fn touch_down(pointer_id: PointerId, pos: sk::Point) -> Self {
        Self::Down {
            pointer_id,
            pos,
            button: 0,
            kind: PointerDeviceKind::Touch,
        }
    }

    /// Convenience constructor for a [`PointerDeviceKind::Touch`] contact move.
    #[inline]
    pub const fn touch_move(pointer_id: PointerId, pos: sk::Point) -> Self {
        Self::Move {
            pointer_id,
            pos,
            kind: PointerDeviceKind::Touch,
        }
    }

    /// Convenience constructor for a [`PointerDeviceKind::Touch`] contact release (`button = 0`).
    #[inline]
    pub const fn touch_up(pointer_id: PointerId, pos: sk::Point) -> Self {
        Self::Up {
            pointer_id,
            pos,
            button: 0,
            kind: PointerDeviceKind::Touch,
        }
    }

    /// Convenience constructor for a [`PointerDeviceKind::Trackpad`] pan/zoom start event.
    #[inline]
    pub const fn pan_zoom_start(pointer_id: PointerId, pos: sk::Point) -> Self {
        Self::PanZoomStart {
            pointer_id,
            pos,
            kind: PointerDeviceKind::Trackpad,
        }
    }

    /// Convenience constructor for a pan/zoom update event.
    #[inline]
    pub const fn pan_zoom_update(pointer_id: PointerId, pos: sk::Point) -> Self {
        Self::PanZoomUpdate { pointer_id, pos }
    }

    /// Convenience constructor for a pan/zoom end event.
    #[inline]
    pub const fn pan_zoom_end(pointer_id: PointerId, pos: sk::Point) -> Self {
        Self::PanZoomEnd { pointer_id, pos }
    }
}

/// Lifecycle transition events emitted by [`TopologyRouter`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TopologyEvent {
    PointerLeave {
        viewport: ViewportId,
        pointer_id: PointerId,
        target: NodeId,
    },
    PointerEnter {
        viewport: ViewportId,
        pointer_id: PointerId,
        target: NodeId,
    },
    PointerCancel {
        viewport: ViewportId,
        pointer_id: PointerId,
        target: NodeId,
    },
    Blur {
        viewport: ViewportId,
        target: NodeId,
    },
    Focus {
        viewport: ViewportId,
        target: NodeId,
    },
}

/// Result of routing a single [`PointerEvent`] against a [`SpatialSnapshot`].
#[derive(Debug, Clone)]
pub struct RoutedPointer {
    /// Synthesized lifecycle transitions (`PointerCancel`, `PointerLeave`, `PointerEnter`).
    pub lifecycle_events: SmallVec<[TopologyEvent; 8]>,
    /// Resolved primary target node (explicit capture target, active sequence target, or live hit).
    pub target: Option<NodeId>,
    /// Visual ancestor chain from root down to `target` (`root -> ... -> target`).
    pub hit_path: SmallVec<[NodeId; 8]>,
    /// Sequence-captured [`HitTestResult`] (`deepest -> ... -> root`) for active `Down` or
    /// `PanZoom` sequences (including `Down`, active `Move`, `Up`, `PanZoomStart`/`Update`/`End`,
    /// and `Cancel` of an active sequence). `None` for pure hover, wheel signals, or cancelled
    /// sequences.
    pub initial_hit: Option<HitTestResult>,
    /// Event coordinate mapped into `target`'s local space (live matrix for explicit capture/hover,
    /// Down/PanZoomStart-captured matrix for active sequence routing).
    pub local_pos: Option<sk::Point>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SequenceKind {
    Down,
    PanZoom,
}

#[derive(Debug, Clone)]
enum ActiveSequence {
    Active {
        kind: SequenceKind,
        initial_hit: Box<HitTestResult>,
    },
    /// Set when a node in `initial_hit` is removed/hidden while the physical press or pan/zoom
    /// gesture is still in flight. Prevents redirecting subsequent `Move`/`Up`/`PanZoomUpdate`
    /// events to a different target until the physical sequence finishes.
    Cancelled { kind: SequenceKind },
}

#[derive(Debug, Default)]
struct PointerState {
    device_kind: PointerDeviceKind,
    hovered: SmallVec<[NodeId; 8]>,
    /// Strictly last Hover/Move/Down/Up viewport coordinate for hover-capable devices.
    /// Never modified by `Wheel` signals or `Touch` devices.
    hover_position: Option<sk::Point>,
    captured: Option<NodeId>,
    active_sequence: Option<ActiveSequence>,
    spatial_version: Option<u64>,
    pressed_buttons: u64,
}

impl PointerState {
    #[inline]
    fn is_idle(&self) -> bool {
        self.hovered.is_empty()
            && self.hover_position.is_none()
            && self.captured.is_none()
            && self.active_sequence.is_none()
            && self.pressed_buttons == 0
    }
}

#[inline]
fn button_mask(button: u8) -> Result<u64, RouterError> {
    if button <= MAX_BUTTON_INDEX {
        Ok(1u64 << u32::from(button))
    } else {
        Err(RouterError::InvalidButton(button))
    }
}

#[inline]
fn checked_map_point(mat: &sk::Matrix, point: sk::Point) -> Result<sk::Point, SpatialError> {
    if mat.has_perspective() {
        let h = mat.map_point_to_homogeneous(point);
        if !h.x.is_finite() || !h.y.is_finite() || !h.z.is_finite() || h.z.abs() <= 1e-6 {
            return Err(SpatialError::UnmappedPerspective);
        }
    }
    let out = mat.map_point(point);
    if !out.x.is_finite() || !out.y.is_finite() {
        return Err(SpatialError::UnmappedPerspective);
    }
    Ok(out)
}

/// Per-viewport isolated pointer & focus topology state machine driven strictly by `SpatialSnapshot`.
#[derive(Debug, Default)]
pub struct TopologyRouter {
    pointers: HashMap<(ViewportId, PointerId), PointerState>,
    focused_node: HashMap<ViewportId, NodeId>,
}

impl TopologyRouter {
    /// Creates an empty [`TopologyRouter`].
    pub fn new() -> Self {
        Self::default()
    }

    /// Returns the currently focused node for `viewport`, if any.
    #[inline]
    pub fn focused_node(&self, viewport: ViewportId) -> Option<NodeId> {
        self.focused_node.get(&viewport).copied()
    }

    /// Returns the explicit pointer-capture target for `(viewport, pointer_id)`, if any.
    #[inline]
    pub fn pointer_capture(&self, viewport: ViewportId, pointer_id: PointerId) -> Option<NodeId> {
        self.pointers
            .get(&(viewport, pointer_id))
            .and_then(|st| st.captured)
    }

    /// Returns the current hover path (`root -> ... -> deepest`) for `(viewport, pointer_id)`.
    #[inline]
    pub fn hovered_path(&self, viewport: ViewportId, pointer_id: PointerId) -> &[NodeId] {
        self.pointers
            .get(&(viewport, pointer_id))
            .map_or(&[], |st| st.hovered.as_slice())
    }

    /// Returns the active `Down` or `PanZoom` sequence's captured [`HitTestResult`], if any.
    /// Returns `None` when idle or when the sequence has been cancelled.
    #[inline]
    pub fn active_hit_test(
        &self,
        viewport: ViewportId,
        pointer_id: PointerId,
    ) -> Option<&HitTestResult> {
        self.pointers
            .get(&(viewport, pointer_id))
            .and_then(|st| match &st.active_sequence {
                Some(ActiveSequence::Active { initial_hit, .. }) => Some(initial_hit.as_ref()),
                _ => None,
            })
    }

    /// Returns the bitmask of currently pressed buttons for `(viewport, pointer_id)`.
    #[inline]
    pub fn pressed_buttons(&self, viewport: ViewportId, pointer_id: PointerId) -> u64 {
        self.pointers
            .get(&(viewport, pointer_id))
            .map_or(0, |st| st.pressed_buttons)
    }

    /// Returns `true` if `TopologyRouter` currently retains any state entry for
    /// `(viewport, pointer_id)`.
    #[inline]
    pub fn has_pointer_state(&self, viewport: ViewportId, pointer_id: PointerId) -> bool {
        self.pointers.contains_key(&(viewport, pointer_id))
    }

    /// Sets or releases explicit pointer capture for `pointer_id` in `snapshot.viewport()`.
    ///
    /// - `Some(node)` fails atomically with `RouterError::Spatial(SpatialError::NotInVisualPlan)`
    ///   if `node` is not in `snapshot`.
    /// - `None` releases capture atomically:
    ///   - If the pointer has a known hover position (hover-capable device inside viewport),
    ///     immediately resyncs hover against `snapshot`.
    ///   - If the pointer has no known hover position (e.g., `Captured -> LeaveViewport ->
    ///     ReleaseCapture`), emits `PointerLeave` along the previous hover path (`target -> root`),
    ///     clears hover, and prunes idle pointer state.
    pub fn set_pointer_capture(
        &mut self,
        pointer_id: PointerId,
        target: Option<NodeId>,
        snapshot: &SpatialSnapshot<'_>,
    ) -> Result<SmallVec<[TopologyEvent; 8]>, RouterError> {
        let viewport = snapshot.viewport();
        let key = (viewport, pointer_id);
        match target {
            Some(node) => {
                if !snapshot.contains(node) {
                    return Err(SpatialError::NotInVisualPlan(node).into());
                }
                let st = self.pointers.entry(key).or_default();
                st.captured = Some(node);
                Ok(SmallVec::new())
            }
            None => {
                let mut events = SmallVec::new();
                let (hover_pos, supports_hover) = match self.pointers.get(&key) {
                    Some(st) if st.captured.is_some() => {
                        (st.hover_position, st.device_kind.supports_hover())
                    }
                    _ => return Ok(events),
                };

                // Perform ALL fallible spatial queries BEFORE mutating state (atomic on Err).
                let new_hover_path: SmallVec<[NodeId; 8]> = match (hover_pos, supports_hover) {
                    (Some(pos), true) => match snapshot.hit_test_top(pos) {
                        Some(h) => snapshot.visual_path(h.node)?,
                        None => SmallVec::new(),
                    },
                    _ => SmallVec::new(),
                };

                // Commit state transitions atomically.
                if let Some(st) = self.pointers.get_mut(&key) {
                    st.captured = None;
                    if hover_pos.is_some() && supports_hover {
                        st.spatial_version = Some(snapshot.version());
                    }
                    Self::diff_hover_into(viewport, pointer_id, st, &new_hover_path, &mut events);
                }
                self.prune_if_idle(key);
                Ok(events)
            }
        }
    }

    /// Sets or clears focus for `snapshot.viewport()`.
    ///
    /// Rejects non-visible / foreign-viewport nodes with
    /// `Err(RouterError::Spatial(SpatialError::NotInVisualPlan))` without clearing existing focus.
    pub fn set_focus(
        &mut self,
        target: Option<NodeId>,
        snapshot: &SpatialSnapshot<'_>,
    ) -> Result<SmallVec<[TopologyEvent; 2]>, RouterError> {
        let viewport = snapshot.viewport();
        if let Some(t) = target
            && !snapshot.contains(t)
        {
            return Err(SpatialError::NotInVisualPlan(t).into());
        }
        let mut events = SmallVec::new();
        let prev = self.focused_node.get(&viewport).copied();
        if prev == target {
            return Ok(events);
        }
        if let Some(old) = prev {
            self.focused_node.remove(&viewport);
            events.push(TopologyEvent::Blur {
                viewport,
                target: old,
            });
        }
        if let Some(next) = target {
            self.focused_node.insert(viewport, next);
            events.push(TopologyEvent::Focus {
                viewport,
                target: next,
            });
        }
        Ok(events)
    }

    /// Returns `true` if any tracked pointer in `snapshot.viewport()` is behind `snapshot.version()`
    /// OR if the focused node, captured node, or any node in an active sequence hit path is no
    /// longer present in `snapshot`.
    pub fn needs_revalidation(&self, snapshot: &SpatialSnapshot<'_>) -> bool {
        let viewport = snapshot.viewport();
        let cur = snapshot.version();
        if let Some(&focused) = self.focused_node.get(&viewport)
            && !snapshot.contains(focused)
        {
            return true;
        }
        self.pointers
            .iter()
            .filter(|&(&(vp, _), _)| vp == viewport)
            .any(|(_, st)| {
                if let Some(c) = st.captured
                    && !snapshot.contains(c)
                {
                    return true;
                }
                if let Some(ActiveSequence::Active { initial_hit, .. }) = &st.active_sequence
                    && !initial_hit.all_in_snapshot(snapshot)
                {
                    return true;
                }
                st.hover_position.is_some() && st.spatial_version != Some(cur)
            })
    }

    /// Routes a single [`PointerEvent`] against `snapshot` (`snapshot.viewport()` identifies the
    /// target viewport). All validation and spatial queries run before state mutation so errors
    /// propagate atomically with zero partial state corruption.
    pub fn route_pointer(
        &mut self,
        event: PointerEvent,
        snapshot: &SpatialSnapshot<'_>,
    ) -> Result<RoutedPointer, RouterError> {
        match event {
            PointerEvent::Hover {
                pointer_id,
                pos,
                kind,
            } => self.route_hover(pointer_id, pos, kind, snapshot),
            PointerEvent::Move {
                pointer_id,
                pos,
                kind,
            } => self.route_move(pointer_id, pos, kind, snapshot),
            PointerEvent::Down {
                pointer_id,
                pos,
                button,
                kind,
            } => self.route_down(pointer_id, pos, button, kind, snapshot),
            PointerEvent::Up {
                pointer_id,
                pos,
                button,
                kind,
            } => self.route_up(pointer_id, pos, button, kind, snapshot),
            PointerEvent::Wheel {
                pointer_id, pos, ..
            } => self.route_wheel(pointer_id, pos, snapshot),
            PointerEvent::PanZoomStart {
                pointer_id,
                pos,
                kind,
            } => self.route_pan_zoom_start(pointer_id, pos, kind, snapshot),
            PointerEvent::PanZoomUpdate { pointer_id, pos } => {
                self.route_pan_zoom_update(pointer_id, pos, snapshot)
            }
            PointerEvent::PanZoomEnd { pointer_id, pos } => {
                self.route_pan_zoom_end(pointer_id, pos, snapshot)
            }
            PointerEvent::Cancel { pointer_id } => Ok(self.route_cancel(pointer_id, snapshot)),
            PointerEvent::LeaveViewport { pointer_id } => {
                Ok(self.route_leave_viewport(pointer_id, snapshot))
            }
        }
    }

    fn route_hover(
        &mut self,
        pointer_id: PointerId,
        pos: sk::Point,
        kind: PointerDeviceKind,
        snapshot: &SpatialSnapshot<'_>,
    ) -> Result<RoutedPointer, RouterError> {
        let viewport = snapshot.viewport();
        let key = (viewport, pointer_id);

        if self
            .pointers
            .get(&key)
            .is_some_and(|st| st.active_sequence.is_some())
        {
            return Err(RouterError::InvalidSequence(
                "hover event received during active pointer sequence",
            ));
        }

        self.route_unpressed_hover(key, pointer_id, pos, kind, snapshot)
    }

    fn route_move(
        &mut self,
        pointer_id: PointerId,
        pos: sk::Point,
        kind: PointerDeviceKind,
        snapshot: &SpatialSnapshot<'_>,
    ) -> Result<RoutedPointer, RouterError> {
        let viewport = snapshot.viewport();
        let key = (viewport, pointer_id);

        // If a PanZoom sequence is active, Move is invalid for that sequence.
        if let Some(st) = self.pointers.get(&key)
            && matches!(
                st.active_sequence,
                Some(
                    ActiveSequence::Active {
                        kind: SequenceKind::PanZoom,
                        ..
                    } | ActiveSequence::Cancelled {
                        kind: SequenceKind::PanZoom
                    }
                )
            )
        {
            return Err(RouterError::InvalidSequence(
                "pointer move received during active pan-zoom sequence",
            ));
        }

        let has_down_sequence = self
            .pointers
            .get(&key)
            .is_some_and(|st| st.active_sequence.is_some());

        if !has_down_sequence {
            return self.route_unpressed_hover(key, pointer_id, pos, kind, snapshot);
        }

        // Active (or cancelled) Down sequence.
        let existing_capture = self.pointers.get(&key).and_then(|st| st.captured);
        let capture_alive = existing_capture.filter(|&c| snapshot.contains(c));
        let capture_lost = existing_capture.filter(|&c| !snapshot.contains(c));

        // 1. Live capture path (takes precedence for primary target & live coordinate mapping).
        if let Some(captured) = capture_alive {
            let local_pos = snapshot.map_point(None, Some(captured), pos)?;
            let path = snapshot.visual_path(captured)?;

            let mut lifecycle_events = SmallVec::new();
            let seq_info = self.pointers.get(&key).and_then(|st| {
                if let Some(ActiveSequence::Active { initial_hit, .. }) = &st.active_sequence {
                    if initial_hit.all_in_snapshot(snapshot) {
                        Some(Ok((**initial_hit).clone()))
                    } else {
                        Some(Err(initial_hit.target()))
                    }
                } else {
                    None
                }
            });

            // Commit atomically.
            let st = self.pointers.entry(key).or_default();
            st.device_kind = kind;
            if kind.supports_hover() {
                st.hover_position = Some(pos);
                st.spatial_version = Some(snapshot.version());
            }
            let initial_hit = match seq_info {
                Some(Ok(hit)) => Some(hit),
                Some(Err(lost_target)) => {
                    st.active_sequence = Some(ActiveSequence::Cancelled {
                        kind: SequenceKind::Down,
                    });
                    if let Some(t) = lost_target
                        && t != captured
                    {
                        lifecycle_events.push(TopologyEvent::PointerCancel {
                            viewport,
                            pointer_id,
                            target: t,
                        });
                    }
                    None
                }
                None => None,
            };

            return Ok(RoutedPointer {
                lifecycle_events,
                target: Some(captured),
                hit_path: path,
                initial_hit,
                local_pos: Some(local_pos),
            });
        }

        // 2. Non-captured (or capture lost): compute hover path (orthogonal to Down Hit Path) and
        //    validate active Down sequence BEFORE mutating state.
        let hover_path: Option<SmallVec<[NodeId; 8]>> = if kind.supports_hover() {
            let top = snapshot.hit_test_top(pos);
            Some(match top {
                Some(h) => snapshot.visual_path(h.node)?,
                None => SmallVec::new(),
            })
        } else {
            None
        };

        enum SeqOutcome {
            Alive(Option<sk::Point>),
            Lost(Option<NodeId>),
            AlreadyCancelled,
        }

        let outcome = match self
            .pointers
            .get(&key)
            .and_then(|st| st.active_sequence.as_ref())
        {
            Some(ActiveSequence::Active { initial_hit, .. }) => {
                if initial_hit.all_in_snapshot(snapshot) {
                    let local_pos = initial_hit.map_target_point(pos)?;
                    SeqOutcome::Alive(local_pos)
                } else {
                    SeqOutcome::Lost(initial_hit.target())
                }
            }
            Some(ActiveSequence::Cancelled { .. }) => SeqOutcome::AlreadyCancelled,
            None => unreachable!("checked has_down_sequence above"),
        };

        // Commit atomically.
        let mut lifecycle_events = SmallVec::new();
        let st = self.pointers.entry(key).or_default();
        st.device_kind = kind;

        if let Some(lost_cap) = capture_lost {
            st.captured = None;
            lifecycle_events.push(TopologyEvent::PointerCancel {
                viewport,
                pointer_id,
                target: lost_cap,
            });
        }

        let (target, hit_path, initial_hit, local_pos) = match outcome {
            SeqOutcome::Alive(local_pos) => {
                let Some(ActiveSequence::Active { initial_hit, .. }) = &st.active_sequence else {
                    unreachable!("checked active sequence above");
                };
                let hit = (**initial_hit).clone();
                let hit_path = hit.visual_path();
                (hit.target(), hit_path, Some(hit), local_pos)
            }
            SeqOutcome::Lost(lost_target) => {
                st.active_sequence = Some(ActiveSequence::Cancelled {
                    kind: SequenceKind::Down,
                });
                if let Some(t) = lost_target
                    && Some(t) != capture_lost
                {
                    lifecycle_events.push(TopologyEvent::PointerCancel {
                        viewport,
                        pointer_id,
                        target: t,
                    });
                }
                (None, SmallVec::new(), None, None)
            }
            SeqOutcome::AlreadyCancelled => (None, SmallVec::new(), None, None),
        };

        if let Some(new_hover) = hover_path {
            st.hover_position = Some(pos);
            st.spatial_version = Some(snapshot.version());
            Self::diff_hover_into(viewport, pointer_id, st, &new_hover, &mut lifecycle_events);
        } else {
            st.hover_position = None;
            st.spatial_version = None;
            if !st.hovered.is_empty() {
                Self::diff_hover_into(viewport, pointer_id, st, &[], &mut lifecycle_events);
            }
        }

        Ok(RoutedPointer {
            lifecycle_events,
            target,
            hit_path,
            initial_hit,
            local_pos,
        })
    }

    fn route_unpressed_hover(
        &mut self,
        key: (ViewportId, PointerId),
        pointer_id: PointerId,
        pos: sk::Point,
        kind: PointerDeviceKind,
        snapshot: &SpatialSnapshot<'_>,
    ) -> Result<RoutedPointer, RouterError> {
        let viewport = snapshot.viewport();
        let existing_capture = self.pointers.get(&key).and_then(|st| st.captured);

        if let Some(captured) = existing_capture
            && snapshot.contains(captured)
        {
            let local_pos = snapshot.map_point(None, Some(captured), pos)?;
            let path = snapshot.visual_path(captured)?;

            let st = self.pointers.entry(key).or_default();
            st.device_kind = kind;
            if kind.supports_hover() {
                st.hover_position = Some(pos);
                st.spatial_version = Some(snapshot.version());
            }
            return Ok(RoutedPointer {
                lifecycle_events: SmallVec::new(),
                target: Some(captured),
                hit_path: path,
                initial_hit: None,
                local_pos: Some(local_pos),
            });
        }

        let top = snapshot.hit_test_top(pos);
        let new_path = match top {
            Some(h) => snapshot.visual_path(h.node)?,
            None => SmallVec::new(),
        };

        let mut lifecycle_events = SmallVec::new();
        if let Some(lost_cap) = existing_capture {
            if let Some(st) = self.pointers.get_mut(&key) {
                st.captured = None;
            }
            lifecycle_events.push(TopologyEvent::PointerCancel {
                viewport,
                pointer_id,
                target: lost_cap,
            });
        }

        if kind.supports_hover() {
            let st = self.pointers.entry(key).or_default();
            st.device_kind = kind;
            st.hover_position = Some(pos);
            st.spatial_version = Some(snapshot.version());
            Self::diff_hover_into(viewport, pointer_id, st, &new_path, &mut lifecycle_events);
        } else if let Some(st) = self.pointers.get_mut(&key) {
            st.device_kind = kind;
            st.hover_position = None;
            st.spatial_version = None;
            if !st.hovered.is_empty() {
                Self::diff_hover_into(viewport, pointer_id, st, &[], &mut lifecycle_events);
            }
            self.prune_if_idle(key);
        }

        Ok(RoutedPointer {
            lifecycle_events,
            target: top.map(|h| h.node),
            hit_path: new_path,
            initial_hit: None,
            local_pos: top.map(|h| h.local_position),
        })
    }

    fn route_down(
        &mut self,
        pointer_id: PointerId,
        pos: sk::Point,
        button: u8,
        kind: PointerDeviceKind,
        snapshot: &SpatialSnapshot<'_>,
    ) -> Result<RoutedPointer, RouterError> {
        let mask = button_mask(button)?;
        let viewport = snapshot.viewport();
        let key = (viewport, pointer_id);

        if let Some(st) = self.pointers.get(&key) {
            if matches!(
                st.active_sequence,
                Some(
                    ActiveSequence::Active {
                        kind: SequenceKind::PanZoom,
                        ..
                    } | ActiveSequence::Cancelled {
                        kind: SequenceKind::PanZoom
                    }
                )
            ) {
                return Err(RouterError::InvalidSequence(
                    "pointer down received during active pan-zoom sequence",
                ));
            }
            if (st.pressed_buttons & mask) != 0 {
                return Err(RouterError::InvalidSequence(
                    "pointer down for button that is already pressed",
                ));
            }
        }

        let existing_capture = self.pointers.get(&key).and_then(|st| st.captured);
        let capture_alive = existing_capture.filter(|&c| snapshot.contains(c));
        let capture_lost = existing_capture.filter(|&c| !snapshot.contains(c));
        let existing_seq = self
            .pointers
            .get(&key)
            .and_then(|st| st.active_sequence.clone());

        // 1. Explicitly captured target is alive: compute everything BEFORE mutating state.
        if let Some(captured) = capture_alive {
            let local_pos = snapshot.map_point(None, Some(captured), pos)?;
            let path = snapshot.visual_path(captured)?;
            let mut lifecycle_events = SmallVec::new();

            let next_seq = match existing_seq {
                None => {
                    let initial_hit = HitTestResult::from_visual_path(snapshot, &path)?;
                    ActiveSequence::Active {
                        kind: SequenceKind::Down,
                        initial_hit: Box::new(initial_hit),
                    }
                }
                Some(ActiveSequence::Active { initial_hit, .. }) => {
                    if initial_hit.all_in_snapshot(snapshot) {
                        ActiveSequence::Active {
                            kind: SequenceKind::Down,
                            initial_hit,
                        }
                    } else {
                        if let Some(t) = initial_hit.target()
                            && t != captured
                        {
                            lifecycle_events.push(TopologyEvent::PointerCancel {
                                viewport,
                                pointer_id,
                                target: t,
                            });
                        }
                        ActiveSequence::Cancelled {
                            kind: SequenceKind::Down,
                        }
                    }
                }
                Some(ActiveSequence::Cancelled { .. }) => ActiveSequence::Cancelled {
                    kind: SequenceKind::Down,
                },
            };

            let out_initial_hit = match &next_seq {
                ActiveSequence::Active { initial_hit, .. } => Some((**initial_hit).clone()),
                ActiveSequence::Cancelled { .. } => None,
            };

            // Commit atomically.
            let st = self.pointers.entry(key).or_default();
            st.device_kind = kind;
            st.pressed_buttons |= mask;
            st.active_sequence = Some(next_seq);
            if kind.supports_hover() {
                st.hover_position = Some(pos);
                st.spatial_version = Some(snapshot.version());
            }

            return Ok(RoutedPointer {
                lifecycle_events,
                target: Some(captured),
                hit_path: path,
                initial_hit: out_initial_hit,
                local_pos: Some(local_pos),
            });
        }

        // 2. Non-captured (or capture lost): perform all fallible queries BEFORE mutating state.
        let top = snapshot.hit_test_top(pos);
        let live_path = match top {
            Some(h) => snapshot.visual_path(h.node)?,
            None => SmallVec::new(),
        };

        enum DownPlan {
            New {
                initial_hit: Box<HitTestResult>,
                hit_path: SmallVec<[NodeId; 8]>,
                local_pos: Option<sk::Point>,
            },
            ExistingAlive {
                initial_hit: Box<HitTestResult>,
                hit_path: SmallVec<[NodeId; 8]>,
                local_pos: Option<sk::Point>,
            },
            ExistingLost(Option<NodeId>),
            AlreadyCancelled,
        }

        let plan = match existing_seq {
            None => {
                let initial_hit = HitTestResult::from_visual_path(snapshot, &live_path)?;
                DownPlan::New {
                    initial_hit: Box::new(initial_hit),
                    hit_path: live_path.clone(),
                    local_pos: top.map(|h| h.local_position),
                }
            }
            Some(ActiveSequence::Active { initial_hit, .. }) => {
                if initial_hit.all_in_snapshot(snapshot) {
                    let local_pos = initial_hit.map_target_point(pos)?;
                    let hit_path = initial_hit.visual_path();
                    DownPlan::ExistingAlive {
                        initial_hit,
                        hit_path,
                        local_pos,
                    }
                } else {
                    DownPlan::ExistingLost(initial_hit.target())
                }
            }
            Some(ActiveSequence::Cancelled { .. }) => DownPlan::AlreadyCancelled,
        };

        // Commit atomically.
        let mut lifecycle_events = SmallVec::new();
        let st = self.pointers.entry(key).or_default();
        st.device_kind = kind;
        st.pressed_buttons |= mask;

        if let Some(lost_cap) = capture_lost {
            st.captured = None;
            lifecycle_events.push(TopologyEvent::PointerCancel {
                viewport,
                pointer_id,
                target: lost_cap,
            });
        }

        let (target, hit_path, initial_hit, local_pos) = match plan {
            DownPlan::New {
                initial_hit,
                hit_path,
                local_pos,
            }
            | DownPlan::ExistingAlive {
                initial_hit,
                hit_path,
                local_pos,
            } => {
                let target = initial_hit.target();
                let out_hit = (*initial_hit).clone();
                st.active_sequence = Some(ActiveSequence::Active {
                    kind: SequenceKind::Down,
                    initial_hit,
                });
                (target, hit_path, Some(out_hit), local_pos)
            }
            DownPlan::ExistingLost(lost_target) => {
                st.active_sequence = Some(ActiveSequence::Cancelled {
                    kind: SequenceKind::Down,
                });
                if let Some(t) = lost_target
                    && Some(t) != capture_lost
                {
                    lifecycle_events.push(TopologyEvent::PointerCancel {
                        viewport,
                        pointer_id,
                        target: t,
                    });
                }
                (None, SmallVec::new(), None, None)
            }
            DownPlan::AlreadyCancelled => (None, SmallVec::new(), None, None),
        };

        if kind.supports_hover() {
            st.hover_position = Some(pos);
            st.spatial_version = Some(snapshot.version());
            Self::diff_hover_into(viewport, pointer_id, st, &live_path, &mut lifecycle_events);
        } else {
            st.hover_position = None;
            st.spatial_version = None;
            if !st.hovered.is_empty() {
                Self::diff_hover_into(viewport, pointer_id, st, &[], &mut lifecycle_events);
            }
        }

        Ok(RoutedPointer {
            lifecycle_events,
            target,
            hit_path,
            initial_hit,
            local_pos,
        })
    }

    fn route_up(
        &mut self,
        pointer_id: PointerId,
        pos: sk::Point,
        button: u8,
        kind: PointerDeviceKind,
        snapshot: &SpatialSnapshot<'_>,
    ) -> Result<RoutedPointer, RouterError> {
        let mask = button_mask(button)?;
        let viewport = snapshot.viewport();
        let key = (viewport, pointer_id);

        let st_ref = self
            .pointers
            .get(&key)
            .ok_or(RouterError::UnknownPointer(pointer_id))?;

        if matches!(
            st_ref.active_sequence,
            Some(
                ActiveSequence::Active {
                    kind: SequenceKind::PanZoom,
                    ..
                } | ActiveSequence::Cancelled {
                    kind: SequenceKind::PanZoom
                }
            )
        ) {
            return Err(RouterError::InvalidSequence(
                "pointer up received during active pan-zoom sequence",
            ));
        }
        if (st_ref.pressed_buttons & mask) == 0 {
            return Err(RouterError::InvalidSequence(
                "pointer up for button that is not pressed",
            ));
        }

        let next_buttons = st_ref.pressed_buttons & !mask;
        let finishing_sequence = next_buttons == 0;
        let existing_capture = st_ref.captured;
        let capture_alive = existing_capture.filter(|&c| snapshot.contains(c));
        let capture_lost = existing_capture.filter(|&c| !snapshot.contains(c));
        let existing_seq = st_ref.active_sequence.clone();

        // 1. Live explicit capture path: perform ALL fallible queries BEFORE mutating state.
        if let Some(captured) = capture_alive {
            let local_pos = snapshot.map_point(None, Some(captured), pos)?;
            let path = snapshot.visual_path(captured)?;

            let post_release_hover: Option<SmallVec<[NodeId; 8]>> =
                if finishing_sequence && kind.supports_hover() {
                    let top = snapshot.hit_test_top(pos);
                    Some(match top {
                        Some(h) => snapshot.visual_path(h.node)?,
                        None => SmallVec::new(),
                    })
                } else {
                    None
                };

            // Commit atomically.
            let mut lifecycle_events = SmallVec::new();
            let st = self.pointers.get_mut(&key).expect("pointer exists");
            st.device_kind = kind;
            st.pressed_buttons = next_buttons;

            let initial_hit = match existing_seq {
                Some(ActiveSequence::Active { initial_hit, .. }) => {
                    if initial_hit.all_in_snapshot(snapshot) {
                        if finishing_sequence {
                            st.active_sequence = None;
                        }
                        Some(*initial_hit)
                    } else {
                        if let Some(t) = initial_hit.target()
                            && t != captured
                        {
                            lifecycle_events.push(TopologyEvent::PointerCancel {
                                viewport,
                                pointer_id,
                                target: t,
                            });
                        }
                        st.active_sequence = if finishing_sequence {
                            None
                        } else {
                            Some(ActiveSequence::Cancelled {
                                kind: SequenceKind::Down,
                            })
                        };
                        None
                    }
                }
                Some(ActiveSequence::Cancelled { .. }) | None => {
                    if finishing_sequence {
                        st.active_sequence = None;
                    }
                    None
                }
            };

            if finishing_sequence {
                st.captured = None;
                if let Some(new_hover) = post_release_hover {
                    st.hover_position = Some(pos);
                    st.spatial_version = Some(snapshot.version());
                    Self::diff_hover_into(
                        viewport,
                        pointer_id,
                        st,
                        &new_hover,
                        &mut lifecycle_events,
                    );
                } else {
                    st.hover_position = None;
                    st.spatial_version = None;
                    if !st.hovered.is_empty() {
                        Self::diff_hover_into(viewport, pointer_id, st, &[], &mut lifecycle_events);
                    }
                }
                self.prune_if_idle(key);
            } else if kind.supports_hover() {
                st.hover_position = Some(pos);
                st.spatial_version = Some(snapshot.version());
            }

            return Ok(RoutedPointer {
                lifecycle_events,
                target: Some(captured),
                hit_path: path,
                initial_hit,
                local_pos: Some(local_pos),
            });
        }

        // 2. Non-captured (or capture lost): perform all fallible queries BEFORE mutating state.
        let hover_path: Option<SmallVec<[NodeId; 8]>> = if kind.supports_hover() {
            let top = snapshot.hit_test_top(pos);
            Some(match top {
                Some(h) => snapshot.visual_path(h.node)?,
                None => SmallVec::new(),
            })
        } else {
            None
        };

        enum UpOutcome {
            Alive(Option<sk::Point>),
            Lost(Option<NodeId>),
            CancelledOrNone,
        }

        let outcome = match &existing_seq {
            Some(ActiveSequence::Active { initial_hit, .. }) => {
                if initial_hit.all_in_snapshot(snapshot) {
                    let local_pos = initial_hit.map_target_point(pos)?;
                    UpOutcome::Alive(local_pos)
                } else {
                    UpOutcome::Lost(initial_hit.target())
                }
            }
            Some(ActiveSequence::Cancelled { .. }) | None => UpOutcome::CancelledOrNone,
        };

        // Commit atomically.
        let mut lifecycle_events = SmallVec::new();
        let st = self.pointers.get_mut(&key).expect("pointer exists");
        st.device_kind = kind;
        st.pressed_buttons = next_buttons;

        if let Some(lost_cap) = capture_lost {
            st.captured = None;
            lifecycle_events.push(TopologyEvent::PointerCancel {
                viewport,
                pointer_id,
                target: lost_cap,
            });
        }

        let (target, hit_path, initial_hit, local_pos) = match outcome {
            UpOutcome::Alive(local_pos) => {
                let hit = if finishing_sequence {
                    match st.active_sequence.take() {
                        Some(ActiveSequence::Active { initial_hit, .. }) => *initial_hit,
                        _ => unreachable!("checked active sequence above"),
                    }
                } else {
                    match &st.active_sequence {
                        Some(ActiveSequence::Active { initial_hit, .. }) => (**initial_hit).clone(),
                        _ => unreachable!("checked active sequence above"),
                    }
                };
                let hit_path = hit.visual_path();
                (hit.target(), hit_path, Some(hit), local_pos)
            }
            UpOutcome::Lost(lost_target) => {
                st.active_sequence = if finishing_sequence {
                    None
                } else {
                    Some(ActiveSequence::Cancelled {
                        kind: SequenceKind::Down,
                    })
                };
                if let Some(t) = lost_target
                    && Some(t) != capture_lost
                {
                    lifecycle_events.push(TopologyEvent::PointerCancel {
                        viewport,
                        pointer_id,
                        target: t,
                    });
                }
                (None, SmallVec::new(), None, None)
            }
            UpOutcome::CancelledOrNone => {
                if finishing_sequence {
                    st.active_sequence = None;
                }
                (None, SmallVec::new(), None, None)
            }
        };

        if let Some(new_hover) = hover_path {
            st.hover_position = Some(pos);
            st.spatial_version = Some(snapshot.version());
            Self::diff_hover_into(viewport, pointer_id, st, &new_hover, &mut lifecycle_events);
        } else {
            st.hover_position = None;
            st.spatial_version = None;
            if !st.hovered.is_empty() {
                Self::diff_hover_into(viewport, pointer_id, st, &[], &mut lifecycle_events);
            }
        }

        if finishing_sequence {
            self.prune_if_idle(key);
        }

        Ok(RoutedPointer {
            lifecycle_events,
            target,
            hit_path,
            initial_hit,
            local_pos,
        })
    }

    fn route_wheel(
        &mut self,
        pointer_id: PointerId,
        pos: sk::Point,
        snapshot: &SpatialSnapshot<'_>,
    ) -> Result<RoutedPointer, RouterError> {
        let viewport = snapshot.viewport();
        let key = (viewport, pointer_id);
        let mut lifecycle_events = SmallVec::new();

        // P0-D: Wheel NEVER mutates `st.hover_position`, `st.hovered`, or `st.spatial_version`,
        // and never creates a phantom PointerState.
        if let Some(captured) = self.pointers.get(&key).and_then(|st| st.captured) {
            if snapshot.contains(captured) {
                let local_pos = snapshot.map_point(None, Some(captured), pos)?;
                let path = snapshot.visual_path(captured)?;
                return Ok(RoutedPointer {
                    lifecycle_events,
                    target: Some(captured),
                    hit_path: path,
                    initial_hit: None,
                    local_pos: Some(local_pos),
                });
            }

            // Compute fallback hit BEFORE mutating state (atomic on Err).
            let top = snapshot.hit_test_top(pos);
            let hit_path = match top {
                Some(h) => snapshot.visual_path(h.node)?,
                None => SmallVec::new(),
            };

            if let Some(st) = self.pointers.get_mut(&key) {
                st.captured = None;
                if let Some(ActiveSequence::Active { kind, initial_hit }) = &st.active_sequence
                    && !initial_hit.all_in_snapshot(snapshot)
                {
                    let seq_kind = *kind;
                    st.active_sequence = Some(ActiveSequence::Cancelled { kind: seq_kind });
                }
            }
            lifecycle_events.push(TopologyEvent::PointerCancel {
                viewport,
                pointer_id,
                target: captured,
            });
            self.prune_if_idle(key);

            return Ok(RoutedPointer {
                lifecycle_events,
                target: top.map(|h| h.node),
                hit_path,
                initial_hit: None,
                local_pos: top.map(|h| h.local_position),
            });
        }

        let top = snapshot.hit_test_top(pos);
        let hit_path = match top {
            Some(h) => snapshot.visual_path(h.node)?,
            None => SmallVec::new(),
        };
        Ok(RoutedPointer {
            lifecycle_events,
            target: top.map(|h| h.node),
            hit_path,
            initial_hit: None,
            local_pos: top.map(|h| h.local_position),
        })
    }

    fn route_pan_zoom_start(
        &mut self,
        pointer_id: PointerId,
        pos: sk::Point,
        kind: PointerDeviceKind,
        snapshot: &SpatialSnapshot<'_>,
    ) -> Result<RoutedPointer, RouterError> {
        let viewport = snapshot.viewport();
        let key = (viewport, pointer_id);

        if self
            .pointers
            .get(&key)
            .is_some_and(|st| st.active_sequence.is_some())
        {
            return Err(RouterError::InvalidSequence(
                "pan-zoom start received while another sequence is active",
            ));
        }

        let top = snapshot.hit_test_top(pos);
        let hit_path = match top {
            Some(h) => snapshot.visual_path(h.node)?,
            None => SmallVec::new(),
        };
        let initial_hit = HitTestResult::from_visual_path(snapshot, &hit_path)?;

        // Commit atomically (PanZoom does not overwrite hover_position so dedicated trackpad
        // pan/zoom pointers clean up completely on PanZoomEnd).
        let st = self.pointers.entry(key).or_default();
        st.device_kind = kind;
        st.active_sequence = Some(ActiveSequence::Active {
            kind: SequenceKind::PanZoom,
            initial_hit: Box::new(initial_hit.clone()),
        });

        Ok(RoutedPointer {
            lifecycle_events: SmallVec::new(),
            target: top.map(|h| h.node),
            hit_path,
            initial_hit: Some(initial_hit),
            local_pos: top.map(|h| h.local_position),
        })
    }

    fn route_pan_zoom_update(
        &mut self,
        pointer_id: PointerId,
        pos: sk::Point,
        snapshot: &SpatialSnapshot<'_>,
    ) -> Result<RoutedPointer, RouterError> {
        let viewport = snapshot.viewport();
        let key = (viewport, pointer_id);

        let st_ref = self
            .pointers
            .get(&key)
            .ok_or(RouterError::UnknownPointer(pointer_id))?;

        match &st_ref.active_sequence {
            Some(ActiveSequence::Active {
                kind: SequenceKind::PanZoom,
                initial_hit,
            }) => {
                if initial_hit.all_in_snapshot(snapshot) {
                    let local_pos = initial_hit.map_target_point(pos)?;
                    let hit_path = initial_hit.visual_path();
                    Ok(RoutedPointer {
                        lifecycle_events: SmallVec::new(),
                        target: initial_hit.target(),
                        hit_path,
                        initial_hit: Some((**initial_hit).clone()),
                        local_pos,
                    })
                } else {
                    let lost_target = initial_hit.target();
                    let st = self.pointers.get_mut(&key).expect("pointer exists");
                    st.active_sequence = Some(ActiveSequence::Cancelled {
                        kind: SequenceKind::PanZoom,
                    });
                    let mut lifecycle_events = SmallVec::new();
                    if let Some(t) = lost_target {
                        lifecycle_events.push(TopologyEvent::PointerCancel {
                            viewport,
                            pointer_id,
                            target: t,
                        });
                    }
                    Ok(RoutedPointer {
                        lifecycle_events,
                        target: None,
                        hit_path: SmallVec::new(),
                        initial_hit: None,
                        local_pos: None,
                    })
                }
            }
            Some(ActiveSequence::Cancelled {
                kind: SequenceKind::PanZoom,
            }) => Ok(RoutedPointer {
                lifecycle_events: SmallVec::new(),
                target: None,
                hit_path: SmallVec::new(),
                initial_hit: None,
                local_pos: None,
            }),
            _ => Err(RouterError::InvalidSequence(
                "pan-zoom update without active pan-zoom sequence",
            )),
        }
    }

    fn route_pan_zoom_end(
        &mut self,
        pointer_id: PointerId,
        pos: sk::Point,
        snapshot: &SpatialSnapshot<'_>,
    ) -> Result<RoutedPointer, RouterError> {
        let viewport = snapshot.viewport();
        let key = (viewport, pointer_id);

        let st_ref = self
            .pointers
            .get(&key)
            .ok_or(RouterError::UnknownPointer(pointer_id))?;

        match &st_ref.active_sequence {
            Some(ActiveSequence::Active {
                kind: SequenceKind::PanZoom,
                initial_hit,
            }) => {
                if initial_hit.all_in_snapshot(snapshot) {
                    // Fallible mapping BEFORE mutating state (atomic on Err).
                    let local_pos = initial_hit.map_target_point(pos)?;
                    let hit_path = initial_hit.visual_path();
                    let initial_hit = (**initial_hit).clone();
                    let target = initial_hit.target();

                    if let Some(st) = self.pointers.get_mut(&key) {
                        st.active_sequence = None;
                    }
                    self.prune_if_idle(key);

                    Ok(RoutedPointer {
                        lifecycle_events: SmallVec::new(),
                        target,
                        hit_path,
                        initial_hit: Some(initial_hit),
                        local_pos,
                    })
                } else {
                    let lost_target = initial_hit.target();
                    if let Some(st) = self.pointers.get_mut(&key) {
                        st.active_sequence = None;
                    }
                    self.prune_if_idle(key);
                    let mut lifecycle_events = SmallVec::new();
                    if let Some(t) = lost_target {
                        lifecycle_events.push(TopologyEvent::PointerCancel {
                            viewport,
                            pointer_id,
                            target: t,
                        });
                    }
                    Ok(RoutedPointer {
                        lifecycle_events,
                        target: None,
                        hit_path: SmallVec::new(),
                        initial_hit: None,
                        local_pos: None,
                    })
                }
            }
            Some(ActiveSequence::Cancelled {
                kind: SequenceKind::PanZoom,
            }) => {
                if let Some(st) = self.pointers.get_mut(&key) {
                    st.active_sequence = None;
                }
                self.prune_if_idle(key);
                Ok(RoutedPointer {
                    lifecycle_events: SmallVec::new(),
                    target: None,
                    hit_path: SmallVec::new(),
                    initial_hit: None,
                    local_pos: None,
                })
            }
            _ => Err(RouterError::InvalidSequence(
                "pan-zoom end without active pan-zoom sequence",
            )),
        }
    }

    fn route_cancel(
        &mut self,
        pointer_id: PointerId,
        snapshot: &SpatialSnapshot<'_>,
    ) -> RoutedPointer {
        let viewport = snapshot.viewport();
        let key = (viewport, pointer_id);
        let mut lifecycle_events = SmallVec::new();
        let mut target = None;
        let mut initial_hit = None;
        let mut hit_path = SmallVec::new();

        if let Some(mut st) = self.pointers.remove(&key) {
            let captured = st.captured.take();
            if let Some(cap) = captured {
                target = Some(cap);
                lifecycle_events.push(TopologyEvent::PointerCancel {
                    viewport,
                    pointer_id,
                    target: cap,
                });
            }
            if let Some(ActiveSequence::Active {
                initial_hit: seq_hit,
                ..
            }) = st.active_sequence.take()
            {
                if let Some(seq_target) = seq_hit.target() {
                    if target.is_none() {
                        target = Some(seq_target);
                    }
                    if Some(seq_target) != captured {
                        lifecycle_events.push(TopologyEvent::PointerCancel {
                            viewport,
                            pointer_id,
                            target: seq_target,
                        });
                    }
                }
                hit_path = seq_hit.visual_path();
                initial_hit = Some(*seq_hit);
            }
            Self::diff_hover_into(viewport, pointer_id, &mut st, &[], &mut lifecycle_events);
        }

        RoutedPointer {
            lifecycle_events,
            target,
            hit_path,
            initial_hit,
            local_pos: None,
        }
    }

    fn route_leave_viewport(
        &mut self,
        pointer_id: PointerId,
        snapshot: &SpatialSnapshot<'_>,
    ) -> RoutedPointer {
        let viewport = snapshot.viewport();
        let key = (viewport, pointer_id);
        let mut lifecycle_events = SmallVec::new();

        if let Some(st) = self.pointers.get_mut(&key) {
            st.hover_position = None;
            st.spatial_version = None;
            if st.captured.is_none() {
                Self::diff_hover_into(viewport, pointer_id, st, &[], &mut lifecycle_events);
            }
        }
        self.prune_if_idle(key);

        RoutedPointer {
            lifecycle_events,
            target: None,
            hit_path: SmallVec::new(),
            initial_hit: None,
            local_pos: None,
        }
    }

    /// Atomically reconciles focus, pointer capture, active sequences, and stationary hover state
    /// against `snapshot` in deterministic order (`Blur` -> sorted `pointer_id` capture/sequence
    /// liveness -> hover re-hit).
    ///
    /// Computes all spatial queries before mutating any state; if any query fails, returns
    /// `Err(RouterError)` without modifying router state.
    pub fn reconcile(
        &mut self,
        snapshot: &SpatialSnapshot<'_>,
    ) -> Result<SmallVec<[TopologyEvent; 8]>, RouterError> {
        let viewport = snapshot.viewport();
        let cur = snapshot.version();

        // Phase 1: Read-only validation and path computation (zero mutation before all queries pass).
        let blur_focus = self
            .focused_node
            .get(&viewport)
            .copied()
            .filter(|&focused| !snapshot.contains(focused));

        let mut pids: SmallVec<[PointerId; 4]> = self
            .pointers
            .keys()
            .filter(|&&(vp, _)| vp == viewport)
            .map(|&(_, pid)| pid)
            .collect();
        pids.sort_unstable();

        struct ReconcilePlan {
            pid: PointerId,
            capture_lost: Option<NodeId>,
            capture_still_alive: bool,
            sequence_lost: Option<(SequenceKind, Option<NodeId>)>,
            hover_update: Option<SmallVec<[NodeId; 8]>>,
        }

        let mut plans: SmallVec<[ReconcilePlan; 4]> = SmallVec::with_capacity(pids.len());
        for pid in pids {
            let key = (viewport, pid);
            let Some(st) = self.pointers.get(&key) else {
                continue;
            };

            let capture_lost = st.captured.filter(|&c| !snapshot.contains(c));
            let capture_still_alive = st.captured.is_some() && capture_lost.is_none();

            let sequence_lost = match &st.active_sequence {
                Some(ActiveSequence::Active { kind, initial_hit })
                    if !initial_hit.all_in_snapshot(snapshot) =>
                {
                    Some((*kind, initial_hit.target()))
                }
                _ => None,
            };

            let hover_update = if capture_still_alive {
                None
            } else if st.device_kind.supports_hover() {
                if let Some(pos) = st.hover_position {
                    let top = snapshot.hit_test_top(pos);
                    let new_path = match top {
                        Some(h) => snapshot.visual_path(h.node)?,
                        None => SmallVec::new(),
                    };
                    Some(new_path)
                } else if capture_lost.is_some() && !st.hovered.is_empty() {
                    Some(SmallVec::new())
                } else {
                    None
                }
            } else if !st.hovered.is_empty() {
                Some(SmallVec::new())
            } else {
                None
            };

            plans.push(ReconcilePlan {
                pid,
                capture_lost,
                capture_still_alive,
                sequence_lost,
                hover_update,
            });
        }

        // Phase 2: Infallible state commit in deterministic order.
        let mut events = SmallVec::new();

        if let Some(focused) = blur_focus {
            self.focused_node.remove(&viewport);
            events.push(TopologyEvent::Blur {
                viewport,
                target: focused,
            });
        }

        for plan in plans {
            let key = (viewport, plan.pid);
            let Some(st) = self.pointers.get_mut(&key) else {
                continue;
            };

            if let Some(captured) = plan.capture_lost {
                st.captured = None;
                events.push(TopologyEvent::PointerCancel {
                    viewport,
                    pointer_id: plan.pid,
                    target: captured,
                });
            }

            if let Some((seq_kind, seq_target)) = plan.sequence_lost {
                st.active_sequence = Some(ActiveSequence::Cancelled { kind: seq_kind });
                if let Some(target) = seq_target
                    && Some(target) != plan.capture_lost
                {
                    events.push(TopologyEvent::PointerCancel {
                        viewport,
                        pointer_id: plan.pid,
                        target,
                    });
                }
            }

            if plan.capture_still_alive {
                st.spatial_version = Some(cur);
            } else if let Some(new_path) = plan.hover_update {
                if st.hover_position.is_some() {
                    st.spatial_version = Some(cur);
                }
                Self::diff_hover_into(viewport, plan.pid, st, &new_path, &mut events);
            }

            self.prune_if_idle(key);
        }

        Ok(events)
    }

    /// Completely removes all pointer, active sequence, capture, hover, and focus state associated
    /// with `viewport` (must be called when `UiEngine::destroy_viewport` destroys `viewport`,
    /// preventing stale pointer positions from leaking if `ViewportId` is later reused).
    pub fn on_viewport_destroyed(&mut self, viewport: ViewportId) -> SmallVec<[TopologyEvent; 8]> {
        let mut events = SmallVec::new();
        let mut pids: SmallVec<[PointerId; 4]> = self
            .pointers
            .keys()
            .filter(|&&(vp, _)| vp == viewport)
            .map(|&(_, pid)| pid)
            .collect();
        pids.sort_unstable();

        for pid in pids {
            if let Some(mut st) = self.pointers.remove(&(viewport, pid)) {
                let captured = st.captured.take();
                if let Some(cap) = captured {
                    events.push(TopologyEvent::PointerCancel {
                        viewport,
                        pointer_id: pid,
                        target: cap,
                    });
                }
                if let Some(ActiveSequence::Active { initial_hit, .. }) = st.active_sequence.take()
                    && let Some(seq_target) = initial_hit.target()
                    && Some(seq_target) != captured
                {
                    events.push(TopologyEvent::PointerCancel {
                        viewport,
                        pointer_id: pid,
                        target: seq_target,
                    });
                }
                Self::diff_hover_into(viewport, pid, &mut st, &[], &mut events);
            }
        }
        if let Some(focused) = self.focused_node.remove(&viewport) {
            events.push(TopologyEvent::Blur {
                viewport,
                target: focused,
            });
        }
        events
    }

    /// Cleans up hover, capture, active sequence, and focus state when `UiEngine::remove_node`
    /// returns removed `NodeId`s.
    ///
    /// If any node in an active `Down` or `PanZoom` sequence's [`HitTestResult`] is removed,
    /// emits [`TopologyEvent::PointerCancel`] and marks the sequence cancelled so subsequent
    /// events never redirect to another target.
    pub fn on_nodes_removed(&mut self, removed: &[NodeId]) -> SmallVec<[TopologyEvent; 8]> {
        if removed.is_empty() {
            return SmallVec::new();
        }
        let removed_set: HashSet<NodeId> = removed.iter().copied().collect();
        let mut events = SmallVec::new();

        let mut keys: SmallVec<[(ViewportId, PointerId); 4]> =
            self.pointers.keys().copied().collect();
        keys.sort_by_key(|&(vp, pid)| (vp.0, pid));

        for key @ (viewport, pointer_id) in keys {
            if let Some(st) = self.pointers.get_mut(&key) {
                let mut cancelled_capture: Option<NodeId> = None;
                if let Some(captured) = st.captured
                    && removed_set.contains(&captured)
                {
                    st.captured = None;
                    cancelled_capture = Some(captured);
                    events.push(TopologyEvent::PointerCancel {
                        viewport,
                        pointer_id,
                        target: captured,
                    });
                }
                if let Some(ActiveSequence::Active { kind, initial_hit }) = &st.active_sequence
                    && initial_hit
                        .entries
                        .iter()
                        .any(|e| removed_set.contains(&e.target))
                {
                    let seq_kind = *kind;
                    let seq_target = initial_hit.target();
                    st.active_sequence = Some(ActiveSequence::Cancelled { kind: seq_kind });
                    if let Some(target) = seq_target
                        && Some(target) != cancelled_capture
                    {
                        events.push(TopologyEvent::PointerCancel {
                            viewport,
                            pointer_id,
                            target,
                        });
                    }
                }
                if let Some(cut) = st.hovered.iter().position(|n| removed_set.contains(n)) {
                    for &leaving in st.hovered[cut..].iter().rev() {
                        events.push(TopologyEvent::PointerLeave {
                            viewport,
                            pointer_id,
                            target: leaving,
                        });
                    }
                    st.hovered.truncate(cut);
                }
                if st.captured.is_none()
                    && st.hover_position.is_none()
                    && !st.hovered.is_empty()
                {
                    Self::diff_hover_into(viewport, pointer_id, st, &[], &mut events);
                }
            }
            self.prune_if_idle(key);
        }

        let mut blurred: SmallVec<[(ViewportId, NodeId); 2]> = self
            .focused_node
            .iter()
            .filter(|(_, n)| removed_set.contains(n))
            .map(|(&vp, &n)| (vp, n))
            .collect();
        blurred.sort_by_key(|&(vp, _)| vp.0);
        for (viewport, target) in blurred {
            self.focused_node.remove(&viewport);
            events.push(TopologyEvent::Blur { viewport, target });
        }

        events
    }

    fn prune_if_idle(&mut self, key: (ViewportId, PointerId)) {
        if self.pointers.get(&key).is_some_and(PointerState::is_idle) {
            self.pointers.remove(&key);
        }
    }

    /// Zero-allocation fast path when `st.hovered == new_path`; otherwise diffs LCA and updates
    /// `st.hovered` in place.
    fn diff_hover_into(
        viewport: ViewportId,
        pointer_id: PointerId,
        st: &mut PointerState,
        new_path: &[NodeId],
        events: &mut SmallVec<[TopologyEvent; 8]>,
    ) {
        if st.hovered.as_slice() == new_path {
            return;
        }
        let lca = st
            .hovered
            .iter()
            .zip(new_path.iter())
            .take_while(|(a, b)| a == b)
            .count();

        for &target in st.hovered[lca..].iter().rev() {
            events.push(TopologyEvent::PointerLeave {
                viewport,
                pointer_id,
                target,
            });
        }
        for &target in &new_path[lca..] {
            events.push(TopologyEvent::PointerEnter {
                viewport,
                pointer_id,
                target,
            });
        }

        st.hovered.clear();
        st.hovered.extend_from_slice(new_path);
    }
}
