//! Pure analytical 1-D scroll physics solvers (f64 internal precision).
//!
//! All solvers here are unconditionally stable for any finite validated parameters
//! and any finite non-negative time step `dt`, with zero substep truncation.

/// Settling position threshold in logical pixels (`dp`).
pub(crate) const POSITION_EPSILON: f32 = 0.05;

/// Settling velocity threshold in logical pixels per second (`dp/s`).
pub(crate) const VELOCITY_EPSILON: f32 = 1.0;

/// Minimum inertia velocity floor when caller sets `min_velocity == 0.0`.
pub(crate) const INERTIA_ZERO_FLOOR: f32 = 1e-3;

/// Exact analytical solution of the 2nd-order damped harmonic oscillator:
///
/// `x'' + damping * x' + stiffness * (x - target) = 0`
///
/// Handles underdamped (`zeta < 1`), critically damped (`zeta == 1`), and
/// overdamped (`zeta > 1`) regimes in `f64` precision.
///
/// Unconditionally stable for any finite `stiffness > 0`, `damping > 0`, and `dt >= 0`.
#[inline]
pub(crate) fn step_spring_analytical(
    pos: f32,
    vel: f32,
    target: f32,
    stiffness: f32,
    damping: f32,
    dt: f32,
) -> (f32, f32) {
    if dt == 0.0 {
        return (pos, vel);
    }

    let x0 = f64::from(pos);
    let v0 = f64::from(vel);
    let xt = f64::from(target);
    let k = f64::from(stiffness);
    let c = f64::from(damping);
    let t = f64::from(dt);

    let u0 = x0 - xt;
    if u0 == 0.0 && v0 == 0.0 {
        return (target, 0.0);
    }

    let omega0 = k.sqrt();
    let gamma = 0.5 * c;
    let zeta = gamma / omega0;

    // Tolerance around zeta == 1 where critical-damping expansion matches f64 to > 8 digits
    // while avoiding division by tiny sqrt(|1 - zeta^2|).
    const CRITICAL_EPS: f64 = 1e-8;

    let (u, v) = if (zeta - 1.0).abs() <= CRITICAL_EPS {
        // Critically damped: u(t) = exp(-gamma * t) * (u0 + (v0 + gamma * u0) * t)
        let gt = gamma * t;
        if gt >= 700.0 {
            (0.0, 0.0)
        } else {
            let decay = (-gt).exp();
            let c1 = v0 + gamma * u0;
            let u_t = decay * (u0 + c1 * t);
            let v_t = decay * (v0 - gamma * c1 * t);
            (u_t, v_t)
        }
    } else if zeta < 1.0 {
        // Underdamped: u(t) = exp(-gamma * t) * (A * cos(wd * t) + B * sin(wd * t))
        let gt = gamma * t;
        if gt >= 700.0 {
            (0.0, 0.0)
        } else {
            let decay = (-gt).exp();
            let wd = (k - gamma * gamma).max(0.0).sqrt();
            let a = u0;
            let b = (v0 + gamma * u0) / wd;
            let (sin_wdt, cos_wdt) = (wd * t).sin_cos();
            let u_t = decay * (a * cos_wdt + b * sin_wdt);
            let v_sin_coeff = (k * u0 + gamma * v0) / wd;
            let v_t = decay * (v0 * cos_wdt - v_sin_coeff * sin_wdt);
            (u_t, v_t)
        }
    } else {
        // Overdamped: two strictly negative real roots r2 < r1 < 0.
        // Use Vieta's identity r1 = -k / (gamma + s) to avoid catastrophic cancellation
        // when gamma >> sqrt(k).
        let s = (gamma * gamma - k).max(0.0).sqrt();
        let r2 = -(gamma + s);
        let r1 = -k / (gamma + s);
        let denom = 2.0 * s;

        let c1 = (v0 - r2 * u0) / denom;
        let c2 = (r1 * u0 - v0) / denom;

        // Since r2 < r1 < 0 and t > 0, both exponentials are in [0, 1] and never overflow.
        let e1 = (r1 * t).exp();
        if e1 == 0.0 {
            (0.0, 0.0)
        } else {
            let e2 = (r2 * t).exp();
            let u_t = c1 * e1 + c2 * e2;
            let v_t = c1 * r1 * e1 + c2 * r2 * e2;
            (u_t, v_t)
        }
    };

    let next_pos = (xt + u) as f32;
    let next_vel = v as f32;

    if (target - next_pos).abs() < POSITION_EPSILON && next_vel.abs() < VELOCITY_EPSILON {
        (target, 0.0)
    } else {
        (next_pos, next_vel)
    }
}

