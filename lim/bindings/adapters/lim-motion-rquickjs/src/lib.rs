//! Independent QuickJS adapter for `lim-motion` (static registration at app entrypoint).
//!
//! Strictly adheres to LIM's M×N zero-reverse-dependency boundary:
//! - Depends ONLY on `lim-rquickjs` and `lim-motion`.
//! - Installs global `__lim_motion` via [`install`].
//! - Drives 120Hz scalar springs, deformable lens geometry, shared-element
//!   hero transitions, and ambient shader clocks purely in Rust via
//!   [`MotionAdapterStore::step_all`] with zero QuickJS re-entry per frame.

#![forbid(unsafe_code)]

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use lim_motion::{MotionError, MotionState, Spring, advance, is_settled};
use lim_rquickjs::lim_ui_core::{Slot, UiEngine, skia_safe as sk};
use lim_rquickjs::rquickjs::function::Opt;
use lim_rquickjs::rquickjs::{Ctx, Exception, Function, Object, Value};
use lim_rquickjs::{BindingError, EngineHandle};

const SETTLE_POS_EPS: f32 = 1e-3;
const SETTLE_VEL_EPS: f32 = 1e-3;
const DEFAULT_LENS_STRETCH_FACTOR: f32 = 0.42;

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
    active: bool,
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
    active: bool,
}

impl LiquidLensController {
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

    fn sync_slots(&self, engine: &mut UiEngine) -> Result<(), MotionError> {
        let (geom, deform) = self.compute_geom_and_deform();
        engine
            .set_slot(self.geom_slot, geom)
            .map_err(|_| MotionError::InvalidState("failed to update liquid lens geom_slot"))?;
        if let Some(ds) = self.deform_slot {
            engine
                .set_slot(ds, deform)
                .map_err(|_| MotionError::InvalidState("failed to update liquid lens deform_slot"))?;
        }
        Ok(())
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
    active: bool,
}

impl HeroTransitionController {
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

    fn sync_slots(&self, engine: &mut UiEngine) -> Result<(), MotionError> {
        let (matrix, alpha) = self.compute_matrix_and_alpha();
        engine
            .set_slot(self.matrix_slot, matrix)
            .map_err(|_| MotionError::InvalidState("failed to update hero matrix_slot"))?;
        if let Some(a_slot) = self.alpha_slot {
            engine
                .set_slot(a_slot, alpha)
                .map_err(|_| MotionError::InvalidState("failed to update hero alpha_slot"))?;
        }
        Ok(())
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
    active: bool,
}

impl ElasticTransformController {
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

    fn sync_slots(&self, engine: &mut UiEngine) -> Result<(), MotionError> {
        let (matrix, energy) = self.compute_matrix_and_energy();
        engine
            .set_slot(self.matrix_slot, matrix)
            .map_err(|_| MotionError::InvalidState("failed to update elastic matrix_slot"))?;
        if let Some(e_slot) = self.energy_slot {
            engine
                .set_slot(e_slot, energy)
                .map_err(|_| MotionError::InvalidState("failed to update elastic energy_slot"))?;
        }
        Ok(())
    }
}

/// 120Hz ambient shader clock driver writing elapsed `time` directly into `Slot<f32>`.
#[derive(Debug, Clone)]
pub struct ClockSlotController {
    /// Target `Slot<f32>` (e.g. Shader A `u_time`).
    pub slot: Slot<f32>,
    /// Accumulated clock time in seconds.
    pub time: f32,
    /// Playback speed multiplier.
    pub speed: f32,
    /// Whether the clock advances during [`MotionAdapterStore::step_all`].
    pub running: bool,
}

/// Breakdown returned by [`MotionAdapterStore::step_all_detailed`] separating finite spring /
/// lens / hero / elastic animations from perpetual ambient shader clocks.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct MotionStepReport {
    /// `true` if at least one finite animation controller (spring, liquid lens, hero transition,
    /// or elastic transform) is still actively moving.
    pub animations_active: bool,
    /// `true` if at least one ambient shader clock is running.
    pub clocks_active: bool,
}

impl MotionStepReport {
    /// Returns `true` if either finite animations or ambient clocks require another frame.
    #[inline]
    #[must_use]
    pub const fn wants_next_frame(self) -> bool {
        self.animations_active || self.clocks_active
    }
}

/// Retained motion controller store shared between the 120Hz Rust frame loop and QuickJS.
#[derive(Debug, Default)]
pub struct MotionAdapterStore {
    springs: HashMap<u32, SpringSlotController>,
    lenses: HashMap<u32, LiquidLensController>,
    heroes: HashMap<u32, HeroTransitionController>,
    elastics: HashMap<u32, ElasticTransformController>,
    clocks: HashMap<u32, ClockSlotController>,
    next_id: u32,
}

impl MotionAdapterStore {
    /// Creates an empty [`MotionAdapterStore`].
    #[must_use]
    pub fn new() -> Self {
        Self {
            springs: HashMap::new(),
            lenses: HashMap::new(),
            heroes: HashMap::new(),
            elastics: HashMap::new(),
            clocks: HashMap::new(),
            next_id: 1,
        }
    }

