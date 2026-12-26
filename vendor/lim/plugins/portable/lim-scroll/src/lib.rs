//! Portable LIM scroll offset controller driving `lim-ui-core`'s `Slot<[f32; 2]>` directly.
//!
//! Zero-layout, zero-recompile fast path: `lim-scroll` owns ONLY scroll offset/activity state and
//! writes the resolved offset into a caller-owned `Slot<[f32; 2]>`. It never renders scrollbars,
//! never implements virtual lists, and never mutates any node's `VisualSpec`.

#![forbid(unsafe_code)]

mod solver;

use std::fmt;

use lim_ui_core::{EngineError, Slot, UiEngine};

use crate::solver::{
    INERTIA_ZERO_FLOOR, InertiaStepOutcome, POSITION_EPSILON, VELOCITY_EPSILON,
    apply_damped_drag_axis, step_inertia_analytical, step_spring_analytical,
};

/// Errors returned by `lim-scroll` operations.
#[derive(Debug, Clone, PartialEq)]
pub enum ScrollError {
    InvalidConfig(&'static str),
    InvalidBounds(&'static str),
    InvalidDelta(&'static str),
    NotDragging,
    Engine(EngineError),
}

impl fmt::Display for ScrollError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidConfig(msg) => write!(f, "invalid scroll config: {msg}"),
            Self::InvalidBounds(msg) => write!(f, "invalid scroll bounds: {msg}"),
            Self::InvalidDelta(msg) => write!(f, "invalid scroll delta/dt: {msg}"),
            Self::NotDragging => {
                write!(
                    f,
                    "drag operation called without an active drag (call begin_drag first)"
                )
            }
            Self::Engine(e) => write!(f, "engine error: {e}"),
        }
    }
}

impl std::error::Error for ScrollError {}

impl From<EngineError> for ScrollError {
    fn from(e: EngineError) -> Self {
        Self::Engine(e)
    }
}

/// Allowed scrolling axes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ScrollAxes {
    Horizontal,
    #[default]
    Vertical,
    Both,
}

impl ScrollAxes {
    #[inline]
    pub fn allows_x(self) -> bool {
        matches!(self, Self::Horizontal | Self::Both)
    }

    #[inline]
    pub fn allows_y(self) -> bool {
        matches!(self, Self::Vertical | Self::Both)
    }

    #[inline]
    fn allows_axis(self, axis: usize) -> bool {
        if axis == 0 {
            self.allows_x()
        } else {
            self.allows_y()
        }
    }
}

/// Boundary policy when scroll offset reaches `[0, max_offset]`.
///
/// Defaults to strict hard clamping (zero implicit bounce physics).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub enum OverscrollBehavior {
    #[default]
    Clamp,
    /// Explicit caller-opted rubber-band overscroll resistance & spring return.
    Damped {
        /// Resistance factor in `(0.0, 1.0]` applied only to drag deltas moving further past `[0, max_offset]`.
        resistance: f32,
        /// Spring stiffness (`s^-2`, `> 0`) pulling back to `[0, max_offset]` when released.
        stiffness: f32,
        /// Spring damping (`s^-1`, `> 0`).
        damping: f32,
    },
}

/// Optional momentum / snap solver applied during `ScrollState::step(dt)`.
///
/// Defaults to `None` (pure direct offset positioning).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub enum ScrollPhysics {
    #[default]
    None,
    /// Exponential velocity decay (`v(t) = v0 * exp(-deceleration * t)`).
    Inertia {
        /// Exponential decay rate (`s^-1`, `> 0`, e.g. `3.2`–`5.0`).
        deceleration: f32,
        /// Velocity threshold (`dp/s`, `>= 0`) below which motion stops cleanly at `0.0`.
        min_velocity: f32,
    },
    /// Discrete page-snap spring targeting multiples of `page_size` (e.g. full-screen cinema feed).
    PageSnap {
        page_size: [f32; 2],
        stiffness: f32,
        damping: f32,
        /// Velocity lookahead duration in seconds (`>= 0.0`) used when projecting the target page on release.
        projection_secs: f32,
    },
}

/// Configuration for a single `ScrollState`.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct ScrollConfig {
    pub axes: ScrollAxes,
    pub overscroll: OverscrollBehavior,
    pub physics: ScrollPhysics,
}