/// Result of advancing 1-D exponential inertia over `dt`.
#[derive(Debug, Clone, Copy)]
pub(crate) enum InertiaStepOutcome {
    /// Coasted inside `[0, max]` and still moving.
    Coasting { pos: f32, vel: f32 },
    /// Stopped naturally inside `[0, max]`.
    Stopped { pos: f32 },
    /// Crossed `boundary` (`0.0` or `max`) at `hit_vel` with `remaining_dt` left.
    HitBoundary {
        boundary: f32,
        hit_vel: f32,
        remaining_dt: f32,
    },
}

/// Advances 1-D exponential velocity decay (`v(t) = v0 * exp(-deceleration * t)`)
/// analytically over `dt` inside `[0.0, max]`.
#[inline]
pub(crate) fn step_inertia_analytical(
    pos: f32,
    vel: f32,
    max: f32,
    deceleration: f32,
    min_velocity: f32,
    dt: f32,
) -> InertiaStepOutcome {
    let stop_v = f64::from(min_velocity.max(INERTIA_ZERO_FLOOR));
    let v0 = f64::from(vel);
    let x0 = f64::from(pos);
    let hi = f64::from(max);
    let lambda = f64::from(deceleration);
    let dt64 = f64::from(dt);

    if v0.abs() <= stop_v {
        return InertiaStepOutcome::Stopped {
            pos: pos.clamp(0.0, max),
        };
    }

    // Exact time until |v(t)| reaches stop_v.
    let t_stop = (v0.abs() / stop_v).ln() / lambda;
    let will_stop = dt64 >= t_stop;
    let t_eff = if will_stop { t_stop } else { dt64 };

    // Exact integral of v0 * exp(-lambda * tau) over [0, t_eff]:
    // dx = -v0 * expm1(-lambda * t_eff) / lambda
    let dx = -v0 * (-lambda * t_eff).exp_m1() / lambda;
    let next_x = x0 + dx;

    if next_x < 0.0 || next_x > hi {
        let boundary = if next_x < 0.0 { 0.0 } else { hi };
        let dist_to_boundary = boundary - x0;
        // Solve dist_to_boundary = v0 * (1 - exp(-lambda * t_hit)) / lambda
        // => 1 - exp(-lambda * t_hit) = lambda * dist_to_boundary / v0
        let ratio = (lambda * dist_to_boundary / v0).clamp(0.0, 1.0 - f64::EPSILON);
        let t_hit = (-(-ratio).ln_1p() / lambda).clamp(0.0, t_eff);
        let hit_vel = (v0 * (-lambda * t_hit).exp()) as f32;
        let remaining_dt = (dt64 - t_hit).max(0.0) as f32;
        return InertiaStepOutcome::HitBoundary {
            boundary: boundary as f32,
            hit_vel,
            remaining_dt,
        };
    }

    if will_stop {
        InertiaStepOutcome::Stopped {
            pos: (next_x as f32).clamp(0.0, max),
        }
    } else {
        let next_v = (v0 * (-lambda * dt64).exp()) as f32;
        if next_v.abs() <= stop_v as f32 {
            InertiaStepOutcome::Stopped {
                pos: (next_x as f32).clamp(0.0, max),
            }
        } else {
            InertiaStepOutcome::Coasting {
                pos: (next_x as f32).clamp(0.0, max),
                vel: next_v,
            }
        }
    }
}

/// Applies 1-D damped overscroll drag delta with path-independent piecewise resistance.
///
/// Only the portion of `delta` moving FURTHER past `[0.0, max]` is multiplied by `resistance`.
/// Moving BACK from overscroll toward `[0.0, max]` and moving inside `[0.0, max]` are strictly 1:1.
///
/// Returns `None` if the resulting offset overflows finite `f32` range.
#[inline]
pub(crate) fn apply_damped_drag_axis(cur: f32, delta: f32, max: f32, resistance: f32) -> Option<f32> {
    if delta == 0.0 {
        return Some(cur);
    }

    let c = f64::from(cur);
    let d = f64::from(delta);
    let hi = f64::from(max);
    let r = f64::from(resistance);

    let next = if d > 0.0 {
        if c >= hi {
            // Already past high boundary and pushing further out.
            c + d * r
        } else {
            // Recovering from low overscroll and/or moving through [0, max] is 1:1 up to `hi`.
            let raw = c + d;
            if raw <= hi {
                raw
            } else {
                hi + (raw - hi) * r
            }
        }
    } else if c <= 0.0 {
        // Already past low boundary and pushing further out.
        c + d * r
    } else {
        // Recovering from high overscroll and/or moving through [0, max] is 1:1 down to `0.0`.
        let raw = c + d;
        if raw >= 0.0 {
            raw
        } else {
            raw * r
        }
    };

    if next.is_finite() && next.abs() <= f64::from(f32::MAX) {
        Some(next as f32)
    } else {
        None
    }
}