    /// Advances all active springs, Liquid Lens controllers, Hero transitions, elastic transforms,
    /// and running clocks by `dt` seconds, writing updated values directly into `lim-ui-core`
    /// `Slot`s with zero JS calls.
    ///
    /// Returns `Ok(true)` if at least one controller remains active after this step.
    pub fn step_all(&mut self, engine: &mut UiEngine, dt: f32) -> Result<bool, MotionError> {
        Ok(self.step_all_detailed(engine, dt)?.wants_next_frame())
    }

    /// Advances all active controllers and reports finite animation activity separately from
    /// perpetual shader clocks.
    pub fn step_all_detailed(
        &mut self,
        engine: &mut UiEngine,
        dt: f32,
    ) -> Result<MotionStepReport, MotionError> {
        if !dt.is_finite() || dt < 0.0 {
            return Err(MotionError::InvalidDt("dt must be finite and >= 0"));
        }

        let mut animations_active = false;
        let mut clocks_active = false;

        // 1. Scalar springs
        for ctrl in self.springs.values_mut() {
            if !ctrl.active {
                continue;
            }
            let next = advance(ctrl.spring, ctrl.state, ctrl.target, dt)?;
            if is_settled(next, ctrl.target, SETTLE_POS_EPS, SETTLE_VEL_EPS) {
                ctrl.state = MotionState::new(ctrl.target, 0.0);
                ctrl.active = false;
            } else {
                ctrl.state = next;
                animations_active = true;
            }
            engine
                .set_slot(ctrl.slot, ctrl.state.position)
                .map_err(|_| MotionError::InvalidState("failed to update scalar spring slot"))?;
        }

        // 2. Deformable Liquid Lenses
        for lens in self.lenses.values_mut() {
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
            } else {
                lens.state_x = nx;
                lens.state_y = ny;
                lens.state_w = nw;
                lens.state_h = nh;
                animations_active = true;
            }
            lens.sync_slots(engine)?;
        }

        // 3. Shared-Element Hero Transitions
        for hero in self.heroes.values_mut() {
            if !hero.active {
                continue;
            }
            let next = advance(hero.spring, hero.progress, hero.target, dt)?;
            if is_settled(next, hero.target, SETTLE_POS_EPS, SETTLE_VEL_EPS) {
                hero.progress = MotionState::new(hero.target, 0.0);
                hero.active = false;
            } else {
                hero.progress = next;
                animations_active = true;
            }
            hero.sync_slots(engine)?;
        }

        // 4. 2-Axis Elastic Pivot Transforms
        for elastic in self.elastics.values_mut() {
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
            } else {
                animations_active = true;
            }
            elastic.sync_slots(engine)?;
        }

        // 5. Ambient Clock Drivers
        for clock in self.clocks.values_mut() {
            if !clock.running {
                continue;
            }
            let next_time = clock.time + dt * clock.speed;
            if !next_time.is_finite() {
                return Err(MotionError::InvalidState("clock time overflowed f32"));
            }
            clock.time = next_time;
            engine
                .set_slot(clock.slot, clock.time)
                .map_err(|_| MotionError::InvalidState("failed to update clock slot"))?;
            clocks_active = true;
        }