impl ScrollConfig {
    pub fn validate(&self) -> Result<(), ScrollError> {
        if let OverscrollBehavior::Damped {
            resistance,
            stiffness,
            damping,
        } = self.overscroll
        {
            if !resistance.is_finite() || resistance <= 0.0 || resistance > 1.0 {
                return Err(ScrollError::InvalidConfig(
                    "overscroll resistance must be finite and in (0.0, 1.0]",
                ));
            }
            if !stiffness.is_finite() || stiffness <= 0.0 {
                return Err(ScrollError::InvalidConfig(
                    "overscroll stiffness must be finite and > 0",
                ));
            }
            if !damping.is_finite() || damping <= 0.0 {
                return Err(ScrollError::InvalidConfig(
                    "overscroll damping must be finite and > 0",
                ));
            }
        }
        match self.physics {
            ScrollPhysics::None => {}
            ScrollPhysics::Inertia {
                deceleration,
                min_velocity,
            } => {
                if !deceleration.is_finite() || deceleration <= 0.0 {
                    return Err(ScrollError::InvalidConfig(
                        "inertia deceleration must be finite and > 0",
                    ));
                }
                if !min_velocity.is_finite() || min_velocity < 0.0 {
                    return Err(ScrollError::InvalidConfig(
                        "inertia min_velocity must be finite and >= 0",
                    ));
                }
            }
            ScrollPhysics::PageSnap {
                page_size,
                stiffness,
                damping,
                projection_secs,
            } => {
                if !page_size[0].is_finite()
                    || page_size[0] < 0.0
                    || !page_size[1].is_finite()
                    || page_size[1] < 0.0
                {
                    return Err(ScrollError::InvalidConfig(
                        "page_size components must be finite and >= 0",
                    ));
                }
                if !stiffness.is_finite() || stiffness <= 0.0 {
                    return Err(ScrollError::InvalidConfig(
                        "page_snap stiffness must be finite and > 0",
                    ));
                }
                if !damping.is_finite() || damping <= 0.0 {
                    return Err(ScrollError::InvalidConfig(
                        "page_snap damping must be finite and > 0",
                    ));
                }
                if !projection_secs.is_finite() || projection_secs < 0.0 {
                    return Err(ScrollError::InvalidConfig(
                        "page_snap projection_secs must be finite and >= 0",
                    ));
                }
            }
        }
        Ok(())
    }
}

/// Partition of a discrete scroll delta into the portion consumed by this scroll state
/// and the unconsumed remainder available for nested outer scroll containers.
///
/// Always satisfies `consumed[axis] + remainder[axis] == input[axis]` for every finite input.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct ScrollDelta {
    pub consumed: [f32; 2],
    pub remainder: [f32; 2],
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum AxisBallistic {
    Idle,
    Inertia { velocity: f32 },
    OverscrollReturn { boundary: f32, velocity: f32 },
}

impl AxisBallistic {
    #[inline]
    fn velocity(self) -> f32 {
        match self {
            Self::Idle => 0.0,
            Self::Inertia { velocity } | Self::OverscrollReturn { velocity, .. } => velocity,
        }
    }
}

/// Mutually exclusive activity states so velocity and spring targets can never leak
/// across transitions.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
enum ScrollActivity {
    #[default]
    Idle,
    Drag {
        velocity: [f32; 2],
    },
    Ballistic {
        axes: [AxisBallistic; 2],
    },
    Driven {
        target: [f32; 2],
        velocity: [f32; 2],
        stiffness: f32,
        damping: f32,
    },
}

/// Retained scroll offset & momentum controller.
#[derive(Debug, Clone, Default)]
pub struct ScrollState {
    config: ScrollConfig,
    viewport_size: [f32; 2],
    content_size: [f32; 2],
    offset: [f32; 2],
    activity: ScrollActivity,
}

impl ScrollState {
    pub fn new(config: ScrollConfig) -> Result<Self, ScrollError> {
        config.validate()?;
        Ok(Self {
            config,
            ..Self::default()
        })
    }

    #[inline]
    pub fn config(&self) -> ScrollConfig {
        self.config
    }

    /// Atomically updates configuration, clearing stale velocity/target on axis or physics changes,
    /// zeroing disabled axes, and immediately enforcing `Clamp` bounds when switching to `Clamp`.
    pub fn set_config(&mut self, config: ScrollConfig) -> Result<(), ScrollError> {
        config.validate()?;
        let old = self.config;
        let axes_changed = old.axes != config.axes;
        let physics_changed = old.physics != config.physics;
        let overscroll_changed = old.overscroll != config.overscroll;

        self.config = config;
        let max = self.max_offset();

        for axis in 0..2 {
            if !self.config.axes.allows_axis(axis) {
                self.offset[axis] = 0.0;
            }
        }

        if matches!(self.config.overscroll, OverscrollBehavior::Clamp) {
            self.offset = self.clamp_offset(self.offset);
        }

        if axes_changed || physics_changed {
            match self.activity {
                ScrollActivity::Drag { .. } => {
                    self.activity = ScrollActivity::Drag {
                        velocity: [0.0, 0.0],
                    };
                }
                ScrollActivity::Idle
                | ScrollActivity::Ballistic { .. }
                | ScrollActivity::Driven { .. } => {
                    self.activity = self.idle_or_overscroll_return(max);
                }
            }
        } else if overscroll_changed {
            match self.activity {
                ScrollActivity::Idle => {}
                ScrollActivity::Drag { mut velocity } => {
                    for (axis, v) in velocity.iter_mut().enumerate() {
                        if !self.config.axes.allows_axis(axis) {
                            *v = 0.0;
                        }
                    }
                    self.activity = ScrollActivity::Drag { velocity };
                }
                ScrollActivity::Ballistic { mut axes } => {
                    if matches!(self.config.overscroll, OverscrollBehavior::Clamp) {
                        for axis in 0..2 {
                            axes[axis] = match axes[axis] {
                                AxisBallistic::Idle | AxisBallistic::OverscrollReturn { .. } => {
                                    AxisBallistic::Idle
                                }
                                AxisBallistic::Inertia { velocity } => {
                                    if (self.offset[axis] <= 0.0 && velocity < 0.0)
                                        || (self.offset[axis] >= max[axis] && velocity > 0.0)
                                    {
                                        AxisBallistic::Idle
                                    } else {
                                        AxisBallistic::Inertia { velocity }
                                    }
                                }
                            };
                        }
                        self.activity =
                            if axes[0] == AxisBallistic::Idle && axes[1] == AxisBallistic::Idle {
                                ScrollActivity::Idle
                            } else {
                                ScrollActivity::Ballistic { axes }
                            };
                    }
                }
                ScrollActivity::Driven {
                    mut target,
                    mut velocity,
                    stiffness,
                    damping,
                } => {
                    for axis in 0..2 {
                        target[axis] = target[axis].clamp(0.0, max[axis]);
                        if matches!(self.config.overscroll, OverscrollBehavior::Clamp)
                            && ((self.offset[axis] <= 0.0 && velocity[axis] < 0.0)
                                || (self.offset[axis] >= max[axis] && velocity[axis] > 0.0))
                        {
                            velocity[axis] = 0.0;
                        }
                    }
                    if Self::is_driven_settled(self.offset, target, velocity) {
                        self.offset = target;
                        self.activity = ScrollActivity::Idle;
                    } else {
                        self.activity = ScrollActivity::Driven {
                            target,
                            velocity,
                            stiffness,
                            damping,
                        };
                    }
                }
            }
        }

        self.debug_assert_invariants();
        Ok(())
    }

