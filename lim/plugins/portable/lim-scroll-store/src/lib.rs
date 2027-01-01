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
use lim_ui_core::{EngineError, NodeId, Slot, UiEngine, skia_safe as sk};

/// Single axis for scroll-derived slot bindings.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScrollAxis {
    /// Horizontal axis (`x`).
    X,
    /// Vertical axis (`y`).
    Y,
}

impl ScrollAxis {
    #[inline]
    fn read(self, offset: [f32; 2]) -> f32 {
        match self {
            Self::X => offset[0],
            Self::Y => offset[1],
        }
    }
}

/// Scalar channel read by a 120Hz scroll-derived slot binding.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScrollDerivedSource {
    /// Horizontal scroll offset (`offset[0]`).
    OffsetX,
    /// Vertical scroll offset (`offset[1]`).
    OffsetY,
    /// Remaining horizontal scrollable distance (`(max_offset[0] - offset[0]).max(0.0)`).
    RemainingX,
    /// Remaining vertical scrollable distance (`(max_offset[1] - offset[1]).max(0.0)`).
    RemainingY,
    /// Top overscroll pull visual offset (`0.0..=max_offset`).
    PullOffset,
    /// Top overscroll pull normalized progress (`0.0..=1.0`).
    PullProgress,
}

/// Domain-agnostic affine transform derived from a scroll controller channel on the 120Hz fast path.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum ScrollTransformSpec {
    /// Sticky pinning along `axis`: translates by `+(offset - threshold).max(0.0)`.
    Sticky {
        /// Axis along which to pin.
        axis: ScrollAxis,
        /// Scroll offset threshold at which sticky translation starts.
        threshold: f32,
    },
    /// Linear translation along `axis` by `value * factor + offset`.
    Translate {
        /// Input scalar channel.
        source: ScrollDerivedSource,
        /// Output translation axis.
        axis: ScrollAxis,
        /// Multiplier applied to the input value.
        factor: f32,
        /// Constant translation bias in logical pixels.
        offset: f32,
    },
    /// Uniform scale around `pivot` linearly ramped over `[start, end]` -> `[from, to]`.
    Scale {
        /// Input scalar channel.
        source: ScrollDerivedSource,
        /// Output scale when `value <= start`.
        from: f32,
        /// Output scale when `value >= end`.
        to: f32,
        /// Ramp start threshold.
        start: f32,
        /// Ramp end threshold (`>= start`).
        end: f32,
        /// Local pivot `[px, py]` around which scaling occurs.
        pivot: [f32; 2],
    },
    /// 2D rotation in degrees around `pivot` linearly ramped over `[start, end]` -> `[from_deg, to_deg]`.
    Rotate {
        /// Input scalar channel.
        source: ScrollDerivedSource,
        /// Output rotation angle in degrees when `value <= start`.
        from_deg: f32,
        /// Output rotation angle in degrees when `value >= end`.
        to_deg: f32,
        /// Ramp start threshold.
        start: f32,
        /// Ramp end threshold (`>= start`).
        end: f32,
        /// Local pivot `[px, py]` around which rotation occurs.
        pivot: [f32; 2],
    },
}

/// Default divisor mapping visual pull offset (in logical pixels) to normalized `0..=1` progress.
pub const DEFAULT_PULL_PROGRESS_DISTANCE: f32 = 54.0;

/// Optional generic top overscroll pull recognizer configuration for a vertical scroll controller.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PullOverscrollConfig {
    /// Initial downward pointer displacement (in logical pixels) producing `0.0` visual offset.
    pub deadzone: f32,
    /// Downward pointer displacement (in logical pixels) required to arm the pull trigger.
    pub trigger_distance: f32,
    /// Downward pointer displacement (in logical pixels) at or below which an armed pull disarms.
    pub cancel_distance: f32,
    /// Damping multiplier applied to `(dy - deadzone)` to produce visual `offset`.
    pub resistance: f32,
    /// Maximum visual `offset` written to [`Self::offset_slot`].
    pub max_offset: f32,
    /// Visual `offset` divisor used to normalize [`Self::progress_slot`] into `[0.0, 1.0]`.
    pub progress_distance: f32,
    /// 120Hz scalar slot receiving visual pull offset in `[0.0, max_offset]`.
    pub offset_slot: Slot<f32>,
    /// 120Hz scalar slot receiving normalized pull progress in `[0.0, 1.0]`.
    pub progress_slot: Slot<f32>,
    /// 120Hz scalar slot receiving `1.0` while armed and `0.0` otherwise.
    pub armed_slot: Slot<f32>,
}

