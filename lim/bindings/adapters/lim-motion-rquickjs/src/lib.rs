//! Independent QuickJS adapter for `lim-motion` (static registration at app entrypoint).
//!
//! Strictly adheres to LIM's M×N zero-reverse-dependency boundary:
//! - Depends ONLY on `lim-rquickjs` and `lim-motion`.
//! - Installs global `__lim_motion` via [`install`].
//! - Drives 120Hz scalar springs, deformable lens geometry, shared-element
//!   hero transitions, 2-axis elastic pivot transforms, fixed-duration eased tweens
//!   (`Scalar`, `Vec4`, `Matrix`), and continuous clocks purely in Rust via
//!   [`MotionAdapterStore::step_all_detailed`] with zero QuickJS re-entry per frame.
//! - Emits versioned `(controller_id, run_id)` completion notifications via
//!   [`MotionAdapterStore::drain_settled`] and `__lim_motion.drainSettled()`.

#![forbid(unsafe_code)]

mod mapping;
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use lim_motion::{
    MotionError, MotionState, Spring, TweenCurve, advance, evaluate_curve, is_settled,
};
use lim_rquickjs::lim_ui_core::{Slot, UiEngine, skia_safe as sk};
use lim_rquickjs::rquickjs::function::{Opt, This};
use lim_rquickjs::rquickjs::{Array, Ctx, Exception, Function, Object, Value};
use lim_rquickjs::{BindingError, EngineHandle};

const SETTLE_POS_EPS: f32 = 1e-3;
const SETTLE_VEL_EPS: f32 = 1e-3;
const DEFAULT_LENS_STRETCH_FACTOR: f32 = 0.42;
const MIN_TWEEN_SCALE: f32 = 0.001;
const TWEEN_VALUE_EPS: f32 = 1e-5;
const DEFAULT_TWEEN_DURATION_SECS: f32 = 0.16;
const MAX_SAFE_JS_RUN_ID: u64 = (1_u64 << 53) - 1;

/// 120Hz pure-Rust scalar spring writing directly into a `Slot<f32>`.
#[derive(Debug, Clone)]
pub struct SpringSlotController {
    /// Physical spring parameters (`stiffness`, `damping`, `mass`).
    pub spring: Spring,
    /// Current 1D kinematic state.
    pub state: MotionState,
    /// Target scalar position.
    pub target: f32,
    /// Target `lim-ui-core` scalar slot.
    pub slot: Slot<f32>,
    run_id: u64,
    active: bool,
}

impl SpringSlotController {
    /// Returns the monotonic run identifier associated with the latest command on this spring.
    #[must_use]
    pub const fn run_id(&self) -> u64 {
        self.run_id
    }
}

/// 120Hz deformable Liquid Lens controller computing subtle velocity-aligned volume-preserving
/// stretch `λ = clamp(1 + k * |v| / 1000, 1.0, 1.12)`, `μ = 1 / sqrt(λ)` along the dominant motion
/// axis (`|vx| >= |vy|` stretches X and compresses Y; `|vy| > |vx|` stretches Y and compresses X)
/// and writing `[cx, cy, rx, ry]` into `geom_slot`.
#[derive(Debug, Clone)]
pub struct LiquidLensController {
    /// Spring governing center X coordinate.
    pub spring_x: Spring,
    /// Spring governing center Y coordinate.
    pub spring_y: Spring,
    /// Spring governing full lens width.
    pub spring_w: Spring,
    /// Spring governing full lens height.
    pub spring_h: Spring,
    /// Velocity stretch gain `k >= 0.0`.
    pub stretch_factor: f32,
    /// Target `Slot<[f32; 4]>` receiving `[cx, cy, half_w * λ, half_h * μ]`.
    pub geom_slot: Slot<[f32; 4]>,
    /// Optional `Slot<[f32; 4]>` receiving `[λ, μ, vx, vy]`.
    pub deform_slot: Option<Slot<[f32; 4]>>,
    state_x: MotionState,
    state_y: MotionState,
    state_w: MotionState,
    state_h: MotionState,
    target_x: f32,
    target_y: f32,
    target_w: f32,
    target_h: f32,
    run_id: u64,
    active: bool,
}

impl LiquidLensController {
    /// Returns the monotonic run identifier associated with the latest command on this lens.
    #[must_use]
    pub const fn run_id(&self) -> u64 {
        self.run_id
    }

    fn compute_geom_and_deform(&self) -> ([f32; 4], [f32; 4]) {
        let vx = self.state_x.velocity;
        let vy = self.state_y.velocity;
        let speed = vx.hypot(vy);
        let lambda = (1.0 + self.stretch_factor * speed / 1000.0).clamp(1.0, 1.12);
        let mu = 1.0 / lambda.sqrt();
        let half_w = (self.state_w.position * 0.5).max(0.0);
        let half_h = (self.state_h.position * 0.5).max(0.0);
        let (sx, sy) = if vx.abs() >= vy.abs() {
            (lambda, mu)
        } else {
            (mu, lambda)
        };
        (
            [
                self.state_x.position,
                self.state_y.position,
                half_w * sx,
                half_h * sy,
            ],
            [sx, sy, vx, vy],
        )
    }

    fn sync_slots(&self, engine: &mut UiEngine) -> Result<bool, MotionError> {
        let (geom, deform) = self.compute_geom_and_deform();
        let mut changed = engine
            .set_slot(self.geom_slot, geom)
            .map_err(|_| MotionError::InvalidState("failed to update liquid lens geom_slot"))?;
        if let Some(ds) = self.deform_slot {
            changed |= engine
                .set_slot(ds, deform)
                .map_err(|_| MotionError::InvalidState("failed to update liquid lens deform_slot"))?;
        }
        Ok(changed)
    }
}

/// 120Hz shared-element hero transition controller interpolating an affine
/// scale+translation [`sk::Matrix`] and optional alpha purely in Rust.
#[derive(Debug, Clone)]
pub struct HeroTransitionController {
    /// Spring driving normalized transition progress.
    pub spring: Spring,
    /// Current 1D progress kinematic state.
    pub progress: MotionState,
    /// Target normalized progress (typically `0.0` or `1.0`).
    pub target: f32,
    /// Source rectangle `[x, y, width, height]`.
    pub src: [f32; 4],
    /// Destination rectangle `[x, y, width, height]`.
    pub dst: [f32; 4],
    /// Target `Slot<skia_safe::Matrix>` receiving affine `Translate * Scale`.
    pub matrix_slot: Slot<sk::Matrix>,
    /// Optional `Slot<f32>` receiving clamped progress alpha in `[0.0, 1.0]`.
    pub alpha_slot: Option<Slot<f32>>,
    run_id: u64,
    active: bool,
}

impl HeroTransitionController {
    /// Returns the monotonic run identifier associated with the latest command on this hero.
    #[must_use]
    pub const fn run_id(&self) -> u64 {
        self.run_id
    }

    fn compute_matrix_and_alpha(&self) -> (sk::Matrix, f32) {
        let p = self.progress.position;
        let cur_x = self.src[0] + (self.dst[0] - self.src[0]) * p;
        let cur_y = self.src[1] + (self.dst[1] - self.src[1]) * p;
        let cur_w = (self.src[2] + (self.dst[2] - self.src[2]) * p).max(0.0);
        let cur_h = (self.src[3] + (self.dst[3] - self.src[3]) * p).max(0.0);

        let sx = if self.src[2].abs() > 1e-6 {
            cur_w / self.src[2]
        } else {
            1.0
        };
        let sy = if self.src[3].abs() > 1e-6 {
            cur_h / self.src[3]
        } else {
            1.0
        };

        let mut matrix = sk::Matrix::scale((sx, sy));
        matrix.post_translate((cur_x, cur_y));
        (matrix, p.clamp(0.0, 1.0))
    }

    fn sync_slots(&self, engine: &mut UiEngine) -> Result<bool, MotionError> {
        let (matrix, alpha) = self.compute_matrix_and_alpha();
        let mut changed = engine
            .set_slot(self.matrix_slot, matrix)
            .map_err(|_| MotionError::InvalidState("failed to update hero matrix_slot"))?;
        if let Some(a_slot) = self.alpha_slot {
            changed |= engine
                .set_slot(a_slot, alpha)
                .map_err(|_| MotionError::InvalidState("failed to update hero alpha_slot"))?;
        }
        Ok(changed)
    }
}

/// 120Hz pure-Rust 2-axis elastic pivot transform controller driving independent scale (`sx`, `sy`)
/// and offset (`tx`, `ty`) analytical springs around `(pivot_x, pivot_y)` with physical velocity
/// impulses and optional real-time kinetic energy output.
#[derive(Debug, Clone)]
pub struct ElasticTransformController {
    /// Transform pivot in local node coordinates `[pivot_x, pivot_y]`.
    pub pivot: [f32; 2],
    /// Spring governing horizontal scale `sx`.
    pub spring_sx: Spring,
    /// Spring governing vertical scale `sy`.
    pub spring_sy: Spring,
    /// Spring governing local translation `[tx, ty]`.
    pub spring_pos: Spring,
    /// Target `Slot<skia_safe::Matrix>` receiving `Translate(pivot + offset) * Scale(sx, sy) * Translate(-pivot)`.
    pub matrix_slot: Slot<sk::Matrix>,
    /// Optional `Slot<f32>` receiving normalized live elastic deformation/kinetic energy in `[0.0, 1.0]`.
    pub energy_slot: Option<Slot<f32>>,
    state_sx: MotionState,
    state_sy: MotionState,
    state_tx: MotionState,
    state_ty: MotionState,
    target_sx: f32,
    target_sy: f32,
    target_tx: f32,
    target_ty: f32,
    run_id: u64,
    active: bool,
}

impl ElasticTransformController {
    /// Returns the monotonic run identifier associated with the latest command on this controller.
    #[must_use]
    pub const fn run_id(&self) -> u64 {
        self.run_id
    }

    fn compute_matrix_and_energy(&self) -> (sk::Matrix, f32) {
        let sx = self.state_sx.position.max(0.05);
        let sy = self.state_sy.position.max(0.05);
        let tx = self.state_tx.position;
        let ty = self.state_ty.position;
        let [px, py] = self.pivot;

        let mut matrix = sk::Matrix::translate((-px, -py));
        matrix.post_scale((sx, sy), None);
        matrix.post_translate((px + tx, py + ty));

        let deform = ((sx - 1.0).abs() + (sy - 1.0).abs()) * 4.2;
        let kinetic = (self.state_sx.velocity.abs() + self.state_sy.velocity.abs()) * 0.14
            + (self.state_tx.velocity.abs() + self.state_ty.velocity.abs()) * 0.0025;
        let energy = (deform + kinetic).clamp(0.0, 1.0);
        (matrix, energy)
    }

    fn is_settled(&self) -> bool {
        is_settled(self.state_sx, self.target_sx, SETTLE_POS_EPS, SETTLE_VEL_EPS)
            && is_settled(self.state_sy, self.target_sy, SETTLE_POS_EPS, SETTLE_VEL_EPS)
            && is_settled(self.state_tx, self.target_tx, SETTLE_POS_EPS, SETTLE_VEL_EPS)
            && is_settled(self.state_ty, self.target_ty, SETTLE_POS_EPS, SETTLE_VEL_EPS)
    }

    fn sync_slots(&self, engine: &mut UiEngine) -> Result<bool, MotionError> {
        let (matrix, energy) = self.compute_matrix_and_energy();
        let mut changed = engine
            .set_slot(self.matrix_slot, matrix)
            .map_err(|_| MotionError::InvalidState("failed to update elastic matrix_slot"))?;
        if let Some(e_slot) = self.energy_slot {
            changed |= engine
                .set_slot(e_slot, energy)
                .map_err(|_| MotionError::InvalidState("failed to update elastic energy_slot"))?;
        }
        Ok(changed)
    }
}

/// Composes `Translate(px + tx, py + ty) * Scale(sx, sy) * Translate(-px, -py)` with
/// `sx`/`sy` clamped to `>= MIN_TWEEN_SCALE` and fast paths for identity and pure translation.
fn compose_pivot_matrix(pivot: [f32; 2], transform: [f32; 4]) -> sk::Matrix {
    let sx = transform[0].max(MIN_TWEEN_SCALE);
    let sy = transform[1].max(MIN_TWEEN_SCALE);
    let tx = transform[2];
    let ty = transform[3];

    if sx == 1.0 && sy == 1.0 {
        if tx == 0.0 && ty == 0.0 {
            return sk::Matrix::new_identity();
        }
        return sk::Matrix::translate((tx, ty));
    }

    let [px, py] = pivot;
    let mut matrix = sk::Matrix::translate((-px, -py));
    matrix.post_scale((sx, sy), None);
    matrix.post_translate((px + tx, py + ty));
    matrix
}

fn lerp_f32(from: f32, to: f32, eased: f32) -> Result<f32, MotionError> {
    let v = (f64::from(from) + (f64::from(to) - f64::from(from)) * f64::from(eased)) as f32;
    if !v.is_finite() {
        return Err(MotionError::InvalidState(
            "tween interpolation overflowed f32",
        ));
    }
    Ok(v)
}

fn lerp_vec4(from: [f32; 4], to: [f32; 4], eased: f32) -> Result<[f32; 4], MotionError> {
    Ok([
        lerp_f32(from[0], to[0], eased)?,
        lerp_f32(from[1], to[1], eased)?,
        lerp_f32(from[2], to[2], eased)?,
        lerp_f32(from[3], to[3], eased)?,
    ])
}

fn scalar_close(a: f32, b: f32) -> bool {
    (a - b).abs() <= TWEEN_VALUE_EPS
}

fn vec4_close(a: [f32; 4], b: [f32; 4]) -> bool {
    (0..4).all(|i| (a[i] - b[i]).abs() <= TWEEN_VALUE_EPS)
}

/// Typed slot target and interpolation endpoints owned by a [`TweenController`].
#[derive(Debug, Clone)]
pub enum TweenPayload {
    /// Drives a scalar `Slot<f32>`.
    Scalar {
        /// Target `lim-ui-core` scalar slot.
        slot: Slot<f32>,
        /// Starting value of the current run.
        from: f32,
        /// Target value of the current run.
        to: f32,
        /// Live interpolated scalar value.
        current: f32,
    },
    /// Drives a 4-component vector `Slot<[f32; 4]>`.
    Vec4 {
        /// Target `lim-ui-core` vec4 slot.
        slot: Slot<[f32; 4]>,
        /// Starting vector of the current run.
        from: [f32; 4],
        /// Target vector of the current run.
        to: [f32; 4],
        /// Live interpolated vector value.
        current: [f32; 4],
    },
    /// Drives an affine pivot transform `Slot<skia_safe::Matrix>` parameterized by
    /// `[sx, sy, tx, ty]` around `pivot = [px, py]`.
    Matrix {
        /// Target `lim-ui-core` matrix slot.
        slot: Slot<sk::Matrix>,
        /// Local transform pivot `[px, py]`.
        pivot: [f32; 2],
        /// Starting transform parameters `[sx, sy, tx, ty]`.
        from: [f32; 4],
        /// Target transform parameters `[sx, sy, tx, ty]`.
        to: [f32; 4],
        /// Live interpolated transform parameters `[sx, sy, tx, ty]`.
        current: [f32; 4],
    },
}

/// Repeat policy for a [`TweenController`] run.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum TweenRepeat {
    /// Run once from `from` to `to`, settle at `target`, and emit a [`SettledEvent`].
    #[default]
    None,
    /// Loop continuously from `from` to `to` modulo `duration_secs` without settling.
    Loop,
}

/// 120Hz pure-Rust fixed-duration eased tween controller writing directly into a typed
/// `lim-ui-core` `Slot` (`f32`, `[f32; 4]`, or [`sk::Matrix`]) with zero JS re-entry per frame.
///
/// Supports optional start delay (`delaySecs`) and continuous looping (`repeat: 'loop'`).
/// Synchronous completion paths (`reducedMotion: true`, `durationSecs <= 0` with zero delay,
/// start already within `1e-5` of target, `snap*Tween`, or `cancelTween`) immediately write
/// the final value, mark the controller inactive (`is_active() == false`), and do **not**
/// enqueue a [`SettledEvent`]. Store-managed asynchronous non-looping runs enqueue
/// `SettledEvent { controller_id, run_id }` once elapsed time reaches `duration_secs`.
/// Looping runs ([`TweenRepeat::Loop`]) remain active as continuous clocks (`clocks_active`)
/// after any initial delay and never emit a [`SettledEvent`].
#[derive(Debug, Clone)]
pub struct TweenController {
    /// Typed slot payload and endpoints.
    pub payload: TweenPayload,
    /// Easing curve evaluated against normalized progress `elapsed_secs / duration_secs`.
    pub curve: TweenCurve,
    /// Run duration in seconds (`>= 0.0`).
    pub duration_secs: f32,
    origin: Option<(std::time::Instant, f32)>,
    elapsed_secs: f32,
    delay_remaining_secs: f32,
    repeat: TweenRepeat,
    run_id: u64,
    active: bool,
}

impl TweenController {
    /// Start a standalone one-shot run. The initial value is written immediately.
    /// The caller owns the controller and can drop it to cancel without events.
    pub fn start_scalar(
        engine: &mut UiEngine,
        slot: Slot<f32>,
        from: f32,
        to: f32,
        duration_secs: f32,
        curve: TweenCurve,
    ) -> Result<Self, MotionError> {
        curve.validate()?;
        if !from.is_finite() || !to.is_finite() {
            return Err(MotionError::InvalidState("non-finite scalar endpoint"));
        }
        if !duration_secs.is_finite() || duration_secs < 0.0 {
            return Err(MotionError::InvalidState("invalid tween duration"));
        }
        let active = duration_secs > 0.0 && (to - from).abs() > TWEEN_VALUE_EPS;
        let current = if active { from } else { to };
        let run = Self {
            payload: TweenPayload::Scalar {
                slot,
                from: current,
                to,
                current,
            },
            curve,
            duration_secs,
            origin: None,
            elapsed_secs: if active { 0.0 } else { duration_secs },
            delay_remaining_secs: 0.0,
            repeat: TweenRepeat::None,
            run_id: 1,
            active,
        };
        run.sync_slot(engine)?;
        Ok(run)
    }

    /// Anchor a standalone run on its first sample. Returns whether its slot changed.
    /// Check [`Self::is_active`] for completion, including unchanged samples.
    pub fn step_at(
        &mut self,
        engine: &mut UiEngine,
        now: std::time::Instant,
    ) -> Result<bool, MotionError> {
        if !self.active {
            return Ok(false);
        }
        self.origin
            .get_or_insert((now, self.delay_remaining_secs - self.elapsed_secs));
        self.step_inner(engine, 0.0, Some(now))
    }

    fn step_inner(
        &mut self,
        engine: &mut UiEngine,
        mut dt: f32,
        now: Option<std::time::Instant>,
    ) -> Result<bool, MotionError> {
        if let (Some(time), Some((start, delay))) = (now, self.origin) {
            let elapsed = time.saturating_duration_since(start).as_secs_f32() - delay;
            self.delay_remaining_secs = (-elapsed).max(0.);
            if elapsed < 0. {
                return Ok(false);
            }
            dt = elapsed.max(self.elapsed_secs);
            self.elapsed_secs = 0.;
        } else if now.is_none() {
            self.origin = None;
        }
        if self.delay_remaining_secs > 0.0 {
            if dt < self.delay_remaining_secs {
                self.delay_remaining_secs -= dt;
                return Ok(false);
            }
            dt -= self.delay_remaining_secs;
            self.delay_remaining_secs = 0.0;
        }
        let mut next = self.elapsed_secs + dt;
        if !next.is_finite() {
            return Err(MotionError::InvalidState(
                "tween elapsed time overflowed f32",
            ));
        }
        if self.repeat == TweenRepeat::Loop && self.duration_secs > 0.0 {
            next %= self.duration_secs;
        }
        if self.duration_secs <= 0.0 || next >= self.duration_secs {
            self.elapsed_secs = self.duration_secs.max(0.0);
            self.snap_current_to_target();
            self.active = false;
        } else {
            self.elapsed_secs = next;
            let t = (next / self.duration_secs).clamp(0.0, 1.0);
            self.sample_at(evaluate_curve(self.curve, t))?;
        }
        self.sync_slot(engine)
    }

    /// Returns the monotonic run identifier associated with the latest start, snap, or cancel.
    #[must_use]
    pub const fn run_id(&self) -> u64 {
        self.run_id
    }

    /// Returns `true` if this tween is actively stepping in [`MotionAdapterStore::step_all_detailed`].
    #[must_use]
    pub const fn is_active(&self) -> bool {
        self.active
    }