    #[inline]
    pub fn offset(&self) -> [f32; 2] {
        self.offset
    }

    #[inline]
    pub fn velocity(&self) -> [f32; 2] {
        match self.activity {
            ScrollActivity::Idle => [0.0, 0.0],
            ScrollActivity::Drag { velocity } | ScrollActivity::Driven { velocity, .. } => velocity,
            ScrollActivity::Ballistic { axes } => [axes[0].velocity(), axes[1].velocity()],
        }
    }

    #[inline]
    pub fn viewport_size(&self) -> [f32; 2] {
        self.viewport_size
    }

    #[inline]
    pub fn content_size(&self) -> [f32; 2] {
        self.content_size
    }

    #[inline]
    pub fn max_offset(&self) -> [f32; 2] {
        [
            if self.config.axes.allows_x() {
                (self.content_size[0] - self.viewport_size[0]).max(0.0)
            } else {
                0.0
            },
            if self.config.axes.allows_y() {
                (self.content_size[1] - self.viewport_size[1]).max(0.0)
            } else {
                0.0
            },
        ]
    }

    #[inline]
    pub fn is_idle(&self) -> bool {
        matches!(self.activity, ScrollActivity::Idle)
    }

    #[inline]
    pub fn is_dragging(&self) -> bool {
        matches!(self.activity, ScrollActivity::Drag { .. })
    }

    #[inline]
    pub fn is_animating(&self) -> bool {
        matches!(
            self.activity,
            ScrollActivity::Ballistic { .. } | ScrollActivity::Driven { .. }
        )
    }

    /// Cancels any active drag, ballistic motion, or driven spring animation, clamping
    /// `offset` into `[0, max_offset]` and transitioning cleanly to `Idle`.
    pub fn cancel(&mut self) {
        self.offset = self.clamp_offset(self.offset);
        self.activity = ScrollActivity::Idle;
        self.debug_assert_invariants();
    }

