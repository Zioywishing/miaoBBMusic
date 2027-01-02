//! Checked, feed-forward numeric transforms with caller-owned evaluation storage.
use crate::{MotionError, TweenCurve, evaluate_curve};
use MotionError::InvalidState as Invalid;

/// Zero-based result register of an operation.
pub type OutputRef = usize;

/// Scalar operations. Operands reference earlier registers, except for input indices.
#[derive(Debug, Clone, PartialEq)]
pub enum MappingOp {
    Input(usize),
    Constant(f64),
    Abs(usize),
    Round(usize),
    Floor(usize),
    Trunc(usize),
    Add(usize, usize),
    Sub(usize, usize),
    Mul(usize, usize),
    Div(usize, usize),
    Min(usize, usize),
    Max(usize, usize),
    Clamp(usize, usize, usize),
    Lerp(usize, usize, usize),
    /// Choose the second operand if the first is positive and the third otherwise.
    Select(usize, usize, usize),
    Curve(usize, TweenCurve),
    /// Piecewise linear with strictly increasing abscissae and constant outer values.
    Stops(usize, Box<[[f64; 2]]>),
}

/// Immutable multi-output transform. No VM, clocks or resources are retained.
#[derive(Debug)]
pub struct Mapping {
    arity: usize,
    ops: Box<[MappingOp]>,
    outputs: Box<[OutputRef]>,
}

impl Mapping {
    /// Check every reference and constant before accepting a transform.
    pub fn new(
        arity: usize,
        ops: Box<[MappingOp]>,
        outputs: Box<[OutputRef]>,
    ) -> Result<Self, MotionError> {
        use MappingOp::*;
        if outputs.is_empty() || outputs.iter().any(|&i| i >= ops.len()) {
            return Err(Invalid("invalid output register"));
        }
        for (i, op) in ops.iter().enumerate() {
            let valid = match *op {
                Input(n) => n < arity,
                Constant(x) => x.is_finite(),
                Abs(a) | Round(a) | Floor(a) | Trunc(a) => a < i,
                Add(a, b) | Sub(a, b) | Mul(a, b) | Div(a, b) | Min(a, b) | Max(a, b) => {
                    a < i && b < i
                }
                Clamp(a, b, c) | Lerp(a, b, c) | Select(a, b, c) => a < i && b < i && c < i,
                Curve(a, curve) => {
                    curve.validate()?;
                    a < i
                }
                Stops(a, ref points) => {
                    a < i
                        && points.len() >= 2
                        && points.iter().flatten().all(|x| x.is_finite())
                        && points.windows(2).all(|p| p[0][0] < p[1][0])
                }
            };
            if !valid {
                return Err(Invalid("invalid mapping operand"));
            }
        }
        Ok(Self {
            arity,
            ops,
            outputs,
        })
    }

    /// Number of intermediate values needed per invocation.
    pub fn scratch_len(&self) -> usize {
        self.ops.len()
    }

    /// Evaluate without allocating. An error leaves the output slice untouched.
    pub fn eval(
        &self,
        inputs: &[f64],
        scratch: &mut [f64],
        outputs: &mut [f64],
    ) -> Result<(), MotionError> {
        use MappingOp::*;
        if inputs.len() != self.arity
            || scratch.len() < self.ops.len()
            || outputs.len() != self.outputs.len()
        {
            return Err(Invalid("mapping storage size mismatch"));
        }
        let r = scratch;
        for (i, op) in self.ops.iter().enumerate() {
            let v = match *op {
                Input(a) => inputs[a],
                Constant(x) => x,
                Abs(a) => r[a].abs(),
                Round(a) => r[a].round(),
                Floor(a) => r[a].floor(),
                Trunc(a) => r[a].trunc(),
                Add(a, b) => r[a] + r[b],
                Sub(a, b) => r[a] - r[b],
                Mul(a, b) => r[a] * r[b],
                Div(a, b) => r[a] / r[b],
                Min(a, b) => r[a].min(r[b]),
                Max(a, b) => r[a].max(r[b]),
                Clamp(a, b, c) => {
                    if r[b] > r[c] {
                        return Err(Invalid("inverted interval"));
                    }
                    r[a].clamp(r[b], r[c])
                }
                Lerp(a, b, c) => lerp(r[a], r[b], r[c]),
                Select(a, b, c) => {
                    if r[a] > 0. {
                        r[b]
                    } else {
                        r[c]
                    }
                }
                Curve(a, curve) => f64::from(evaluate_curve(curve, r[a] as f32)),
                Stops(a, ref points) => {
                    let x = r[a];
                    let k = points.partition_point(|p| p[0] < x);
                    if k == 0 {
                        points[0][1]
                    } else if k == points.len() {
                        points[k - 1][1]
                    } else {
                        let [x0, y0] = points[k - 1];
                        let [x1, y1] = points[k];
                        lerp(y0, y1, (x - x0) / (x1 - x0))
                    }
                }
            };
            if !v.is_finite() {
                return Err(Invalid("non-finite mapping result"));
            }
            r[i] = v;
        }
        for (dst, &src) in outputs.iter_mut().zip(&self.outputs) {
            *dst = r[src];
        }
        Ok(())
    }
}

fn lerp(a: f64, b: f64, t: f64) -> f64 {
    if t == 1. {
        b
    } else if t == 0. {
        a
    } else {
        a + (b - a) * t
    }
}
