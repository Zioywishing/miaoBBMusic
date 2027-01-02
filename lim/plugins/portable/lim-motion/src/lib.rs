//! Pure analytical 2nd-order spring motion solver and fixed-duration easing curves for LIM.
//!
//! Solves the damped harmonic oscillator
//! `m * x''(t) + c * x'(t) + k * (x(t) - target) = 0`
//! in closed form across underdamped (`ζ < 1`), critically damped (`|ζ - 1| < 1e-5`),
//! and overdamped (`ζ > 1`) regimes.
//!
//! Because the closed-form solution forms an exact semigroup, advancing by `dt`
//! in one step matches advancing by `N` substeps of `dt / N` regardless of frame rate.
//!
//! Also provides pure fixed-duration easing curves ([`TweenCurve`], [`evaluate_curve`]),
//! including an exact safeguarded Newton-Raphson + bisection cubic Bezier solver.

#![forbid(unsafe_code)]

use std::fmt;
mod mapping;
pub use mapping::{Mapping, MappingOp, OutputRef};

/// Threshold around `ζ = 1.0` treated as critically damped to avoid
/// division by near-zero `sqrt(|1 - ζ²|)`.
const CRITICAL_EPSILON: f64 = 1e-5;

/// Errors returned by motion parameter validation or integration.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MotionError {
    /// Spring parameters are non-finite or non-positive.
    InvalidSpring(&'static str),
    /// Motion state or target is non-finite (or overflowed during evaluation).
    InvalidState(&'static str),
    /// Time step `dt` is non-finite or negative.
    InvalidDt(&'static str),
    /// Fixed-duration curve parameters are non-finite or out of valid domain.
    InvalidCurve(&'static str),
}

impl fmt::Display for MotionError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidSpring(msg) => write!(f, "invalid spring: {msg}"),
            Self::InvalidState(msg) => write!(f, "invalid motion state: {msg}"),
            Self::InvalidDt(msg) => write!(f, "invalid dt: {msg}"),
            Self::InvalidCurve(msg) => write!(f, "invalid curve: {msg}"),
        }
    }
}

impl std::error::Error for MotionError {}

/// Physical parameters of a 2nd-order linear spring-damper system.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Spring {
    /// Spring stiffness `k > 0`.
    pub stiffness: f32,
    /// Damping coefficient `c > 0`.
    pub damping: f32,
    /// Attached mass `m > 0`.
    pub mass: f32,
}

impl Spring {
    /// Creates and validates a new [`Spring`].
    pub fn new(stiffness: f32, damping: f32, mass: f32) -> Result<Self, MotionError> {
        let spring = Self {
            stiffness,
            damping,
            mass,
        };
        spring.validate()?;
        Ok(spring)
    }

    /// Creates and validates a [`Spring`] from stiffness, damping ratio `ζ`, and mass.
    ///
    /// Computes `damping = 2 * damping_ratio * sqrt(stiffness * mass)`.
    pub fn from_damping_ratio(
        stiffness: f32,
        damping_ratio: f32,
        mass: f32,
    ) -> Result<Self, MotionError> {
        if !damping_ratio.is_finite() || damping_ratio <= 0.0 {
            return Err(MotionError::InvalidSpring(
                "damping_ratio must be finite and > 0",
            ));
        }
        if !stiffness.is_finite() || stiffness <= 0.0 {
            return Err(MotionError::InvalidSpring(
                "stiffness must be finite and > 0",
            ));
        }
        if !mass.is_finite() || mass <= 0.0 {
            return Err(MotionError::InvalidSpring("mass must be finite and > 0"));
        }
        let damping = (2.0 * f64::from(damping_ratio) * (f64::from(stiffness) * f64::from(mass)).sqrt()) as f32;
        Self::new(stiffness, damping, mass)
    }

    /// Validates that `stiffness`, `damping`, and `mass` are finite and strictly positive.
    pub fn validate(&self) -> Result<(), MotionError> {
        if !self.stiffness.is_finite() || self.stiffness <= 0.0 {
            return Err(MotionError::InvalidSpring(
                "stiffness must be finite and > 0",
            ));
        }
        if !self.damping.is_finite() || self.damping <= 0.0 {
            return Err(MotionError::InvalidSpring(
                "damping must be finite and > 0",
            ));
        }
        if !self.mass.is_finite() || self.mass <= 0.0 {
            return Err(MotionError::InvalidSpring("mass must be finite and > 0"));
        }
        Ok(())
    }