impl PullOverscrollConfig {
    /// Validates all numeric parameters for finiteness and physical monotonicity.
    pub fn validate(&self) -> Result<(), ScrollError> {
        if !self.deadzone.is_finite() || self.deadzone < 0.0 {
            return Err(ScrollError::InvalidConfig(
                "pull deadzone must be finite and >= 0",
            ));
        }
        if !self.trigger_distance.is_finite() || self.trigger_distance <= self.deadzone {
            return Err(ScrollError::InvalidConfig(
                "pull trigger_distance must be finite and > deadzone",
            ));
        }
        if !self.cancel_distance.is_finite()
            || self.cancel_distance < 0.0
            || self.cancel_distance > self.trigger_distance
        {
            return Err(ScrollError::InvalidConfig(
                "pull cancel_distance must be finite and in [0, trigger_distance]",
            ));
        }
        if !self.resistance.is_finite() || self.resistance <= 0.0 {
            return Err(ScrollError::InvalidConfig(
                "pull resistance must be finite and > 0",
            ));
        }
        if !self.max_offset.is_finite() || self.max_offset <= 0.0 {
            return Err(ScrollError::InvalidConfig(
                "pull max_offset must be finite and > 0",
            ));
        }
        if !self.progress_distance.is_finite() || self.progress_distance <= 0.0 {
            return Err(ScrollError::InvalidConfig(
                "pull progress_distance must be finite and > 0",
            ));
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Copy, Default)]
struct PullRuntimeState {
    candidate: bool,
    dy: f32,
    offset: f32,
    progress: f32,
    pulling: bool,
    engaged: bool,
    armed: bool,
    slots_dirty: bool,
}

#[derive(Debug, Clone, Copy)]
enum DerivedBindingKind {
    Ramp {
        slot: Slot<f32>,
        source: ScrollDerivedSource,
        from: f32,
        to: f32,
        start: f32,
        end: f32,
    },
    Transform {
        slot: Slot<sk::Matrix>,
        spec: ScrollTransformSpec,
    },
}

#[derive(Debug, Clone, Copy)]
struct DerivedBindingEntry {
    id: u32,
    kind: DerivedBindingKind,
}

impl DerivedBindingEntry {
    #[inline]
    fn is_pull_dependent(&self) -> bool {
        let src = match self.kind {
            DerivedBindingKind::Ramp { source, .. } => source,
            DerivedBindingKind::Transform { spec, .. } => match spec {
                ScrollTransformSpec::Sticky { .. } => return false,
                ScrollTransformSpec::Translate { source, .. }
                | ScrollTransformSpec::Scale { source, .. }
                | ScrollTransformSpec::Rotate { source, .. } => source,
            },
        };
        matches!(
            src,
            ScrollDerivedSource::PullOffset | ScrollDerivedSource::PullProgress
        )
    }
}

#[inline]
fn eval_ramp(value: f32, from: f32, to: f32, start: f32, end: f32) -> f32 {
    let span = end - start;
    let t = if span.abs() <= 1e-6 {
        if value >= end { 1.0 } else { 0.0 }
    } else {
        ((value - start) / span).clamp(0.0, 1.0)
    };
    from + (to - from) * t
}

fn validate_ramp(from: f32, to: f32, start: f32, end: f32) -> Result<(), ScrollError> {
    if !from.is_finite() || !to.is_finite() || !start.is_finite() || !end.is_finite() {
        return Err(ScrollError::InvalidConfig(
            "scroll ramp parameters must be finite",
        ));
    }
    if end < start {
        return Err(ScrollError::InvalidConfig(
            "scroll ramp requires end >= start",
        ));
    }
    Ok(())
}

fn validate_transform_spec(spec: ScrollTransformSpec) -> Result<(), ScrollError> {
    match spec {
        ScrollTransformSpec::Sticky { threshold, .. } => {
            if !threshold.is_finite() {
                return Err(ScrollError::InvalidConfig(
                    "sticky threshold must be finite",
                ));
            }
        }
        ScrollTransformSpec::Translate { factor, offset, .. } => {
            if !factor.is_finite() || !offset.is_finite() {
                return Err(ScrollError::InvalidConfig(
                    "translate factor and offset must be finite",
                ));
            }
        }
        ScrollTransformSpec::Scale {
            from,
            to,
            start,
            end,
            pivot,
            ..
        } => {
            validate_ramp(from, to, start, end)?;
            if !pivot[0].is_finite() || !pivot[1].is_finite() {
                return Err(ScrollError::InvalidConfig("scale pivot must be finite"));
            }
        }
        ScrollTransformSpec::Rotate {
            from_deg,
            to_deg,
            start,
            end,
            pivot,
            ..
        } => {
            validate_ramp(from_deg, to_deg, start, end)?;
            if !pivot[0].is_finite() || !pivot[1].is_finite() {
                return Err(ScrollError::InvalidConfig("rotate pivot must be finite"));
            }
        }
    }
    Ok(())
}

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
    /// Whether top overscroll pull is currently active past `deadzone`.
    pub pull_active: bool,
    /// Whether the active drag gesture has entered top overscroll pull and remains engaged
    /// (stays `true` if pushed back into the `<= deadzone` band before releasing or crossing back).
    pub pull_engaged: bool,
    /// Whether top overscroll pull is currently armed past `trigger_distance` (with cancel hysteresis).
    pub pull_armed: bool,
    /// Single-shot edge flag set to `true` when a drag releases while armed past `cancel_distance`.
    pub pull_triggered: bool,
    /// Visual top overscroll pull offset at the time this event was queued.
    pub pull_offset: f32,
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
    /// Whether top overscroll pull is currently active past `deadzone`.
    pub pull_active: bool,
    /// Whether an active drag gesture is currently engaged in top overscroll pull.
    pub pull_engaged: bool,
    /// Whether top overscroll pull is currently armed.
    pub pull_armed: bool,
    /// Current visual top overscroll pull offset.
    pub pull_offset: f32,
    /// Whether top overscroll pull recognition is currently enabled.
    pub pull_enabled: bool,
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
    /// Optional top overscroll pull recognizer configuration.
    pull_config: Option<PullOverscrollConfig>,
    /// Runtime enable gate for top overscroll pull recognition.
    pull_enabled: bool,
    /// Live top overscroll pull state machine for the active drag.
    pull: PullRuntimeState,
    /// Derived 120Hz slot bindings evaluated synchronously whenever scroll/pull changes.
    derived: Vec<DerivedBindingEntry>,
    next_derived_id: u32,
}

impl ScrollBinding {
    #[inline]
    fn is_active(&self) -> bool {
        self.state.is_dragging() || self.state.is_animating()
    }

    #[inline]
    fn read_derived_source(&self, source: ScrollDerivedSource) -> f32 {
        match source {
            ScrollDerivedSource::OffsetX => self.state.offset()[0],
            ScrollDerivedSource::OffsetY => self.state.offset()[1],
            ScrollDerivedSource::RemainingX => {
                (self.state.max_offset()[0] - self.state.offset()[0]).max(0.0)
            }
            ScrollDerivedSource::RemainingY => {
                (self.state.max_offset()[1] - self.state.offset()[1]).max(0.0)
            }
            ScrollDerivedSource::PullOffset => self.pull.offset,
            ScrollDerivedSource::PullProgress => self.pull.progress,
        }
    }

    fn sync_derived_entry(
        &self,
        engine: &mut UiEngine,
        entry: &DerivedBindingEntry,
    ) -> Result<(), EngineError> {
        match entry.kind {
            DerivedBindingKind::Ramp {
                slot,
                source,
                from,
                to,
                start,
                end,
            } => {
                let v = self.read_derived_source(source);
                let out = eval_ramp(v, from, to, start, end);
                engine.set_slot(slot, out)?;
            }
            DerivedBindingKind::Transform { slot, spec } => {
                let mat = match spec {
                    ScrollTransformSpec::Sticky { axis, threshold } => {
                        let shift = (axis.read(self.state.offset()) - threshold).max(0.0);
                        match axis {
                            ScrollAxis::X => sk::Matrix::translate((shift, 0.0)),
                            ScrollAxis::Y => sk::Matrix::translate((0.0, shift)),
                        }
                    }
                    ScrollTransformSpec::Translate {
                        source,
                        axis,
                        factor,
                        offset,
                    } => {
                        let shift = self.read_derived_source(source) * factor + offset;
                        match axis {
                            ScrollAxis::X => sk::Matrix::translate((shift, 0.0)),
                            ScrollAxis::Y => sk::Matrix::translate((0.0, shift)),
                        }
                    }
                    ScrollTransformSpec::Scale {
                        source,
                        from,
                        to,
                        start,
                        end,
                        pivot,
                    } => {
                        let s = eval_ramp(self.read_derived_source(source), from, to, start, end);
                        let tx = pivot[0] * (1.0 - s);
                        let ty = pivot[1] * (1.0 - s);
                        sk::Matrix::new_all(s, 0.0, tx, 0.0, s, ty, 0.0, 0.0, 1.0)
                    }
                    ScrollTransformSpec::Rotate {
                        source,
                        from_deg,
                        to_deg,
                        start,
                        end,
                        pivot,
                    } => {
                        let deg = eval_ramp(
                            self.read_derived_source(source),
                            from_deg,
                            to_deg,
                            start,
                            end,
                        );
                        let (sin, cos) = deg.to_radians().sin_cos();
                        let tx = pivot[0] * (1.0 - cos) + pivot[1] * sin;
                        let ty = pivot[1] * (1.0 - cos) - pivot[0] * sin;
                        sk::Matrix::new_all(cos, -sin, tx, sin, cos, ty, 0.0, 0.0, 1.0)
                    }
                };
                engine.set_slot(slot, mat)?;
            }
        }
        Ok(())
    }

    fn sync_pull_slots(&mut self, engine: &mut UiEngine) -> Result<(), EngineError> {
        if let Some(cfg) = self.pull_config {
            engine.set_slot(cfg.offset_slot, self.pull.offset)?;
            engine.set_slot(cfg.progress_slot, self.pull.progress)?;
            engine.set_slot(cfg.armed_slot, if self.pull.armed { 1.0 } else { 0.0 })?;
        }
        self.pull.slots_dirty = false;
        Ok(())
    }

    fn sync_pull_derived_slots(&self, engine: &mut UiEngine) -> Result<(), EngineError> {
        for entry in &self.derived {
            if entry.is_pull_dependent() {
                self.sync_derived_entry(engine, entry)?;
            }
        }
        Ok(())
    }

    fn sync_derived_slots(&self, engine: &mut UiEngine) -> Result<(), EngineError> {
        for entry in &self.derived {
            self.sync_derived_entry(engine, entry)?;
        }
        Ok(())
    }