    /// Updates viewport and content extents.
    ///
    /// Always zeroes disabled axes, clamps `offset` immediately when not dragging or whenever
    /// `OverscrollBehavior::Clamp` is active (even during a drag), and clamps any active
    /// `Driven` target into `[0, max_offset]`.
    pub fn set_bounds(
        &mut self,
        viewport_size: [f32; 2],
        content_size: [f32; 2],
    ) -> Result<(), ScrollError> {
        for &v in viewport_size.iter().chain(content_size.iter()) {
            if !v.is_finite() || v < 0.0 {
                return Err(ScrollError::InvalidBounds(
                    "viewport and content dimensions must be finite and >= 0",
                ));
            }
        }
        self.viewport_size = viewport_size;
        self.content_size = content_size;

        let max = self.max_offset();
        let clamp_mode = matches!(self.config.overscroll, OverscrollBehavior::Clamp);

        for axis in 0..2 {
            if !self.config.axes.allows_axis(axis) {
                self.offset[axis] = 0.0;
            }
        }

        if !self.is_dragging() || clamp_mode {
            self.offset = [
                self.offset[0].clamp(0.0, max[0]),
                self.offset[1].clamp(0.0, max[1]),
            ];
        }

        match self.activity {
            ScrollActivity::Idle => {}
            ScrollActivity::Drag { mut velocity } => {
                for (axis, v) in velocity.iter_mut().enumerate() {
                    if !self.config.axes.allows_axis(axis) {
                        *v = 0.0;
                    }
                }
                self.activity = ScrollActivity::Drag { velocity };
            }
            ScrollActivity::Ballistic { mut axes } => {
                for axis in 0..2 {
                    if !self.config.axes.allows_axis(axis) {
                        axes[axis] = AxisBallistic::Idle;
                        continue;
                    }
                    axes[axis] = match axes[axis] {
                        AxisBallistic::Idle => AxisBallistic::Idle,
                        // Offset was clamped into [0, max] above, so any prior overscroll return is resolved.
                        AxisBallistic::OverscrollReturn { .. } => AxisBallistic::Idle,
                        AxisBallistic::Inertia { velocity } => {
                            if clamp_mode
                                && ((self.offset[axis] <= 0.0 && velocity < 0.0)
                                    || (self.offset[axis] >= max[axis] && velocity > 0.0))
                            {
                                AxisBallistic::Idle
                            } else {
                                AxisBallistic::Inertia { velocity }
                            }
                        }
                    };
                }
                self.activity =
                    if axes[0] == AxisBallistic::Idle && axes[1] == AxisBallistic::Idle {
                        ScrollActivity::Idle
                    } else {
                        ScrollActivity::Ballistic { axes }
                    };
            }
            ScrollActivity::Driven {
                mut target,
                mut velocity,
                stiffness,
                damping,
            } => {
                for axis in 0..2 {
                    if !self.config.axes.allows_axis(axis) {
                        target[axis] = 0.0;
                        velocity[axis] = 0.0;
                    } else {
                        target[axis] = target[axis].clamp(0.0, max[axis]);
                        if clamp_mode
                            && ((self.offset[axis] <= 0.0 && velocity[axis] < 0.0)
                                || (self.offset[axis] >= max[axis] && velocity[axis] > 0.0))
                        {
                            velocity[axis] = 0.0;
                        }
                    }
                }
                if Self::is_driven_settled(self.offset, target, velocity) {
                    self.offset = target;
                    self.activity = ScrollActivity::Idle;
                } else {
                    self.activity = ScrollActivity::Driven {
                        target,
                        velocity,
                        stiffness,
                        damping,
                    };
                }
            }
        }

        self.debug_assert_invariants();
        Ok(())
    }

    /// Immediately jumps to `target` (clamped to `[0, max_offset]`), explicitly canceling any
    /// active `Drag`, `Ballistic`, or `Driven` activity and transitioning to `Idle`.
    pub fn scroll_to(&mut self, target: [f32; 2]) -> Result<[f32; 2], ScrollError> {
        if !target[0].is_finite() || !target[1].is_finite() {
            return Err(ScrollError::InvalidDelta("target offset must be finite"));
        }
        self.offset = self.clamp_offset(target);
        self.activity = ScrollActivity::Idle;
        self.debug_assert_invariants();
        Ok(self.offset)
    }

    /// Immediately jumps to `offset` (clamped to `[0, max_offset]`), explicitly canceling any
    /// active `Drag`, `Ballistic`, or `Driven` activity and transitioning to `Idle`.
    pub fn jump_to(&mut self, offset: [f32; 2]) -> Result<(), ScrollError> {
        self.scroll_to(offset).map(|_| ())
    }

    /// Starts an explicit analytical spring animation toward `target` (clamped to `[0, max_offset]`),
    /// replacing any prior `Drag`, `Ballistic`, or `Driven` activity with zero leaked velocity.
    pub fn animate_to(
        &mut self,
        target: [f32; 2],
        stiffness: f32,
        damping: f32,
    ) -> Result<(), ScrollError> {
        if !target[0].is_finite() || !target[1].is_finite() {
            return Err(ScrollError::InvalidDelta("target offset must be finite"));
        }
        if !stiffness.is_finite() || stiffness <= 0.0 {
            return Err(ScrollError::InvalidConfig(
                "animate_to stiffness must be finite and > 0",
            ));
        }
        if !damping.is_finite() || damping <= 0.0 {
            return Err(ScrollError::InvalidConfig(
                "animate_to damping must be finite and > 0",
            ));
        }

        let clamped_target = self.clamp_offset(target);
        if matches!(self.config.overscroll, OverscrollBehavior::Clamp) {
            self.offset = self.clamp_offset(self.offset);
        } else {
            for axis in 0..2 {
                if !self.config.axes.allows_axis(axis) {
                    self.offset[axis] = 0.0;
                }
            }
        }

        if (clamped_target[0] - self.offset[0]).abs() < 1e-5
            && (clamped_target[1] - self.offset[1]).abs() < 1e-5
        {
            self.offset = clamped_target;
            self.activity = ScrollActivity::Idle;
        } else {
            self.activity = ScrollActivity::Driven {
                target: clamped_target,
                velocity: [0.0, 0.0],
                stiffness,
                damping,
            };
        }

        self.debug_assert_invariants();
        Ok(())
    }