    /// Returns elapsed seconds within the current run.
    #[must_use]
    pub const fn elapsed_secs(&self) -> f32 {
        self.elapsed_secs
    }

    /// Returns remaining start delay in seconds before interpolation begins.
    #[must_use]
    pub const fn delay_remaining_secs(&self) -> f32 {
        self.delay_remaining_secs
    }

    /// Returns the repeat policy of the current run.
    #[must_use]
    pub const fn repeat(&self) -> TweenRepeat {
        self.repeat
    }

    fn is_active_clock(&self) -> bool {
        self.active && self.repeat == TweenRepeat::Loop && self.delay_remaining_secs <= 0.0
    }

    fn is_active_animation(&self) -> bool {
        self.active && !self.is_active_clock()
    }

    fn sample_at(&mut self, eased: f32) -> Result<(), MotionError> {
        match &mut self.payload {
            TweenPayload::Scalar {
                from, to, current, ..
            } => {
                *current = lerp_f32(*from, *to, eased)?;
            }
            TweenPayload::Vec4 {
                from, to, current, ..
            }
            | TweenPayload::Matrix {
                from, to, current, ..
            } => {
                *current = lerp_vec4(*from, *to, eased)?;
            }
        }
        Ok(())
    }

    fn snap_current_to_target(&mut self) {
        match &mut self.payload {
            TweenPayload::Scalar {
                from, to, current, ..
            } => {
                *current = *to;
                *from = *to;
            }
            TweenPayload::Vec4 {
                from, to, current, ..
            }
            | TweenPayload::Matrix {
                from, to, current, ..
            } => {
                *current = *to;
                *from = *to;
            }
        }
    }

    fn freeze_at_current(&mut self) {
        match &mut self.payload {
            TweenPayload::Scalar {
                from, to, current, ..
            } => {
                *from = *current;
                *to = *current;
            }
            TweenPayload::Vec4 {
                from, to, current, ..
            }
            | TweenPayload::Matrix {
                from, to, current, ..
            } => {
                *from = *current;
                *to = *current;
            }
        }
    }

    fn sync_slot(&self, engine: &mut UiEngine) -> Result<bool, MotionError> {
        match &self.payload {
            TweenPayload::Scalar { slot, current, .. } => engine
                .set_slot(*slot, *current)
                .map_err(|_| MotionError::InvalidState("failed to update scalar tween slot")),
            TweenPayload::Vec4 { slot, current, .. } => engine
                .set_slot(*slot, *current)
                .map_err(|_| MotionError::InvalidState("failed to update vec4 tween slot")),
            TweenPayload::Matrix {
                slot,
                pivot,
                current,
                ..
            } => {
                let matrix = compose_pivot_matrix(*pivot, *current);
                engine
                    .set_slot(*slot, matrix)
                    .map_err(|_| MotionError::InvalidState("failed to update matrix tween slot"))
            }
        }
    }
}

/// 120Hz continuous clock driver writing elapsed `time` directly into `Slot<f32>`.
#[derive(Debug, Clone)]
pub struct ClockSlotController {
    /// Target `Slot<f32>` receiving accumulated elapsed seconds.
    pub slot: Slot<f32>,
    /// Accumulated clock time in seconds.
    pub time: f32,
    /// Playback speed multiplier.
    pub speed: f32,
    /// Whether the clock advances during [`MotionAdapterStore::step_all_detailed`].
    pub running: bool,
}

/// Completion notification emitted when a finite motion controller settles naturally.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SettledEvent {
    /// Identifier of the motion controller that settled.
    pub controller_id: u32,
    /// Monotonic run identifier associated with the settled run.
    pub run_id: u64,
}

/// Breakdown returned by [`MotionAdapterStore::step_all_detailed`] separating finite
/// animations, continuous clocks, slot mutations, and pending completion notifications.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct MotionStepReport {
    /// `true` if at least one finite animation controller (spring, liquid lens, hero transition,
    /// elastic transform, or non-looping/delayed tween) is still actively moving after this step.
    pub animations_active: bool,
    /// `true` if at least one continuous clock controller (or looping tween after its delay) is
    /// currently running.
    pub clocks_active: bool,
    /// `true` if at least one slot value was updated during this step.
    pub changed: bool,
    /// `true` if there are settled completion events waiting to be drained.
    pub has_settled_events: bool,
}

impl MotionStepReport {
    /// Returns `true` if finite animations, continuous clocks, or undrained settled events
    /// require another host frame/dispatch turn.
    #[inline]
    #[must_use]
    pub const fn wants_next_frame(self) -> bool {
        self.animations_active || self.clocks_active || self.has_settled_events
    }
}

/// Retained motion controller store shared between the 120Hz Rust frame loop and QuickJS.
#[derive(Debug, Default)]
pub struct MotionAdapterStore {
    last_sample: Option<std::time::Instant>,
    mappings: Vec<mapping::Binding>,
    mapped_at: Option<(usize, u64)>,
    springs: HashMap<u32, SpringSlotController>,
    lenses: HashMap<u32, LiquidLensController>,
    heroes: HashMap<u32, HeroTransitionController>,
    elastics: HashMap<u32, ElasticTransformController>,
    tweens: HashMap<u32, TweenController>,
    clocks: HashMap<u32, ClockSlotController>,
    settled_events: Vec<SettledEvent>,
    next_id: u32,
    next_run_id: u64,
}

impl MotionAdapterStore {
    /// Creates an empty [`MotionAdapterStore`].
    #[must_use]
    pub fn new() -> Self {
        Self {
            last_sample: None,
            mappings: Vec::new(),
            mapped_at: None,
            springs: HashMap::new(),
            lenses: HashMap::new(),
            heroes: HashMap::new(),
            elastics: HashMap::new(),
            tweens: HashMap::new(),
            clocks: HashMap::new(),
            settled_events: Vec::new(),
            next_id: 1,
            next_run_id: 1,
        }
    }

    /// Advances all active springs, Liquid Lens controllers, Hero transitions, elastic transforms,
    /// tweens, and running clocks by `dt` seconds, writing updated values directly into
    /// `lim-ui-core` `Slot`s with zero JS calls.
    ///
    /// Returns `Ok(true)` if at least one finite animation or continuous clock remains active
    /// after this step. Hosts that also drain settled notifications should use
    /// [`Self::step_all_detailed`] and inspect [`MotionStepReport::wants_next_frame`].
    pub fn step_all(&mut self, engine: &mut UiEngine, dt: f32) -> Result<bool, MotionError> {
        let report = self.step_all_detailed(engine, dt)?;
        Ok(report.animations_active || report.clocks_active)
    }

    /// Advances all active controllers and reports finite animation activity, continuous clock
    /// activity, slot mutations, and pending settled completion events.
    pub fn step_all_detailed(
        &mut self,
        engine: &mut UiEngine,
        dt: f32,
    ) -> Result<MotionStepReport, MotionError> {
        self.step_inner(engine, dt, None)
    }

    /// Anchor newly started fixed-duration runs at the current presentation time.
    /// Existing anchors survive unrelated changes to the graph.
    pub fn anchor_runs(&mut self, now: std::time::Instant) {
        let now = self.last_sample.map_or(now, |last| last.max(now));
        for tween in self.tweens.values_mut() {
            if tween.active && tween.origin.is_none() && tween.repeat == TweenRepeat::None {
                tween.origin = Some((now, tween.delay_remaining_secs - tween.elapsed_secs));
            }
        }
    }

    /// Sample fixed-duration runs from a monotonic time. Physics, loops and
    /// continuous clocks use the supplied integration interval in seconds.
    pub fn step_all_at(
        &mut self,
        engine: &mut UiEngine,
        now: std::time::Instant,
        dt: f32,
    ) -> Result<MotionStepReport, MotionError> {
        let time = self.last_sample.map_or(now, |last| last.max(now));
        let interval = if self.last_sample == Some(time) && dt.is_finite() && dt >= 0. {
            0.
        } else {
            dt
        };
        let result = self.step_inner(engine, interval, Some(time))?;
        self.last_sample = Some(time);
        Ok(result)
    }

    fn step_inner(
        &mut self,
        engine: &mut UiEngine,
        dt: f32,
        now: Option<std::time::Instant>,
    ) -> Result<MotionStepReport, MotionError> {
        if !dt.is_finite() || dt < 0.0 {
            return Err(MotionError::InvalidDt("dt must be finite and >= 0"));
        }

        let mut animations_active = false;
        let mut clocks_active = false;
        let mut changed = false;
        let settled_start = self.settled_events.len();

        // 1. Scalar springs
        for (&id, ctrl) in &mut self.springs {
            if !ctrl.active {
                continue;
            }
            let next = advance(ctrl.spring, ctrl.state, ctrl.target, dt)?;
            if is_settled(next, ctrl.target, SETTLE_POS_EPS, SETTLE_VEL_EPS) {
                ctrl.state = MotionState::new(ctrl.target, 0.0);
                ctrl.active = false;
                self.settled_events.push(SettledEvent {
                    controller_id: id,
                    run_id: ctrl.run_id,
                });
            } else {
                ctrl.state = next;
                animations_active = true;
            }
            changed |= engine
                .set_slot(ctrl.slot, ctrl.state.position)
                .map_err(|_| MotionError::InvalidState("failed to update scalar spring slot"))?;
        }

        // 2. Deformable Liquid Lenses
        for (&id, lens) in &mut self.lenses {
            if !lens.active {
                continue;
            }
            let nx = advance(lens.spring_x, lens.state_x, lens.target_x, dt)?;
            let ny = advance(lens.spring_y, lens.state_y, lens.target_y, dt)?;
            let nw = advance(lens.spring_w, lens.state_w, lens.target_w, dt)?;
            let nh = advance(lens.spring_h, lens.state_h, lens.target_h, dt)?;

            let settled = is_settled(nx, lens.target_x, SETTLE_POS_EPS, SETTLE_VEL_EPS)
                && is_settled(ny, lens.target_y, SETTLE_POS_EPS, SETTLE_VEL_EPS)
                && is_settled(nw, lens.target_w, SETTLE_POS_EPS, SETTLE_VEL_EPS)
                && is_settled(nh, lens.target_h, SETTLE_POS_EPS, SETTLE_VEL_EPS);

            if settled {
                lens.state_x = MotionState::new(lens.target_x, 0.0);
                lens.state_y = MotionState::new(lens.target_y, 0.0);
                lens.state_w = MotionState::new(lens.target_w, 0.0);
                lens.state_h = MotionState::new(lens.target_h, 0.0);
                lens.active = false;
                self.settled_events.push(SettledEvent {
                    controller_id: id,
                    run_id: lens.run_id,
                });
            } else {
                lens.state_x = nx;
                lens.state_y = ny;
                lens.state_w = nw;
                lens.state_h = nh;
                animations_active = true;
            }
            changed |= lens.sync_slots(engine)?;
        }

        // 3. Shared-Element Hero Transitions
        for (&id, hero) in &mut self.heroes {
            if !hero.active {
                continue;
            }
            let next = advance(hero.spring, hero.progress, hero.target, dt)?;
            if is_settled(next, hero.target, SETTLE_POS_EPS, SETTLE_VEL_EPS) {
                hero.progress = MotionState::new(hero.target, 0.0);
                hero.active = false;
                self.settled_events.push(SettledEvent {
                    controller_id: id,
                    run_id: hero.run_id,
                });
            } else {
                hero.progress = next;
                animations_active = true;
            }
            changed |= hero.sync_slots(engine)?;
        }

        // 4. 2-Axis Elastic Pivot Transforms
        for (&id, elastic) in &mut self.elastics {
            if !elastic.active {
                continue;
            }
            let nsx = advance(elastic.spring_sx, elastic.state_sx, elastic.target_sx, dt)?;
            let nsy = advance(elastic.spring_sy, elastic.state_sy, elastic.target_sy, dt)?;
            let ntx = advance(elastic.spring_pos, elastic.state_tx, elastic.target_tx, dt)?;
            let nty = advance(elastic.spring_pos, elastic.state_ty, elastic.target_ty, dt)?;

            elastic.state_sx = nsx;
            elastic.state_sy = nsy;
            elastic.state_tx = ntx;
            elastic.state_ty = nty;
            if elastic.is_settled() {
                elastic.state_sx = MotionState::new(elastic.target_sx, 0.0);
                elastic.state_sy = MotionState::new(elastic.target_sy, 0.0);
                elastic.state_tx = MotionState::new(elastic.target_tx, 0.0);
                elastic.state_ty = MotionState::new(elastic.target_ty, 0.0);
                elastic.active = false;
                self.settled_events.push(SettledEvent {
                    controller_id: id,
                    run_id: elastic.run_id,
                });
            } else {
                animations_active = true;
            }
            changed |= elastic.sync_slots(engine)?;
        }

        // 5. Fixed-Duration Eased Tweens (Scalar / Vec4 / Matrix)
        for (&id, tween) in &mut self.tweens {
            if !tween.active {
                continue;
            }
            changed |= tween.step_inner(engine, dt, now)?;
            if !tween.active {
                self.settled_events.push(SettledEvent {
                    controller_id: id,
                    run_id: tween.run_id,
                });
            } else {
                animations_active |= tween.is_active_animation();
                clocks_active |= tween.is_active_clock();
            }
        }

        // 6. Continuous Clock Drivers
        for clock in self.clocks.values_mut() {
            if !clock.running {
                continue;
            }
            let next_time = clock.time + dt * clock.speed;
            if !next_time.is_finite() {
                return Err(MotionError::InvalidState("clock time overflowed f32"));
            }
            clock.time = next_time;
            changed |= engine
                .set_slot(clock.slot, clock.time)
                .map_err(|_| MotionError::InvalidState("failed to update clock slot"))?;
            clocks_active = true;
        }

        if self.settled_events.len() > settled_start + 1 {
            self.settled_events[settled_start..].sort_by_key(|e| (e.run_id, e.controller_id));
        }

        changed |= self.sync_mappings(engine)?;
        Ok(MotionStepReport {
            animations_active,
            clocks_active,
            changed,
            has_settled_events: !self.settled_events.is_empty(),
        })
    }

    /// Drains all pending [`SettledEvent`] notifications accumulated since the last drain.
    ///
    /// Hosts must drop any `RefCell` borrow on [`MotionAdapterStore`] after calling this method
    /// and before invoking JS completion callbacks.
    pub fn drain_settled(&mut self) -> Vec<SettledEvent> {
        std::mem::take(&mut self.settled_events)
    }

    /// Returns `true` if there is at least one undrained [`SettledEvent`] waiting in the queue.
    #[must_use]
    pub fn has_pending_settled(&self) -> bool {
        !self.settled_events.is_empty()
    }

    /// Returns `true` if any finite animation controller (spring, lens, hero, elastic, or
    /// non-looping/delayed tween) is currently active (independent of continuous clocks).
    #[must_use]
    pub fn has_active_animations(&self) -> bool {
        self.springs.values().any(|c| c.active)
            || self.lenses.values().any(|c| c.active)
            || self.heroes.values().any(|c| c.active)
            || self.elastics.values().any(|c| c.active)
            || self
                .tweens
                .values()
                .any(TweenController::is_active_animation)
    }

    /// Returns `true` if at least one continuous clock controller (or looping tween after its
    /// initial delay) is currently running.
    #[must_use]
    pub fn has_active_clocks(&self) -> bool {
        self.clocks.values().any(|c| c.running)
            || self.tweens.values().any(TweenController::is_active_clock)
    }

    /// Returns `true` if any finite animation, continuous clock, or pending settled completion
    /// notification requires another host frame/dispatch turn.
    #[must_use]
    pub fn wants_next_frame(&self) -> bool {
        self.has_active_animations() || self.has_active_clocks() || self.has_pending_settled()
    }

    /// Returns `true` if controller `id` exists and is currently active (or running for clocks).
    #[must_use]
    pub fn is_controller_active(&self, id: u32) -> bool {
        if let Some(c) = self.springs.get(&id) {
            return c.active;
        }
        if let Some(c) = self.lenses.get(&id) {
            return c.active;
        }
        if let Some(c) = self.heroes.get(&id) {
            return c.active;
        }
        if let Some(c) = self.elastics.get(&id) {
            return c.active;
        }
        if let Some(c) = self.tweens.get(&id) {
            return c.active;
        }
        if let Some(c) = self.clocks.get(&id) {
            return c.running;
        }
        false
    }

    /// Returns the current monotonic `run_id` for any finite controller (`spring`, `lens`, `hero`,
    /// `elastic`, or `tween`), or `None` for clocks and unknown identifiers.
    #[must_use]
    pub fn current_run_id(&self, id: u32) -> Option<u64> {
        if let Some(c) = self.springs.get(&id) {
            return Some(c.run_id);
        }
        if let Some(c) = self.lenses.get(&id) {
            return Some(c.run_id);
        }
        if let Some(c) = self.heroes.get(&id) {
            return Some(c.run_id);
        }
        if let Some(c) = self.elastics.get(&id) {
            return Some(c.run_id);
        }
        if let Some(c) = self.tweens.get(&id) {
            return Some(c.run_id);
        }
        None
    }

    /// Returns a reference to a registered scalar spring controller.
    #[must_use]
    pub fn spring(&self, id: u32) -> Option<&SpringSlotController> {
        self.springs.get(&id)
    }

    /// Returns a reference to a registered Liquid Lens controller.
    #[must_use]
    pub fn liquid_lens(&self, id: u32) -> Option<&LiquidLensController> {
        self.lenses.get(&id)
    }

    /// Returns a reference to a registered Hero transition controller.
    #[must_use]
    pub fn hero(&self, id: u32) -> Option<&HeroTransitionController> {
        self.heroes.get(&id)
    }

    /// Returns a reference to a registered elastic pivot transform controller.
    #[must_use]
    pub fn elastic(&self, id: u32) -> Option<&ElasticTransformController> {
        self.elastics.get(&id)
    }

    /// Returns a reference to a registered fixed-duration tween controller.
    #[must_use]
    pub fn tween(&self, id: u32) -> Option<&TweenController> {
        self.tweens.get(&id)
    }

    /// Returns a reference to a registered clock controller.
    #[must_use]
    pub fn clock(&self, id: u32) -> Option<&ClockSlotController> {
        self.clocks.get(&id)
    }

    /// Returns the total number of registered controllers across all motion types.
    #[must_use]
    pub fn total_controllers(&self) -> usize {
        self.springs.len()
            + self.lenses.len()
            + self.heroes.len()
            + self.elastics.len()
            + self.tweens.len()
            + self.clocks.len()
    }

    /// Returns the number of registered continuous clock controllers.
    #[must_use]
    pub fn clock_count(&self) -> usize {
        self.clocks.len()
    }

    /// Returns the number of queued settled-completion notifications awaiting drain.
    #[must_use]
    pub fn pending_settled_count(&self) -> usize {
        self.settled_events.len()
    }

    fn allocate_id(&mut self) -> Result<u32, String> {
        if self.next_id == 0 {
            self.next_id = 1;
        }
        let id = self.next_id;
        self.next_id = self
            .next_id
            .checked_add(1)
            .ok_or_else(|| "motion controller id space exhausted".to_string())?;
        Ok(id)
    }

    fn allocate_run_id(&mut self) -> Result<u64, String> {
        if self.next_run_id == 0 {
            self.next_run_id = 1;
        }
        let run_id = self.next_run_id;
        if run_id > MAX_SAFE_JS_RUN_ID {
            return Err("motion run_id space exhausted".to_string());
        }
        self.next_run_id = run_id + 1;
        Ok(run_id)
    }

    fn clear_settled_for(&mut self, controller_id: u32) {
        self.settled_events
            .retain(|event| event.controller_id != controller_id);
    }
}

fn throw_js<'js>(ctx: &Ctx<'js>, msg: impl AsRef<str>) -> lim_rquickjs::rquickjs::Error {
    Exception::throw_message(ctx, msg.as_ref())
}

fn to_js_binding<'js, T>(
    ctx: &Ctx<'js>,
    res: Result<T, BindingError>,
) -> lim_rquickjs::rquickjs::Result<T> {
    res.map_err(|e| throw_js(ctx, e.to_string()))
}

fn require_f32(val: &Value<'_>, field: &str) -> Result<f32, String> {
    let raw = if let Some(i) = val.as_int() {
        i as f64
    } else if let Some(f) = val.as_float() {
        f
    } else {
        return Err(format!(
            "TypeMismatch: expected number for '{field}', got {:?}",
            val.type_of()
        ));
    };
    if !raw.is_finite() {
        return Err(format!("InvalidSpec: '{field}' must be finite"));
    }
    let f = raw as f32;
    if !f.is_finite() {
        return Err(format!("InvalidSpec: '{field}' overflowed f32"));
    }
    Ok(f)
}

