//! Pure analytical 2nd-order spring motion solver for LIM.
//!
//! Solves the damped harmonic oscillator
//! `m * x''(t) + c * x'(t) + k * (x(t) - target) = 0`
//! in closed form across underdamped (`ζ < 1`), critically damped (`|ζ - 1| < 1e-5`),
//! and overdamped (`ζ > 1`) regimes.
//!
//! Because the closed-form solution forms an exact semigroup, advancing by `dt`
//! in one step matches advancing by `N` substeps of `dt / N` regardless of frame rate.

#![forbid(unsafe_code)]

use std::fmt;

/// Threshold around `ζ = 1.0` treated as critically damped to avoid
/// division by near-zero `sqrt(|1 - ζ²|)`.
const CRITICAL_EPSILON: f64 = 1e-5;

/// Errors returned by spring parameter validation or motion integration.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MotionError {
    /// Spring parameters are non-finite or non-positive.
    InvalidSpring(&'static str),
    /// Motion state or target is non-finite (or overflowed during evaluation).
    InvalidState(&'static str),
    /// Time step `dt` is non-finite or negative.
    InvalidDt(&'static str),
}

impl fmt::Display for MotionError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidSpring(msg) => write!(f, "invalid spring: {msg}"),
            Self::InvalidState(msg) => write!(f, "invalid motion state: {msg}"),
            Self::InvalidDt(msg) => write!(f, "invalid dt: {msg}"),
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