    /// Returns the dimensionless damping ratio `ζ = damping / (2 * sqrt(stiffness * mass))`.
    ///
    /// - `ζ < 1`: underdamped (oscillatory)
    /// - `ζ == 1`: critically damped
    /// - `ζ > 1`: overdamped
    #[must_use]
    pub fn damping_ratio(&self) -> f32 {
        let k = f64::from(self.stiffness);
        let c = f64::from(self.damping);
        let m = f64::from(self.mass);
        (c / (2.0 * (k * m).sqrt())) as f32
    }

    /// Returns the undamped natural angular frequency `ω₀ = sqrt(stiffness / mass)`.
    #[must_use]
    pub fn angular_frequency(&self) -> f32 {
        let k = f64::from(self.stiffness);
        let m = f64::from(self.mass);
        (k / m).sqrt() as f32
    }
}

/// 1D kinematic state for spring simulation.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct MotionState {
    /// Current scalar position.
    pub position: f32,
    /// Current scalar velocity (units per second).
    pub velocity: f32,
}

impl MotionState {
    /// Constructs a new [`MotionState`].
    #[must_use]
    pub const fn new(position: f32, velocity: f32) -> Self {
        Self { position, velocity }
    }

    /// Validates that both `position` and `velocity` are finite.
    pub fn validate(&self) -> Result<(), MotionError> {
        if !self.position.is_finite() {
            return Err(MotionError::InvalidState("position must be finite"));
        }
        if !self.velocity.is_finite() {
            return Err(MotionError::InvalidState("velocity must be finite"));
        }
        Ok(())
    }
}

/// 2D kinematic state composed of two independent 1D [`MotionState`] axes.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct MotionState2D {
    /// Horizontal axis motion state.
    pub x: MotionState,
    /// Vertical axis motion state.
    pub y: MotionState,
}

impl MotionState2D {
    /// Constructs a 2D state from position and velocity vectors.
    #[must_use]
    pub const fn new(position: [f32; 2], velocity: [f32; 2]) -> Self {
        Self {
            x: MotionState::new(position[0], velocity[0]),
            y: MotionState::new(position[1], velocity[1]),
        }
    }

    /// Returns the 2D position `[x, y]`.
    #[must_use]
    pub const fn position(&self) -> [f32; 2] {
        [self.x.position, self.y.position]
    }

    /// Returns the 2D velocity `[vx, vy]`.
    #[must_use]
    pub const fn velocity(&self) -> [f32; 2] {
        [self.x.velocity, self.y.velocity]
    }
}

/// Advances a 1D [`MotionState`] toward `target` over elapsed time `dt` (in seconds)
/// using the exact closed-form analytical solution of the 2nd-order spring ODE.
pub fn advance(
    spring: Spring,
    state: MotionState,
    target: f32,
    dt: f32,
) -> Result<MotionState, MotionError> {
    spring.validate()?;
    state.validate()?;
    if !target.is_finite() {
        return Err(MotionError::InvalidState("target must be finite"));
    }
    if !dt.is_finite() || dt < 0.0 {
        return Err(MotionError::InvalidDt("dt must be finite and >= 0"));
    }
    if dt == 0.0 {
        return Ok(state);
    }

    let k = f64::from(spring.stiffness);
    let c = f64::from(spring.damping);
    let m = f64::from(spring.mass);
    let t = f64::from(dt);
    let target_f64 = f64::from(target);

    let y0 = f64::from(state.position) - target_f64;
    let v0 = f64::from(state.velocity);

    let omega0 = (k / m).sqrt();
    let zeta = c / (2.0 * (k * m).sqrt());

    let (y, v) = if (zeta - 1.0).abs() < CRITICAL_EPSILON {
        // Critically damped: y(t) = e^(-ω₀ t) * (y0 + (v0 + ω₀ y0) * t)
        let decay = (-omega0 * t).exp();
        let b = v0 + omega0 * y0;
        let y_t = decay * (y0 + b * t);
        let v_t = decay * (v0 - omega0 * b * t);
        (y_t, v_t)
    } else if zeta < 1.0 {
        // Underdamped: ω_d = ω₀ * sqrt(1 - ζ²), α = ζ * ω₀
        let alpha = zeta * omega0;
        let omega_d = omega0 * (1.0 - zeta * zeta).sqrt();
        let decay = (-alpha * t).exp();
        let (sin_wt, cos_wt) = (omega_d * t).sin_cos();

        let b = (v0 + alpha * y0) / omega_d;
        let y_t = decay * (y0 * cos_wt + b * sin_wt);
        let v_t = decay * (v0 * cos_wt - ((alpha * v0 + omega0 * omega0 * y0) / omega_d) * sin_wt);
        (y_t, v_t)
    } else {
        // Overdamped: roots r1, r2 < 0
        // Use r2 = -(α + β) and r1 = ω₀² / r2 to avoid catastrophic cancellation for large ζ.
        let alpha = zeta * omega0;
        let beta = omega0 * (zeta * zeta - 1.0).sqrt();
        let r2 = -(alpha + beta);
        let r1 = (omega0 * omega0) / r2;
        let denom = 2.0 * beta; // == r1 - r2

        let c1 = (v0 - r2 * y0) / denom;
        let c2 = (r1 * y0 - v0) / denom;

        let e1 = (r1 * t).exp();
        let e2 = (r2 * t).exp();

        let y_t = c1 * e1 + c2 * e2;
        let v_t = c1 * r1 * e1 + c2 * r2 * e2;
        (y_t, v_t)
    };

    let position = (target_f64 + y) as f32;
    let velocity = v as f32;

    if !position.is_finite() || !velocity.is_finite() {
        return Err(MotionError::InvalidState(
            "spring integration overflowed to a non-finite value",
        ));
    }

    Ok(MotionState { position, velocity })
}