    /// Applies a discrete/trackpad scroll delta, immediately canceling any running activity,
    /// separating any boundary repair from input consumption, and returning `ScrollDelta`
    /// where `consumed + remainder == delta` holds for every finite input.
    pub fn apply_delta(&mut self, delta: [f32; 2]) -> Result<ScrollDelta, ScrollError> {
        if !delta[0].is_finite() || !delta[1].is_finite() {
            return Err(ScrollError::InvalidDelta("wheel delta must be finite"));
        }

        // Cancel any running Drag / Ballistic / Driven motion immediately.
        self.activity = ScrollActivity::Idle;

        let max = self.max_offset();
        let mut consumed = [0.0; 2];
        let mut remainder = delta;

        for axis in 0..2 {
            if !self.config.axes.allows_axis(axis) {
                self.offset[axis] = 0.0;
                continue;
            }

            // Separate boundary repair from input consumption: clamp any prior overscroll first
            // so `consumed` reflects only the input delta actually absorbed within `[0, max]`.
            let base = self.offset[axis].clamp(0.0, max[axis]);
            let d = delta[axis];

            let (next, c, r) = if d > 0.0 {
                let room = (max[axis] - base).max(0.0);
                if d <= room {
                    ((base + d).min(max[axis]), d, 0.0)
                } else {
                    (max[axis], room, d - room)
                }
            } else if d < 0.0 {
                let room = base.max(0.0);
                if -d <= room {
                    ((base + d).max(0.0), d, 0.0)
                } else {
                    (0.0, -room, d + room)
                }
            } else {
                (base, 0.0, 0.0)
            };

            self.offset[axis] = next;
            consumed[axis] = c;
            remainder[axis] = r;
        }

        self.debug_assert_invariants();
        Ok(ScrollDelta {
            consumed,
            remainder,
        })
    }

    /// Applies a discrete/trackpad scroll wheel delta and returns `(consumed, remainder)` so
    /// nested scroll containers can hand off unconsumed remainder cleanly.
    ///
    /// Equivalent to [`Self::apply_delta`] returning a tuple.
    pub fn apply_wheel_with_remainder(
        &mut self,
        delta: [f32; 2],
    ) -> Result<([f32; 2], [f32; 2]), ScrollError> {
        let res = self.apply_delta(delta)?;
        Ok((res.consumed, res.remainder))
    }

    /// Convenience wrapper over [`Self::apply_delta`] returning the new offset.
    pub fn apply_wheel(&mut self, delta: [f32; 2]) -> Result<[f32; 2], ScrollError> {
        let _ = self.apply_delta(delta)?;
        Ok(self.offset)
    }

    /// Begins a pointer/touch drag gesture, canceling any running inertia/snap animation.
    pub fn begin_drag(&mut self) {
        for axis in 0..2 {
            if !self.config.axes.allows_axis(axis) {
                self.offset[axis] = 0.0;
            }
        }
        if matches!(self.config.overscroll, OverscrollBehavior::Clamp) {
            self.offset = self.clamp_offset(self.offset);
        }
        self.activity = ScrollActivity::Drag {
            velocity: [0.0, 0.0],
        };
        self.debug_assert_invariants();
    }

    /// Applies an incremental drag delta (`scroll_delta = -pointer_delta`) over `dt` seconds.
    /// Requires an active drag started via `begin_drag`.
    pub fn drag_by(&mut self, scroll_delta: [f32; 2], dt: f32) -> Result<[f32; 2], ScrollError> {
        let mut drag_velocity = match self.activity {
            ScrollActivity::Drag { velocity } => velocity,
            _ => return Err(ScrollError::NotDragging),
        };
        if !scroll_delta[0].is_finite() || !scroll_delta[1].is_finite() {
            return Err(ScrollError::InvalidDelta("drag delta must be finite"));
        }
        if !dt.is_finite() || dt < 0.0 {
            return Err(ScrollError::InvalidDelta("dt must be finite and >= 0"));
        }

        let max = self.max_offset();
        let mut next_offset = self.offset;

        for axis in 0..2 {
            if !self.config.axes.allows_axis(axis) {
                next_offset[axis] = 0.0;
                drag_velocity[axis] = 0.0;
                continue;
            }
            let d = scroll_delta[axis];
            let cur = next_offset[axis];
            let next = match self.config.overscroll {
                OverscrollBehavior::Clamp => (f64::from(cur) + f64::from(d))
                    .clamp(0.0, f64::from(max[axis]))
                    as f32,
                OverscrollBehavior::Damped { resistance, .. } => {
                    apply_damped_drag_axis(cur, d, max[axis], resistance).ok_or(
                        ScrollError::InvalidDelta("drag delta overflowed finite offset range"),
                    )?
                }
            };
            let actual_d = next - cur;
            next_offset[axis] = next;
            if dt > 1e-5 {
                let inst_v = actual_d / dt;
                if !inst_v.is_finite() {
                    return Err(ScrollError::InvalidDelta(
                        "drag velocity overflowed finite range",
                    ));
                }
                let blended = drag_velocity[axis] * 0.4 + inst_v * 0.6;
                if !blended.is_finite() {
                    return Err(ScrollError::InvalidDelta(
                        "drag velocity overflowed finite range",
                    ));
                }
                drag_velocity[axis] = blended;
            }
        }

        self.offset = next_offset;
        self.activity = ScrollActivity::Drag {
            velocity: drag_velocity,
        };
        self.debug_assert_invariants();
        Ok(self.offset)
    }