    fn sync_all_slots(&mut self, engine: &mut UiEngine) -> Result<(), EngineError> {
        engine.set_slot(self.slot, self.state.offset())?;
        self.slot_synced = true;
        if self.pull.slots_dirty {
            self.sync_pull_slots(engine)?;
        }
        self.sync_derived_slots(engine)?;
        Ok(())
    }

    fn reset_pull_state(&mut self, engine: &mut UiEngine) -> Result<bool, EngineError> {
        let was_visible =
            self.pull.pulling || self.pull.engaged || self.pull.armed || self.pull.offset > 0.0;
        self.pull = PullRuntimeState::default();
        if self.pull_config.is_some() {
            self.sync_pull_slots(engine)?;
        }
        if !self.derived.is_empty() {
            self.sync_pull_derived_slots(engine)?;
        }
        Ok(was_visible)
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
            pull_active: self.pull.pulling,
            pull_engaged: self.pull.engaged,
            pull_armed: self.pull.armed,
            pull_offset: self.pull.offset,
            pull_enabled: self.pull_config.is_some() && self.pull_enabled,
        }
    }

    fn exceeds_threshold(&self, offset: [f32; 2]) -> bool {
        if self.event_threshold.is_infinite() {
            return false;
        }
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
        if self.event_threshold.is_infinite() {
            return false;
        }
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
        self.queue_event_with_pull(id, reason, active, settled, force, false);
    }

    fn queue_event_with_pull(
        &mut self,
        id: u32,
        reason: ScrollChangeReason,
        active: bool,
        settled: bool,
        force: bool,
        pull_triggered: bool,
    ) {
        if !self.subscribed {
            return;
        }
        let offset = self.state.offset();
        let viewport = self.state.viewport_size();
        let content = self.state.content_size();
        let max_offset = self.state.max_offset();
        let bounds = (viewport, content);

        if !force && !settled && !pull_triggered {
            let bounds_changed = self.last_emitted_bounds != Some(bounds);
            if !bounds_changed && !self.exceeds_threshold(offset) && !self.reached_boundary(offset)
            {
                return;
            }
        }

        let prev = self.pending_event;
        let merged_settled = if active {
            false
        } else {
            settled || prev.is_some_and(|p| p.settled)
        };
        let merged_triggered = pull_triggered || prev.is_some_and(|p| p.pull_triggered);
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
            pull_active: self.pull.pulling,
            pull_engaged: self.pull.engaged,
            pull_armed: self.pull.armed,
            pull_triggered: merged_triggered,
            pull_offset: self.pull.offset,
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
            pull_config: None,
            pull_enabled: false,
            pull: PullRuntimeState::default(),
            derived: Vec::new(),
            next_derived_id: 1,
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
    /// intermediate throttling `threshold` (in logical pixels; `+f32::INFINITY` suppresses all
    /// continuous intermediate offset notifications while still delivering settled, bounds,
    /// discrete, and pull-edge events).
    ///
    /// When bounds are already known or the slot has already been synchronized, immediately queues
    /// a settled initial state synchronization event.
    pub fn subscribe(&mut self, id: u32, threshold: f32) -> Result<(), ScrollStoreError> {
        if threshold.is_nan() || threshold < 0.0 {
            return Err(ScrollStoreError::Scroll(ScrollError::InvalidConfig(
                "event threshold must be non-negative (or +infinity)",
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

    /// Updates the non-settled per-axis displacement throttling threshold (in logical pixels,
    /// or `+f32::INFINITY` for discrete/settled/edge-only delivery) for controller `id`.
    pub fn set_event_threshold(&mut self, id: u32, threshold: f32) -> Result<(), ScrollStoreError> {
        if threshold.is_nan() || threshold < 0.0 {
            return Err(ScrollStoreError::Scroll(ScrollError::InvalidConfig(
                "event threshold must be non-negative (or +infinity)",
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
        binding.sync_all_slots(engine)?;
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
        let _ = binding.reset_pull_state(engine)?;
        binding.sync_all_slots(engine)?;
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
        let _ = binding.reset_pull_state(engine)?;
        binding.sync_all_slots(engine)?;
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
                binding.sync_all_slots(engine)?;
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
                binding.sync_all_slots(engine)?;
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
    ///
    /// When an active top overscroll pull was engaged, transitions pull to released (untriggered)
    /// while preserving visual pull offset/progress so the host can animate a smooth retract
    /// before calling [`Self::reset_pull`].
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
        let was_pull_engaged = binding.pull.pulling || binding.pull.engaged || binding.pull.armed;
        binding.pending_offset = None;
        binding.has_driven_target = false;
        binding.restored_initial = false;
        binding.state.cancel();
        binding.target_offset = binding.state.offset();
        if was_pull_engaged {
            binding.pull.candidate = false;
            binding.pull.pulling = false;
            binding.pull.engaged = false;
            binding.pull.armed = false;
            binding.pull.dy = 0.0;
            binding.pull.slots_dirty = false;
        } else {
            let _ = binding.reset_pull_state(engine)?;
        }
        binding.sync_all_slots(engine)?;
        binding.queue_event_with_pull(id, reason, false, true, true, false);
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
        let _ = binding.reset_pull_state(engine)?;
        binding.sync_all_slots(engine)?;
        binding.queue_event(id, ScrollChangeReason::Wheel, false, true, true);
        Ok(res)
    }

    /// Configures or removes the optional generic top overscroll pull recognizer on controller `id`.
    ///
    /// Atomically validates controller existence, numeric parameters, and all target slot handles
    /// BEFORE performing any mutation. When replacing or removing an existing pull config, resets
    /// the previously bound output slots to `0.0` before committing the new configuration.
    pub fn set_pull_config(
        &mut self,
        id: u32,
        engine: &mut UiEngine,
        config: Option<PullOverscrollConfig>,
    ) -> Result<(), ScrollStoreError> {
        if !self.bindings.contains_key(&id) {
            return Err(ScrollStoreError::UnknownId(id));
        }
        if let Some(cfg) = config {
            cfg.validate()?;
            // Validate all three target slots exist before mutating any state or slot values.
            let _ = engine.get_slot(cfg.offset_slot)?;
            let _ = engine.get_slot(cfg.progress_slot)?;
            let _ = engine.get_slot(cfg.armed_slot)?;
        }
        let binding = self
            .bindings
            .get_mut(&id)
            .ok_or(ScrollStoreError::UnknownId(id))?;
        let prev_cfg = binding.pull_config;
        let was_visible = binding.pull.pulling
            || binding.pull.engaged
            || binding.pull.armed
            || binding.pull.offset > 0.0;
        if let Some(old) = prev_cfg {
            // Reset previously bound output slots so hot-swapping or removing pull never leaves
            // stale non-zero visual values behind.
            let _ = engine.set_slot(old.offset_slot, 0.0);
            let _ = engine.set_slot(old.progress_slot, 0.0);
            let _ = engine.set_slot(old.armed_slot, 0.0);
        }
        if let Some(cfg) = config {
            engine.set_slot(cfg.offset_slot, 0.0)?;
            engine.set_slot(cfg.progress_slot, 0.0)?;
            engine.set_slot(cfg.armed_slot, 0.0)?;
        }
        binding.pull_config = config;
        binding.pull_enabled = config.is_some();
        binding.pull = PullRuntimeState::default();
        if !binding.derived.is_empty() {
            let _ = binding.sync_pull_derived_slots(engine);
        }
        if was_visible {
            let active = binding.is_active();
            binding.queue_event(id, ScrollChangeReason::Drag, active, !active, true);
        }
        Ok(())
    }

    /// Enables or disables top overscroll pull recognition on controller `id` at runtime.
    ///
    /// Disabling while a pull is active cancels the pull immediately, resets pull slots to `0.0`,
    /// and emits a pull-exit state event.
    pub fn set_pull_enabled(
        &mut self,
        id: u32,
        engine: &mut UiEngine,
        enabled: bool,
    ) -> Result<(), ScrollStoreError> {
        let binding = self
            .bindings
            .get_mut(&id)
            .ok_or(ScrollStoreError::UnknownId(id))?;
        binding.pull_enabled = enabled;
        if !enabled {
            let was_pulling = binding.pull.pulling || binding.pull.engaged || binding.pull.armed;
            let _ = binding.reset_pull_state(engine)?;
            if was_pulling {
                let active = binding.is_active();
                binding.queue_event(id, ScrollChangeReason::Drag, active, !active, true);
            }
        }
        Ok(())
    }

    /// Explicitly resets pull overscroll visual offset/progress/armed slots back to `0.0` (for
    /// example after a host retract animation completes). No-ops while an active pull drag
    /// gesture is still in progress so stale retract completions never abort a live drag.
    pub fn reset_pull(&mut self, id: u32, engine: &mut UiEngine) -> Result<(), ScrollStoreError> {
        let binding = self
            .bindings
            .get_mut(&id)
            .ok_or(ScrollStoreError::UnknownId(id))?;
        if binding.state.is_dragging() && binding.pull.candidate {
            return Ok(());
        }
        let _ = binding.reset_pull_state(engine)?;
        Ok(())
    }

    /// Binds a 120Hz sticky translation `Slot<skia_safe::Matrix>` to controller `id` along `axis`
    /// starting at `threshold`. Immediately synchronizes the target slot and returns a binding ID.
    pub fn bind_sticky_transform(
        &mut self,
        id: u32,
        engine: &mut UiEngine,
        slot: Slot<sk::Matrix>,
        axis: ScrollAxis,
        threshold: f32,
    ) -> Result<u32, ScrollStoreError> {
        self.bind_scroll_transform(
            id,
            engine,
            slot,
            ScrollTransformSpec::Sticky { axis, threshold },
        )
    }

    /// Atomically updates the threshold of an existing sticky transform binding and re-synchronizes
    /// its slot. Leaves internal state untouched if slot synchronization fails.
    pub fn update_sticky_transform(
        &mut self,
        id: u32,
        binding_id: u32,
        engine: &mut UiEngine,
        threshold: f32,
    ) -> Result<(), ScrollStoreError> {
        if !threshold.is_finite() {
            return Err(ScrollStoreError::Scroll(ScrollError::InvalidConfig(
                "sticky threshold must be finite",
            )));
        }
        let binding = self
            .bindings
            .get_mut(&id)
            .ok_or(ScrollStoreError::UnknownId(id))?;
        let Some(pos) = binding.derived.iter().position(|e| e.id == binding_id) else {
            return Err(ScrollStoreError::UnknownId(binding_id));
        };
        let candidate = match binding.derived[pos].kind {
            DerivedBindingKind::Transform {
                slot,
                spec: ScrollTransformSpec::Sticky { axis, .. },
            } => DerivedBindingEntry {
                id: binding_id,
                kind: DerivedBindingKind::Transform {
                    slot,
                    spec: ScrollTransformSpec::Sticky { axis, threshold },
                },
            },
            _ => {
                return Err(ScrollStoreError::Scroll(ScrollError::InvalidConfig(
                    "derived binding is not a sticky transform",
                )));
            }
        };
        binding.sync_derived_entry(engine, &candidate)?;
        binding.derived[pos] = candidate;
        Ok(())
    }

    /// Binds a 120Hz clamped linear scalar ramp `Slot<f32>` to controller `id` mapping
    /// `source` over `[start, end]` into `[from, to]`. Immediately synchronizes the target slot.
    #[allow(clippy::too_many_arguments)]
    pub fn bind_scroll_ramp(
        &mut self,
        id: u32,
        engine: &mut UiEngine,
        slot: Slot<f32>,
        source: ScrollDerivedSource,
        from: f32,
        to: f32,
        start: f32,
        end: f32,
    ) -> Result<u32, ScrollStoreError> {
        validate_ramp(from, to, start, end)?;
        let binding = self
            .bindings
            .get_mut(&id)
            .ok_or(ScrollStoreError::UnknownId(id))?;
        let bid = binding.next_derived_id;
        let next_bid = bid
            .checked_add(1)
            .ok_or(ScrollStoreError::IdSpaceExhausted)?;
        let entry = DerivedBindingEntry {
            id: bid,
            kind: DerivedBindingKind::Ramp {
                slot,
                source,
                from,
                to,
                start,
                end,
            },
        };
        binding.sync_derived_entry(engine, &entry)?;
        binding.next_derived_id = next_bid;
        binding.derived.push(entry);
        Ok(bid)
    }

    /// Atomically updates an existing scalar ramp binding's range and immediately re-synchronizes
    /// its slot. Leaves internal state untouched if slot synchronization fails.
    #[allow(clippy::too_many_arguments)]
    pub fn update_scroll_ramp(
        &mut self,
        id: u32,
        binding_id: u32,
        engine: &mut UiEngine,
        from: f32,
        to: f32,
        start: f32,
        end: f32,
    ) -> Result<(), ScrollStoreError> {
        validate_ramp(from, to, start, end)?;
        let binding = self
            .bindings
            .get_mut(&id)
            .ok_or(ScrollStoreError::UnknownId(id))?;
        let Some(pos) = binding.derived.iter().position(|e| e.id == binding_id) else {
            return Err(ScrollStoreError::UnknownId(binding_id));
        };
        let candidate = match binding.derived[pos].kind {
            DerivedBindingKind::Ramp { slot, source, .. } => DerivedBindingEntry {
                id: binding_id,
                kind: DerivedBindingKind::Ramp {
                    slot,
                    source,
                    from,
                    to,
                    start,
                    end,
                },
            },
            _ => {
                return Err(ScrollStoreError::Scroll(ScrollError::InvalidConfig(
                    "derived binding is not a scalar ramp",
                )));
            }
        };
        binding.sync_derived_entry(engine, &candidate)?;
        binding.derived[pos] = candidate;
        Ok(())
    }

    /// Binds a 120Hz derived affine transform `Slot<skia_safe::Matrix>` to controller `id`.
    /// Immediately synchronizes the target slot and returns a binding ID.
    pub fn bind_scroll_transform(
        &mut self,
        id: u32,
        engine: &mut UiEngine,
        slot: Slot<sk::Matrix>,
        spec: ScrollTransformSpec,
    ) -> Result<u32, ScrollStoreError> {
        validate_transform_spec(spec)?;
        let binding = self
            .bindings
            .get_mut(&id)
            .ok_or(ScrollStoreError::UnknownId(id))?;
        let bid = binding.next_derived_id;
        let next_bid = bid
            .checked_add(1)
            .ok_or(ScrollStoreError::IdSpaceExhausted)?;
        let entry = DerivedBindingEntry {
            id: bid,
            kind: DerivedBindingKind::Transform { slot, spec },
        };
        binding.sync_derived_entry(engine, &entry)?;
        binding.next_derived_id = next_bid;
        binding.derived.push(entry);
        Ok(bid)
    }

    /// Removes a previously registered derived binding from controller `id`.
    pub fn unbind_derived(&mut self, id: u32, binding_id: u32) -> Result<(), ScrollStoreError> {
        let binding = self
            .bindings
            .get_mut(&id)
            .ok_or(ScrollStoreError::UnknownId(id))?;
        let Some(pos) = binding.derived.iter().position(|e| e.id == binding_id) else {
            return Err(ScrollStoreError::UnknownId(binding_id));
        };
        binding.derived.swap_remove(pos);
        Ok(())
    }

    /// Begins a pointer/touch drag gesture on controller `id`.
    pub fn begin_drag(&mut self, id: u32) -> Result<(), ScrollError> {
        self.begin_drag_with_edge(id, false)
    }

    /// Begins a pointer/touch drag gesture on controller `id` with an explicit top-edge block flag.
    ///
    /// Top overscroll pull recognition activates strictly when `edge_top_blocked == false`,
    /// pull recognition is configured and enabled, vertical scrolling is allowed, and the scroll
    /// controller is completely idle (`state.is_idle()`) at the top (`state.offset()[1] <= 0.0`)
    /// prior to starting the drag.
    pub fn begin_drag_with_edge(
        &mut self,
        id: u32,
        edge_top_blocked: bool,
    ) -> Result<(), ScrollError> {
        let binding = self
            .bindings
            .get_mut(&id)
            .ok_or(ScrollError::InvalidConfig("unknown scroll controller id"))?;
        binding.pending_offset = None;
        binding.has_driven_target = false;
        binding.restored_initial = false;
        let can_pull = binding.pull_config.is_some()
            && binding.pull_enabled
            && !edge_top_blocked
            && binding.state.config().axes.allows_y()
            && binding.state.is_idle()
            && binding.state.offset()[1] <= 0.0;
        let had_stale_pull = binding.pull.offset > 0.0
            || binding.pull.progress > 0.0
            || binding.pull.pulling
            || binding.pull.engaged
            || binding.pull.armed;
        binding.pull = PullRuntimeState {
            candidate: can_pull,
            dy: 0.0,
            offset: 0.0,
            progress: 0.0,
            pulling: false,
            engaged: false,
            armed: false,
            slots_dirty: can_pull || had_stale_pull,
        };
        binding.state.begin_drag();
        binding.target_offset = binding.state.offset();
        Ok(())
    }

    /// Applies an incremental drag delta (`scroll_delta = -pointer_delta`) over `dt` seconds to
    /// controller `id` and synchronizes its `Slot<[f32; 2]>` (plus any pull and derived slots)
    /// immediately.
    pub fn drag_by(
        &mut self,
        id: u32,
        engine: &mut UiEngine,
        delta: [f32; 2],
        dt: f32,
    ) -> Result<[f32; 2], ScrollError> {
        if !delta[0].is_finite() || !delta[1].is_finite() {
            return Err(ScrollError::InvalidDelta("drag delta must be finite"));
        }
        let binding = self
            .bindings
            .get_mut(&id)
            .ok_or(ScrollError::InvalidConfig("unknown scroll controller id"))?;
        let bounds_outcome = sync_binding_layout_bounds(binding, engine);
        let mut effective_delta = delta;
        let mut pull_edge_event = false;

        if binding.pull.candidate
            && let Some(cfg) = binding.pull_config
        {
            let at_top = binding.state.offset()[1] <= 0.0;
            if at_top && binding.pull_enabled {
                let prev_pulling = binding.pull.pulling;
                let prev_engaged = binding.pull.engaged;
                let prev_armed = binding.pull.armed;
                let next_dy = binding.pull.dy - delta[1];
                if next_dy > 0.0 {
                    binding.pull.dy = next_dy;
                    let next_offset = if next_dy <= cfg.deadzone {
                        0.0
                    } else {
                        ((next_dy - cfg.deadzone) * cfg.resistance).clamp(0.0, cfg.max_offset)
                    };
                    let next_armed = next_dy >= cfg.trigger_distance
                        || (prev_armed && next_dy > cfg.cancel_distance);
                    let next_progress = (next_offset / cfg.progress_distance).clamp(0.0, 1.0);
                    let next_pulling = next_offset > 0.0;
                    let next_engaged = prev_engaged || next_pulling;
                    binding.pull.offset = next_offset;
                    binding.pull.progress = next_progress;
                    binding.pull.pulling = next_pulling;
                    binding.pull.engaged = next_engaged;
                    binding.pull.armed = next_armed;
                    binding.pull.slots_dirty = true;
                    effective_delta[1] = 0.0;
                    if next_pulling != prev_pulling
                        || next_engaged != prev_engaged
                        || next_armed != prev_armed
                    {
                        pull_edge_event = true;
                    }
                } else {
                    let remainder_y = -next_dy;
                    binding.pull = PullRuntimeState {
                        slots_dirty: true,
                        ..PullRuntimeState::default()
                    };
                    effective_delta[1] = remainder_y;
                    if prev_pulling || prev_engaged || prev_armed {
                        pull_edge_event = true;
                    }
                }
            } else {
                let prev_pulling = binding.pull.pulling;
                let prev_engaged = binding.pull.engaged;
                let prev_armed = binding.pull.armed;
                binding.pull = PullRuntimeState {
                    slots_dirty: true,
                    ..PullRuntimeState::default()
                };
                if prev_pulling || prev_engaged || prev_armed {
                    pull_edge_event = true;
                }
            }
        }

        let offset = binding.state.drag_by(effective_delta, dt)?;
        binding.has_driven_target = false;
        binding.restored_initial = false;
        binding.target_offset = offset;
        binding.sync_all_slots(engine)?;
        binding.queue_event(
            id,
            ScrollChangeReason::Drag,
            true,
            false,
            bounds_outcome.bounds_changed || pull_edge_event,
        );
        Ok(offset)
    }

    /// Ends the active drag gesture on controller `id`, engaging its configured inertia / snap /
    /// overscroll-return physics and emitting a single-shot `pull_triggered` edge event if an
    /// active pull was released while armed past `cancel_distance`.
    pub fn end_drag(&mut self, id: u32) -> Result<(), ScrollError> {
        let binding = self
            .bindings
            .get_mut(&id)
            .ok_or(ScrollError::InvalidConfig("unknown scroll controller id"))?;
        let mut pull_triggered = false;
        let mut pull_released = false;
        if binding.pull.candidate
            && let Some(cfg) = binding.pull_config
        {
            let at_top = binding.state.offset()[1] <= 0.0;
            pull_released = binding.pull.pulling || binding.pull.engaged || binding.pull.armed;
            pull_triggered =
                at_top && binding.pull.armed && binding.pull.dy > cfg.cancel_distance;
            binding.pull.candidate = false;
            binding.pull.pulling = false;
            binding.pull.engaged = false;
            binding.pull.armed = false;
            binding.pull.dy = 0.0;
        }
        binding.state.end_drag()?;
        binding.has_driven_target = false;
        binding.target_offset = binding.state.offset();
        if !binding.state.is_animating() || pull_released || pull_triggered {
            let animating = binding.state.is_animating();
            binding.queue_event_with_pull(
                id,
                ScrollChangeReason::Drag,
                animating,
                !animating,
                true,
                pull_triggered,
            );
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

    #[test]
    fn derived_sticky_transform_ramp_and_affine_bindings_sync_at_120hz() {
        let mut engine = UiEngine::new();
        let vp = ViewportId(0);
        let _root = engine
            .create_viewport(vp, sk::Size::new(400.0, 600.0), 1.0, taffy::Style::default())
            .expect("viewport");
        let scroll_slot = engine.create_slot([0.0f32, 0.0]);
        let sticky_slot = engine.create_slot(sk::Matrix::new_identity());
        let ramp_slot = engine.create_slot(16.0f32);
        let fade_slot = engine.create_slot(0.0f32);
        let rotate_slot = engine.create_slot(sk::Matrix::new_identity());

        let mut store = ScrollStore::new();
        let id = store
            .create(
                &mut engine,
                scroll_slot,
                ScrollConfig::default(),
                None,
                false,
                None,
            )
            .expect("create");
        store
            .set_bounds(id, &mut engine, [400.0, 600.0], [400.0, 2400.0])
            .expect("bounds");

        // Sticky bar pins at Y >= 180; sheet radius ramps 16 -> 0 across [160, 180]; top fade 0 -> 1 across [0, 16].
        let sticky_bid = store
            .bind_sticky_transform(id, &mut engine, sticky_slot, ScrollAxis::Y, 180.0)
            .expect("bind sticky");
        let ramp_bid = store
            .bind_scroll_ramp(
                id,
                &mut engine,
                ramp_slot,
                ScrollDerivedSource::OffsetY,
                16.0,
                0.0,
                160.0,
                180.0,
            )
            .expect("bind ramp");
        let fade_bid = store
            .bind_scroll_ramp(
                id,
                &mut engine,
                fade_slot,
                ScrollDerivedSource::OffsetY,
                0.0,
                1.0,
                0.0,
                16.0,
            )
            .expect("bind fade");
        let rot_bid = store
            .bind_scroll_transform(
                id,
                &mut engine,
                rotate_slot,
                ScrollTransformSpec::Rotate {
                    source: ScrollDerivedSource::OffsetY,
                    from_deg: 0.0,
                    to_deg: 180.0,
                    start: 0.0,
                    end: 180.0,
                    pivot: [9.0, 9.0],
                },
            )
            .expect("bind rotate");

        // Initial values at offset y = 0.
        assert_eq!(*engine.get_slot(sticky_slot).unwrap(), sk::Matrix::new_identity());
        assert!((*engine.get_slot(ramp_slot).unwrap() - 16.0).abs() < 1e-4);
        assert!((*engine.get_slot(fade_slot).unwrap() - 0.0).abs() < 1e-4);

        // Scroll to y = 170 (halfway through radius ramp, before sticky threshold).
        store.scroll_to(id, &mut engine, [0.0, 170.0]).unwrap();
        assert_eq!(*engine.get_slot(sticky_slot).unwrap(), sk::Matrix::new_identity());
        assert!((*engine.get_slot(ramp_slot).unwrap() - 8.0).abs() < 1e-4);
        assert!((*engine.get_slot(fade_slot).unwrap() - 1.0).abs() < 1e-4);

        // Scroll to y = 300 (past sticky threshold -> translate Y by +120, radius -> 0).
        store.scroll_to(id, &mut engine, [0.0, 300.0]).unwrap();
        assert_eq!(
            *engine.get_slot(sticky_slot).unwrap(),
            sk::Matrix::translate((0.0, 120.0))
        );
        assert!((*engine.get_slot(ramp_slot).unwrap() - 0.0).abs() < 1e-4);
        let rot_mat = *engine.get_slot(rotate_slot).unwrap();
        // 180 degrees around (9, 9) maps (0, 0) -> (18, 18).
        let mapped = rot_mat.map_point((0.0, 0.0));
        assert!((mapped.x - 18.0).abs() < 1e-3 && (mapped.y - 18.0).abs() < 1e-3);

        // Update threshold & ramp dynamically.
        store
            .update_sticky_transform(id, sticky_bid, &mut engine, 220.0)
            .unwrap();
        assert_eq!(
            *engine.get_slot(sticky_slot).unwrap(),
            sk::Matrix::translate((0.0, 80.0))
        );
        store
            .update_scroll_ramp(id, ramp_bid, &mut engine, 20.0, 0.0, 200.0, 220.0)
            .unwrap();
        assert!((*engine.get_slot(ramp_slot).unwrap() - 0.0).abs() < 1e-4);

        // Animate back to y = 210 via step_all and verify 120Hz derived sync.
        store
            .animate_to(id, &mut engine, [0.0, 210.0], 260.0, 28.0)
            .unwrap();
        for _ in 0..240 {
            if !store.step_all(&mut engine, 1.0 / 120.0).unwrap() {
                break;
            }
        }
        assert_eq!(*engine.get_slot(sticky_slot).unwrap(), sk::Matrix::new_identity());
        assert!((*engine.get_slot(ramp_slot).unwrap() - 10.0).abs() < 0.2);

        // Unbind stops further updates.
        store.unbind_derived(id, sticky_bid).unwrap();
        store.unbind_derived(id, ramp_bid).unwrap();
        store.unbind_derived(id, fade_bid).unwrap();
        store.unbind_derived(id, rot_bid).unwrap();
        store.scroll_to(id, &mut engine, [0.0, 500.0]).unwrap();
        assert_eq!(*engine.get_slot(sticky_slot).unwrap(), sk::Matrix::new_identity());
    }

    #[test]
    fn pull_overscroll_recognizer_physics_hysteresis_handoff_and_gates() {
        let mut engine = UiEngine::new();
        let vp = ViewportId(0);
        let _root = engine
            .create_viewport(vp, sk::Size::new(400.0, 600.0), 1.0, taffy::Style::default())
            .expect("viewport");
        let scroll_slot = engine.create_slot([0.0f32, 0.0]);
        let offset_slot = engine.create_slot(0.0f32);
        let progress_slot = engine.create_slot(0.0f32);
        let armed_slot = engine.create_slot(0.0f32);
        let pull_vis_slot = engine.create_slot(0.0f32);

        let mut store = ScrollStore::new();
        let cfg = ScrollConfig {
            axes: ScrollAxes::Vertical,
            overscroll: OverscrollBehavior::Clamp,
            physics: ScrollPhysics::Inertia {
                deceleration: 4.0,
                min_velocity: 10.0,
            },
        };
        let id = store
            .create(&mut engine, scroll_slot, cfg, None, false, None)
            .expect("create");
        store
            .set_bounds(id, &mut engine, [400.0, 600.0], [400.0, 2400.0])
            .expect("bounds");
        store
            .set_pull_config(
                id,
                &mut engine,
                Some(PullOverscrollConfig {
                    deadzone: 12.0,
                    trigger_distance: 120.0,
                    cancel_distance: 90.0,
                    resistance: 0.45,
                    max_offset: 84.0,
                    progress_distance: DEFAULT_PULL_PROGRESS_DISTANCE,
                    offset_slot,
                    progress_slot,
                    armed_slot,
                }),
            )
            .expect("set_pull_config");
        store
            .bind_scroll_ramp(
                id,
                &mut engine,
                pull_vis_slot,
                ScrollDerivedSource::PullProgress,
                0.0,
                1.0,
                0.0,
                1.0 / 3.0,
            )
            .expect("bind pull vis ramp");
        store.subscribe(id, 16.0).expect("subscribe");
        let _ = store.drain_events();

        // 1. Edge-blocked drag must NEVER activate pull.
        store.begin_drag_with_edge(id, true).unwrap();
        store
            .drag_by(id, &mut engine, [0.0, -180.0], 1.0 / 60.0)
            .unwrap();
        assert_eq!(*engine.get_slot(offset_slot).unwrap(), 0.0);
        assert_eq!(*engine.get_slot(armed_slot).unwrap(), 0.0);
        store.end_drag(id).unwrap();
        for ev in store.drain_events() {
            assert!(!ev.pull_triggered);
            assert!(!ev.pull_active);
        }

        // 2. Pull through deadzone -> visible -> armed -> release triggers once with zero mid-drag spam.
        store.begin_drag_with_edge(id, false).unwrap();
        // Within deadzone (10dp <= 12dp): offset stays 0, zero events.
        let off0 = store
            .drag_by(id, &mut engine, [0.0, -10.0], 1.0 / 60.0)
            .unwrap();
        assert_eq!(off0, [0.0, 0.0]);
        assert_eq!(*engine.get_slot(offset_slot).unwrap(), 0.0);
        assert!(store.drain_events().is_empty());

        // Cross deadzone (dy = 32dp -> offset = 20 * 0.45 = 9.0): emits 1 enter event.
        store
            .drag_by(id, &mut engine, [0.0, -22.0], 1.0 / 60.0)
            .unwrap();
        assert!((*engine.get_slot(offset_slot).unwrap() - 9.0).abs() < 1e-4);
        assert!((*engine.get_slot(progress_slot).unwrap() - (9.0 / 54.0)).abs() < 1e-4);
        assert!((*engine.get_slot(pull_vis_slot).unwrap() - 0.5).abs() < 1e-4);
        let enter_events = store.drain_events();
        assert_eq!(enter_events.len(), 1);
        assert!(enter_events[0].pull_active);
        assert!(!enter_events[0].pull_armed);

        // Mid-drag increments below trigger (dy = 72dp, 110dp): ZERO JS events, slots update at 120Hz.
        store
            .drag_by(id, &mut engine, [0.0, -40.0], 1.0 / 60.0)
            .unwrap();
        store
            .drag_by(id, &mut engine, [0.0, -38.0], 1.0 / 60.0)
            .unwrap();
        assert!(store.drain_events().is_empty());
        assert!((*engine.get_slot(offset_slot).unwrap() - (98.0 * 0.45)).abs() < 1e-3);
        assert_eq!(store.offset(id).unwrap(), [0.0, 0.0]);

        // Cross trigger (dy = 120dp -> armed = true): emits 1 armed event.
        store
            .drag_by(id, &mut engine, [0.0, -10.0], 1.0 / 60.0)
            .unwrap();
        assert_eq!(*engine.get_slot(armed_slot).unwrap(), 1.0);
        let arm_events = store.drain_events();
        assert_eq!(arm_events.len(), 1);
        assert!(arm_events[0].pull_active && arm_events[0].pull_armed);

        // Continue pulling to 180dp: ZERO JS events, offset = ((180-12)*0.45) = 75.6, progress = 1.0.
        store
            .drag_by(id, &mut engine, [0.0, -60.0], 1.0 / 60.0)
            .unwrap();
        assert!(store.drain_events().is_empty());
        assert!((*engine.get_slot(offset_slot).unwrap() - 75.6).abs() < 1e-3);
        assert!((*engine.get_slot(progress_slot).unwrap() - 1.0).abs() < 1e-4);

        // Release while armed: emits single-shot pull_triggered = true and preserves release offset for retract.
        store.end_drag(id).unwrap();
        let rel_events = store.drain_events();
        assert_eq!(rel_events.len(), 1);
        assert!(!rel_events[0].pull_active);
        assert!(rel_events[0].pull_triggered);
        assert!((rel_events[0].pull_offset - 75.6).abs() < 1e-3);

        // 3. Hysteresis & seamless handoff past origin.
        store.begin_drag_with_edge(id, false).unwrap();
        store
            .drag_by(id, &mut engine, [0.0, -130.0], 1.0 / 60.0)
            .unwrap();
        let _ = store.drain_events();
        // Pull back to dy = 95 (> 90 cancel): remains armed, zero events.
        store
            .drag_by(id, &mut engine, [0.0, 35.0], 1.0 / 60.0)
            .unwrap();
        assert_eq!(*engine.get_slot(armed_slot).unwrap(), 1.0);
        assert!(store.drain_events().is_empty());
        // Pull back to dy = 90 (<= 90 cancel): disarms, emits 1 event.
        store
            .drag_by(id, &mut engine, [0.0, 5.0], 1.0 / 60.0)
            .unwrap();
        assert_eq!(*engine.get_slot(armed_slot).unwrap(), 0.0);
        let disarm_events = store.drain_events();
        assert_eq!(disarm_events.len(), 1);
        assert!(disarm_events[0].pull_active && !disarm_events[0].pull_armed);
        // Push up 120dp (90 retracts to 0, 30dp seamlessly handed to list scroll).
        let after_handoff = store
            .drag_by(id, &mut engine, [0.0, 120.0], 1.0 / 60.0)
            .unwrap();
        assert!((after_handoff[1] - 30.0).abs() < 1e-4);
        assert_eq!(*engine.get_slot(offset_slot).unwrap(), 0.0);
        assert_eq!(*engine.get_slot(progress_slot).unwrap(), 0.0);
        store.end_drag(id).unwrap();
        for ev in store.drain_events() {
            assert!(!ev.pull_triggered);
        }

        // 4. Catching in-flight animate_to back to top must NOT arm pull.
        store.scroll_to(id, &mut engine, [0.0, 200.0]).unwrap();
        store
            .animate_to(id, &mut engine, [0.0, 0.0], 260.0, 28.0)
            .unwrap();
        let _ = store.drain_events();
        store.begin_drag_with_edge(id, false).unwrap();
        store
            .drag_by(id, &mut engine, [0.0, -180.0], 1.0 / 60.0)
            .unwrap();
        assert_eq!(*engine.get_slot(offset_slot).unwrap(), 0.0);
        store.end_drag(id).unwrap();
        for ev in store.drain_events() {
            assert!(!ev.pull_triggered);
        }

        // 5. set_pull_enabled(false) disables pull and cancels an active pull.
        store.scroll_to(id, &mut engine, [0.0, 0.0]).unwrap();
        store.set_pull_enabled(id, &mut engine, false).unwrap();
        store.begin_drag_with_edge(id, false).unwrap();
        store
            .drag_by(id, &mut engine, [0.0, -180.0], 1.0 / 60.0)
            .unwrap();
        assert_eq!(*engine.get_slot(offset_slot).unwrap(), 0.0);
        store.end_drag(id).unwrap();
        for ev in store.drain_events() {
            assert!(!ev.pull_triggered);
        }
    }

    #[test]
    fn pull_config_and_derived_updates_are_atomic_and_support_deadzone_re_pull_cancel_and_remaining_ramp() {
        let mut engine = UiEngine::new();
        let vp = ViewportId(0);
        let _root = engine
            .create_viewport(vp, sk::Size::new(400.0, 600.0), 1.0, taffy::Style::default())
            .expect("viewport");
        let scroll_slot = engine.create_slot([0.0f32, 0.0]);
        let old_off = engine.create_slot(12.0f32);
        let old_prog = engine.create_slot(0.5f32);
        let old_arm = engine.create_slot(1.0f32);
        let new_off = engine.create_slot(9.0f32);
        let new_prog = engine.create_slot(0.25f32);
        let new_arm = engine.create_slot(1.0f32);
        let destroyed_slot = engine.create_slot(0.0f32);
        engine.destroy_slot(destroyed_slot).unwrap();

        let mut store = ScrollStore::new();
        let cfg = ScrollConfig {
            axes: ScrollAxes::Both,
            overscroll: OverscrollBehavior::Clamp,
            physics: ScrollPhysics::Inertia {
                deceleration: 3.0,
                min_velocity: 10.0,
            },
        };
        let id = store
            .create(&mut engine, scroll_slot, cfg, None, false, None)
            .expect("create");
        store
            .set_bounds(id, &mut engine, [400.0, 600.0], [1000.0, 2400.0])
            .expect("bounds");

        // 1. Unknown id leaves slots completely untouched.
        assert!(matches!(
            store.set_pull_config(
                999,
                &mut engine,
                Some(PullOverscrollConfig {
                    deadzone: 12.0,
                    trigger_distance: 120.0,
                    cancel_distance: 90.0,
                    resistance: 0.45,
                    max_offset: 84.0,
                    progress_distance: DEFAULT_PULL_PROGRESS_DISTANCE,
                    offset_slot: old_off,
                    progress_slot: old_prog,
                    armed_slot: old_arm,
                }),
            ),
            Err(ScrollStoreError::UnknownId(999))
        ));
        assert_eq!(*engine.get_slot(old_off).unwrap(), 12.0);
        assert_eq!(*engine.get_slot(old_prog).unwrap(), 0.5);
        assert_eq!(*engine.get_slot(old_arm).unwrap(), 1.0);

        // 2. Bind valid pull config, pull to non-zero, then reject invalid hot-swap with destroyed slot.
        let valid_old = PullOverscrollConfig {
            deadzone: 12.0,
            trigger_distance: 120.0,
            cancel_distance: 90.0,
            resistance: 0.45,
            max_offset: 84.0,
            progress_distance: DEFAULT_PULL_PROGRESS_DISTANCE,
            offset_slot: old_off,
            progress_slot: old_prog,
            armed_slot: old_arm,
        };
        store
            .set_pull_config(id, &mut engine, Some(valid_old))
            .unwrap();
        store.begin_drag_with_edge(id, false).unwrap();
        store
            .drag_by(id, &mut engine, [0.0, -140.0], 1.0 / 60.0)
            .unwrap();
        let active_val = *engine.get_slot(old_off).unwrap();
        assert!(active_val > 50.0);

        let bad_swap = PullOverscrollConfig {
            offset_slot: new_off,
            progress_slot: destroyed_slot,
            armed_slot: new_arm,
            ..valid_old
        };
        assert!(store.set_pull_config(id, &mut engine, Some(bad_swap)).is_err());
        // Neither old nor new slots were mutated on failed swap!
        assert_eq!(*engine.get_slot(old_off).unwrap(), active_val);
        assert_eq!(*engine.get_slot(new_off).unwrap(), 9.0);

        // 3. Valid hot-swap resets OLD output slots to 0.0 and zeroes NEW slots.
        let valid_new = PullOverscrollConfig {
            offset_slot: new_off,
            progress_slot: new_prog,
            armed_slot: new_arm,
            ..valid_old
        };
        store
            .set_pull_config(id, &mut engine, Some(valid_new))
            .unwrap();
        assert_eq!(*engine.get_slot(old_off).unwrap(), 0.0);
        assert_eq!(*engine.get_slot(old_prog).unwrap(), 0.0);
        assert_eq!(*engine.get_slot(old_arm).unwrap(), 0.0);
        assert_eq!(*engine.get_slot(new_off).unwrap(), 0.0);
        store.end_drag(id).unwrap();

        // 4. Deadzone push-back keeps pull_engaged=true and reset_pull() during drag is ignored;
        //    pulling back down to 130dp in the SAME gesture still arms and triggers!
        store.subscribe(id, f32::INFINITY).unwrap();
        let _ = store.drain_events();
        store.begin_drag_with_edge(id, false).unwrap();
        store
            .drag_by(id, &mut engine, [0.0, -60.0], 1.0 / 60.0)
            .unwrap();
        let enter_ev = store.drain_events();
        assert_eq!(enter_ev.len(), 1);
        assert!(enter_ev[0].pull_active && enter_ev[0].pull_engaged);
        // Push back into deadzone (dy = 6dp <= 12dp): offset=0, pull_active=false, pull_engaged=TRUE!
        store
            .drag_by(id, &mut engine, [0.0, 54.0], 1.0 / 60.0)
            .unwrap();
        assert_eq!(*engine.get_slot(new_off).unwrap(), 0.0);
        let dz_ev = store.drain_events();
        assert_eq!(dz_ev.len(), 1);
        assert!(!dz_ev[0].pull_active && dz_ev[0].pull_engaged);
        // Stale reset_pull during active drag must NOT kill candidate.
        store.reset_pull(id, &mut engine).unwrap();
        // Pull back down to dy = 136dp in SAME gesture -> arms and triggers on release!
        store
            .drag_by(id, &mut engine, [0.0, -130.0], 1.0 / 60.0)
            .unwrap();
        assert_eq!(*engine.get_slot(new_arm).unwrap(), 1.0);
        store.end_drag(id).unwrap();
        let rel = store.drain_events();
        assert!(rel.iter().any(|e| e.pull_triggered));
        store.reset_pull(id, &mut engine).unwrap();

        // 5. System cancel preserves visual pull offset for smooth retract instead of snapping to 0.
        store.begin_drag_with_edge(id, false).unwrap();
        store
            .drag_by(id, &mut engine, [0.0, -140.0], 1.0 / 60.0)
            .unwrap();
        let pulled_off = *engine.get_slot(new_off).unwrap();
        let _ = store.drain_events();
        store.cancel(id, &mut engine).unwrap();
        let cancel_ev = store.drain_events();
        assert_eq!(cancel_ev.len(), 1);
        assert!(!cancel_ev[0].pull_active && !cancel_ev[0].pull_engaged && !cancel_ev[0].pull_triggered);
        assert!((*engine.get_slot(new_off).unwrap() - pulled_off).abs() < 1e-4);
        store.reset_pull(id, &mut engine).unwrap();
        assert_eq!(*engine.get_slot(new_off).unwrap(), 0.0);

        // 6. Infinity threshold emits ZERO intermediate events across 60-frame inertia fling!
        let _ = store.drain_events();
        store.begin_drag_with_edge(id, true).unwrap();
        for _ in 0..4 {
            store
                .drag_by(id, &mut engine, [0.0, 40.0], 1.0 / 60.0)
                .unwrap();
        }
        store.end_drag(id).unwrap();
        assert!(store.drain_events().is_empty());
        let mut mid_events = 0usize;
        let mut settled_events = 0usize;
        for _ in 0..180 {
            let active = store.step_all(&mut engine, 1.0 / 60.0).unwrap();
            let evs = store.drain_events();
            if active {
                mid_events += evs.len();
            } else {
                settled_events += evs.len();
                break;
            }
        }
        assert_eq!(mid_events, 0, "Infinity threshold must emit 0 fling callbacks");
        assert_eq!(settled_events, 1, "Fling settle must emit final settled event");

        // 7. RemainingX ramp tracks right-edge distance automatically (0 when short or at right end).
        let rem_slot = engine.create_slot(0.0f32);
        let rem_bid = store
            .bind_scroll_ramp(
                id,
                &mut engine,
                rem_slot,
                ScrollDerivedSource::RemainingX,
                0.0,
                1.0,
                0.0,
                16.0,
            )
            .unwrap();
        // maxX = 600, offsetX = 0 -> remaining = 600 >= 16 -> 1.0
        assert!((*engine.get_slot(rem_slot).unwrap() - 1.0).abs() < 1e-4);
        store.scroll_to(id, &mut engine, [592.0, 0.0]).unwrap();
        assert!((*engine.get_slot(rem_slot).unwrap() - 0.5).abs() < 1e-4);
        store.scroll_to(id, &mut engine, [600.0, 0.0]).unwrap();
        assert!((*engine.get_slot(rem_slot).unwrap() - 0.0).abs() < 1e-4);

        // 8. Atomic derived update failure preserves prior internal binding state.
        engine.destroy_slot(rem_slot).unwrap();
        assert!(
            store
                .update_scroll_ramp(id, rem_bid, &mut engine, 0.0, 2.0, 0.0, 32.0)
                .is_err()
        );
        // Removing pull config resets new_off/new_prog/new_arm back to 0 cleanly even if an
        // unrelated derived slot was destroyed prior to unbind.
        store.set_pull_config(id, &mut engine, None).unwrap();
        assert_eq!(*engine.get_slot(new_off).unwrap(), 0.0);
        store.unbind_derived(id, rem_bid).unwrap();
    }
}