/// Advances a 2D [`MotionState2D`] toward `target` over elapsed time `dt` (in seconds).
pub fn advance_2d(
    spring: Spring,
    state: MotionState2D,
    target: [f32; 2],
    dt: f32,
) -> Result<MotionState2D, MotionError> {
    let x = advance(spring, state.x, target[0], dt)?;
    let y = advance(spring, state.y, target[1], dt)?;
    Ok(MotionState2D { x, y })
}

/// Returns `true` when `state` is within `pos_eps` of `target` and `|velocity| <= vel_eps`.
///
/// Returns `false` if any argument is non-finite or if either epsilon is negative.
#[must_use]
pub fn is_settled(state: MotionState, target: f32, pos_eps: f32, vel_eps: f32) -> bool {
    if !state.position.is_finite()
        || !state.velocity.is_finite()
        || !target.is_finite()
        || !pos_eps.is_finite()
        || !vel_eps.is_finite()
        || pos_eps < 0.0
        || vel_eps < 0.0
    {
        return false;
    }
    (state.position - target).abs() <= pos_eps && state.velocity.abs() <= vel_eps
}

/// Returns `true` when both axes of a 2D state are settled within the given tolerances.
#[must_use]
pub fn is_settled_2d(state: MotionState2D, target: [f32; 2], pos_eps: f32, vel_eps: f32) -> bool {
    is_settled(state.x, target[0], pos_eps, vel_eps)
        && is_settled(state.y, target[1], pos_eps, vel_eps)
}

/// Fixed-duration easing curve presets and custom cubic Bezier curves.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum TweenCurve {
    /// Linear interpolation `f(t) = t`.
    Linear,
    /// Standard deceleration curve `cubic-bezier(0.2, 0.8, 0.2, 1.0)`.
    Ease,
    /// Symmetric cubic Hermite smoothstep `t * t * (3.0 - 2.0 * t)`.
    Smooth,
    /// Wide spatial trajectory `cubic-bezier(0.22, 1.0, 0.36, 1.0)`.
    Cover,
    /// Fixed-duration gentle overshoot curve `1.0 - (1.0 - t)^2 * (1.78 * (1.0 - t) - 0.78)`.
    SpringCurve,
    /// Custom cubic Bezier curve with control points `(x1, y1)` and `(x2, y2)`.
    ///
    /// Valid curves require finite `x1` and `x2` in `[0.0, 1.0]`, and finite `y1` and `y2`.
    CubicBezier {
        /// First control point X coordinate in `[0.0, 1.0]`.
        x1: f32,
        /// First control point Y coordinate (finite; values outside `[0.0, 1.0]` permit overshoot).
        y1: f32,
        /// Second control point X coordinate in `[0.0, 1.0]`.
        x2: f32,
        /// Second control point Y coordinate (finite; values outside `[0.0, 1.0]` permit overshoot).
        y2: f32,
    },
}