    /// Ends the active drag gesture using the internally tracked drag velocity, engaging
    /// configured `ScrollPhysics` (inertia / page snap / overscroll return).
    ///
    /// Returns `Err(ScrollError::NotDragging)` when called outside an active drag.
    pub fn end_drag(&mut self) -> Result<(), ScrollError> {
        let velocity = match self.activity {
            ScrollActivity::Drag { velocity } => velocity,
            _ => return Err(ScrollError::NotDragging),
        };
        self.end_drag_with_velocity(velocity)
    }

    /// Ends the active drag gesture with an explicit caller-supplied release `velocity`
    /// (for example from an external `VelocityTracker`), engaging configured `ScrollPhysics`.
    ///
    /// Returns `Err(ScrollError::NotDragging)` when called outside an active drag.
    pub fn end_drag_with_velocity(&mut self, velocity: [f32; 2]) -> Result<(), ScrollError> {
        if !self.is_dragging() {
            return Err(ScrollError::NotDragging);
        }
        if !velocity[0].is_finite() || !velocity[1].is_finite() {
            return Err(ScrollError::InvalidDelta("release velocity must be finite"));
        }

        let max = self.max_offset();
        let clamp_mode = matches!(self.config.overscroll, OverscrollBehavior::Clamp);

        let masked_vel = [
            if self.config.axes.allows_x() {
                velocity[0]
            } else {
                0.0
            },
            if self.config.axes.allows_y() {
                velocity[1]
            } else {
                0.0
            },
        ];

        for axis in 0..2 {
            if !self.config.axes.allows_axis(axis) {
                self.offset[axis] = 0.0;
            }
        }
        if clamp_mode {
            self.offset = self.clamp_offset(self.offset);
        }

        match self.config.physics {
            ScrollPhysics::None => {
                self.activity = self.idle_or_overscroll_return(max);
            }
            ScrollPhysics::Inertia { min_velocity, .. } => {
                let stop_v = min_velocity.max(INERTIA_ZERO_FLOOR);
                let mut axes = [AxisBallistic::Idle; 2];

                for axis in 0..2 {
                    if !self.config.axes.allows_axis(axis) {
                        continue;
                    }
                    let cur = self.offset[axis];
                    let hi = max[axis];
                    let v = masked_vel[axis];

                    if cur < 0.0 || cur > hi {
                        let boundary = cur.clamp(0.0, hi);
                        if clamp_mode
                            || ((cur - boundary).abs() < POSITION_EPSILON
                                && v.abs() < VELOCITY_EPSILON)
                        {
                            self.offset[axis] = boundary;
                            axes[axis] = AxisBallistic::Idle;
                        } else {
                            axes[axis] = AxisBallistic::OverscrollReturn {
                                boundary,
                                velocity: v,
                            };
                        }
                    } else if v.abs() <= stop_v {
                        axes[axis] = AxisBallistic::Idle;
                    } else if (cur <= 0.0 && v < 0.0) || (cur >= hi && v > 0.0) {
                        if clamp_mode {
                            axes[axis] = AxisBallistic::Idle;
                        } else {
                            axes[axis] = AxisBallistic::OverscrollReturn {
                                boundary: cur.clamp(0.0, hi),
                                velocity: v,
                            };
                        }
                    } else {
                        axes[axis] = AxisBallistic::Inertia { velocity: v };
                    }
                }

                self.activity =
                    if axes[0] == AxisBallistic::Idle && axes[1] == AxisBallistic::Idle {
                        ScrollActivity::Idle
                    } else {
                        ScrollActivity::Ballistic { axes }
                    };
            }
            ScrollPhysics::PageSnap {
                page_size,
                stiffness,
                damping,
                projection_secs,
            } => {
                let mut snap = [0.0; 2];
                let mut vel = [0.0; 2];

                for axis in 0..2 {
                    if !self.config.axes.allows_axis(axis) {
                        continue;
                    }
                    let ps = page_size[axis];
                    let v = masked_vel[axis];
                    if ps > 1e-3 {
                        let projected = (f64::from(self.offset[axis])
                            + f64::from(v) * f64::from(projection_secs))
                        .clamp(0.0, f64::from(max[axis]))
                            as f32;
                        let page = (projected / ps).round();
                        snap[axis] = (page * ps).clamp(0.0, max[axis]);
                    } else {
                        snap[axis] = self.offset[axis].clamp(0.0, max[axis]);
                    }

                    if clamp_mode
                        && ((self.offset[axis] <= 0.0 && v < 0.0)
                            || (self.offset[axis] >= max[axis] && v > 0.0))
                    {
                        vel[axis] = 0.0;
                    } else {
                        vel[axis] = v;
                    }
                }

                if Self::is_driven_settled(self.offset, snap, vel) {
                    self.offset = snap;
                    self.activity = ScrollActivity::Idle;
                } else {
                    self.activity = ScrollActivity::Driven {
                        target: snap,
                        velocity: vel,
                        stiffness,
                        damping,
                    };
                }
            }
        }

        self.debug_assert_invariants();
        Ok(())
    }

