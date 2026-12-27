//! Shared platform-agnostic input primitives and error types.

use core::fmt;

/// Column-major 4x4 identity matrix for [`crate::ime::ImeGeometry::transform_4x4`].
pub const IDENTITY_TRANSFORM_4X4: [f32; 16] = [
    1.0, 0.0, 0.0, 0.0, // col 0
    0.0, 1.0, 0.0, 0.0, // col 1
    0.0, 0.0, 1.0, 0.0, // col 2
    0.0, 0.0, 0.0, 1.0, // col 3
];

/// Identifies a host viewport/view instance without depending on `lim-host`.
///
/// The `generation` counter lets callers reject late callbacks targeting a destroyed view
/// whose `viewport` slot has been reused.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct InputViewToken {
    /// Viewport slot identifier.
    pub viewport: u32,
    /// Monotonic generation for this viewport instance.
    pub generation: u64,
}

impl InputViewToken {
    /// Creates a new [`InputViewToken`].
    #[inline]
    pub const fn new(viewport: u32, generation: u64) -> Self {
        Self {
            viewport,
            generation,
        }
    }
}

/// Axis-aligned rectangle in logical coordinates used for IME candidate/caret geometry.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct InputRect {
    /// Left origin coordinate.
    pub x: f32,
    /// Top origin coordinate.
    pub y: f32,
    /// Non-negative width.
    pub width: f32,
    /// Non-negative height.
    pub height: f32,
}

impl InputRect {
    /// Creates a new [`InputRect`].
    #[inline]
    pub const fn new(x: f32, y: f32, width: f32, height: f32) -> Self {
        Self {
            x,
            y,
            width,
            height,
        }
    }

    /// Returns `true` if all fields are finite and `width`/`height` are non-negative.
    #[inline]
    pub fn is_valid(&self) -> bool {
        self.x.is_finite()
            && self.y.is_finite()
            && self.width.is_finite()
            && self.height.is_finite()
            && self.width >= 0.0
            && self.height >= 0.0
    }

    /// Transforms this rectangle by a column-major 4x4 matrix and returns its
    /// axis-aligned bounding box in the target coordinate space.
    ///
    /// Returns [`InputError::InvalidGeometry`] if the rectangle, matrix, or transformed
    /// coordinates are non-finite, negative-sized, or hit a perspective singularity.
    pub fn transform_4x4(&self, matrix: &[f32; 16]) -> Result<Self, InputError> {
        if !self.is_valid() || !matrix.iter().all(|v| v.is_finite()) {
            return Err(InputError::InvalidGeometry);
        }

        let corners = [
            [self.x, self.y],
            [self.x + self.width, self.y],
            [self.x, self.y + self.height],
            [self.x + self.width, self.y + self.height],
        ];

        let mut min_x = f32::INFINITY;
        let mut min_y = f32::INFINITY;
        let mut max_x = f32::NEG_INFINITY;
        let mut max_y = f32::NEG_INFINITY;

        for [cx, cy] in corners {
            let x = matrix[0] * cx + matrix[4] * cy + matrix[12];
            let y = matrix[1] * cx + matrix[5] * cy + matrix[13];
            let w = matrix[3] * cx + matrix[7] * cy + matrix[15];
            if !w.is_finite() || w.abs() <= f32::EPSILON {
                return Err(InputError::InvalidGeometry);
            }
            let px = x / w;
            let py = y / w;
            if !px.is_finite() || !py.is_finite() {
                return Err(InputError::InvalidGeometry);
            }
            min_x = min_x.min(px);
            min_y = min_y.min(py);
            max_x = max_x.max(px);
            max_y = max_y.max(py);
        }

        Ok(Self {
            x: min_x,
            y: min_y,
            width: (max_x - min_x).max(0.0),
            height: (max_y - min_y).max(0.0),
        })
    }
}

/// Errors returned by `lim-input` pointer, keyboard, and IME APIs.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum InputError {
    /// Device pixel ratio, coordinates, or deltas are non-finite or non-positive.
    InvalidMetrics,
    /// A UTF-16 offset or range is out of bounds, inverted, or splits a surrogate pair.
    InvalidUtf16Range,
    /// Operation referenced an inactive, closed, or superseded IME connection.
    StaleConnection,
    /// Operation requires an active IME connection, but none is open.
    NoActiveConnection,
    /// Hardware keyboard received a sequence violating key-state invariants.
    InvalidKeySequence,
    /// Invalid editable geometry (non-finite/negative rect or singular transform).
    InvalidGeometry,
    /// Editing delta did not match the current mirrored text buffer.
    OutOfSync,
    /// Requested platform capability or payload is not supported.
    Unsupported(&'static str),
}

impl fmt::Display for InputError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidMetrics => write!(f, "invalid input metrics or non-finite coordinates"),
            Self::InvalidUtf16Range => {
                write!(f, "invalid UTF-16 range or surrogate boundary violation")
            }
            Self::StaleConnection => write!(f, "stale IME connection"),
            Self::NoActiveConnection => write!(f, "no active IME connection"),
            Self::InvalidKeySequence => write!(f, "invalid hardware key event sequence"),
            Self::InvalidGeometry => write!(f, "invalid editable geometry"),
            Self::OutOfSync => write!(f, "IME editing delta out of sync with current text"),
            Self::Unsupported(feature) => write!(f, "unsupported input capability: {feature}"),
        }
    }
}

impl std::error::Error for InputError {}