impl TweenCurve {
    /// Constructs and validates a [`TweenCurve::CubicBezier`].
    ///
    /// Returns [`MotionError::InvalidCurve`] if `x1` or `x2` is non-finite or outside `[0.0, 1.0]`,
    /// or if `y1` or `y2` is non-finite.
    pub fn cubic_bezier(x1: f32, y1: f32, x2: f32, y2: f32) -> Result<Self, MotionError> {
        let curve = Self::CubicBezier { x1, y1, x2, y2 };
        curve.validate()?;
        Ok(curve)
    }

    /// Validates that the curve parameters are finite and lie within their required domains.
    pub fn validate(&self) -> Result<(), MotionError> {
        match *self {
            Self::Linear | Self::Ease | Self::Smooth | Self::Cover | Self::SpringCurve => Ok(()),
            Self::CubicBezier { x1, y1, x2, y2 } => {
                if !(0.0..=1.0).contains(&x1) {
                    return Err(MotionError::InvalidCurve(
                        "cubic bezier x1 must be finite and in [0.0, 1.0]",
                    ));
                }
                if !(0.0..=1.0).contains(&x2) {
                    return Err(MotionError::InvalidCurve(
                        "cubic bezier x2 must be finite and in [0.0, 1.0]",
                    ));
                }
                if !y1.is_finite() {
                    return Err(MotionError::InvalidCurve("cubic bezier y1 must be finite"));
                }
                if !y2.is_finite() {
                    return Err(MotionError::InvalidCurve("cubic bezier y2 must be finite"));
                }
                Ok(())
            }
        }
    }
}

/// Evaluates `y(u)` for a cubic Bezier curve with `P0 = (0, 0)`, `P1 = (x1, y1)`,
/// `P2 = (x2, y2)`, `P3 = (1, 1)` at `x(u) = t`, assuming `0 < t < 1` and `x1, x2 ∈ [0, 1]`.
fn sample_cubic_bezier(x1: f32, y1: f32, x2: f32, y2: f32, t: f32) -> f32 {
    let x1 = f64::from(x1);
    let y1 = f64::from(y1);
    let x2 = f64::from(x2);
    let y2 = f64::from(y2);
    let target_x = f64::from(t);

    let cx = 3.0 * x1;
    let bx = 3.0 * (x2 - x1) - cx;
    let ax = 1.0 - cx - bx;

    let cy = 3.0 * y1;
    let by = 3.0 * (y2 - y1) - cy;
    let ay = 1.0 - cy - by;

    let eval_x = |u: f64| ((ax * u + bx) * u + cx) * u;
    let eval_dx = |u: f64| (3.0 * ax * u + 2.0 * bx) * u + cx;
    let eval_y = |u: f64| ((ay * u + by) * u + cy) * u;

    // Safeguarded Newton-Raphson with bracketed bisection fallback.
    // Because x1, x2 ∈ [0, 1], eval_x(u) is monotonically non-decreasing on [0, 1]
    // with eval_x(0) = 0 and eval_x(1) = 1, guaranteeing absolute convergence.
    let mut lo = 0.0_f64;
    let mut hi = 1.0_f64;
    let mut u = target_x;

    for _ in 0..12 {
        let err = eval_x(u) - target_x;
        let dx = eval_dx(u);
        if err == 0.0 || (hi - lo) < 1e-10 || (dx.abs() >= 1e-9 && (err / dx).abs() < 1e-10) {
            return eval_y(u) as f32;
        }
        if err < 0.0 {
            lo = u;
        } else {
            hi = u;
        }
        if dx.abs() < 1e-12 {
            u = 0.5 * (lo + hi);
        } else {
            let next = u - err / dx;
            if next > lo && next < hi {
                u = next;
            } else {
                u = 0.5 * (lo + hi);
            }
        }
    }

    for _ in 0..52 {
        let err = eval_x(u) - target_x;
        if err == 0.0 || (hi - lo) < 1e-10 {
            break;
        }
        if err < 0.0 {
            lo = u;
        } else {
            hi = u;
        }
        u = 0.5 * (lo + hi);
    }

    eval_y(u) as f32
}