fn get_req_f32(obj: &Object<'_>, field: &str) -> Result<f32, String> {
    let val: Value<'_> = obj.get(field).map_err(|e| format!("JsError: {e}"))?;
    require_f32(&val, field)
}

fn get_opt_f32(obj: &Object<'_>, field: &str, default: f32) -> Result<f32, String> {
    let val: Value<'_> = obj.get(field).map_err(|e| format!("JsError: {e}"))?;
    if val.is_undefined() || val.is_null() {
        return Ok(default);
    }
    require_f32(&val, field)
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

fn parse_vec2(val: &Value<'_>, field: &str) -> Result<[f32; 2], String> {
    let Some(arr) = val.as_array() else {
        return Err(format!(
            "TypeMismatch: expected [number, number] for '{field}', got {:?}",
            val.type_of()
        ));
    };
    if arr.len() != 2 {
        return Err(format!(
            "InvalidSpec: '{field}' must have length 2, got {}",
            arr.len()
        ));
    }
    let v0: Value<'_> = arr.get(0).map_err(|e| format!("JsError: {e}"))?;
    let v1: Value<'_> = arr.get(1).map_err(|e| format!("JsError: {e}"))?;
    Ok([require_f32(&v0, field)?, require_f32(&v1, field)?])
}

fn parse_vec4(val: &Value<'_>, field: &str) -> Result<[f32; 4], String> {
    let Some(arr) = val.as_array() else {
        return Err(format!(
            "TypeMismatch: expected [number, number, number, number] for '{field}', got {:?}",
            val.type_of()
        ));
    };
    if arr.len() != 4 {
        return Err(format!(
            "InvalidSpec: '{field}' must have length 4, got {}",
            arr.len()
        ));
    }
    let mut out = [0.0f32; 4];
    for (i, dst) in out.iter_mut().enumerate() {
        let v: Value<'_> = arr.get(i).map_err(|e| format!("JsError: {e}"))?;
        *dst = require_f32(&v, field)?;
    }
    Ok(out)
}

fn vec4_to_js<'js>(ctx: &Ctx<'js>, v: [f32; 4]) -> lim_rquickjs::rquickjs::Result<Array<'js>> {
    let arr = Array::new(ctx.clone())?;
    for (idx, item) in v.iter().enumerate() {
        arr.set(idx, f64::from(*item))?;
    }
    Ok(arr)
}

fn require_bool(val: &Value<'_>, field: &str) -> Result<bool, String> {
    val.as_bool().ok_or_else(|| {
        format!(
            "TypeMismatch: expected boolean for '{field}', got {:?}",
            val.type_of()
        )
    })
}

fn opt_object<'a, 'js>(
    val: &'a Option<Value<'js>>,
    label: &str,
) -> Result<Option<&'a Object<'js>>, String> {
    match val {
        None => Ok(None),
        Some(v) if v.is_undefined() || v.is_null() => Ok(None),
        Some(v) => {
            if v.as_array().is_some() {
                return Err(format!(
                    "TypeMismatch: expected object for {label}, got Array"
                ));
            }
            v.as_object()
                .ok_or_else(|| {
                    format!(
                        "TypeMismatch: expected object for {label}, got {:?}",
                        v.type_of()
                    )
                })
                .map(Some)
        }
    }
}

fn parse_curve_spec(val: &Value<'_>) -> Result<TweenCurve, String> {
    if let Some(s) = val.as_string() {
        let name = s.to_string().map_err(|e| format!("JsError: {e}"))?;
        return match name.as_str() {
            "linear" => Ok(TweenCurve::Linear),
            "ease" => Ok(TweenCurve::Ease),
            "smooth" => Ok(TweenCurve::Smooth),
            "cover" => Ok(TweenCurve::Cover),
            "springCurve" => Ok(TweenCurve::SpringCurve),
            other => Err(format!(
                "InvalidSpec: unsupported tween curve '{other}'; expected 'linear', 'ease', 'smooth', 'cover', 'springCurve', [x1, y1, x2, y2], or {{ kind: 'cubicBezier', x1, y1, x2, y2 }}"
            )),
        };
    }
    if val.as_array().is_some() {
        let [x1, y1, x2, y2] = parse_vec4(val, "curve")?;
        return TweenCurve::cubic_bezier(x1, y1, x2, y2).map_err(|e| format!("MotionError: {e}"));
    }
    if let Some(obj) = val.as_object() {
        let kind_val: Value<'_> = obj.get("kind").map_err(|e| format!("JsError: {e}"))?;
        let Some(kind_str) = kind_val.as_string() else {
            return Err(
                "InvalidSpec: curve object must have string field kind: 'cubicBezier'".to_string(),
            );
        };
        let kind = kind_str.to_string().map_err(|e| format!("JsError: {e}"))?;
        if kind != "cubicBezier" {
            return Err(format!(
                "InvalidSpec: unsupported curve kind '{kind}'; expected 'cubicBezier'"
            ));
        }
        let x1 = get_req_f32(obj, "x1")?;
        let y1 = get_req_f32(obj, "y1")?;
        let x2 = get_req_f32(obj, "x2")?;
        let y2 = get_req_f32(obj, "y2")?;
        return TweenCurve::cubic_bezier(x1, y1, x2, y2).map_err(|e| format!("MotionError: {e}"));
    }
    Err(format!(
        "TypeMismatch: expected curve name, [x1, y1, x2, y2], or cubicBezier object, got {:?}",
        val.type_of()
    ))
}

fn get_opt_curve(obj: &Object<'_>, field: &str) -> Result<Option<TweenCurve>, String> {
    let val: Value<'_> = obj.get(field).map_err(|e| format!("JsError: {e}"))?;
    if val.is_undefined() || val.is_null() {
        return Ok(None);
    }
    parse_curve_spec(&val).map(Some)
}

fn get_opt_non_neg_f32(obj: &Object<'_>, field: &str) -> Result<Option<f32>, String> {
    let val: Value<'_> = obj.get(field).map_err(|e| format!("JsError: {e}"))?;
    if val.is_undefined() || val.is_null() {
        return Ok(None);
    }
    let v = require_f32(&val, field)?;
    if v < 0.0 {
        return Err(format!("InvalidSpec: '{field}' must be >= 0"));
    }
    Ok(Some(v))
}

fn get_opt_f32_some(obj: &Object<'_>, field: &str) -> Result<Option<f32>, String> {
    let val: Value<'_> = obj.get(field).map_err(|e| format!("JsError: {e}"))?;
    if val.is_undefined() || val.is_null() {
        return Ok(None);
    }
    require_f32(&val, field).map(Some)
}

fn get_opt_vec2(obj: &Object<'_>, field: &str) -> Result<Option<[f32; 2]>, String> {
    let val: Value<'_> = obj.get(field).map_err(|e| format!("JsError: {e}"))?;
    if val.is_undefined() || val.is_null() {
        return Ok(None);
    }
    parse_vec2(&val, field).map(Some)
}

fn get_opt_vec4(obj: &Object<'_>, field: &str) -> Result<Option<[f32; 4]>, String> {
    let val: Value<'_> = obj.get(field).map_err(|e| format!("JsError: {e}"))?;
    if val.is_undefined() || val.is_null() {
        return Ok(None);
    }
    parse_vec4(&val, field).map(Some)
}

fn get_opt_bool(obj: &Object<'_>, field: &str, default: bool) -> Result<bool, String> {
    let val: Value<'_> = obj.get(field).map_err(|e| format!("JsError: {e}"))?;
    if val.is_undefined() || val.is_null() {
        return Ok(default);
    }
    require_bool(&val, field)
}

fn get_opt_repeat(obj: &Object<'_>, field: &str) -> Result<TweenRepeat, String> {
    let val: Value<'_> = obj.get(field).map_err(|e| format!("JsError: {e}"))?;
    if val.is_undefined() || val.is_null() {
        return Ok(TweenRepeat::None);
    }
    let Some(s) = val.as_string() else {
        return Err(format!(
            "InvalidSpec: expected 'none' or 'loop' for '{field}', got {:?}",
            val.type_of()
        ));
    };
    let name = s.to_string().map_err(|e| format!("JsError: {e}"))?;
    match name.as_str() {
        "none" => Ok(TweenRepeat::None),
        "loop" => Ok(TweenRepeat::Loop),
        other => Err(format!(
            "InvalidSpec: unsupported tween repeat '{other}'; expected 'none' or 'loop'"
        )),
    }
}

struct TweenCommonStartOpts {
    duration_opt: Option<f32>,
    curve_opt: Option<TweenCurve>,
    delay_secs: f32,
    repeat: TweenRepeat,
    reduced: bool,
}

fn parse_tween_common_start_opts(
    opts: Option<&Object<'_>>,
) -> Result<TweenCommonStartOpts, String> {
    let Some(obj) = opts else {
        return Ok(TweenCommonStartOpts {
            duration_opt: None,
            curve_opt: None,
            delay_secs: 0.0,
            repeat: TweenRepeat::None,
            reduced: false,
        });
    };
    let duration_opt = get_opt_non_neg_f32(obj, "durationSecs")?;
    let curve_opt = get_opt_curve(obj, "curve")?;
    let raw_delay = get_opt_non_neg_f32(obj, "delaySecs")?.unwrap_or(0.0);
    let repeat = get_opt_repeat(obj, "repeat")?;
    let reduced = get_opt_bool(obj, "reducedMotion", false)?;
    Ok(TweenCommonStartOpts {
        duration_opt,
        curve_opt,
        delay_secs: if raw_delay <= 0.0 { 0.0 } else { raw_delay },
        repeat,
        reduced,
    })
}

/// Converts a [`SettledEvent`] into its JS object representation `{ controllerId, runId }`.
pub fn settled_event_to_js<'js>(
    ctx: &Ctx<'js>,
    event: &SettledEvent,
) -> lim_rquickjs::rquickjs::Result<Object<'js>> {
    let obj = Object::new(ctx.clone())?;
    obj.set("controllerId", event.controller_id)?;
    obj.set("runId", event.run_id as f64)?;
    Ok(obj)
}

/// Converts a slice of [`SettledEvent`] values into a JS `Array<{ controllerId, runId }>`.
pub fn settled_events_to_js<'js>(
    ctx: &Ctx<'js>,
    events: &[SettledEvent],
) -> lim_rquickjs::rquickjs::Result<Array<'js>> {
    let arr = Array::new(ctx.clone())?;
    for (idx, event) in events.iter().enumerate() {
        arr.set(idx, settled_event_to_js(ctx, event)?)?;
    }
    Ok(arr)
}

/// Dispatches `events` to `bridge.dispatchMotionSettled(events)` when `events` is non-empty and
/// `bridge.dispatchMotionSettled` is a function.
///
/// Hosts must call [`MotionAdapterStore::drain_settled`] and drop the `RefCell` borrow **before**
/// invoking this helper so JS callbacks may freely re-enter `__lim_motion` without triggering a
/// reentrant borrow error.
///
/// Returns `Ok(true)` if the callback was invoked, or `Ok(false)` when `events` is empty or
/// `bridge.dispatchMotionSettled` is missing or not a function.
pub fn dispatch_settled_in_ctx<'js>(
    ctx: &Ctx<'js>,
    bridge: &Object<'js>,
    events: &[SettledEvent],
) -> lim_rquickjs::rquickjs::Result<bool> {
    if events.is_empty() {
        return Ok(false);
    }
    let Ok(dispatch_fn) = bridge.get::<_, Function<'js>>("dispatchMotionSettled") else {
        return Ok(false);
    };
    let arr = settled_events_to_js(ctx, events)?;
    let _: Value<'js> = dispatch_fn.call((This(bridge.clone()), arr))?;
    Ok(true)
}