        Ok(MotionStepReport {
            animations_active,
            clocks_active,
        })
    }

    /// Returns `true` if any finite animation controller (spring, lens, hero, or elastic) is
    /// currently active (independent of ambient clocks).
    #[must_use]
    pub fn has_active_animations(&self) -> bool {
        self.springs.values().any(|c| c.active)
            || self.lenses.values().any(|c| c.active)
            || self.heroes.values().any(|c| c.active)
            || self.elastics.values().any(|c| c.active)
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
        if let Some(c) = self.clocks.get(&id) {
            return c.running;
        }
        false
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
            + self.clocks.len()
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

fn require_bool(val: &Value<'_>, field: &str) -> Result<bool, String> {
    val.as_bool().ok_or_else(|| {
        format!(
            "TypeMismatch: expected boolean for '{field}', got {:?}",
            val.type_of()
        )
    })
}

/// Installs the global `__lim_motion` namespace into `ctx` for explicit static registration.
pub fn install<'js>(
    ctx: &Ctx<'js>,
    engine: EngineHandle,
    store: Rc<RefCell<MotionAdapterStore>>,
) -> lim_rquickjs::rquickjs::Result<()> {
    let ns = Object::new(ctx.clone())?;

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
                    let ctrl = guard.springs.get_mut(&id).ok_or_else(|| {
                        throw_js(&ctx, format!("InvalidHandle: unknown spring id {id}"))
                    })?;
                    ctrl.target = target;
                    ctrl.active = !is_settled(ctrl.state, target, SETTLE_POS_EPS, SETTLE_VEL_EPS);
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
                        let ctrl = guard.springs.get_mut(&id).ok_or_else(|| {
                            throw_js(&ctx, format!("InvalidHandle: unknown spring id {id}"))
                        })?;
                        ctrl.state = MotionState::new(value, 0.0);
                        ctrl.target = value;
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
                    let ctrl = guard.springs.get_mut(&id).ok_or_else(|| {
                        throw_js(&ctx, format!("InvalidHandle: unknown spring id {id}"))
                    })?;
                    let next_vel = ctrl.state.velocity + dv;
                    if !next_vel.is_finite() {
                        return Err(throw_js(&ctx, "InvalidSpec: spring impulse overflowed f32"));
                    }
                    ctrl.state.velocity = next_vel;
                    ctrl.active =
                        !is_settled(ctrl.state, ctrl.target, SETTLE_POS_EPS, SETTLE_VEL_EPS);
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
                Ok(())
            })?,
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
                    let lens = guard.lenses.get_mut(&id).ok_or_else(|| {
                        throw_js(&ctx, format!("InvalidHandle: unknown liquid lens id {id}"))
                    })?;
                    lens.target_x = x;
                    lens.target_y = y;
                    lens.target_w = w;
                    lens.target_h = h;
                    lens.active = true;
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
                    let lens = guard.lenses.get_mut(&id).ok_or_else(|| {
                        throw_js(&ctx, format!("InvalidHandle: unknown liquid lens id {id}"))
                    })?;
                    let nx = lens.state_x.velocity + dvx;
                    let ny = lens.state_y.velocity + dvy;
                    let nw = lens.state_w.velocity + dvw;
                    let nh = lens.state_h.velocity + dvh;
                    if !nx.is_finite() || !ny.is_finite() || !nw.is_finite() || !nh.is_finite() {
                        return Err(throw_js(
                            &ctx,
                            "InvalidSpec: liquid lens impulse overflowed f32",
                        ));
                    }
                    lens.state_x.velocity = nx;
                    lens.state_y.velocity = ny;
                    lens.state_w.velocity = nw;
                    lens.state_h.velocity = nh;
                    lens.active = true;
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
                Ok(())
            })?,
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
                        let hero = guard.heroes.get_mut(&id).ok_or_else(|| {
                            throw_js(&ctx, format!("InvalidHandle: unknown hero id {id}"))
                        })?;
                        hero.src = src;
                        hero.dst = dst;
                        hero.target = target;
                        if let Some(init_p) = initial {
                            hero.progress = MotionState::new(init_p, 0.0);
                        }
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
                    let hero = guard.heroes.get_mut(&id).ok_or_else(|| {
                        throw_js(&ctx, format!("InvalidHandle: unknown hero id {id}"))
                    })?;
                    let next_vel = hero.progress.velocity + dv;
                    if !next_vel.is_finite() {
                        return Err(throw_js(&ctx, "InvalidSpec: hero impulse overflowed f32"));
                    }
                    hero.progress.velocity = next_vel;
                    hero.active =
                        !is_settled(hero.progress, hero.target, SETTLE_POS_EPS, SETTLE_VEL_EPS);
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
                Ok(())
            })?,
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
                    let elastic = guard.elastics.get_mut(&id).ok_or_else(|| {
                        throw_js(&ctx, format!("InvalidHandle: unknown elastic id {id}"))
                    })?;
                    elastic.target_sx = sx;
                    elastic.target_sy = sy;
                    elastic.target_tx = tx;
                    elastic.target_ty = ty;
                    elastic.active = !elastic.is_settled();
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
                    let elastic = guard.elastics.get_mut(&id).ok_or_else(|| {
                        throw_js(&ctx, format!("InvalidHandle: unknown elastic id {id}"))
                    })?;
                    let vx = elastic.state_sx.velocity + dsx;
                    let vy = elastic.state_sy.velocity + dsy;
                    let vtx = elastic.state_tx.velocity + dtx;
                    let vty = elastic.state_ty.velocity + dty;
                    if !vx.is_finite() || !vy.is_finite() || !vtx.is_finite() || !vty.is_finite() {
                        return Err(throw_js(
                            &ctx,
                            "InvalidSpec: elastic impulse overflowed f32",
                        ));
                    }
                    elastic.state_sx.velocity = vx;
                    elastic.state_sy.velocity = vy;
                    elastic.state_tx.velocity = vtx;
                    elastic.state_ty.velocity = vty;
                    elastic.active = !elastic.is_settled();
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
                    Ok(())
                },
            )?,
        )?;
    }

    // createClock(slot, speed?) -> number
    {
        let eng = engine;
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
        let st = store;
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

    ctx.globals().set("__lim_motion", ns)?;
    Ok(())
}
