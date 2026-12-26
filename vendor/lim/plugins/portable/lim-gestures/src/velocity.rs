use smallvec::SmallVec;

use crate::GestureError;

/// Default lookback window for velocity estimation (100 ms in nanoseconds).
pub const DEFAULT_VELOCITY_HORIZON_NS: u64 = 100_000_000;
/// Default maximum sample history retained by [`VelocityTracker`].
pub const DEFAULT_VELOCITY_MAX_SAMPLES: usize = 20;
/// Default inter-sample gap (40 ms) beyond which the pointer is treated as having paused.
pub const DEFAULT_STOPPING_GAP_NS: u64 = 40_000_000;

/// Configuration for [`VelocityTracker`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct VelocityTrackerConfig {
    /// Maximum age (in nanoseconds) of samples relative to the newest sample.
    pub horizon_ns: u64,
    /// Maximum number of recent samples retained (`>= 2`).
    pub max_samples: usize,
    /// Optional inter-sample gap threshold (in nanoseconds) after which older samples are
    /// excluded because the pointer is assumed to have paused.
    pub stopping_gap_ns: Option<u64>,
}

impl Default for VelocityTrackerConfig {
    fn default() -> Self {
        Self {
            horizon_ns: DEFAULT_VELOCITY_HORIZON_NS,
            max_samples: DEFAULT_VELOCITY_MAX_SAMPLES,
            stopping_gap_ns: Some(DEFAULT_STOPPING_GAP_NS),
        }
    }
}

impl VelocityTrackerConfig {
    /// Validates tracker configuration parameters.
    pub fn validate(&self) -> Result<(), GestureError> {
        if self.horizon_ns == 0 {
            return Err(GestureError::InvalidConfig("horizon_ns must be > 0"));
        }
        if self.max_samples < 2 {
            return Err(GestureError::InvalidConfig("max_samples must be >= 2"));
        }
        if let Some(gap) = self.stopping_gap_ns
            && gap == 0
        {
            return Err(GestureError::InvalidConfig(
                "stopping_gap_ns must be > 0 when set",
            ));
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Copy)]
struct TimedPosition {
    timestamp_ns: u64,
    position: [f32; 2],
}

/// Flutter-style bounded least-squares polynomial (degree 2) pointer velocity estimator.
///
/// Estimates instantaneous velocity `[vx, vy]` in logical units per second (dp/s) at the newest
/// sample timestamp by fitting a quadratic polynomial `p(t) = c0 + c1*t + c2*t^2` (falling back
/// to degree 1 when fewer than 3 distinct samples are available) using Householder QR
/// decomposition in `f64`.
#[derive(Debug, Clone)]
pub struct VelocityTracker {
    config: VelocityTrackerConfig,
    samples: SmallVec<[TimedPosition; DEFAULT_VELOCITY_MAX_SAMPLES]>,
}

impl Default for VelocityTracker {
    fn default() -> Self {
        Self::new()
    }
}

impl VelocityTracker {
    /// Creates a [`VelocityTracker`] with default Flutter-compatible settings
    /// (100 ms horizon, 20 max samples, 40 ms pause cutoff).
    #[must_use]
    pub fn new() -> Self {
        Self {
            config: VelocityTrackerConfig::default(),
            samples: SmallVec::new(),
        }
    }

    /// Creates a [`VelocityTracker`] with custom validated configuration.
    pub fn with_config(config: VelocityTrackerConfig) -> Result<Self, GestureError> {
        config.validate()?;
        Ok(Self {
            config,
            samples: SmallVec::new(),
        })
    }

    /// Returns the active [`VelocityTrackerConfig`].
    #[must_use]
    pub const fn config(&self) -> VelocityTrackerConfig {
        self.config
    }

    /// Records a `(timestamp_ns, position)` sample.
    ///
    /// Rejects non-finite positions with [`GestureError::InvalidPosition`] and strictly
    /// decreasing timestamps with [`GestureError::InvalidTimestamp`]. If `timestamp_ns` equals
    /// the latest recorded timestamp, the latest sample's position is updated in place.
    pub fn add_position(
        &mut self,
        timestamp_ns: u64,
        position: [f32; 2],
    ) -> Result<(), GestureError> {
        if !position[0].is_finite() || !position[1].is_finite() {
            return Err(GestureError::InvalidPosition);
        }
        if let Some(last) = self.samples.last_mut() {
            if timestamp_ns < last.timestamp_ns {
                return Err(GestureError::InvalidTimestamp);
            }
            if timestamp_ns == last.timestamp_ns {
                last.position = position;
                return Ok(());
            }
        }
        if self.samples.len() == self.config.max_samples {
            self.samples.remove(0);
        }
        self.samples.push(TimedPosition {
            timestamp_ns,
            position,
        });
        Ok(())
    }

    /// Clears all recorded samples.
    pub fn reset(&mut self) {
        self.samples.clear();
    }

    /// Returns the number of currently stored samples.
    #[must_use]
    pub fn sample_count(&self) -> usize {
        self.samples.len()
    }