    /// Advances active physics analytically by `dt` seconds.
    ///
    /// Uses exact closed-form damped harmonic oscillator and exponential decay solutions with
    /// zero substep truncation, unconditionally stable for any finite `dt >= 0`.
    /// Returns `true` if motion is still active (`self.is_animating()`).
    pub fn step(&mut self, dt: f32) -> Result<bool, ScrollError> {
        if !dt.is_finite() || dt < 0.0 {
            return Err(ScrollError::InvalidDelta("dt must be finite and >= 0"));
        }
        if dt == 0.0 {
            return Ok(self.is_animating());
        }

        let max = self.max_offset();
        let clamp_mode = matches!(self.config.overscroll, OverscrollBehavior::Clamp);

        match self.activity {
            ScrollActivity::Idle | ScrollActivity::Drag { .. } => {
                return Ok(false);
            }
            ScrollActivity::Driven {
                mut target,
                mut velocity,
                stiffness,
                damping,
            } => {
                let mut all_settled = true;

                for axis in 0..2 {
                    if !self.config.axes.allows_axis(axis) {
                        self.offset[axis] = 0.0;
                        target[axis] = 0.0;
                        velocity[axis] = 0.0;
                        continue;
                    }

                    target[axis] = target[axis].clamp(0.0, max[axis]);
                    let (mut next_pos, mut next_vel) = step_spring_analytical(
                        self.offset[axis],
                        velocity[axis],
                        target[axis],
                        stiffness,
                        damping,
                        dt,
                    );

                    if clamp_mode {
                        if next_pos < 0.0 {
                            next_pos = 0.0;
                            next_vel = 0.0;
                        } else if next_pos > max[axis] {
                            next_pos = max[axis];
                            next_vel = 0.0;
                        } else if (next_pos == 0.0 && next_vel < 0.0)
                            || (next_pos == max[axis] && next_vel > 0.0)
                        {
                            next_vel = 0.0;
                        }
                    }

                    if (target[axis] - next_pos).abs() < POSITION_EPSILON
                        && next_vel.abs() < VELOCITY_EPSILON
                    {
                        self.offset[axis] = target[axis];
                        velocity[axis] = 0.0;
                    } else {
                        self.offset[axis] = next_pos;
                        velocity[axis] = next_vel;
                        all_settled = false;
                    }
                }

                if all_settled {
                    self.activity = ScrollActivity::Idle;
                } else {
                    self.activity = ScrollActivity::Driven {
                        target,
                        velocity,
                        stiffness,
                        damping,
                    };
                }
            }
            ScrollActivity::Ballistic { mut axes } => {
                for axis in 0..2 {
                    if !self.config.axes.allows_axis(axis) {
                        self.offset[axis] = 0.0;
                        axes[axis] = AxisBallistic::Idle;
                        continue;
                    }

                    match axes[axis] {
                        AxisBallistic::Idle => {}
                        AxisBallistic::OverscrollReturn { boundary, velocity } => {
                            let boundary = boundary.clamp(0.0, max[axis]);
                            match self.config.overscroll {
                                OverscrollBehavior::Clamp => {
                                    self.offset[axis] = self.offset[axis].clamp(0.0, max[axis]);
                                    axes[axis] = AxisBallistic::Idle;
                                }
                                OverscrollBehavior::Damped {
                                    stiffness, damping, ..
                                } => {
                                    let (next_pos, next_vel) = step_spring_analytical(
                                        self.offset[axis],
                                        velocity,
                                        boundary,
                                        stiffness,
                                        damping,
                                        dt,
                                    );
                                    if (boundary - next_pos).abs() < POSITION_EPSILON
                                        && next_vel.abs() < VELOCITY_EPSILON
                                    {
                                        self.offset[axis] = boundary;
                                        axes[axis] = AxisBallistic::Idle;
                                    } else {
                                        self.offset[axis] = next_pos;
                                        axes[axis] = AxisBallistic::OverscrollReturn {
                                            boundary,
                                            velocity: next_vel,
                                        };
                                    }
                                }
                            }
                        }
                        AxisBallistic::Inertia { velocity } => {
                            let ScrollPhysics::Inertia {
                                deceleration,
                                min_velocity,
                            } = self.config.physics
                            else {
                                axes[axis] = AxisBallistic::Idle;
                                continue;
                            };

                            match step_inertia_analytical(
                                self.offset[axis],
                                velocity,
                                max[axis],
                                deceleration,
                                min_velocity,
                                dt,
                            ) {
                                InertiaStepOutcome::Coasting { pos, vel } => {
                                    self.offset[axis] = pos;
                                    axes[axis] = AxisBallistic::Inertia { velocity: vel };
                                }
                                InertiaStepOutcome::Stopped { pos } => {
                                    self.offset[axis] = pos;
                                    axes[axis] = AxisBallistic::Idle;
                                }
                                InertiaStepOutcome::HitBoundary {
                                    boundary,
                                    hit_vel,
                                    remaining_dt,
                                } => match self.config.overscroll {
                                    OverscrollBehavior::Clamp => {
                                        self.offset[axis] = boundary;
                                        axes[axis] = AxisBallistic::Idle;
                                    }
                                    OverscrollBehavior::Damped {
                                        stiffness, damping, ..
                                    } => {
                                        let (next_pos, next_vel) = step_spring_analytical(
                                            boundary,
                                            hit_vel,
                                            boundary,
                                            stiffness,
                                            damping,
                                            remaining_dt,
                                        );
                                        if (boundary - next_pos).abs() < POSITION_EPSILON
                                            && next_vel.abs() < VELOCITY_EPSILON
                                        {
                                            self.offset[axis] = boundary;
                                            axes[axis] = AxisBallistic::Idle;
                                        } else {
                                            self.offset[axis] = next_pos;
                                            axes[axis] = AxisBallistic::OverscrollReturn {
                                                boundary,
                                                velocity: next_vel,
                                            };
                                        }
                                    }
                                },
                            }
                        }
                    }
                }

                if axes[0] == AxisBallistic::Idle && axes[1] == AxisBallistic::Idle {
                    self.activity = ScrollActivity::Idle;
                } else {
                    self.activity = ScrollActivity::Ballistic { axes };
                }
            }
        }

        self.debug_assert_invariants();
        Ok(self.is_animating())
    }