/// Evaluates a fixed-duration easing [`TweenCurve`] at normalized progress `t`.
///
/// - Returns `0.0` when `t <= 0.0` or `t` is `NaN`.
/// - Returns `1.0` when `t >= 1.0`.
/// - For [`TweenCurve::CubicBezier`], solves `x(u) = t` via safeguarded Newton-Raphson with
///   bisection fallback to `< 1e-6` precision and returns `y(u)`. Callers accepting untrusted
///   parameters should validate via [`TweenCurve::validate`] first; non-finite control points
///   fall back linearly and out-of-range `x1`/`x2` values are safely clamped to `[0.0, 1.0]`.
#[must_use]
pub fn evaluate_curve(curve: TweenCurve, t: f32) -> f32 {
    if t.is_nan() || t <= 0.0 {
        return 0.0;
    }
    if t >= 1.0 {
        return 1.0;
    }
    match curve {
        TweenCurve::Linear => t,
        TweenCurve::Ease => sample_cubic_bezier(0.2, 0.8, 0.2, 1.0, t),
        TweenCurve::Smooth => {
            let td = f64::from(t);
            (td * td * (3.0 - 2.0 * td)) as f32
        }
        TweenCurve::Cover => sample_cubic_bezier(0.22, 1.0, 0.36, 1.0, t),
        TweenCurve::SpringCurve => {
            let u = 1.0 - f64::from(t);
            (1.0 - u * u * (1.78 * u - 0.78)) as f32
        }
        TweenCurve::CubicBezier { x1, y1, x2, y2 } => {
            if !x1.is_finite() || !y1.is_finite() || !x2.is_finite() || !y2.is_finite() {
                return t;
            }
            sample_cubic_bezier(x1.clamp(0.0, 1.0), y1, x2.clamp(0.0, 1.0), y2, t)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bezier_axis(u: f64, p1: f64, p2: f64) -> f64 {
        let v = 1.0 - u;
        3.0 * v * v * u * p1 + 3.0 * v * u * u * p2 + u * u * u
    }

    #[test]
    fn curve_presets_hit_exact_endpoints_and_clamp_out_of_range_inputs() {
        let presets = [
            TweenCurve::Linear,
            TweenCurve::Ease,
            TweenCurve::Smooth,
            TweenCurve::Cover,
            TweenCurve::SpringCurve,
            TweenCurve::cubic_bezier(0.42, 0.0, 0.58, 1.0).unwrap(),
        ];

        for curve in presets {
            curve.validate().expect("preset must validate");
            assert_eq!(evaluate_curve(curve, 0.0), 0.0);
            assert_eq!(evaluate_curve(curve, 1.0), 1.0);
            assert_eq!(evaluate_curve(curve, -0.5), 0.0);
            assert_eq!(evaluate_curve(curve, 1.5), 1.0);
            assert_eq!(evaluate_curve(curve, f32::NEG_INFINITY), 0.0);
            assert_eq!(evaluate_curve(curve, f32::INFINITY), 1.0);
            assert_eq!(evaluate_curve(curve, f32::NAN), 0.0);
        }
    }

    #[test]
    fn monotonic_presets_increase_and_spring_curve_overshoots_gently() {
        for curve in [
            TweenCurve::Linear,
            TweenCurve::Ease,
            TweenCurve::Smooth,
            TweenCurve::Cover,
        ] {
            let mut prev = 0.0_f32;
            for step in 1..=100 {
                let t = step as f32 / 100.0;
                let v = evaluate_curve(curve, t);
                assert!(
                    v >= prev - 1e-6,
                    "curve {curve:?} decreased at t={t}: prev={prev}, v={v}"
                );
                assert!(
                    (0.0..=1.0 + 1e-6).contains(&v),
                    "curve {curve:?} left [0, 1] at t={t}: v={v}"
                );
                prev = v;
            }
        }

        // Smoothstep midpoint is exact 0.5.
        assert!((evaluate_curve(TweenCurve::Smooth, 0.5) - 0.5).abs() < 1e-6);

        // Ease and Cover decelerate quickly (above linear at t = 0.5).
        assert!(evaluate_curve(TweenCurve::Ease, 0.5) > 0.7);
        assert!(evaluate_curve(TweenCurve::Cover, 0.5) > 0.8);

        // SpringCurve gently overshoots above 1.0 in the mid-to-late range and settles at 1.0.
        let mut peak = 0.0_f32;
        for step in 1..100 {
            let t = step as f32 / 100.0;
            peak = peak.max(evaluate_curve(TweenCurve::SpringCurve, t));
        }
        assert!(
            peak > 1.01 && peak < 1.05,
            "expected gentle SpringCurve overshoot peak, got {peak}"
        );
        assert_eq!(evaluate_curve(TweenCurve::SpringCurve, 1.0), 1.0);
    }

    #[test]
    fn cubic_bezier_solver_matches_parametric_ground_truth_within_1e_6() {
        let cases = [
            (0.2_f32, 0.8_f32, 0.2_f32, 1.0_f32),
            (0.22, 1.0, 0.36, 1.0),
            (0.42, 0.0, 0.58, 1.0),
            // Overshoot custom curves with y1 > 1.0 and y2 outside [0, 1].
            (0.34, 1.56, 0.64, 1.0),
            (0.68, -0.55, 0.27, 1.55),
        ];

        for (x1, y1, x2, y2) in cases {
            let curve = TweenCurve::cubic_bezier(x1, y1, x2, y2).unwrap();
            for step in 1..100 {
                let u = f64::from(step) / 100.0;
                let tx = bezier_axis(u, f64::from(x1), f64::from(x2)) as f32;
                let expected_y = bezier_axis(u, f64::from(y1), f64::from(y2)) as f32;
                let got_y = evaluate_curve(curve, tx);
                let diff = (got_y - expected_y).abs();
                assert!(
                    diff < 1e-6,
                    "bezier ({x1}, {y1}, {x2}, {y2}) at u={u} (t={tx}): expected {expected_y}, got {got_y}, diff={diff}"
                );
            }
        }

        // Zero-derivative boundary curve (0, 0, 0, 1): x(u) = u^3 => u = t^(1/3).
        let boundary = TweenCurve::cubic_bezier(0.0, 0.0, 0.0, 1.0).unwrap();
        for step in 1..100 {
            let t = step as f32 / 100.0;
            let u = f64::from(t).cbrt();
            let expected_y = bezier_axis(u, 0.0, 1.0) as f32;
            let got_y = evaluate_curve(boundary, t);
            assert!(
                (got_y - expected_y).abs() < 1e-6,
                "boundary bezier at t={t}: expected {expected_y}, got {got_y}"
            );
        }

        // Triple-root inflection curve (1, 0, 0, 1): x(u) = 0.5 + 4*(u - 0.5)^3.
        let inflection = TweenCurve::cubic_bezier(1.0, 0.0, 0.0, 1.0).unwrap();
        for step in 1..100 {
            let t = step as f32 / 100.0;
            let u = 0.5 + ((f64::from(t) - 0.5) / 4.0).cbrt();
            let expected_y = bezier_axis(u, 0.0, 1.0) as f32;
            let got_y = evaluate_curve(inflection, t);
            assert!(
                (got_y - expected_y).abs() < 1e-6,
                "inflection bezier at t={t}: expected {expected_y}, got {got_y}"
            );
        }
    }

    #[test]
    fn rejects_invalid_cubic_bezier_parameters() {
        let invalid = [
            (-0.01_f32, 0.5_f32, 0.5_f32, 1.0_f32),
            (1.01, 0.5, 0.5, 1.0),
            (f32::NAN, 0.5, 0.5, 1.0),
            (f32::INFINITY, 0.5, 0.5, 1.0),
            (0.2, 0.5, -0.01, 1.0),
            (0.2, 0.5, 1.01, 1.0),
            (0.2, 0.5, f32::NEG_INFINITY, 1.0),
            (0.2, f32::NAN, 0.5, 1.0),
            (0.2, f32::INFINITY, 0.5, 1.0),
            (0.2, 0.5, 0.5, f32::NAN),
            (0.2, 0.5, 0.5, f32::NEG_INFINITY),
        ];

        for (x1, y1, x2, y2) in invalid {
            assert!(matches!(
                TweenCurve::cubic_bezier(x1, y1, x2, y2),
                Err(MotionError::InvalidCurve(_))
            ));
            let raw = TweenCurve::CubicBezier { x1, y1, x2, y2 };
            assert!(matches!(raw.validate(), Err(MotionError::InvalidCurve(_))));
            // Even without validate(), evaluate_curve remains finite and safe.
            assert!(evaluate_curve(raw, 0.5).is_finite());
        }
    }
}