/// Installs the global `__lim_motion` namespace into `ctx` for explicit static registration.
pub fn install<'js>(
    ctx: &Ctx<'js>,
    engine: EngineHandle,
    store: Rc<RefCell<MotionAdapterStore>>,
) -> lim_rquickjs::rquickjs::Result<()> {
    let ns = Object::new(ctx.clone())?;

    mapping::install(ctx, &ns, engine.clone(), Rc::clone(&store))?;

    // createSpring(slot, params) -> number
    {
        let eng = engine.clone();
        let st = Rc::clone(&store);
        ns.set(
            "createSpring",
            Function::new(
                ctx.clone(),
                move |ctx: Ctx<'js>,
                      slot_val: Value<'js>,
                      params_val: Value<'js>|
                      -> lim_rquickjs::rquickjs::Result<u32> {
                    let slot = to_js_binding(&ctx, eng.extract_slot_scalar(&slot_val))?;
                    mapping::check_target(&ctx, &st, slot.erase())?;
                    let Some(obj) = params_val.as_object() else {
                        return Err(throw_js(
                            &ctx,
                            "TypeMismatch: expected params object for createSpring",
                        ));
                    };
                    let stiffness = get_req_f32(obj, "stiffness").map_err(|m| throw_js(&ctx, m))?;
                    let damping = get_req_f32(obj, "damping").map_err(|m| throw_js(&ctx, m))?;
                    let mass = get_opt_f32(obj, "mass", 1.0).map_err(|m| throw_js(&ctx, m))?;
                    let initial = get_opt_f32(obj, "initial", 0.0).map_err(|m| throw_js(&ctx, m))?;

                    let spring = Spring::new(stiffness, damping, mass)
                        .map_err(|e| throw_js(&ctx, format!("MotionError: {e}")))?;

                    to_js_binding(&ctx, eng.with_engine(|e| e.set_slot(slot, initial).map(|_| ())))?;

                    let mut guard = st
                        .try_borrow_mut()
                        .map_err(|_| throw_js(&ctx, "ReentrantBorrow: MotionAdapterStore"))?;
                    let id = guard.allocate_id().map_err(|m| throw_js(&ctx, m))?;
                    guard.springs.insert(
                        id,
                        SpringSlotController {
                            spring,
                            state: MotionState::new(initial, 0.0),
                            target: initial,
                            slot,
                            run_id: 0,
                            active: false,
                        },
                    );
                    Ok(id)
                },
            )?,
        )?;
    }

    // setSpringTarget(id, target)
    {
        let st = Rc::clone(&store);
        ns.set(
            "setSpringTarget",
            Function::new(
                ctx.clone(),
                move |ctx: Ctx<'js>,
                      id_val: Value<'js>,
                      target_val: Value<'js>|
                      -> lim_rquickjs::rquickjs::Result<()> {
                    let id = parse_u32(&id_val, "id").map_err(|m| throw_js(&ctx, m))?;
                    let target = require_f32(&target_val, "target").map_err(|m| throw_js(&ctx, m))?;
                    let mut guard = st
                        .try_borrow_mut()
                        .map_err(|_| throw_js(&ctx, "ReentrantBorrow: MotionAdapterStore"))?;
                    if !guard.springs.contains_key(&id) {
                        return Err(throw_js(
                            &ctx,
                            format!("InvalidHandle: unknown spring id {id}"),
                        ));
                    }
                    let run_id = guard.allocate_run_id().map_err(|m| throw_js(&ctx, m))?;
                    guard.clear_settled_for(id);
                    if let Some(ctrl) = guard.springs.get_mut(&id) {
                        ctrl.target = target;
                        ctrl.run_id = run_id;
                        ctrl.active =
                            !is_settled(ctrl.state, target, SETTLE_POS_EPS, SETTLE_VEL_EPS);
                    }
                    Ok(())
                },
            )?,
        )?;
    }

    // snapSpring(id, value)
    {
        let eng = engine.clone();
        let st = Rc::clone(&store);
        ns.set(
            "snapSpring",
            Function::new(
                ctx.clone(),
                move |ctx: Ctx<'js>, id_val: Value<'js>, value_val: Value<'js>| {
                    let id = parse_u32(&id_val, "id").map_err(|m| throw_js(&ctx, m))?;
                    let value = require_f32(&value_val, "value").map_err(|m| throw_js(&ctx, m))?;
                    let slot = {
                        let mut guard = st
                            .try_borrow_mut()
                            .map_err(|_| throw_js(&ctx, "ReentrantBorrow: MotionAdapterStore"))?;
                        if !guard.springs.contains_key(&id) {
                            return Err(throw_js(
                                &ctx,
                                format!("InvalidHandle: unknown spring id {id}"),
                            ));
                        }
                        let run_id = guard.allocate_run_id().map_err(|m| throw_js(&ctx, m))?;
                        guard.clear_settled_for(id);
                        let ctrl = guard.springs.get_mut(&id).ok_or_else(|| {
                            throw_js(&ctx, format!("InvalidHandle: unknown spring id {id}"))
                        })?;
                        ctrl.state = MotionState::new(value, 0.0);
                        ctrl.target = value;
                        ctrl.run_id = run_id;
                        ctrl.active = false;
                        ctrl.slot
                    };
                    to_js_binding(&ctx, eng.with_engine(|e| e.set_slot(slot, value).map(|_| ())))
                },
            )?,
        )?;
    }

    // impulseSpring(id, dv)
    {
        let st = Rc::clone(&store);
        ns.set(
            "impulseSpring",
            Function::new(
                ctx.clone(),
                move |ctx: Ctx<'js>,
                      id_val: Value<'js>,
                      dv_val: Value<'js>|
                      -> lim_rquickjs::rquickjs::Result<()> {
                    let id = parse_u32(&id_val, "id").map_err(|m| throw_js(&ctx, m))?;
                    let dv = require_f32(&dv_val, "dv").map_err(|m| throw_js(&ctx, m))?;
                    let mut guard = st
                        .try_borrow_mut()
                        .map_err(|_| throw_js(&ctx, "ReentrantBorrow: MotionAdapterStore"))?;
                    let next_vel = {
                        let ctrl = guard.springs.get(&id).ok_or_else(|| {
                            throw_js(&ctx, format!("InvalidHandle: unknown spring id {id}"))
                        })?;
                        let v = ctrl.state.velocity + dv;
                        if !v.is_finite() {
                            return Err(throw_js(
                                &ctx,
                                "InvalidSpec: spring impulse overflowed f32",
                            ));
                        }
                        v
                    };
                    let run_id = guard.allocate_run_id().map_err(|m| throw_js(&ctx, m))?;
                    guard.clear_settled_for(id);
                    if let Some(ctrl) = guard.springs.get_mut(&id) {
                        ctrl.state.velocity = next_vel;
                        ctrl.run_id = run_id;
                        ctrl.active =
                            !is_settled(ctrl.state, ctrl.target, SETTLE_POS_EPS, SETTLE_VEL_EPS);
                    }
                    Ok(())
                },
            )?,
        )?;
    }

    // destroySpring(id)
    {
        let st = Rc::clone(&store);
        ns.set(
            "destroySpring",
            Function::new(
                ctx.clone(),
                move |ctx: Ctx<'js>, id_val: Value<'js>| -> lim_rquickjs::rquickjs::Result<()> {
                    let id = parse_u32(&id_val, "id").map_err(|m| throw_js(&ctx, m))?;
                    let mut guard = st
                        .try_borrow_mut()
                        .map_err(|_| throw_js(&ctx, "ReentrantBorrow: MotionAdapterStore"))?;
                    if guard.springs.remove(&id).is_none() {
                        return Err(throw_js(
                            &ctx,
                            format!("InvalidHandle: unknown spring id {id}"),
                        ));
                    }
                    guard.clear_settled_for(id);
                    Ok(())
                },
            )?,
        )?;
    }

    // createLiquidLens(geomSlot, params) -> number
    {
        let eng = engine.clone();
        let st = Rc::clone(&store);
        ns.set(
            "createLiquidLens",
            Function::new(
                ctx.clone(),
                move |ctx: Ctx<'js>,
                      geom_slot_val: Value<'js>,
                      params_val: Value<'js>|
                      -> lim_rquickjs::rquickjs::Result<u32> {
                    let geom_slot = to_js_binding(&ctx, eng.extract_slot_vec4(&geom_slot_val))?;
                    let Some(obj) = params_val.as_object() else {
                        return Err(throw_js(
                            &ctx,
                            "TypeMismatch: expected params object for createLiquidLens",
                        ));
                    };
                    let stiffness = get_req_f32(obj, "stiffness").map_err(|m| throw_js(&ctx, m))?;
                    let damping = get_req_f32(obj, "damping").map_err(|m| throw_js(&ctx, m))?;
                    let stretch_factor =
                        get_opt_f32(obj, "stretchFactor", DEFAULT_LENS_STRETCH_FACTOR)
                            .map_err(|m| throw_js(&ctx, m))?;
                    if stretch_factor < 0.0 {
                        return Err(throw_js(
                            &ctx,
                            "InvalidSpec: 'stretchFactor' must be >= 0",
                        ));
                    }
                    let x = get_req_f32(obj, "x").map_err(|m| throw_js(&ctx, m))?;
                    let y = get_req_f32(obj, "y").map_err(|m| throw_js(&ctx, m))?;
                    let width = get_req_f32(obj, "width").map_err(|m| throw_js(&ctx, m))?;
                    let height = get_req_f32(obj, "height").map_err(|m| throw_js(&ctx, m))?;
                    if width < 0.0 || height < 0.0 {
                        return Err(throw_js(
                            &ctx,
                            "InvalidSpec: liquid lens 'width' and 'height' must be >= 0",
                        ));
                    }

                    let deform_slot_val: Value<'_> = obj.get("deformSlot")?;
                    let deform_slot =
                        if deform_slot_val.is_undefined() || deform_slot_val.is_null() {
                            None
                        } else {
                            Some(to_js_binding(&ctx, eng.extract_slot_vec4(&deform_slot_val))?)
                        };
                    mapping::check_target(&ctx, &st, geom_slot.erase())?;
                    if let Some(s) = deform_slot {
                        mapping::check_target(&ctx, &st, s.erase())?;
                    }

                    let spring = Spring::new(stiffness, damping, 1.0)
                        .map_err(|e| throw_js(&ctx, format!("MotionError: {e}")))?;

                    let lens = LiquidLensController {
                        spring_x: spring,
                        spring_y: spring,
                        spring_w: spring,
                        spring_h: spring,
                        stretch_factor,
                        geom_slot,
                        deform_slot,
                        state_x: MotionState::new(x, 0.0),
                        state_y: MotionState::new(y, 0.0),
                        state_w: MotionState::new(width, 0.0),
                        state_h: MotionState::new(height, 0.0),
                        target_x: x,
                        target_y: y,
                        target_w: width,
                        target_h: height,
                        run_id: 0,
                        active: false,
                    };

                    let (init_geom, init_deform) = lens.compute_geom_and_deform();
                    to_js_binding(
                        &ctx,
                        eng.with_engine(|e| {
                            e.set_slot(geom_slot, init_geom)?;
                            if let Some(ds) = deform_slot {
                                e.set_slot(ds, init_deform)?;
                            }
                            Ok(())
                        }),
                    )?;

                    let mut guard = st
                        .try_borrow_mut()
                        .map_err(|_| throw_js(&ctx, "ReentrantBorrow: MotionAdapterStore"))?;
                    let id = guard.allocate_id().map_err(|m| throw_js(&ctx, m))?;
                    guard.lenses.insert(id, lens);
                    Ok(id)
                },
            )?,
        )?;
    }

    // setLensTarget(id, x, y, width, height)
    {
        let st = Rc::clone(&store);
        ns.set(
            "setLensTarget",
            Function::new(
                ctx.clone(),
                move |ctx: Ctx<'js>,
                      id_val: Value<'js>,
                      x_val: Value<'js>,
                      y_val: Value<'js>,
                      w_val: Value<'js>,
                      h_val: Value<'js>|
                      -> lim_rquickjs::rquickjs::Result<()> {
                    let id = parse_u32(&id_val, "id").map_err(|m| throw_js(&ctx, m))?;
                    let x = require_f32(&x_val, "x").map_err(|m| throw_js(&ctx, m))?;
                    let y = require_f32(&y_val, "y").map_err(|m| throw_js(&ctx, m))?;
                    let w = require_f32(&w_val, "width").map_err(|m| throw_js(&ctx, m))?;
                    let h = require_f32(&h_val, "height").map_err(|m| throw_js(&ctx, m))?;
                    if w < 0.0 || h < 0.0 {
                        return Err(throw_js(
                            &ctx,
                            "InvalidSpec: liquid lens 'width' and 'height' must be >= 0",
                        ));
                    }
                    let mut guard = st
                        .try_borrow_mut()
                        .map_err(|_| throw_js(&ctx, "ReentrantBorrow: MotionAdapterStore"))?;
                    if !guard.lenses.contains_key(&id) {
                        return Err(throw_js(
                            &ctx,
                            format!("InvalidHandle: unknown liquid lens id {id}"),
                        ));
                    }
                    let run_id = guard.allocate_run_id().map_err(|m| throw_js(&ctx, m))?;
                    guard.clear_settled_for(id);
                    if let Some(lens) = guard.lenses.get_mut(&id) {
                        lens.target_x = x;
                        lens.target_y = y;
                        lens.target_w = w;
                        lens.target_h = h;
                        lens.run_id = run_id;
                        lens.active = true;
                    }
                    Ok(())
                },
            )?,
        )?;
    }

    // snapLens(id, x, y, width, height)
    {
        let eng = engine.clone();
        let st = Rc::clone(&store);
        ns.set(
            "snapLens",
            Function::new(
                ctx.clone(),
                move |ctx: Ctx<'js>,
                      id_val: Value<'js>,
                      x_val: Value<'js>,
                      y_val: Value<'js>,
                      w_val: Value<'js>,
                      h_val: Value<'js>| {
                    let id = parse_u32(&id_val, "id").map_err(|m| throw_js(&ctx, m))?;
                    let x = require_f32(&x_val, "x").map_err(|m| throw_js(&ctx, m))?;
                    let y = require_f32(&y_val, "y").map_err(|m| throw_js(&ctx, m))?;
                    let w = require_f32(&w_val, "width").map_err(|m| throw_js(&ctx, m))?;
                    let h = require_f32(&h_val, "height").map_err(|m| throw_js(&ctx, m))?;
                    if w < 0.0 || h < 0.0 {
                        return Err(throw_js(
                            &ctx,
                            "InvalidSpec: liquid lens 'width' and 'height' must be >= 0",
                        ));
                    }
                    let (geom_slot, deform_slot, geom, deform) = {
                        let mut guard = st
                            .try_borrow_mut()
                            .map_err(|_| throw_js(&ctx, "ReentrantBorrow: MotionAdapterStore"))?;
                        if !guard.lenses.contains_key(&id) {
                            return Err(throw_js(
                                &ctx,
                                format!("InvalidHandle: unknown liquid lens id {id}"),
                            ));
                        }
                        let run_id = guard.allocate_run_id().map_err(|m| throw_js(&ctx, m))?;
                        guard.clear_settled_for(id);
                        let lens = guard.lenses.get_mut(&id).ok_or_else(|| {
                            throw_js(&ctx, format!("InvalidHandle: unknown liquid lens id {id}"))
                        })?;
                        lens.state_x = MotionState::new(x, 0.0);
                        lens.state_y = MotionState::new(y, 0.0);
                        lens.state_w = MotionState::new(w, 0.0);
                        lens.state_h = MotionState::new(h, 0.0);
                        lens.target_x = x;
                        lens.target_y = y;
                        lens.target_w = w;
                        lens.target_h = h;
                        lens.run_id = run_id;
                        lens.active = false;
                        let (geom, deform) = lens.compute_geom_and_deform();
                        (lens.geom_slot, lens.deform_slot, geom, deform)
                    };
                    to_js_binding(
                        &ctx,
                        eng.with_engine(|e| {
                            e.set_slot(geom_slot, geom)?;
                            if let Some(ds) = deform_slot {
                                e.set_slot(ds, deform)?;
                            }
                            Ok(())
                        }),
                    )
                },
            )?,
        )?;
    }

    // impulseLens(id, dvx, dvy, dvw, dvh)
    {
        let st = Rc::clone(&store);
        ns.set(
            "impulseLens",
            Function::new(
                ctx.clone(),
                move |ctx: Ctx<'js>,
                      id_val: Value<'js>,
                      dvx_val: Value<'js>,
                      dvy_val: Value<'js>,
                      dvw_val: Value<'js>,
                      dvh_val: Value<'js>|
                      -> lim_rquickjs::rquickjs::Result<()> {
                    let id = parse_u32(&id_val, "id").map_err(|m| throw_js(&ctx, m))?;
                    let dvx = require_f32(&dvx_val, "dvx").map_err(|m| throw_js(&ctx, m))?;
                    let dvy = require_f32(&dvy_val, "dvy").map_err(|m| throw_js(&ctx, m))?;
                    let dvw = require_f32(&dvw_val, "dvw").map_err(|m| throw_js(&ctx, m))?;
                    let dvh = require_f32(&dvh_val, "dvh").map_err(|m| throw_js(&ctx, m))?;
                    let mut guard = st
                        .try_borrow_mut()
                        .map_err(|_| throw_js(&ctx, "ReentrantBorrow: MotionAdapterStore"))?;
                    let (nx, ny, nw, nh) = {
                        let lens = guard.lenses.get(&id).ok_or_else(|| {
                            throw_js(&ctx, format!("InvalidHandle: unknown liquid lens id {id}"))
                        })?;
                        let nx = lens.state_x.velocity + dvx;
                        let ny = lens.state_y.velocity + dvy;
                        let nw = lens.state_w.velocity + dvw;
                        let nh = lens.state_h.velocity + dvh;
                        if !nx.is_finite() || !ny.is_finite() || !nw.is_finite() || !nh.is_finite()
                        {
                            return Err(throw_js(
                                &ctx,
                                "InvalidSpec: liquid lens impulse overflowed f32",
                            ));
                        }
                        (nx, ny, nw, nh)
                    };
                    let run_id = guard.allocate_run_id().map_err(|m| throw_js(&ctx, m))?;
                    guard.clear_settled_for(id);
                    if let Some(lens) = guard.lenses.get_mut(&id) {
                        lens.state_x.velocity = nx;
                        lens.state_y.velocity = ny;
                        lens.state_w.velocity = nw;
                        lens.state_h.velocity = nh;
                        lens.run_id = run_id;
                        lens.active = true;
                    }
                    Ok(())
                },
            )?,
        )?;
    }

    // destroyLiquidLens(id)
    {
        let st = Rc::clone(&store);
        ns.set(
            "destroyLiquidLens",
            Function::new(
                ctx.clone(),
                move |ctx: Ctx<'js>, id_val: Value<'js>| -> lim_rquickjs::rquickjs::Result<()> {
                    let id = parse_u32(&id_val, "id").map_err(|m| throw_js(&ctx, m))?;
                    let mut guard = st
                        .try_borrow_mut()
                        .map_err(|_| throw_js(&ctx, "ReentrantBorrow: MotionAdapterStore"))?;
                    if guard.lenses.remove(&id).is_none() {
                        return Err(throw_js(
                            &ctx,
                            format!("InvalidHandle: unknown liquid lens id {id}"),
                        ));
                    }
                    guard.clear_settled_for(id);
                    Ok(())
                },
            )?,
        )?;
    }

    // createHero(matrixSlot, alphaSlot | null, params) -> number
    {
        let eng = engine.clone();
        let st = Rc::clone(&store);
        ns.set(
            "createHero",
            Function::new(
                ctx.clone(),
                move |ctx: Ctx<'js>,
                      matrix_slot_val: Value<'js>,
                      alpha_slot_val: Value<'js>,
                      params_val: Value<'js>|
                      -> lim_rquickjs::rquickjs::Result<u32> {
                    let matrix_slot =
                        to_js_binding(&ctx, eng.extract_slot_matrix(&matrix_slot_val))?;
                    let alpha_slot =
                        if alpha_slot_val.is_undefined() || alpha_slot_val.is_null() {
                            None
                        } else {
                            Some(to_js_binding(&ctx, eng.extract_slot_scalar(&alpha_slot_val))?)
                        };
                    mapping::check_target(&ctx, &st, matrix_slot.erase())?;
                    if let Some(s) = alpha_slot {
                        mapping::check_target(&ctx, &st, s.erase())?;
                    }
                    let Some(obj) = params_val.as_object() else {
                        return Err(throw_js(
                            &ctx,
                            "TypeMismatch: expected params object for createHero",
                        ));
                    };
                    let stiffness = get_req_f32(obj, "stiffness").map_err(|m| throw_js(&ctx, m))?;
                    let damping = get_req_f32(obj, "damping").map_err(|m| throw_js(&ctx, m))?;
                    let mass = get_opt_f32(obj, "mass", 1.0).map_err(|m| throw_js(&ctx, m))?;
                    let spring = Spring::new(stiffness, damping, mass)
                        .map_err(|e| throw_js(&ctx, format!("MotionError: {e}")))?;

                    let mut guard = st
                        .try_borrow_mut()
                        .map_err(|_| throw_js(&ctx, "ReentrantBorrow: MotionAdapterStore"))?;
                    let id = guard.allocate_id().map_err(|m| throw_js(&ctx, m))?;
                    guard.heroes.insert(
                        id,
                        HeroTransitionController {
                            spring,
                            progress: MotionState::new(0.0, 0.0),
                            target: 0.0,
                            src: [0.0, 0.0, 1.0, 1.0],
                            dst: [0.0, 0.0, 1.0, 1.0],
                            matrix_slot,
                            alpha_slot,
                            run_id: 0,
                            active: false,
                        },
                    );
                    Ok(id)
                },
            )?,
        )?;
    }

    // setHeroState(id, src, dst, targetProgress, initialProgress?)
    {
        let eng = engine.clone();
        let st = Rc::clone(&store);
        ns.set(
            "setHeroState",
            Function::new(
                ctx.clone(),
                move |ctx: Ctx<'js>,
                      id_val: Value<'js>,
                      src_val: Value<'js>,
                      dst_val: Value<'js>,
                      target_val: Value<'js>,
                      initial_val: Opt<Value<'js>>| {
                    let id = parse_u32(&id_val, "id").map_err(|m| throw_js(&ctx, m))?;
                    let src = parse_vec4(&src_val, "src").map_err(|m| throw_js(&ctx, m))?;
                    let dst = parse_vec4(&dst_val, "dst").map_err(|m| throw_js(&ctx, m))?;
                    let target =
                        require_f32(&target_val, "targetProgress").map_err(|m| throw_js(&ctx, m))?;
                    let initial = match initial_val.0 {
                        Some(v) if !v.is_undefined() && !v.is_null() => {
                            Some(require_f32(&v, "initialProgress").map_err(|m| throw_js(&ctx, m))?)
                        }
                        _ => None,
                    };

                    let (matrix_slot, alpha_slot, matrix, alpha) = {
                        let mut guard = st
                            .try_borrow_mut()
                            .map_err(|_| throw_js(&ctx, "ReentrantBorrow: MotionAdapterStore"))?;
                        if !guard.heroes.contains_key(&id) {
                            return Err(throw_js(
                                &ctx,
                                format!("InvalidHandle: unknown hero id {id}"),
                            ));
                        }
                        let run_id = guard.allocate_run_id().map_err(|m| throw_js(&ctx, m))?;
                        guard.clear_settled_for(id);
                        let hero = guard.heroes.get_mut(&id).ok_or_else(|| {
                            throw_js(&ctx, format!("InvalidHandle: unknown hero id {id}"))
                        })?;
                        hero.src = src;
                        hero.dst = dst;
                        hero.target = target;
                        if let Some(init_p) = initial {
                            hero.progress = MotionState::new(init_p, 0.0);
                        }
                        hero.run_id = run_id;
                        hero.active =
                            !is_settled(hero.progress, target, SETTLE_POS_EPS, SETTLE_VEL_EPS);
                        let (m, a) = hero.compute_matrix_and_alpha();
                        (hero.matrix_slot, hero.alpha_slot, m, a)
                    };

                    to_js_binding(
                        &ctx,
                        eng.with_engine(|e| {
                            e.set_slot(matrix_slot, matrix)?;
                            if let Some(a_slot) = alpha_slot {
                                e.set_slot(a_slot, alpha)?;
                            }
                            Ok(())
                        }),
                    )
                },
            )?,
        )?;
    }

    // impulseHero(id, dv)
    {
        let st = Rc::clone(&store);
        ns.set(
            "impulseHero",
            Function::new(
                ctx.clone(),
                move |ctx: Ctx<'js>,
                      id_val: Value<'js>,
                      dv_val: Value<'js>|
                      -> lim_rquickjs::rquickjs::Result<()> {
                    let id = parse_u32(&id_val, "id").map_err(|m| throw_js(&ctx, m))?;
                    let dv = require_f32(&dv_val, "dv").map_err(|m| throw_js(&ctx, m))?;
                    let mut guard = st
                        .try_borrow_mut()
                        .map_err(|_| throw_js(&ctx, "ReentrantBorrow: MotionAdapterStore"))?;
                    let next_vel = {
                        let hero = guard.heroes.get(&id).ok_or_else(|| {
                            throw_js(&ctx, format!("InvalidHandle: unknown hero id {id}"))
                        })?;
                        let v = hero.progress.velocity + dv;
                        if !v.is_finite() {
                            return Err(throw_js(&ctx, "InvalidSpec: hero impulse overflowed f32"));
                        }
                        v
                    };
                    let run_id = guard.allocate_run_id().map_err(|m| throw_js(&ctx, m))?;
                    guard.clear_settled_for(id);
                    if let Some(hero) = guard.heroes.get_mut(&id) {
                        hero.progress.velocity = next_vel;
                        hero.run_id = run_id;
                        hero.active =
                            !is_settled(hero.progress, hero.target, SETTLE_POS_EPS, SETTLE_VEL_EPS);
                    }
                    Ok(())
                },
            )?,
        )?;
    }

    // destroyHero(id)
    {
        let st = Rc::clone(&store);
        ns.set(
            "destroyHero",
            Function::new(
                ctx.clone(),
                move |ctx: Ctx<'js>, id_val: Value<'js>| -> lim_rquickjs::rquickjs::Result<()> {
                    let id = parse_u32(&id_val, "id").map_err(|m| throw_js(&ctx, m))?;
                    let mut guard = st
                        .try_borrow_mut()
                        .map_err(|_| throw_js(&ctx, "ReentrantBorrow: MotionAdapterStore"))?;
                    if guard.heroes.remove(&id).is_none() {
                        return Err(throw_js(
                            &ctx,
                            format!("InvalidHandle: unknown hero id {id}"),
                        ));
                    }
                    guard.clear_settled_for(id);
                    Ok(())
                },
            )?,
        )?;
    }

    // createElastic(matrixSlot, energySlot | null, params) -> number
    {
        let eng = engine.clone();
        let st = Rc::clone(&store);
        ns.set(
            "createElastic",
            Function::new(
                ctx.clone(),
                move |ctx: Ctx<'js>,
                      matrix_slot_val: Value<'js>,
                      energy_slot_val: Value<'js>,
                      params_val: Value<'js>|
                      -> lim_rquickjs::rquickjs::Result<u32> {
                    let matrix_slot =
                        to_js_binding(&ctx, eng.extract_slot_matrix(&matrix_slot_val))?;
                    let energy_slot =
                        if energy_slot_val.is_undefined() || energy_slot_val.is_null() {
                            None
                        } else {
                            Some(to_js_binding(
                                &ctx,
                                eng.extract_slot_scalar(&energy_slot_val),
                            )?)
                        };
                    mapping::check_target(&ctx, &st, matrix_slot.erase())?;
                    if let Some(s) = energy_slot {
                        mapping::check_target(&ctx, &st, s.erase())?;
                    }
                    let Some(obj) = params_val.as_object() else {
                        return Err(throw_js(
                            &ctx,
                            "TypeMismatch: expected params object for createElastic",
                        ));
                    };
                    let pivot_x =
                        get_opt_f32(obj, "pivotX", 0.0).map_err(|m| throw_js(&ctx, m))?;
                    let pivot_y =
                        get_opt_f32(obj, "pivotY", 0.0).map_err(|m| throw_js(&ctx, m))?;
                    let stiffness_x =
                        get_req_f32(obj, "stiffnessX").map_err(|m| throw_js(&ctx, m))?;
                    let damping_x =
                        get_req_f32(obj, "dampingX").map_err(|m| throw_js(&ctx, m))?;
                    let stiffness_y = get_opt_f32(obj, "stiffnessY", stiffness_x)
                        .map_err(|m| throw_js(&ctx, m))?;
                    let damping_y = get_opt_f32(obj, "dampingY", damping_x)
                        .map_err(|m| throw_js(&ctx, m))?;
                    let stiffness_pos = get_opt_f32(obj, "stiffnessPos", stiffness_x)
                        .map_err(|m| throw_js(&ctx, m))?;
                    let damping_pos = get_opt_f32(obj, "dampingPos", damping_x)
                        .map_err(|m| throw_js(&ctx, m))?;
                    let mass = get_opt_f32(obj, "mass", 1.0).map_err(|m| throw_js(&ctx, m))?;

                    let spring_sx = Spring::new(stiffness_x, damping_x, mass)
                        .map_err(|e| throw_js(&ctx, format!("MotionError: {e}")))?;
                    let spring_sy = Spring::new(stiffness_y, damping_y, mass)
                        .map_err(|e| throw_js(&ctx, format!("MotionError: {e}")))?;
                    let spring_pos = Spring::new(stiffness_pos, damping_pos, mass)
                        .map_err(|e| throw_js(&ctx, format!("MotionError: {e}")))?;

                    let elastic = ElasticTransformController {
                        pivot: [pivot_x, pivot_y],
                        spring_sx,
                        spring_sy,
                        spring_pos,
                        matrix_slot,
                        energy_slot,
                        state_sx: MotionState::new(1.0, 0.0),
                        state_sy: MotionState::new(1.0, 0.0),
                        state_tx: MotionState::new(0.0, 0.0),
                        state_ty: MotionState::new(0.0, 0.0),
                        target_sx: 1.0,
                        target_sy: 1.0,
                        target_tx: 0.0,
                        target_ty: 0.0,
                        run_id: 0,
                        active: false,
                    };
                    let (init_mat, init_energy) = elastic.compute_matrix_and_energy();
                    to_js_binding(
                        &ctx,
                        eng.with_engine(|e| {
                            e.set_slot(matrix_slot, init_mat)?;
                            if let Some(es) = energy_slot {
                                e.set_slot(es, init_energy)?;
                            }
                            Ok(())
                        }),
                    )?;

                    let mut guard = st
                        .try_borrow_mut()
                        .map_err(|_| throw_js(&ctx, "ReentrantBorrow: MotionAdapterStore"))?;
                    let id = guard.allocate_id().map_err(|m| throw_js(&ctx, m))?;
                    guard.elastics.insert(id, elastic);
                    Ok(id)
                },
            )?,
        )?;
    }

    // setElasticTarget(id, sx, sy, tx, ty)
    {
        let st = Rc::clone(&store);
        ns.set(
            "setElasticTarget",
            Function::new(
                ctx.clone(),
                move |ctx: Ctx<'js>,
                      id_val: Value<'js>,
                      sx_val: Value<'js>,
                      sy_val: Value<'js>,
                      tx_val: Value<'js>,
                      ty_val: Value<'js>|
                      -> lim_rquickjs::rquickjs::Result<()> {
                    let id = parse_u32(&id_val, "id").map_err(|m| throw_js(&ctx, m))?;
                    let sx = require_f32(&sx_val, "sx").map_err(|m| throw_js(&ctx, m))?;
                    let sy = require_f32(&sy_val, "sy").map_err(|m| throw_js(&ctx, m))?;
                    let tx = require_f32(&tx_val, "tx").map_err(|m| throw_js(&ctx, m))?;
                    let ty = require_f32(&ty_val, "ty").map_err(|m| throw_js(&ctx, m))?;
                    if sx <= 0.0 || sy <= 0.0 {
                        return Err(throw_js(
                            &ctx,
                            "InvalidSpec: elastic scale targets must be > 0",
                        ));
                    }
                    let mut guard = st
                        .try_borrow_mut()
                        .map_err(|_| throw_js(&ctx, "ReentrantBorrow: MotionAdapterStore"))?;
                    if !guard.elastics.contains_key(&id) {
                        return Err(throw_js(
                            &ctx,
                            format!("InvalidHandle: unknown elastic id {id}"),
                        ));
                    }
                    let run_id = guard.allocate_run_id().map_err(|m| throw_js(&ctx, m))?;
                    guard.clear_settled_for(id);
                    if let Some(elastic) = guard.elastics.get_mut(&id) {
                        elastic.target_sx = sx;
                        elastic.target_sy = sy;
                        elastic.target_tx = tx;
                        elastic.target_ty = ty;
                        elastic.run_id = run_id;
                        elastic.active = !elastic.is_settled();
                    }
                    Ok(())
                },
            )?,
        )?;
    }

    // impulseElastic(id, dsx, dsy, dtx, dty)
    {
        let st = Rc::clone(&store);
        ns.set(
            "impulseElastic",
            Function::new(
                ctx.clone(),
                move |ctx: Ctx<'js>,
                      id_val: Value<'js>,
                      dsx_val: Value<'js>,
                      dsy_val: Value<'js>,
                      dtx_val: Value<'js>,
                      dty_val: Value<'js>|
                      -> lim_rquickjs::rquickjs::Result<()> {
                    let id = parse_u32(&id_val, "id").map_err(|m| throw_js(&ctx, m))?;
                    let dsx = require_f32(&dsx_val, "dsx").map_err(|m| throw_js(&ctx, m))?;
                    let dsy = require_f32(&dsy_val, "dsy").map_err(|m| throw_js(&ctx, m))?;
                    let dtx = require_f32(&dtx_val, "dtx").map_err(|m| throw_js(&ctx, m))?;
                    let dty = require_f32(&dty_val, "dty").map_err(|m| throw_js(&ctx, m))?;
                    let mut guard = st
                        .try_borrow_mut()
                        .map_err(|_| throw_js(&ctx, "ReentrantBorrow: MotionAdapterStore"))?;
                    let (vx, vy, vtx, vty) = {
                        let elastic = guard.elastics.get(&id).ok_or_else(|| {
                            throw_js(&ctx, format!("InvalidHandle: unknown elastic id {id}"))
                        })?;
                        let vx = elastic.state_sx.velocity + dsx;
                        let vy = elastic.state_sy.velocity + dsy;
                        let vtx = elastic.state_tx.velocity + dtx;
                        let vty = elastic.state_ty.velocity + dty;
                        if !vx.is_finite()
                            || !vy.is_finite()
                            || !vtx.is_finite()
                            || !vty.is_finite()
                        {
                            return Err(throw_js(
                                &ctx,
                                "InvalidSpec: elastic impulse overflowed f32",
                            ));
                        }
                        (vx, vy, vtx, vty)
                    };
                    let run_id = guard.allocate_run_id().map_err(|m| throw_js(&ctx, m))?;
                    guard.clear_settled_for(id);
                    if let Some(elastic) = guard.elastics.get_mut(&id) {
                        elastic.state_sx.velocity = vx;
                        elastic.state_sy.velocity = vy;
                        elastic.state_tx.velocity = vtx;
                        elastic.state_ty.velocity = vty;
                        elastic.run_id = run_id;
                        elastic.active = !elastic.is_settled();
                    }
                    Ok(())
                },
            )?,
        )?;
    }

    // snapElastic(id, sx, sy, tx, ty)
    {
        let eng = engine.clone();
        let st = Rc::clone(&store);
        ns.set(
            "snapElastic",
            Function::new(
                ctx.clone(),
                move |ctx: Ctx<'js>,
                      id_val: Value<'js>,
                      sx_val: Value<'js>,
                      sy_val: Value<'js>,
                      tx_val: Value<'js>,
                      ty_val: Value<'js>| {
                    let id = parse_u32(&id_val, "id").map_err(|m| throw_js(&ctx, m))?;
                    let sx = require_f32(&sx_val, "sx").map_err(|m| throw_js(&ctx, m))?;
                    let sy = require_f32(&sy_val, "sy").map_err(|m| throw_js(&ctx, m))?;
                    let tx = require_f32(&tx_val, "tx").map_err(|m| throw_js(&ctx, m))?;
                    let ty = require_f32(&ty_val, "ty").map_err(|m| throw_js(&ctx, m))?;
                    if sx <= 0.0 || sy <= 0.0 {
                        return Err(throw_js(
                            &ctx,
                            "InvalidSpec: elastic scale values must be > 0",
                        ));
                    }
                    let (matrix_slot, energy_slot, matrix, energy) = {
                        let mut guard = st
                            .try_borrow_mut()
                            .map_err(|_| throw_js(&ctx, "ReentrantBorrow: MotionAdapterStore"))?;
                        if !guard.elastics.contains_key(&id) {
                            return Err(throw_js(
                                &ctx,
                                format!("InvalidHandle: unknown elastic id {id}"),
                            ));
                        }
                        let run_id = guard.allocate_run_id().map_err(|m| throw_js(&ctx, m))?;
                        guard.clear_settled_for(id);
                        let elastic = guard.elastics.get_mut(&id).ok_or_else(|| {
                            throw_js(&ctx, format!("InvalidHandle: unknown elastic id {id}"))
                        })?;
                        elastic.state_sx = MotionState::new(sx, 0.0);
                        elastic.state_sy = MotionState::new(sy, 0.0);
                        elastic.state_tx = MotionState::new(tx, 0.0);
                        elastic.state_ty = MotionState::new(ty, 0.0);
                        elastic.target_sx = sx;
                        elastic.target_sy = sy;
                        elastic.target_tx = tx;
                        elastic.target_ty = ty;
                        elastic.run_id = run_id;
                        elastic.active = false;
                        let (m, e) = elastic.compute_matrix_and_energy();
                        (elastic.matrix_slot, elastic.energy_slot, m, e)
                    };
                    to_js_binding(
                        &ctx,
                        eng.with_engine(|e| {
                            e.set_slot(matrix_slot, matrix)?;
                            if let Some(es) = energy_slot {
                                e.set_slot(es, energy)?;
                            }
                            Ok(())
                        }),
                    )
                },
            )?,
        )?;
    }

    // destroyElastic(id)
    {
        let st = Rc::clone(&store);
        ns.set(
            "destroyElastic",
            Function::new(
                ctx.clone(),
                move |ctx: Ctx<'js>, id_val: Value<'js>| -> lim_rquickjs::rquickjs::Result<()> {
                    let id = parse_u32(&id_val, "id").map_err(|m| throw_js(&ctx, m))?;
                    let mut guard = st
                        .try_borrow_mut()
                        .map_err(|_| throw_js(&ctx, "ReentrantBorrow: MotionAdapterStore"))?;
                    if guard.elastics.remove(&id).is_none() {
                        return Err(throw_js(
                            &ctx,
                            format!("InvalidHandle: unknown elastic id {id}"),
                        ));
                    }
                    guard.clear_settled_for(id);
                    Ok(())
                },
            )?,
        )?;
    }

    // createClock(slot, speed?) -> number
    {
        let eng = engine.clone();
        let st = Rc::clone(&store);
        ns.set(
            "createClock",
            Function::new(
                ctx.clone(),
                move |ctx: Ctx<'js>,
                      slot_val: Value<'js>,
                      speed_val: Opt<Value<'js>>|
                      -> lim_rquickjs::rquickjs::Result<u32> {
                    let slot = to_js_binding(&ctx, eng.extract_slot_scalar(&slot_val))?;
                    mapping::check_target(&ctx, &st, slot.erase())?;
                    let speed = match speed_val.0 {
                        None => 1.0,
                        Some(v) if v.is_undefined() || v.is_null() => 1.0,
                        Some(v) => require_f32(&v, "speed").map_err(|m| throw_js(&ctx, m))?,
                    };
                    to_js_binding(&ctx, eng.with_engine(|e| e.set_slot(slot, 0.0).map(|_| ())))?;
                    let mut guard = st
                        .try_borrow_mut()
                        .map_err(|_| throw_js(&ctx, "ReentrantBorrow: MotionAdapterStore"))?;
                    let id = guard.allocate_id().map_err(|m| throw_js(&ctx, m))?;
                    guard.clocks.insert(
                        id,
                        ClockSlotController {
                            slot,
                            time: 0.0,
                            speed,
                            running: true,
                        },
                    );
                    Ok(id)
                },
            )?,
        )?;
    }

    // setClockRunning(id, running)
    {
        let st = Rc::clone(&store);
        ns.set(
            "setClockRunning",
            Function::new(
                ctx.clone(),
                move |ctx: Ctx<'js>,
                      id_val: Value<'js>,
                      running_val: Value<'js>|
                      -> lim_rquickjs::rquickjs::Result<()> {
                    let id = parse_u32(&id_val, "id").map_err(|m| throw_js(&ctx, m))?;
                    let running =
                        require_bool(&running_val, "running").map_err(|m| throw_js(&ctx, m))?;
                    let mut guard = st
                        .try_borrow_mut()
                        .map_err(|_| throw_js(&ctx, "ReentrantBorrow: MotionAdapterStore"))?;
                    let clock = guard.clocks.get_mut(&id).ok_or_else(|| {
                        throw_js(&ctx, format!("InvalidHandle: unknown clock id {id}"))
                    })?;
                    clock.running = running;
                    Ok(())
                },
            )?,
        )?;
    }

    // destroyClock(id)
    {
        let st = Rc::clone(&store);
        ns.set(
            "destroyClock",
            Function::new(
                ctx.clone(),
                move |ctx: Ctx<'js>, id_val: Value<'js>| -> lim_rquickjs::rquickjs::Result<()> {
                    let id = parse_u32(&id_val, "id").map_err(|m| throw_js(&ctx, m))?;
                    let mut guard = st
                        .try_borrow_mut()
                        .map_err(|_| throw_js(&ctx, "ReentrantBorrow: MotionAdapterStore"))?;
                    if guard.clocks.remove(&id).is_none() {
                        return Err(throw_js(
                            &ctx,
                            format!("InvalidHandle: unknown clock id {id}"),
                        ));
                    }
                    Ok(())
                },
            )?,
        )?;
    }

    // createScalarTween(slot, params?) -> number
    {
        let eng = engine.clone();
        let st = Rc::clone(&store);
        ns.set(
            "createScalarTween",
            Function::new(
                ctx.clone(),
                move |ctx: Ctx<'js>,
                      slot_val: Value<'js>,
                      params_val: Opt<Value<'js>>|
                      -> lim_rquickjs::rquickjs::Result<u32> {
                    let slot = to_js_binding(&ctx, eng.extract_slot_scalar(&slot_val))?;
                    mapping::check_target(&ctx, &st, slot.erase())?;
                    let params = opt_object(&params_val.0, "createScalarTween params")
                        .map_err(|m| throw_js(&ctx, m))?;
                    let initial = match params {
                        Some(obj) => {
                            get_opt_f32(obj, "initial", 0.0).map_err(|m| throw_js(&ctx, m))?
                        }
                        None => 0.0,
                    };
                    let curve = match params {
                        Some(obj) => get_opt_curve(obj, "curve")
                            .map_err(|m| throw_js(&ctx, m))?
                            .unwrap_or(TweenCurve::Ease),
                        None => TweenCurve::Ease,
                    };
                    let duration_secs = match params {
                        Some(obj) => get_opt_non_neg_f32(obj, "durationSecs")
                            .map_err(|m| throw_js(&ctx, m))?
                            .unwrap_or(DEFAULT_TWEEN_DURATION_SECS),
                        None => DEFAULT_TWEEN_DURATION_SECS,
                    };

                    to_js_binding(&ctx, eng.with_engine(|e| e.set_slot(slot, initial).map(|_| ())))?;

                    let mut guard = st
                        .try_borrow_mut()
                        .map_err(|_| throw_js(&ctx, "ReentrantBorrow: MotionAdapterStore"))?;
                    let id = guard.allocate_id().map_err(|m| throw_js(&ctx, m))?;
                    guard.tweens.insert(
                        id,
                        TweenController {
                            payload: TweenPayload::Scalar {
                                slot,
                                from: initial,
                                to: initial,
                                current: initial,
                            },
                            curve,
                            duration_secs,
                            origin: None,
                            elapsed_secs: 0.0,
                            delay_remaining_secs: 0.0,
                            repeat: TweenRepeat::None,
                            run_id: 0,
                            active: false,
                        },
                    );
                    Ok(id)
                },
            )?,
        )?;
    }

    // createVec4Tween(slot, params?) -> number
    {
        let eng = engine.clone();
        let st = Rc::clone(&store);
        ns.set(
            "createVec4Tween",
            Function::new(
                ctx.clone(),
                move |ctx: Ctx<'js>,
                      slot_val: Value<'js>,
                      params_val: Opt<Value<'js>>|
                      -> lim_rquickjs::rquickjs::Result<u32> {
                    let slot = to_js_binding(&ctx, eng.extract_slot_vec4(&slot_val))?;
                    mapping::check_target(&ctx, &st, slot.erase())?;
                    let params = opt_object(&params_val.0, "createVec4Tween params")
                        .map_err(|m| throw_js(&ctx, m))?;
                    let initial = match params {
                        Some(obj) => get_opt_vec4(obj, "initial")
                            .map_err(|m| throw_js(&ctx, m))?
                            .unwrap_or([0.0, 0.0, 0.0, 0.0]),
                        None => [0.0, 0.0, 0.0, 0.0],
                    };
                    let curve = match params {
                        Some(obj) => get_opt_curve(obj, "curve")
                            .map_err(|m| throw_js(&ctx, m))?
                            .unwrap_or(TweenCurve::Ease),
                        None => TweenCurve::Ease,
                    };
                    let duration_secs = match params {
                        Some(obj) => get_opt_non_neg_f32(obj, "durationSecs")
                            .map_err(|m| throw_js(&ctx, m))?
                            .unwrap_or(DEFAULT_TWEEN_DURATION_SECS),
                        None => DEFAULT_TWEEN_DURATION_SECS,
                    };

                    to_js_binding(&ctx, eng.with_engine(|e| e.set_slot(slot, initial).map(|_| ())))?;

                    let mut guard = st
                        .try_borrow_mut()
                        .map_err(|_| throw_js(&ctx, "ReentrantBorrow: MotionAdapterStore"))?;
                    let id = guard.allocate_id().map_err(|m| throw_js(&ctx, m))?;
                    guard.tweens.insert(
                        id,
                        TweenController {
                            payload: TweenPayload::Vec4 {
                                slot,
                                from: initial,
                                to: initial,
                                current: initial,
                            },
                            curve,
                            duration_secs,
                            origin: None,
                            elapsed_secs: 0.0,
                            delay_remaining_secs: 0.0,
                            repeat: TweenRepeat::None,
                            run_id: 0,
                            active: false,
                        },
                    );
                    Ok(id)
                },
            )?,
        )?;
    }

    // createMatrixTween(slot, params?) -> number
    {
        let eng = engine.clone();
        let st = Rc::clone(&store);
        ns.set(
            "createMatrixTween",
            Function::new(
                ctx.clone(),
                move |ctx: Ctx<'js>,
                      slot_val: Value<'js>,
                      params_val: Opt<Value<'js>>|
                      -> lim_rquickjs::rquickjs::Result<u32> {
                    let slot = to_js_binding(&ctx, eng.extract_slot_matrix(&slot_val))?;
                    mapping::check_target(&ctx, &st, slot.erase())?;
                    let params = opt_object(&params_val.0, "createMatrixTween params")
                        .map_err(|m| throw_js(&ctx, m))?;
                    let pivot = match params {
                        Some(obj) => get_opt_vec2(obj, "pivot")
                            .map_err(|m| throw_js(&ctx, m))?
                            .unwrap_or([0.0, 0.0]),
                        None => [0.0, 0.0],
                    };
                    let initial = match params {
                        Some(obj) => get_opt_vec4(obj, "initial")
                            .map_err(|m| throw_js(&ctx, m))?
                            .unwrap_or([1.0, 1.0, 0.0, 0.0]),
                        None => [1.0, 1.0, 0.0, 0.0],
                    };
                    let curve = match params {
                        Some(obj) => get_opt_curve(obj, "curve")
                            .map_err(|m| throw_js(&ctx, m))?
                            .unwrap_or(TweenCurve::Ease),
                        None => TweenCurve::Ease,
                    };
                    let duration_secs = match params {
                        Some(obj) => get_opt_non_neg_f32(obj, "durationSecs")
                            .map_err(|m| throw_js(&ctx, m))?
                            .unwrap_or(DEFAULT_TWEEN_DURATION_SECS),
                        None => DEFAULT_TWEEN_DURATION_SECS,
                    };

                    let init_matrix = compose_pivot_matrix(pivot, initial);
                    to_js_binding(
                        &ctx,
                        eng.with_engine(|e| e.set_slot(slot, init_matrix).map(|_| ())),
                    )?;

                    let mut guard = st
                        .try_borrow_mut()
                        .map_err(|_| throw_js(&ctx, "ReentrantBorrow: MotionAdapterStore"))?;
                    let id = guard.allocate_id().map_err(|m| throw_js(&ctx, m))?;
                    guard.tweens.insert(
                        id,
                        TweenController {
                            payload: TweenPayload::Matrix {
                                slot,
                                pivot,
                                from: initial,
                                to: initial,
                                current: initial,
                            },
                            curve,
                            duration_secs,
                            origin: None,
                            elapsed_secs: 0.0,
                            delay_remaining_secs: 0.0,
                            repeat: TweenRepeat::None,
                            run_id: 0,
                            active: false,
                        },
                    );
                    Ok(id)
                },
            )?,
        )?;
    }

    // startScalarTween(id, target, opts?) -> number (runId)
    {
        let eng = engine.clone();
        let st = Rc::clone(&store);
        ns.set(
            "startScalarTween",
            Function::new(
                ctx.clone(),
                move |ctx: Ctx<'js>,
                      id_val: Value<'js>,
                      target_val: Value<'js>,
                      opts_val: Opt<Value<'js>>|
                      -> lim_rquickjs::rquickjs::Result<f64> {
                    let id = parse_u32(&id_val, "id").map_err(|m| throw_js(&ctx, m))?;
                    let target = require_f32(&target_val, "target").map_err(|m| throw_js(&ctx, m))?;
                    let opts = opt_object(&opts_val.0, "startScalarTween opts")
                        .map_err(|m| throw_js(&ctx, m))?;
                    let common =
                        parse_tween_common_start_opts(opts).map_err(|m| throw_js(&ctx, m))?;
                    let from_opt = match opts {
                        Some(obj) => get_opt_f32_some(obj, "from").map_err(|m| throw_js(&ctx, m))?,
                        None => None,
                    };

                    let (run_id, sync_target) = {
                        let mut guard = st
                            .try_borrow_mut()
                            .map_err(|_| throw_js(&ctx, "ReentrantBorrow: MotionAdapterStore"))?;
                        let effective_duration = match guard.tweens.get(&id) {
                            None => {
                                return Err(throw_js(
                                    &ctx,
                                    format!("InvalidHandle: unknown tween id {id}"),
                                ));
                            }
                            Some(t) if !matches!(t.payload, TweenPayload::Scalar { .. }) => {
                                return Err(throw_js(
                                    &ctx,
                                    format!("TypeMismatch: tween id {id} is not a scalar tween"),
                                ));
                            }
                            Some(t) => common.duration_opt.unwrap_or(t.duration_secs),
                        };
                        if common.repeat == TweenRepeat::Loop && effective_duration <= 0.0 {
                            return Err(throw_js(
                                &ctx,
                                "InvalidSpec: 'durationSecs' must be > 0 when repeat is 'loop'",
                            ));
                        }
                        let run_id = guard.allocate_run_id().map_err(|m| throw_js(&ctx, m))?;
                        guard.clear_settled_for(id);
                        let tween = guard.tweens.get_mut(&id).ok_or_else(|| {
                            throw_js(&ctx, format!("InvalidHandle: unknown tween id {id}"))
                        })?;
                        tween.duration_secs = effective_duration;
                        if let Some(c) = common.curve_opt {
                            tween.curve = c;
                        }
                        tween.origin = None;
                        tween.elapsed_secs = 0.0;
                        tween.run_id = run_id;

                        let TweenPayload::Scalar {
                            slot,
                            from,
                            to,
                            current,
                        } = &mut tween.payload
                        else {
                            return Err(throw_js(
                                &ctx,
                                format!("TypeMismatch: tween id {id} is not a scalar tween"),
                            ));
                        };
                        let start_val = from_opt.unwrap_or(*current);
                        let sync_immediately = common.reduced
                            || (tween.duration_secs <= 0.0 && common.delay_secs <= 0.0)
                            || scalar_close(start_val, target);
                        let sync_target = if sync_immediately {
                            *from = target;
                            *to = target;
                            *current = target;
                            tween.delay_remaining_secs = 0.0;
                            tween.repeat = TweenRepeat::None;
                            tween.active = false;
                            Some((*slot, target))
                        } else {
                            *from = start_val;
                            *to = target;
                            *current = start_val;
                            tween.delay_remaining_secs = common.delay_secs;
                            tween.repeat = common.repeat;
                            tween.active = true;
                            from_opt.map(|v| (*slot, v))
                        };
                        (run_id, sync_target)
                    };

                    if let Some((slot, value)) = sync_target {
                        to_js_binding(
                            &ctx,
                            eng.with_engine(|e| e.set_slot(slot, value).map(|_| ())),
                        )?;
                    }
                    Ok(run_id as f64)
                },
            )?,
        )?;
    }

    // startVec4Tween(id, target, opts?) -> number (runId)
    {
        let eng = engine.clone();
        let st = Rc::clone(&store);
        ns.set(
            "startVec4Tween",
            Function::new(
                ctx.clone(),
                move |ctx: Ctx<'js>,
                      id_val: Value<'js>,
                      target_val: Value<'js>,
                      opts_val: Opt<Value<'js>>|
                      -> lim_rquickjs::rquickjs::Result<f64> {
                    let id = parse_u32(&id_val, "id").map_err(|m| throw_js(&ctx, m))?;
                    let target = parse_vec4(&target_val, "target").map_err(|m| throw_js(&ctx, m))?;
                    let opts = opt_object(&opts_val.0, "startVec4Tween opts")
                        .map_err(|m| throw_js(&ctx, m))?;
                    let common =
                        parse_tween_common_start_opts(opts).map_err(|m| throw_js(&ctx, m))?;
                    let from_opt = match opts {
                        Some(obj) => get_opt_vec4(obj, "from").map_err(|m| throw_js(&ctx, m))?,
                        None => None,
                    };

                    let (run_id, sync_target) = {
                        let mut guard = st
                            .try_borrow_mut()
                            .map_err(|_| throw_js(&ctx, "ReentrantBorrow: MotionAdapterStore"))?;
                        let effective_duration = match guard.tweens.get(&id) {
                            None => {
                                return Err(throw_js(
                                    &ctx,
                                    format!("InvalidHandle: unknown tween id {id}"),
                                ));
                            }
                            Some(t) if !matches!(t.payload, TweenPayload::Vec4 { .. }) => {
                                return Err(throw_js(
                                    &ctx,
                                    format!("TypeMismatch: tween id {id} is not a vec4 tween"),
                                ));
                            }
                            Some(t) => common.duration_opt.unwrap_or(t.duration_secs),
                        };
                        if common.repeat == TweenRepeat::Loop && effective_duration <= 0.0 {
                            return Err(throw_js(
                                &ctx,
                                "InvalidSpec: 'durationSecs' must be > 0 when repeat is 'loop'",
                            ));
                        }
                        let run_id = guard.allocate_run_id().map_err(|m| throw_js(&ctx, m))?;
                        guard.clear_settled_for(id);
                        let tween = guard.tweens.get_mut(&id).ok_or_else(|| {
                            throw_js(&ctx, format!("InvalidHandle: unknown tween id {id}"))
                        })?;
                        tween.duration_secs = effective_duration;
                        if let Some(c) = common.curve_opt {
                            tween.curve = c;
                        }
                        tween.origin = None;
                        tween.elapsed_secs = 0.0;
                        tween.run_id = run_id;

                        let TweenPayload::Vec4 {
                            slot,
                            from,
                            to,
                            current,
                        } = &mut tween.payload
                        else {
                            return Err(throw_js(
                                &ctx,
                                format!("TypeMismatch: tween id {id} is not a vec4 tween"),
                            ));
                        };
                        let start_val = from_opt.unwrap_or(*current);
                        let sync_immediately = common.reduced
                            || (tween.duration_secs <= 0.0 && common.delay_secs <= 0.0)
                            || vec4_close(start_val, target);
                        let sync_target = if sync_immediately {
                            *from = target;
                            *to = target;
                            *current = target;
                            tween.delay_remaining_secs = 0.0;
                            tween.repeat = TweenRepeat::None;
                            tween.active = false;
                            Some((*slot, target))
                        } else {
                            *from = start_val;
                            *to = target;
                            *current = start_val;
                            tween.delay_remaining_secs = common.delay_secs;
                            tween.repeat = common.repeat;
                            tween.active = true;
                            from_opt.map(|v| (*slot, v))
                        };
                        (run_id, sync_target)
                    };

                    if let Some((slot, value)) = sync_target {
                        to_js_binding(
                            &ctx,
                            eng.with_engine(|e| e.set_slot(slot, value).map(|_| ())),
                        )?;
                    }
                    Ok(run_id as f64)
                },
            )?,
        )?;
    }

    // startMatrixTween(id, target, opts?) -> number (runId)
    {
        let eng = engine.clone();
        let st = Rc::clone(&store);
        ns.set(
            "startMatrixTween",
            Function::new(
                ctx.clone(),
                move |ctx: Ctx<'js>,
                      id_val: Value<'js>,
                      target_val: Value<'js>,
                      opts_val: Opt<Value<'js>>|
                      -> lim_rquickjs::rquickjs::Result<f64> {
                    let id = parse_u32(&id_val, "id").map_err(|m| throw_js(&ctx, m))?;
                    let target = parse_vec4(&target_val, "target").map_err(|m| throw_js(&ctx, m))?;
                    let opts = opt_object(&opts_val.0, "startMatrixTween opts")
                        .map_err(|m| throw_js(&ctx, m))?;
                    let common =
                        parse_tween_common_start_opts(opts).map_err(|m| throw_js(&ctx, m))?;
                    let pivot_opt = match opts {
                        Some(obj) => get_opt_vec2(obj, "pivot").map_err(|m| throw_js(&ctx, m))?,
                        None => None,
                    };
                    let from_opt = match opts {
                        Some(obj) => get_opt_vec4(obj, "from").map_err(|m| throw_js(&ctx, m))?,
                        None => None,
                    };

                    let (run_id, sync_target) = {
                        let mut guard = st
                            .try_borrow_mut()
                            .map_err(|_| throw_js(&ctx, "ReentrantBorrow: MotionAdapterStore"))?;
                        let effective_duration = match guard.tweens.get(&id) {
                            None => {
                                return Err(throw_js(
                                    &ctx,
                                    format!("InvalidHandle: unknown tween id {id}"),
                                ));
                            }
                            Some(t) if !matches!(t.payload, TweenPayload::Matrix { .. }) => {
                                return Err(throw_js(
                                    &ctx,
                                    format!("TypeMismatch: tween id {id} is not a matrix tween"),
                                ));
                            }
                            Some(t) => common.duration_opt.unwrap_or(t.duration_secs),
                        };
                        if common.repeat == TweenRepeat::Loop && effective_duration <= 0.0 {
                            return Err(throw_js(
                                &ctx,
                                "InvalidSpec: 'durationSecs' must be > 0 when repeat is 'loop'",
                            ));
                        }
                        let run_id = guard.allocate_run_id().map_err(|m| throw_js(&ctx, m))?;
                        guard.clear_settled_for(id);
                        let tween = guard.tweens.get_mut(&id).ok_or_else(|| {
                            throw_js(&ctx, format!("InvalidHandle: unknown tween id {id}"))
                        })?;
                        tween.duration_secs = effective_duration;
                        if let Some(c) = common.curve_opt {
                            tween.curve = c;
                        }
                        tween.origin = None;
                        tween.elapsed_secs = 0.0;
                        tween.run_id = run_id;

                        let TweenPayload::Matrix {
                            slot,
                            pivot,
                            from,
                            to,
                            current,
                        } = &mut tween.payload
                        else {
                            return Err(throw_js(
                                &ctx,
                                format!("TypeMismatch: tween id {id} is not a matrix tween"),
                            ));
                        };
                        if let Some(p) = pivot_opt {
                            *pivot = p;
                        }
                        let start_val = from_opt.unwrap_or(*current);
                        let sync_immediately = common.reduced
                            || (tween.duration_secs <= 0.0 && common.delay_secs <= 0.0)
                            || vec4_close(start_val, target);
                        let sync_target = if sync_immediately {
                            *from = target;
                            *to = target;
                            *current = target;
                            tween.delay_remaining_secs = 0.0;
                            tween.repeat = TweenRepeat::None;
                            tween.active = false;
                            Some((*slot, compose_pivot_matrix(*pivot, target)))
                        } else {
                            *from = start_val;
                            *to = target;
                            *current = start_val;
                            tween.delay_remaining_secs = common.delay_secs;
                            tween.repeat = common.repeat;
                            tween.active = true;
                            if from_opt.is_some() || pivot_opt.is_some() {
                                Some((*slot, compose_pivot_matrix(*pivot, start_val)))
                            } else {
                                None
                            }
                        };
                        (run_id, sync_target)
                    };

                    if let Some((slot, matrix)) = sync_target {
                        to_js_binding(
                            &ctx,
                            eng.with_engine(|e| e.set_slot(slot, matrix).map(|_| ())),
                        )?;
                    }
                    Ok(run_id as f64)
                },
            )?,
        )?;
    }

    // snapScalarTween(id, value)
    {
        let eng = engine.clone();
        let st = Rc::clone(&store);
        ns.set(
            "snapScalarTween",
            Function::new(
                ctx.clone(),
                move |ctx: Ctx<'js>,
                      id_val: Value<'js>,
                      value_val: Value<'js>|
                      -> lim_rquickjs::rquickjs::Result<()> {
                    let id = parse_u32(&id_val, "id").map_err(|m| throw_js(&ctx, m))?;
                    let value = require_f32(&value_val, "value").map_err(|m| throw_js(&ctx, m))?;
                    let slot = {
                        let mut guard = st
                            .try_borrow_mut()
                            .map_err(|_| throw_js(&ctx, "ReentrantBorrow: MotionAdapterStore"))?;
                        match guard.tweens.get(&id) {
                            None => {
                                return Err(throw_js(
                                    &ctx,
                                    format!("InvalidHandle: unknown tween id {id}"),
                                ));
                            }
                            Some(t) if !matches!(t.payload, TweenPayload::Scalar { .. }) => {
                                return Err(throw_js(
                                    &ctx,
                                    format!("TypeMismatch: tween id {id} is not a scalar tween"),
                                ));
                            }
                            Some(_) => {}
                        }
                        let run_id = guard.allocate_run_id().map_err(|m| throw_js(&ctx, m))?;
                        guard.clear_settled_for(id);
                        let tween = guard.tweens.get_mut(&id).ok_or_else(|| {
                            throw_js(&ctx, format!("InvalidHandle: unknown tween id {id}"))
                        })?;
                        tween.origin = None;
                        tween.elapsed_secs = 0.0;
                        tween.delay_remaining_secs = 0.0;
                        tween.repeat = TweenRepeat::None;
                        tween.run_id = run_id;
                        tween.active = false;
                        let TweenPayload::Scalar {
                            slot,
                            from,
                            to,
                            current,
                        } = &mut tween.payload
                        else {
                            return Err(throw_js(
                                &ctx,
                                format!("TypeMismatch: tween id {id} is not a scalar tween"),
                            ));
                        };
                        *from = value;
                        *to = value;
                        *current = value;
                        *slot
                    };
                    to_js_binding(&ctx, eng.with_engine(|e| e.set_slot(slot, value).map(|_| ())))
                },
            )?,
        )?;
    }

    // snapVec4Tween(id, value)
    {
        let eng = engine.clone();
        let st = Rc::clone(&store);
        ns.set(
            "snapVec4Tween",
            Function::new(
                ctx.clone(),
                move |ctx: Ctx<'js>,
                      id_val: Value<'js>,
                      value_val: Value<'js>|
                      -> lim_rquickjs::rquickjs::Result<()> {
                    let id = parse_u32(&id_val, "id").map_err(|m| throw_js(&ctx, m))?;
                    let value = parse_vec4(&value_val, "value").map_err(|m| throw_js(&ctx, m))?;
                    let slot = {
                        let mut guard = st
                            .try_borrow_mut()
                            .map_err(|_| throw_js(&ctx, "ReentrantBorrow: MotionAdapterStore"))?;
                        match guard.tweens.get(&id) {
                            None => {
                                return Err(throw_js(
                                    &ctx,
                                    format!("InvalidHandle: unknown tween id {id}"),
                                ));
                            }
                            Some(t) if !matches!(t.payload, TweenPayload::Vec4 { .. }) => {
                                return Err(throw_js(
                                    &ctx,
                                    format!("TypeMismatch: tween id {id} is not a vec4 tween"),
                                ));
                            }
                            Some(_) => {}
                        }
                        let run_id = guard.allocate_run_id().map_err(|m| throw_js(&ctx, m))?;
                        guard.clear_settled_for(id);
                        let tween = guard.tweens.get_mut(&id).ok_or_else(|| {
                            throw_js(&ctx, format!("InvalidHandle: unknown tween id {id}"))
                        })?;
                        tween.origin = None;
                        tween.elapsed_secs = 0.0;
                        tween.delay_remaining_secs = 0.0;
                        tween.repeat = TweenRepeat::None;
                        tween.run_id = run_id;
                        tween.active = false;
                        let TweenPayload::Vec4 {
                            slot,
                            from,
                            to,
                            current,
                        } = &mut tween.payload
                        else {
                            return Err(throw_js(
                                &ctx,
                                format!("TypeMismatch: tween id {id} is not a vec4 tween"),
                            ));
                        };
                        *from = value;
                        *to = value;
                        *current = value;
                        *slot
                    };
                    to_js_binding(&ctx, eng.with_engine(|e| e.set_slot(slot, value).map(|_| ())))
                },
            )?,
        )?;
    }

    // snapMatrixTween(id, value, pivot?)
    {
        let eng = engine.clone();
        let st = Rc::clone(&store);
        ns.set(
            "snapMatrixTween",
            Function::new(
                ctx.clone(),
                move |ctx: Ctx<'js>,
                      id_val: Value<'js>,
                      value_val: Value<'js>,
                      pivot_val: Opt<Value<'js>>|
                      -> lim_rquickjs::rquickjs::Result<()> {
                    let id = parse_u32(&id_val, "id").map_err(|m| throw_js(&ctx, m))?;
                    let value = parse_vec4(&value_val, "value").map_err(|m| throw_js(&ctx, m))?;
                    let pivot_opt = match pivot_val.0 {
                        None => None,
                        Some(v) if v.is_undefined() || v.is_null() => None,
                        Some(v) => Some(parse_vec2(&v, "pivot").map_err(|m| throw_js(&ctx, m))?),
                    };
                    let (slot, matrix) = {
                        let mut guard = st
                            .try_borrow_mut()
                            .map_err(|_| throw_js(&ctx, "ReentrantBorrow: MotionAdapterStore"))?;
                        match guard.tweens.get(&id) {
                            None => {
                                return Err(throw_js(
                                    &ctx,
                                    format!("InvalidHandle: unknown tween id {id}"),
                                ));
                            }
                            Some(t) if !matches!(t.payload, TweenPayload::Matrix { .. }) => {
                                return Err(throw_js(
                                    &ctx,
                                    format!("TypeMismatch: tween id {id} is not a matrix tween"),
                                ));
                            }
                            Some(_) => {}
                        }
                        let run_id = guard.allocate_run_id().map_err(|m| throw_js(&ctx, m))?;
                        guard.clear_settled_for(id);
                        let tween = guard.tweens.get_mut(&id).ok_or_else(|| {
                            throw_js(&ctx, format!("InvalidHandle: unknown tween id {id}"))
                        })?;
                        tween.origin = None;
                        tween.elapsed_secs = 0.0;
                        tween.delay_remaining_secs = 0.0;
                        tween.repeat = TweenRepeat::None;
                        tween.run_id = run_id;
                        tween.active = false;
                        let TweenPayload::Matrix {
                            slot,
                            pivot,
                            from,
                            to,
                            current,
                        } = &mut tween.payload
                        else {
                            return Err(throw_js(
                                &ctx,
                                format!("TypeMismatch: tween id {id} is not a matrix tween"),
                            ));
                        };
                        if let Some(p) = pivot_opt {
                            *pivot = p;
                        }
                        *from = value;
                        *to = value;
                        *current = value;
                        (*slot, compose_pivot_matrix(*pivot, value))
                    };
                    to_js_binding(
                        &ctx,
                        eng.with_engine(|e| e.set_slot(slot, matrix).map(|_| ())),
                    )
                },
            )?,
        )?;
    }

    // setMatrixTweenPivot(id, pivot)
    {
        let eng = engine;
        let st = Rc::clone(&store);
        ns.set(
            "setMatrixTweenPivot",
            Function::new(
                ctx.clone(),
                move |ctx: Ctx<'js>,
                      id_val: Value<'js>,
                      pivot_val: Value<'js>|
                      -> lim_rquickjs::rquickjs::Result<()> {
                    let id = parse_u32(&id_val, "id").map_err(|m| throw_js(&ctx, m))?;
                    let new_pivot =
                        parse_vec2(&pivot_val, "pivot").map_err(|m| throw_js(&ctx, m))?;
                    let (slot, matrix) = {
                        let mut guard = st
                            .try_borrow_mut()
                            .map_err(|_| throw_js(&ctx, "ReentrantBorrow: MotionAdapterStore"))?;
                        let tween = guard.tweens.get_mut(&id).ok_or_else(|| {
                            throw_js(&ctx, format!("InvalidHandle: unknown tween id {id}"))
                        })?;
                        let TweenPayload::Matrix {
                            slot,
                            pivot,
                            current,
                            ..
                        } = &mut tween.payload
                        else {
                            return Err(throw_js(
                                &ctx,
                                format!("TypeMismatch: tween id {id} is not a matrix tween"),
                            ));
                        };
                        *pivot = new_pivot;
                        (*slot, compose_pivot_matrix(*pivot, *current))
                    };
                    to_js_binding(
                        &ctx,
                        eng.with_engine(|e| e.set_slot(slot, matrix).map(|_| ())),
                    )
                },
            )?,
        )?;
    }

    // cancelTween(id)
    {
        let st = Rc::clone(&store);
        ns.set(
            "cancelTween",
            Function::new(
                ctx.clone(),
                move |ctx: Ctx<'js>, id_val: Value<'js>| -> lim_rquickjs::rquickjs::Result<()> {
                    let id = parse_u32(&id_val, "id").map_err(|m| throw_js(&ctx, m))?;
                    let mut guard = st
                        .try_borrow_mut()
                        .map_err(|_| throw_js(&ctx, "ReentrantBorrow: MotionAdapterStore"))?;
                    if !guard.tweens.contains_key(&id) {
                        return Err(throw_js(
                            &ctx,
                            format!("InvalidHandle: unknown tween id {id}"),
                        ));
                    }
                    let run_id = guard.allocate_run_id().map_err(|m| throw_js(&ctx, m))?;
                    guard.clear_settled_for(id);
                    if let Some(tween) = guard.tweens.get_mut(&id) {
                        tween.active = false;
                        tween.origin = None;
                        tween.elapsed_secs = 0.0;
                        tween.delay_remaining_secs = 0.0;
                        tween.repeat = TweenRepeat::None;
                        tween.run_id = run_id;
                        tween.freeze_at_current();
                    }
                    Ok(())
                },
            )?,
        )?;
    }

    // destroyTween(id)
    {
        let st = Rc::clone(&store);
        ns.set(
            "destroyTween",
            Function::new(
                ctx.clone(),
                move |ctx: Ctx<'js>, id_val: Value<'js>| -> lim_rquickjs::rquickjs::Result<()> {
                    let id = parse_u32(&id_val, "id").map_err(|m| throw_js(&ctx, m))?;
                    let mut guard = st
                        .try_borrow_mut()
                        .map_err(|_| throw_js(&ctx, "ReentrantBorrow: MotionAdapterStore"))?;
                    if guard.tweens.remove(&id).is_none() {
                        return Err(throw_js(
                            &ctx,
                            format!("InvalidHandle: unknown tween id {id}"),
                        ));
                    }
                    guard.clear_settled_for(id);
                    Ok(())
                },
            )?,
        )?;
    }

    // getScalarTween(id) -> number
    {
        let st = Rc::clone(&store);
        ns.set(
            "getScalarTween",
            Function::new(
                ctx.clone(),
                move |ctx: Ctx<'js>, id_val: Value<'js>| -> lim_rquickjs::rquickjs::Result<f64> {
                    let id = parse_u32(&id_val, "id").map_err(|m| throw_js(&ctx, m))?;
                    let guard = st
                        .try_borrow()
                        .map_err(|_| throw_js(&ctx, "ReentrantBorrow: MotionAdapterStore"))?;
                    let tween = guard.tweens.get(&id).ok_or_else(|| {
                        throw_js(&ctx, format!("InvalidHandle: unknown tween id {id}"))
                    })?;
                    let TweenPayload::Scalar { current, .. } = tween.payload else {
                        return Err(throw_js(
                            &ctx,
                            format!("TypeMismatch: tween id {id} is not a scalar tween"),
                        ));
                    };
                    Ok(f64::from(current))
                },
            )?,
        )?;
    }

    // getVec4Tween(id) -> [number, number, number, number]
    {
        let st = Rc::clone(&store);
        ns.set(
            "getVec4Tween",
            Function::new(
                ctx.clone(),
                move |ctx: Ctx<'js>,
                      id_val: Value<'js>|
                      -> lim_rquickjs::rquickjs::Result<Array<'js>> {
                    let id = parse_u32(&id_val, "id").map_err(|m| throw_js(&ctx, m))?;
                    let value = {
                        let guard = st
                            .try_borrow()
                            .map_err(|_| throw_js(&ctx, "ReentrantBorrow: MotionAdapterStore"))?;
                        let tween = guard.tweens.get(&id).ok_or_else(|| {
                            throw_js(&ctx, format!("InvalidHandle: unknown tween id {id}"))
                        })?;
                        let TweenPayload::Vec4 { current, .. } = tween.payload else {
                            return Err(throw_js(
                                &ctx,
                                format!("TypeMismatch: tween id {id} is not a vec4 tween"),
                            ));
                        };
                        current
                    };
                    vec4_to_js(&ctx, value)
                },
            )?,
        )?;
    }

    // getMatrixTween(id) -> [sx, sy, tx, ty]
    {
        let st = Rc::clone(&store);
        ns.set(
            "getMatrixTween",
            Function::new(
                ctx.clone(),
                move |ctx: Ctx<'js>,
                      id_val: Value<'js>|
                      -> lim_rquickjs::rquickjs::Result<Array<'js>> {
                    let id = parse_u32(&id_val, "id").map_err(|m| throw_js(&ctx, m))?;
                    let value = {
                        let guard = st
                            .try_borrow()
                            .map_err(|_| throw_js(&ctx, "ReentrantBorrow: MotionAdapterStore"))?;
                        let tween = guard.tweens.get(&id).ok_or_else(|| {
                            throw_js(&ctx, format!("InvalidHandle: unknown tween id {id}"))
                        })?;
                        let TweenPayload::Matrix { current, .. } = tween.payload else {
                            return Err(throw_js(
                                &ctx,
                                format!("TypeMismatch: tween id {id} is not a matrix tween"),
                            ));
                        };
                        current
                    };
                    vec4_to_js(&ctx, value)
                },
            )?,
        )?;
    }

    // isActive(id) -> boolean
    {
        let st = Rc::clone(&store);
        ns.set(
            "isActive",
            Function::new(
                ctx.clone(),
                move |ctx: Ctx<'js>, id_val: Value<'js>| -> lim_rquickjs::rquickjs::Result<bool> {
                    let id = parse_u32(&id_val, "id").map_err(|m| throw_js(&ctx, m))?;
                    let guard = st
                        .try_borrow()
                        .map_err(|_| throw_js(&ctx, "ReentrantBorrow: MotionAdapterStore"))?;
                    Ok(guard.is_controller_active(id))
                },
            )?,
        )?;
    }

    // hasActiveAnimations() -> boolean
    {
        let st = Rc::clone(&store);
        ns.set(
            "hasActiveAnimations",
            Function::new(
                ctx.clone(),
                move |ctx: Ctx<'js>| -> lim_rquickjs::rquickjs::Result<bool> {
                    let guard = st
                        .try_borrow()
                        .map_err(|_| throw_js(&ctx, "ReentrantBorrow: MotionAdapterStore"))?;
                    Ok(guard.has_active_animations())
                },
            )?,
        )?;
    }

    // hasActiveClocks() -> boolean
    {
        let st = Rc::clone(&store);
        ns.set(
            "hasActiveClocks",
            Function::new(
                ctx.clone(),
                move |ctx: Ctx<'js>| -> lim_rquickjs::rquickjs::Result<bool> {
                    let guard = st
                        .try_borrow()
                        .map_err(|_| throw_js(&ctx, "ReentrantBorrow: MotionAdapterStore"))?;
                    Ok(guard.has_active_clocks())
                },
            )?,
        )?;
    }

    // hasPendingSettled() -> boolean
    {
        let st = Rc::clone(&store);
        ns.set(
            "hasPendingSettled",
            Function::new(
                ctx.clone(),
                move |ctx: Ctx<'js>| -> lim_rquickjs::rquickjs::Result<bool> {
                    let guard = st
                        .try_borrow()
                        .map_err(|_| throw_js(&ctx, "ReentrantBorrow: MotionAdapterStore"))?;
                    Ok(guard.has_pending_settled())
                },
            )?,
        )?;
    }

    // currentRunId(id) -> number
    {
        let st = Rc::clone(&store);
        ns.set(
            "currentRunId",
            Function::new(
                ctx.clone(),
                move |ctx: Ctx<'js>, id_val: Value<'js>| -> lim_rquickjs::rquickjs::Result<f64> {
                    let id = parse_u32(&id_val, "id").map_err(|m| throw_js(&ctx, m))?;
                    let guard = st
                        .try_borrow()
                        .map_err(|_| throw_js(&ctx, "ReentrantBorrow: MotionAdapterStore"))?;
                    Ok(guard.current_run_id(id).unwrap_or(0) as f64)
                },
            )?,
        )?;
    }

    // drainSettled() -> Array<{ controllerId: number, runId: number }>
    {
        let st = store;
        ns.set(
            "drainSettled",
            Function::new(
                ctx.clone(),
                move |ctx: Ctx<'js>| -> lim_rquickjs::rquickjs::Result<Array<'js>> {
                    let events = {
                        let mut guard = st
                            .try_borrow_mut()
                            .map_err(|_| throw_js(&ctx, "ReentrantBorrow: MotionAdapterStore"))?;
                        guard.drain_settled()
                    };
                    settled_events_to_js(&ctx, &events)
                },
            )?,
        )?;
    }

    ctx.globals().set("__lim_motion", ns)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use lim_rquickjs::LimJsRuntime;

    #[test]
    fn standalone_scalar_anchors_once_and_settles_without_events() {
        use std::time::{Duration, Instant};

        let mut engine = UiEngine::new();
        let slot = engine.create_slot(5.0_f32);
        let start = Instant::now();
        let mut run =
            TweenController::start_scalar(&mut engine, slot, 2., 6., 0.25, TweenCurve::Linear)
                .unwrap();
        assert_eq!(*engine.get_slot(slot).unwrap(), 2.);
        assert!(!run.step_at(&mut engine, start).unwrap());
        assert!(
            run.step_at(&mut engine, start + Duration::from_millis(125))
                .unwrap()
        );
        assert_eq!(*engine.get_slot(slot).unwrap(), 4.);
        assert!(!run.step_at(&mut engine, start).unwrap());
        assert_eq!(*engine.get_slot(slot).unwrap(), 4.);
        assert!(
            run.step_at(&mut engine, start + Duration::from_secs(1))
                .unwrap()
        );
        assert!(!run.is_active());
        assert_eq!(*engine.get_slot(slot).unwrap(), 6.);
        assert!(
            TweenController::start_scalar(&mut engine, slot, 1., 0., f32::NAN, TweenCurve::Linear,)
                .is_err()
        );
        assert_eq!(*engine.get_slot(slot).unwrap(), 6.);
        let snap = TweenController::start_scalar(&mut engine, slot, 1., 0., 0., TweenCurve::Linear)
            .unwrap();
        assert!(!snap.is_active());
        assert_eq!(*engine.get_slot(slot).unwrap(), 0.);
        engine.destroy_slot(slot).unwrap();
    }

    fn setup() -> (EngineHandle, LimJsRuntime, Rc<RefCell<MotionAdapterStore>>) {
        let engine = EngineHandle::new(UiEngine::new());
        let rt = LimJsRuntime::new(engine.clone()).expect("init LimJsRuntime");
        let store = Rc::new(RefCell::new(MotionAdapterStore::new()));
        rt.with_ctx(|ctx| install(&ctx, engine.clone(), Rc::clone(&store)))
            .expect("install __lim_motion");
        (engine, rt, store)
    }

    #[test]
    fn tween_scalar_vec4_matrix_curves_reduced_motion_cancel_and_retarget() {
        let (engine, rt, store) = setup();

        let ids: Vec<u32> = rt
            .eval(
                r#"
                const e = __lim_core.engine;
                const m = __lim_motion;

                const scalarSlot = e.createSlot('scalar', 0);
                const vec4Slot = e.createSlot('vec4', [0, 0, 0, 0]);
                const matrixSlot = e.createSlot('matrix', __lim_core.skia.Matrix.identity());

                const sId = m.createScalarTween(scalarSlot, {
                    initial: 0,
                    curve: 'ease',
                    durationSecs: 0.2,
                });
                const vId = m.createVec4Tween(vec4Slot, {
                    initial: [0, 10, 20, 30],
                    curve: 'smooth',
                    durationSecs: 0.2,
                });
                const mId = m.createMatrixTween(matrixSlot, {
                    pivot: [100, 50],
                    initial: [0.9, 0.9, 0, 16],
                    curve: 'springCurve',
                    durationSecs: 0.2,
                });

                // Invalid curve must throw deterministically.
                let badCurveThrew = false;
                try {
                    m.createScalarTween(scalarSlot, { curve: [1.5, 0, 0.5, 1] });
                } catch (err) {
                    badCurveThrew = String(err.message).includes('MotionError');
                }
                if (!badCurveThrew) throw new Error('expected invalid cubicBezier x1 to throw');

                const r1 = m.startScalarTween(sId, 100, { durationSecs: 0.2, curve: 'cover' });
                const r2 = m.startVec4Tween(vId, [100, 110, 120, 130], {
                    durationSecs: 0.2,
                    curve: { kind: 'cubicBezier', x1: 0.42, y1: 0, x2: 0.58, y2: 1 },
                });
                const r3 = m.startMatrixTween(mId, [1.0, 1.0, 0.0, 0.0], {
                    durationSecs: 0.2,
                    curve: 'springCurve',
                });
                if (!(r1 >= 1 && r2 > r1 && r3 > r2)) {
                    throw new Error(`runIds must strictly increase: ${r1}, ${r2}, ${r3}`);
                }

                globalThis.__tweenSlots = { scalarSlot, vec4Slot, matrixSlot };
                [sId, vId, mId];
                "#,
            )
            .expect("setup tweens");

        let (s_id, v_id, m_id) = (ids[0], ids[1], ids[2]);
        assert_eq!(store.borrow().total_controllers(), 3);
        assert!(store.borrow().has_active_animations());
        assert!(store.borrow().is_controller_active(s_id));
        assert!(store.borrow().is_controller_active(v_id));
        assert!(store.borrow().is_controller_active(m_id));

        // Step halfway (0.10s of 0.20s) and verify continuous values + matrix overshoot.
        let mut saw_matrix_overshoot = false;
        for _ in 0..7 {
            let report = engine
                .with_engine(|e| Ok(store.borrow_mut().step_all_detailed(e, 0.02).expect("step")))
                .expect("step");
            assert!(report.animations_active);
            assert!(report.changed);
            let m_cur: Vec<f64> = rt
                .eval(&format!("__lim_motion.getMatrixTween({m_id})"))
                .expect("getMatrixTween");
            if m_cur[0] > 1.001 {
                saw_matrix_overshoot = true;
            }
        }
        assert!(
            saw_matrix_overshoot,
            "springCurve matrix tween must gently overshoot scale past 1.0 before settling"
        );

        // Mid-flight retarget scalar tween without explicit `from`: must preserve live value with zero jump!
        let before_retarget: f64 = rt
            .eval(&format!("__lim_motion.getScalarTween({s_id})"))
            .expect("before retarget");
        assert!(before_retarget > 50.0 && before_retarget < 100.0);

        let after_retarget_immediate: f64 = rt
            .eval(&format!(
                r#"
                __lim_motion.startScalarTween({s_id}, 0, {{ durationSecs: 0.2, curve: 'linear' }});
                __lim_motion.getScalarTween({s_id});
                "#
            ))
            .expect("retarget scalar");
        assert!(
            (after_retarget_immediate - before_retarget).abs() < 1e-5,
            "retarget must start from live value without jumping: before={before_retarget}, after={after_retarget_immediate}"
        );

        // Step once after retarget: scalar must move smoothly downward from before_retarget.
        let _ = engine
            .with_engine(|e| Ok(store.borrow_mut().step_all_detailed(e, 0.02).expect("step")))
            .expect("step");
        let after_one_step: f64 = rt
            .eval(&format!("__lim_motion.getScalarTween({s_id})"))
            .expect("after step");
        assert!(
            after_one_step < before_retarget && after_one_step > 0.0,
            "retargeted scalar must reverse smoothly: before={before_retarget}, after={after_one_step}"
        );

        // Cancel stops in place at the live value and marks inactive.
        let cancelled_val: f64 = rt
            .eval(&format!(
                r#"
                __lim_motion.cancelTween({s_id});
                if (__lim_motion.isActive({s_id})) throw new Error('expected inactive after cancel');
                __lim_motion.getScalarTween({s_id});
                "#
            ))
            .expect("cancel scalar");
        assert!((cancelled_val - after_one_step).abs() < 1e-5);

        // Step remaining time so vec4 and matrix settle cleanly to exact targets.
        for _ in 0..6 {
            let _ = engine
                .with_engine(|e| Ok(store.borrow_mut().step_all_detailed(e, 0.02).expect("step")))
                .expect("step");
        }
        assert!(!store.borrow().has_active_animations());

        let v_final: Vec<f64> = rt
            .eval(&format!("__lim_motion.getVec4Tween({v_id})"))
            .expect("vec4 final");
        assert!((v_final[0] - 100.0).abs() < 1e-5);
        assert!((v_final[3] - 130.0).abs() < 1e-5);

        // Settled matrix at [1, 1, 0, 0] must take the identity fast path.
        let mat_slot = match &store.borrow().tween(m_id).unwrap().payload {
            TweenPayload::Matrix { slot, .. } => *slot,
            _ => panic!("expected matrix payload"),
        };
        let settled_mat = engine
            .with_engine_ref(|e| Ok(*e.get_slot(mat_slot)?))
            .expect("read matrix slot");
        assert!(settled_mat.is_identity());

        // Drain events from vec4 & matrix completion before testing synchronous snaps.
        let _ = store.borrow_mut().drain_settled();

        // reducedMotion: true snaps synchronously without activating or queueing settled events.
        let reduced_ok: bool = rt
            .eval(&format!(
                r#"
                const rSync = __lim_motion.startScalarTween({s_id}, 42.5, {{
                    durationSecs: 0.25,
                    curve: 'ease',
                    reducedMotion: true,
                }});
                const vSync = __lim_motion.getScalarTween({s_id});
                const slotVal = __lim_core.engine.getSlot(globalThis.__tweenSlots.scalarSlot);
                rSync > 0
                    && !__lim_motion.isActive({s_id})
                    && !__lim_motion.hasPendingSettled()
                    && Math.abs(vSync - 42.5) < 1e-4
                    && Math.abs(slotVal - 42.5) < 1e-4;
                "#
            ))
            .expect("reducedMotion sync snap");
        assert!(reduced_ok);

        // Already-at-target start also completes synchronously with isActive == false and no queued event.
        let at_target_ok: bool = rt
            .eval(&format!(
                r#"
                __lim_motion.startScalarTween({s_id}, 42.5, {{ durationSecs: 0.2, curve: 'ease' }});
                !__lim_motion.isActive({s_id}) && !__lim_motion.hasPendingSettled();
                "#
            ))
            .expect("already at target");
        assert!(at_target_ok);

        // snapMatrixTween supports offscreen translation (e.g. -32768) and pivot updates while
        // keeping live state retargetable.
        rt.eval::<()>(&format!(
            r#"
            __lim_motion.snapMatrixTween({m_id}, [0.5, 0.5, 0, 0], [100, 50]);
            __lim_motion.setMatrixTweenPivot({m_id}, [200, 50]);
            "#
        ))
        .expect("snapMatrixTween + pivot");
        let pivoted_mat = engine
            .with_engine_ref(|e| Ok(*e.get_slot(mat_slot)?))
            .expect("read pivoted matrix");
        assert!((pivoted_mat.scale_x() - 0.5).abs() < 1e-5);
        assert!((pivoted_mat.translate_x() - 100.0).abs() < 1e-4);
        assert!((pivoted_mat.translate_y() - 25.0).abs() < 1e-4);

        rt.eval::<()>(&format!(
            "__lim_motion.snapMatrixTween({m_id}, [1, 1, -32768, 0]);"
        ))
        .expect("snapMatrixTween offscreen");
        let offscreen_mat = engine
            .with_engine_ref(|e| Ok(*e.get_slot(mat_slot)?))
            .expect("read offscreen matrix");
        assert!((offscreen_mat.scale_x() - 1.0).abs() < 1e-5);
        assert!((offscreen_mat.translate_x() - (-32768.0)).abs() < 1e-3);
        assert!(offscreen_mat.translate_y().abs() < 1e-5);

        // Cleanup
        rt.eval::<()>(&format!(
            r#"
            __lim_motion.destroyTween({s_id});
            __lim_motion.destroyTween({v_id});
            __lim_motion.destroyTween({m_id});
            "#
        ))
        .expect("destroy tweens");
        assert_eq!(store.borrow().total_controllers(), 0);
    }

    #[test]
    fn stale_settled_events_are_purged_on_restart_cancel_snap_and_destroy() {
        let (engine, rt, store) = setup();

        let setup_vals: Vec<f64> = rt
            .eval(
                r#"
                const e = __lim_core.engine;
                const m = __lim_motion;
                const slotA = e.createSlot('scalar', 1);
                const slotB = e.createSlot('scalar', 0);
                const idA = m.createScalarTween(slotA, { initial: 1, curve: 'ease', durationSecs: 0.1 });
                const idB = m.createScalarTween(slotB, { initial: 0, curve: 'ease', durationSecs: 0.1 });
                const r1 = m.startScalarTween(idA, 0, { durationSecs: 0.1 });
                const rB = m.startScalarTween(idB, 1, { durationSecs: 0.1 });
                [idA, idB, r1, rB];
                "#,
            )
            .expect("setup stale event test");

        let id_a = setup_vals[0] as u32;
        let id_b = setup_vals[1] as u32;
        let r1 = setup_vals[2] as u64;
        let r_b = setup_vals[3] as u64;

        // Finish both runs so (idA, r1) and (idB, rB) are queued and undrained.
        let report = engine
            .with_engine(|e| Ok(store.borrow_mut().step_all_detailed(e, 0.12).expect("step")))
            .expect("step");
        assert!(!report.animations_active);
        assert!(report.has_settled_events);
        assert!(report.wants_next_frame());
        assert!(store.borrow().has_pending_settled());

        // BEFORE draining, immediately restart controller A with run B (r2).
        // Stale (idA, r1) MUST be purged immediately while (idB, rB) stays intact!
        let r2_and_drained: String = rt
            .eval(&format!(
                r#"
                const r2 = __lim_motion.startScalarTween({id_a}, 1, {{ durationSecs: 0.1 }});
                if (!(r2 > {r1})) throw new Error('r2 must be strictly greater than r1');
                if (__lim_motion.currentRunId({id_a}) !== r2) throw new Error('currentRunId mismatch');
                const drained = __lim_motion.drainSettled();
                JSON.stringify({{ r2, drained }});
                "#
            ))
            .expect("restart and drain");

        let expected_b = format!(r#""drained":[{{"controllerId":{id_b},"runId":{r_b}}}]"#);
        assert!(
            r2_and_drained.contains(&expected_b),
            "expected only idB event after restarting idA, got: {r2_and_drained}"
        );
        assert!(
            !r2_and_drained.contains(&format!(r#""runId":{r1}"#)),
            "stale runId r1 must never be emitted: {r2_and_drained}"
        );
        let r2 = store.borrow().current_run_id(id_a).unwrap();
        assert!(r2 > r1);

        // Now finish run r2 and verify ONLY (idA, r2) is queued.
        let report2 = engine
            .with_engine(|e| Ok(store.borrow_mut().step_all_detailed(e, 0.12).expect("step")))
            .expect("step r2");
        assert!(report2.has_settled_events);

        // Dispatch via host helper after dropping RefCell borrow: JS callback safely re-enters __lim_motion!
        rt.eval::<()>(
            r#"
            globalThis.__bridge = {
                received: [],
                dispatchMotionSettled(events) {
                    for (const ev of events) {
                        this.received.push(`${ev.controllerId}:${ev.runId}`);
                        // Re-enter __lim_motion inside callback to verify zero RefCell reentrancy panic.
                        __lim_motion.hasPendingSettled();
                    }
                },
            };
            "#,
        )
        .expect("setup bridge");

        let events = store.borrow_mut().drain_settled();
        assert_eq!(
            events,
            vec![SettledEvent {
                controller_id: id_a,
                run_id: r2,
            }]
        );
        let dispatched = rt
            .with_ctx(|ctx| {
                let bridge: Object<'_> = ctx.globals().get("__bridge")?;
                dispatch_settled_in_ctx(&ctx, &bridge, &events)
            })
            .expect("dispatch_settled_in_ctx");
        assert!(dispatched);
        let log: String = rt
            .eval("globalThis.__bridge.received.join(',')")
            .expect("read received");
        assert_eq!(log, format!("{id_a}:{r2}"));

        // cancelTween immediately purges any undrained settled event and bumps run_id.
        rt.eval::<()>(&format!(
            "__lim_motion.startScalarTween({id_a}, 0, {{ durationSecs: 0.05 }});"
        ))
        .expect("start r3");
        let _ = engine
            .with_engine(|e| Ok(store.borrow_mut().step_all_detailed(e, 0.1).expect("step")))
            .expect("step r3");
        assert!(store.borrow().has_pending_settled());
        rt.eval::<()>(&format!("__lim_motion.cancelTween({id_a});"))
            .expect("cancelTween");
        assert!(!store.borrow().has_pending_settled());

        // snapScalarTween immediately purges any undrained settled event.
        rt.eval::<()>(&format!(
            "__lim_motion.startScalarTween({id_a}, 1, {{ durationSecs: 0.05 }});"
        ))
        .expect("start r4");
        let _ = engine
            .with_engine(|e| Ok(store.borrow_mut().step_all_detailed(e, 0.1).expect("step")))
            .expect("step r4");
        assert!(store.borrow().has_pending_settled());
        rt.eval::<()>(&format!("__lim_motion.snapScalarTween({id_a}, 0.5);"))
            .expect("snapScalarTween");
        assert!(!store.borrow().has_pending_settled());

        // destroyTween immediately purges any undrained settled events for that controller.
        rt.eval::<()>(&format!(
            "__lim_motion.startScalarTween({id_a}, 0, {{ durationSecs: 0.05 }});"
        ))
        .expect("start r5");
        let _ = engine
            .with_engine(|e| Ok(store.borrow_mut().step_all_detailed(e, 0.1).expect("step")))
            .expect("step r5");
        assert!(store.borrow().has_pending_settled());
        rt.eval::<()>(&format!("__lim_motion.destroyTween({id_a});"))
            .expect("destroyTween");
        assert!(!store.borrow().has_pending_settled());
        assert!(store.borrow_mut().drain_settled().is_empty());

        // Spring controllers also emit versioned (controllerId, runId) settled events.
        let sp_info: Vec<f64> = rt
            .eval(
                r#"
                const spSlot = __lim_core.engine.createSlot('scalar', 0);
                const spId = __lim_motion.createSpring(spSlot, { stiffness: 600, damping: 48, initial: 0 });
                __lim_motion.setSpringTarget(spId, 1.0);
                [spId, __lim_motion.currentRunId(spId)];
                "#,
            )
            .expect("spring run");
        let sp_id = sp_info[0] as u32;
        let sp_run = sp_info[1] as u64;
        assert!(sp_run > 0);
        for _ in 0..120 {
            let _ = engine
                .with_engine(|e| Ok(store.borrow_mut().step_all_detailed(e, 1.0 / 60.0).expect("step")))
                .expect("step spring");
        }
        assert_eq!(
            store.borrow_mut().drain_settled(),
            vec![SettledEvent {
                controller_id: sp_id,
                run_id: sp_run,
            }]
        );
        rt.eval::<()>(&format!("__lim_motion.destroySpring({sp_id});"))
            .expect("destroySpring");

        // Cleanup remaining controller B.
        rt.eval::<()>(&format!("__lim_motion.destroyTween({id_b});"))
            .expect("destroyTween B");
    }

    #[test]
    fn clock_only_drives_scheduling_closure_and_stops_cleanly_on_stop_or_destroy() {
        let (engine, rt, store) = setup();

        let clock_id: u32 = rt
            .eval(
                r#"
                const e = __lim_core.engine;
                const m = __lim_motion;
                const clkSlot = e.createSlot('scalar', 0);
                globalThis.__clkSlot = clkSlot;
                m.createClock(clkSlot, 2.0);
                "#,
            )
            .expect("create clock");

        assert!(!store.borrow().has_active_animations());
        assert!(store.borrow().has_active_clocks());
        assert!(store.borrow().wants_next_frame());
        let js_active_clocks: bool = rt
            .eval("__lim_motion.hasActiveClocks()")
            .expect("js hasActiveClocks");
        assert!(js_active_clocks);

        let report = engine
            .with_engine(|e| Ok(store.borrow_mut().step_all_detailed(e, 0.05).expect("step")))
            .expect("step clock");
        assert!(!report.animations_active);
        assert!(report.clocks_active);
        assert!(report.changed);
        assert!(!report.has_settled_events);
        assert!(report.wants_next_frame());

        let clk_time = store.borrow().clock(clock_id).unwrap().time;
        assert!((clk_time - 0.1).abs() < 1e-5, "clock time={clk_time}");

        // Pausing the clock immediately clears has_active_clocks and wants_next_frame.
        rt.eval::<()>(&format!("__lim_motion.setClockRunning({clock_id}, false);"))
            .expect("stop clock");
        assert!(!store.borrow().has_active_clocks());
        assert!(!store.borrow().wants_next_frame());
        let stopped_report = engine
            .with_engine(|e| Ok(store.borrow_mut().step_all_detailed(e, 0.05).expect("step")))
            .expect("step stopped clock");
        assert!(!stopped_report.clocks_active);
        assert!(!stopped_report.changed);
        assert!(!stopped_report.wants_next_frame());

        // Resume, then destroy: has_active_clocks and wants_next_frame must drop to false immediately.
        rt.eval::<()>(&format!(
            r#"
            __lim_motion.setClockRunning({clock_id}, true);
            if (!__lim_motion.hasActiveClocks()) throw new Error('expected active clock after resume');
            __lim_motion.destroyClock({clock_id});
            if (__lim_motion.hasActiveClocks()) throw new Error('expected no active clocks after destroy');
            "#
        ))
        .expect("resume and destroy clock");
        assert!(!store.borrow().has_active_clocks());
        assert!(!store.borrow().wants_next_frame());
        assert_eq!(store.borrow().total_controllers(), 0);
    }

    #[test]
    fn tween_delay_repeat_loop_and_reduced_motion_semantics() {
        let (engine, rt, store) = setup();

        let ids: Vec<u32> = rt
            .eval(
                r#"
                const e = __lim_core.engine;
                const m = __lim_motion;

                const sSlot = e.createSlot('scalar', 5);
                const vSlot = e.createSlot('vec4', [0, 0, 0, 0]);
                const mSlot = e.createSlot('matrix', __lim_core.skia.Matrix.identity());
                globalThis.__delayLoopSlots = { sSlot, vSlot, mSlot };

                const sId = m.createScalarTween(sSlot, { initial: 5, curve: 'linear', durationSecs: 0.5 });
                const vId = m.createVec4Tween(vSlot, { initial: [0, 0, 0, 0], curve: 'linear', durationSecs: 0.5 });
                const mId = m.createMatrixTween(mSlot, { initial: [1, 1, 0, 0], curve: 'linear', durationSecs: 0.5 });

                // Validation: negative/non-finite delaySecs, unknown repeat, and loop with durationSecs <= 0 throw InvalidSpec.
                const expectInvalid = (fn, label) => {
                    let caught = false;
                    try {
                        fn();
                    } catch (err) {
                        caught = String(err.message).includes('InvalidSpec');
                    }
                    if (!caught) throw new Error(`expected InvalidSpec for ${label}`);
                };
                expectInvalid(() => m.startScalarTween(sId, 100, { delaySecs: -0.1 }), 'negative delaySecs');
                expectInvalid(() => m.startScalarTween(sId, 100, { delaySecs: Number.NaN }), 'NaN delaySecs');
                expectInvalid(() => m.startScalarTween(sId, 100, { delaySecs: Number.POSITIVE_INFINITY }), 'Inf delaySecs');
                expectInvalid(() => m.startScalarTween(sId, 100, { repeat: 'pingpong' }), 'invalid repeat string');
                expectInvalid(() => m.startScalarTween(sId, 100, { repeat: 42 }), 'non-string repeat');
                expectInvalid(() => m.startScalarTween(sId, 100, { durationSecs: 0, repeat: 'loop' }), 'loop with zero duration');

                [sId, vId, mId];
                "#,
            )
            .expect("setup delay/loop validation");

        let (s_id, v_id, m_id) = (ids[0], ids[1], ids[2]);

        // 1. delaySecs holds `from` during delay, carries excess dt smoothly across boundary, then settles.
        let run_delay = rt
            .eval::<f64>(&format!(
                "__lim_motion.startScalarTween({s_id}, 100, {{ from: 20, delaySecs: 0.25, durationSecs: 0.5, curve: 'linear' }});"
            ))
            .expect("start delayed scalar") as u64;

        let init_slot: f64 = rt
            .eval("__lim_core.engine.getSlot(globalThis.__delayLoopSlots.sSlot)")
            .expect("slot after start");
        assert!((init_slot - 20.0).abs() < 1e-5);
        assert!(store.borrow().has_active_animations());
        assert!(!store.borrow().has_active_clocks());

        // Step inside delay: elapsed stays 0, slot stays at `from` (20), animations_active = true, no settled.
        let r_wait = engine
            .with_engine(|e| Ok(store.borrow_mut().step_all_detailed(e, 0.125).expect("step")))
            .expect("step inside delay");
        assert!(r_wait.animations_active);
        assert!(!r_wait.clocks_active);
        assert!(!r_wait.has_settled_events);
        assert!(store.borrow().tween(s_id).unwrap().elapsed_secs().abs() < 1e-6);
        assert!((store.borrow().tween(s_id).unwrap().delay_remaining_secs() - 0.125).abs() < 1e-6);
        let during_delay_slot: f64 = rt
            .eval("__lim_core.engine.getSlot(globalThis.__delayLoopSlots.sSlot)")
            .expect("slot during delay");
        assert!((during_delay_slot - 20.0).abs() < 1e-5);

        // Single dt=0.25 crosses remaining delay (0.125) and immediately applies 0.125 to elapsed (t=0.25 -> 40).
        let r_cross = engine
            .with_engine(|e| Ok(store.borrow_mut().step_all_detailed(e, 0.25).expect("step")))
            .expect("step crossing delay");
        assert!(r_cross.animations_active);
        assert!(!r_cross.clocks_active);
        assert!(r_cross.changed);
        assert!(!r_cross.has_settled_events);
        assert!(
            store
                .borrow()
                .tween(s_id)
                .unwrap()
                .delay_remaining_secs()
                .abs()
                < 1e-6
        );
        assert!((store.borrow().tween(s_id).unwrap().elapsed_secs() - 0.125).abs() < 1e-6);
        let after_cross: f64 = rt
            .eval(&format!("__lim_motion.getScalarTween({s_id})"))
            .expect("after cross");
        assert!((after_cross - 40.0).abs() < 1e-4, "got {after_cross}");

        // Finish remaining 0.375s -> settles to 100 and emits SettledEvent.
        let r_done = engine
            .with_engine(|e| Ok(store.borrow_mut().step_all_detailed(e, 0.375).expect("step")))
            .expect("step finish");
        assert!(!r_done.animations_active);
        assert!(!r_done.clocks_active);
        assert!(r_done.has_settled_events);
        assert_eq!(
            store.borrow_mut().drain_settled(),
            vec![SettledEvent {
                controller_id: s_id,
                run_id: run_delay,
            }]
        );

        // 2. Cancel during delay stops immediately without emitting SettledEvent.
        rt.eval::<()>(&format!(
            "__lim_motion.startScalarTween({s_id}, 0, {{ from: 80, delaySecs: 0.25, durationSecs: 0.5, curve: 'linear' }});"
        ))
        .expect("start delayed for cancel");
        let _ = engine
            .with_engine(|e| Ok(store.borrow_mut().step_all_detailed(e, 0.125).expect("step")))
            .expect("step partial delay");
        rt.eval::<()>(&format!("__lim_motion.cancelTween({s_id});"))
            .expect("cancel during delay");
        assert!(!store.borrow().is_controller_active(s_id));
        assert!(!store.borrow().has_active_animations());
        assert!(!store.borrow().has_pending_settled());
        let r_after_cancel = engine
            .with_engine(|e| Ok(store.borrow_mut().step_all_detailed(e, 0.5).expect("step")))
            .expect("step after cancel");
        assert!(!r_after_cancel.animations_active);
        assert!(!r_after_cancel.clocks_active);
        assert!(!r_after_cancel.has_settled_events);
        let frozen_val: f64 = rt
            .eval(&format!("__lim_motion.getScalarTween({s_id})"))
            .expect("frozen val");
        assert!((frozen_val - 80.0).abs() < 1e-5);

        // 3. repeat: 'loop' cycles modulo duration_secs, classifies as clocks_active (never animations_active
        //    after delay), emits zero SettledEvents, and drops cleanly to idle on cancel/destroy.
        rt.eval::<()>(&format!(
            r#"
            __lim_motion.startScalarTween({s_id}, 100, {{ from: 0, delaySecs: 0.125, durationSecs: 0.5, curve: 'linear', repeat: 'loop' }});
            __lim_motion.startVec4Tween({v_id}, [100, 0, 0, 0], {{ from: [0, 0, 0, 0], durationSecs: 0.5, curve: 'linear', repeat: 'loop' }});
            "#
        ))
        .expect("start looping tweens");
        assert!(store.borrow().has_active_animations());
        assert!(store.borrow().has_active_clocks());

        // Advance 0.25s: s_id crosses 0.125s delay -> elapsed=0.125 (val=25) and enters loop clock;
        // v_id advances to elapsed=0.25 (val[0]=50). Neither should count as animations_active.
        let r_loop1 = engine
            .with_engine(|e| Ok(store.borrow_mut().step_all_detailed(e, 0.25).expect("step")))
            .expect("step loop 1");
        assert!(!r_loop1.animations_active);
        assert!(r_loop1.clocks_active);
        assert!(r_loop1.changed);
        assert!(!r_loop1.has_settled_events);
        assert!(!store.borrow().has_active_animations());
        assert!(store.borrow().has_active_clocks());
        assert_eq!(
            store.borrow().tween(s_id).unwrap().repeat(),
            TweenRepeat::Loop
        );
        let s_v1: f64 = rt
            .eval(&format!("__lim_motion.getScalarTween({s_id})"))
            .expect("s_v1");
        assert!((s_v1 - 25.0).abs() < 1e-4, "got {s_v1}");

        // Advance 0.5s + 0.125s (wraps past duration=0.5): s_id elapsed=(0.125+0.625)%0.5=0.25 -> 50.
        let r_loop2 = engine
            .with_engine(|e| Ok(store.borrow_mut().step_all_detailed(e, 0.625).expect("step")))
            .expect("step loop 2");
        assert!(!r_loop2.animations_active);
        assert!(r_loop2.clocks_active);
        assert!(!r_loop2.has_settled_events);
        let s_v2: f64 = rt
            .eval(&format!("__lim_motion.getScalarTween({s_id})"))
            .expect("s_v2");
        assert!((s_v2 - 50.0).abs() < 1e-4, "got {s_v2}");
        assert!(store.borrow_mut().drain_settled().is_empty());

        // Cancel scalar loop and destroy vec4 loop -> immediately idle!
        rt.eval::<()>(&format!(
            r#"
            __lim_motion.cancelTween({s_id});
            __lim_motion.destroyTween({v_id});
            "#
        ))
        .expect("stop looping tweens");
        assert!(!store.borrow().has_active_clocks());
        assert!(!store.borrow().has_active_animations());
        assert!(!store.borrow().wants_next_frame());

        // 4. reducedMotion: true skips both delaySecs and repeat: 'loop', snapping directly to target.
        let reduced_ok: bool = rt
            .eval(&format!(
                r#"
                __lim_motion.startScalarTween({s_id}, 42, {{
                    from: 0,
                    delaySecs: 0.5,
                    durationSecs: 0.5,
                    repeat: 'loop',
                    reducedMotion: true,
                }});
                __lim_motion.startMatrixTween({m_id}, [1, 1, 24, 12], {{
                    from: [1, 1, 0, 0],
                    delaySecs: 0.5,
                    durationSecs: 0.5,
                    repeat: 'loop',
                    reducedMotion: true,
                }});
                const sVal = __lim_motion.getScalarTween({s_id});
                const mVal = __lim_motion.getMatrixTween({m_id});
                !__lim_motion.isActive({s_id})
                    && !__lim_motion.isActive({m_id})
                    && !__lim_motion.hasActiveAnimations()
                    && !__lim_motion.hasActiveClocks()
                    && !__lim_motion.hasPendingSettled()
                    && Math.abs(sVal - 42) < 1e-4
                    && Math.abs(mVal[2] - 24) < 1e-4
                    && Math.abs(mVal[3] - 12) < 1e-4;
                "#
            ))
            .expect("reducedMotion skip delay and loop");
        assert!(reduced_ok);

        rt.eval::<()>(&format!(
            r#"
            __lim_motion.destroyTween({s_id});
            __lim_motion.destroyTween({m_id});
            "#
        ))
        .expect("cleanup delay/loop tweens");
        assert_eq!(store.borrow().total_controllers(), 0);
    }
}