    /// Computes the estimated pointer velocity `[vx, vy]` in units per second (dp/s).
    ///
    /// Returns `[0.0, 0.0]` when fewer than 2 samples fall within the active window.
    #[must_use]
    pub fn velocity(&self) -> [f32; 2] {
        let Some(newest) = self.samples.last().copied() else {
            return [0.0, 0.0];
        };

        // Collect recent samples backwards within horizon_ns and stopping_gap_ns.
        let mut window_t: SmallVec<[f64; DEFAULT_VELOCITY_MAX_SAMPLES]> = SmallVec::new();
        let mut window_x: SmallVec<[f64; DEFAULT_VELOCITY_MAX_SAMPLES]> = SmallVec::new();
        let mut window_y: SmallVec<[f64; DEFAULT_VELOCITY_MAX_SAMPLES]> = SmallVec::new();

        let mut prev_ts = newest.timestamp_ns;
        for sample in self.samples.iter().rev() {
            let age_ns = newest.timestamp_ns.saturating_sub(sample.timestamp_ns);
            if age_ns > self.config.horizon_ns {
                break;
            }
            if let Some(max_gap) = self.config.stopping_gap_ns
                && prev_ts.saturating_sub(sample.timestamp_ns) > max_gap
            {
                break;
            }
            window_t.push(-(age_ns as f64) * 1e-9);
            window_x.push(f64::from(sample.position[0]));
            window_y.push(f64::from(sample.position[1]));
            prev_ts = sample.timestamp_ns;
            if window_t.len() >= self.config.max_samples {
                break;
            }
        }

        let n = window_t.len();
        if n < 2 {
            return [0.0, 0.0];
        }

        let max_abs_t = window_t
            .iter()
            .fold(0.0_f64, |acc, &t| acc.max(t.abs()));
        if max_abs_t <= 1e-12 {
            return [0.0, 0.0];
        }

        // Normalize times to [-1, 0] for optimal numerical conditioning.
        let mut tau: SmallVec<[f64; DEFAULT_VELOCITY_MAX_SAMPLES]> = SmallVec::with_capacity(n);
        for &t in &window_t {
            tau.push(t / max_abs_t);
        }

        let vx = fit_derivative_at_zero(&tau, &window_x) / max_abs_t;
        let vy = fit_derivative_at_zero(&tau, &window_y) / max_abs_t;

        let vx_f32 = if vx.is_finite() { vx as f32 } else { 0.0 };
        let vy_f32 = if vy.is_finite() { vy as f32 } else { 0.0 };
        [vx_f32, vy_f32]
    }
}

/// Fits a polynomial `p(tau) = c0 + c1 * tau + c2 * tau^2` (or degree 1 if `n == 2` or rank < 3)
/// by least squares via Householder QR decomposition, returning `p'(0) = c1`.
fn fit_derivative_at_zero(tau: &[f64], y: &[f64]) -> f64 {
    let n = tau.len();
    debug_assert!(n >= 2 && n == y.len());

    if n >= 3
        && let Some(c1) = solve_poly_lsq::<3>(tau, y)
    {
        return c1;
    }
    solve_poly_lsq::<2>(tau, y).unwrap_or(0.0)
}

/// Solves min ||A c - y||_2 for an `n x M` Vandermonde matrix (`M` is 2 or 3) using
/// Householder QR and returns `c[1]`, or `None` if rank-deficient.
fn solve_poly_lsq<const M: usize>(tau: &[f64], y: &[f64]) -> Option<f64> {
    let n = tau.len();
    if n < M {
        return None;
    }

    // Build Vandermonde matrix A (row-major n x M) and RHS vector b (len n).
    let mut a: SmallVec<[[f64; M]; DEFAULT_VELOCITY_MAX_SAMPLES]> = SmallVec::with_capacity(n);
    let mut b: SmallVec<[f64; DEFAULT_VELOCITY_MAX_SAMPLES]> = SmallVec::with_capacity(n);
    for i in 0..n {
        let mut row = [0.0_f64; M];
        let mut p = 1.0_f64;
        for slot in &mut row {
            *slot = p;
            p *= tau[i];
        }
        a.push(row);
        b.push(y[i]);
    }

    // Householder QR factorization in-place.
    for col in 0..M {
        let mut norm_sq = 0.0_f64;
        for row in a.iter().skip(col) {
            norm_sq += row[col] * row[col];
        }
        let norm = norm_sq.sqrt();
        if norm < 1e-12 {
            return None;
        }

        let x0 = a[col][col];
        let alpha = if x0 >= 0.0 { -norm } else { norm };
        let v0 = x0 - alpha;

        // Householder vector v stored conceptually with v[0] = v0, v[k] = a[col + k][col].
        let mut v_norm_sq = v0 * v0;
        for row in a.iter().skip(col + 1) {
            v_norm_sq += row[col] * row[col];
        }
        if v_norm_sq < 1e-24 {
            continue;
        }
        let beta = 2.0 / v_norm_sq;

        // Apply reflector to remaining columns of A.
        a[col][col] = alpha;
        for c in (col + 1)..M {
            let mut dot = v0 * a[col][c];
            for row in a.iter().skip(col + 1) {
                dot += row[col] * row[c];
            }
            let scale = beta * dot;
            a[col][c] -= scale * v0;
            for row in a.iter_mut().skip(col + 1) {
                row[c] -= scale * row[col];
            }
        }

        // Apply reflector to RHS vector b.
        let mut dot_b = v0 * b[col];
        for r in (col + 1)..n {
            dot_b += a[r][col] * b[r];
        }
        let scale_b = beta * dot_b;
        b[col] -= scale_b * v0;
        for r in (col + 1)..n {
            b[r] -= scale_b * a[r][col];
        }
    }

    // Back-substitution on upper-triangular R (M x M).
    let mut coeffs = [0.0_f64; M];
    for i in (0..M).rev() {
        let diag = a[i][i];
        if diag.abs() < 1e-12 {
            return None;
        }
        let mut sum = b[i];
        for j in (i + 1)..M {
            sum -= a[i][j] * coeffs[j];
        }
        coeffs[i] = sum / diag;
    }

    Some(coeffs[1])
}