    /// Writes the current scroll offset into `slot` on `engine` (triggers `PAINT` fast path only:
    /// zero Taffy layout, zero RenderPlan recompile).
    pub fn sync_slot(
        &self,
        engine: &mut UiEngine,
        slot: Slot<[f32; 2]>,
    ) -> Result<bool, ScrollError> {
        Ok(engine.set_slot(slot, self.offset)?)
    }

    #[inline]
    fn clamp_offset(&self, offset: [f32; 2]) -> [f32; 2] {
        let max = self.max_offset();
        [offset[0].clamp(0.0, max[0]), offset[1].clamp(0.0, max[1])]
    }

    #[inline]
    fn is_driven_settled(offset: [f32; 2], target: [f32; 2], velocity: [f32; 2]) -> bool {
        (target[0] - offset[0]).abs() < POSITION_EPSILON
            && velocity[0].abs() < VELOCITY_EPSILON
            && (target[1] - offset[1]).abs() < POSITION_EPSILON
            && velocity[1].abs() < VELOCITY_EPSILON
    }

    fn idle_or_overscroll_return(&mut self, max: [f32; 2]) -> ScrollActivity {
        if matches!(self.config.overscroll, OverscrollBehavior::Clamp) {
            self.offset = self.clamp_offset(self.offset);
            return ScrollActivity::Idle;
        }
        let mut axes = [AxisBallistic::Idle; 2];
        for axis in 0..2 {
            if !self.config.axes.allows_axis(axis) {
                self.offset[axis] = 0.0;
                continue;
            }
            let cur = self.offset[axis];
            if cur < 0.0 || cur > max[axis] {
                let boundary = cur.clamp(0.0, max[axis]);
                if (cur - boundary).abs() < POSITION_EPSILON {
                    self.offset[axis] = boundary;
                } else {
                    axes[axis] = AxisBallistic::OverscrollReturn {
                        boundary,
                        velocity: 0.0,
                    };
                }
            }
        }
        if axes[0] == AxisBallistic::Idle && axes[1] == AxisBallistic::Idle {
            ScrollActivity::Idle
        } else {
            ScrollActivity::Ballistic { axes }
        }
    }

    #[cfg(debug_assertions)]
    fn debug_assert_invariants(&self) {
        let max = self.max_offset();
        let vel = self.velocity();
        let clamp_mode = matches!(self.config.overscroll, OverscrollBehavior::Clamp);

        for axis in 0..2 {
            debug_assert!(self.offset[axis].is_finite());
            debug_assert!(vel[axis].is_finite());
            if !self.config.axes.allows_axis(axis) {
                debug_assert_eq!(self.offset[axis], 0.0, "disabled axis offset must be 0");
                debug_assert_eq!(vel[axis], 0.0, "disabled axis velocity must be 0");
            }
            if clamp_mode {
                debug_assert!(
                    self.offset[axis] >= 0.0 && self.offset[axis] <= max[axis],
                    "Clamp mode violated on axis {axis}: offset={} not in [0, {}]",
                    self.offset[axis],
                    max[axis]
                );
            }
        }

        match self.activity {
            ScrollActivity::Idle => {
                for (axis, &hi) in max.iter().enumerate() {
                    debug_assert!(
                        self.offset[axis] >= 0.0 && self.offset[axis] <= hi,
                        "Idle offset out of bounds on axis {axis}: {} not in [0, {}]",
                        self.offset[axis],
                        hi
                    );
                }
            }
            ScrollActivity::Drag { .. } => {}
            ScrollActivity::Ballistic { axes } => {
                debug_assert!(
                    axes[0] != AxisBallistic::Idle || axes[1] != AxisBallistic::Idle,
                    "Ballistic activity with both axes Idle must be normalized to Idle"
                );
            }
            ScrollActivity::Driven { target, .. } => {
                for (axis, &hi) in max.iter().enumerate() {
                    debug_assert!(
                        target[axis] >= 0.0 && target[axis] <= hi,
                        "Driven target out of bounds on axis {axis}: {} not in [0, {}]",
                        target[axis],
                        hi
                    );
                }
            }
        }
    }

    #[cfg(not(debug_assertions))]
    #[inline]
    fn debug_assert_invariants(&self) {}
}
