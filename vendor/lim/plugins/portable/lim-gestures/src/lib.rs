//! Portable Flutter-grade gesture pipeline for LIM.
//!
//! Provides four decoupled, pure-Rust gesture primitives with zero dependency on
//! `lim-ui-core`, `lim-scroll`, `lim-input-router`, platform APIs, or script VMs:
//!
//! - [`PointerRouter`]: generational per-pointer route registry with safe mutation during dispatch.
//! - [`GestureArenaManager`]: Flutter's 9-rule gesture competition arena (`add`, `close`,
//!   `resolve`, `hold`, `release`, `sweep`, `cancel`).
//! - [`VelocityTracker`]: bounded least-squares polynomial velocity estimator.
//! - [`PointerSignalResolver`]: single-winner pointer signal (wheel) disambiguator.
//!
//! Plus configurable first-wave recognizers driven explicitly by pointer samples and monotonic
//! timestamps (zero threads or OS timers): [`TapRecognizer`], [`DoubleTapRecognizer`],
//! [`LongPressRecognizer`], [`DragRecognizer`], [`ScaleRecognizer`], and [`TapAndDragRecognizer`].

#![forbid(unsafe_code)]

mod arena;
mod pointer_router;
mod recognizers;
mod signal;
mod velocity;

use std::fmt;

pub use arena::{
    ArenaEntry, ArenaOutcome, GestureArenaManager, GestureDisposition, RecognizerId,
};
pub use pointer_router::{PointerRouter, RouteId};
pub use recognizers::{
    DoubleTapConfig, DoubleTapEvent, DoubleTapRecognizer, DragAxis, DragConfig, DragEvent,
    DragRecognizer, LongPressConfig, LongPressEvent, LongPressRecognizer, ScaleConfig, ScaleEvent,
    ScaleRecognizer, TapAndDragConfig, TapAndDragEvent, TapAndDragRecognizer, TapConfig, TapEvent,
    TapRecognizer,
};
pub use signal::{PointerSignalEvent, PointerSignalResolver};
pub use velocity::{VelocityTracker, VelocityTrackerConfig};

/// Identifier for an active pointer sequence (touch finger, mouse, stylus).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct PointerId(pub u32);

impl From<u32> for PointerId {
    fn from(value: u32) -> Self {
        Self(value)
    }
}

impl From<PointerId> for u32 {
    fn from(value: PointerId) -> Self {
        value.0
    }
}

/// Phase of a pointer sample delivered to gesture recognizers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PointerEventKind {
    /// Pointer made contact.
    Down,
    /// Pointer moved while down.
    Move,
    /// Pointer lifted cleanly.
    Up,
    /// Pointer sequence was cancelled by the host or system.
    Cancel,
}

/// Pure, portable pointer event sample consumed by recognizers.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PointerSample {
    /// Pointer sequence identifier.
    pub pointer: PointerId,
    /// Event phase.
    pub kind: PointerEventKind,
    /// Position in logical coordinates `[x, y]`.
    pub position: [f32; 2],
    /// Monotonic timestamp in nanoseconds.
    pub timestamp_ns: u64,
}

impl PointerSample {
    /// Validates that the sample's position coordinates are finite.
    pub fn validate(&self) -> Result<(), GestureError> {
        if !self.position[0].is_finite() || !self.position[1].is_finite() {
            return Err(GestureError::InvalidPosition);
        }
        Ok(())
    }
}

/// Errors returned by gesture arena, router, velocity tracker, and recognizer operations.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GestureError {
    /// Attempted to add a member to an arena that has already been closed.
    ArenaClosed(PointerId),
    /// Referenced arena does not exist.
    ArenaNotFound(PointerId),
    /// Supplied [`ArenaEntry`] is invalid or stale (its arena already resolved).
    InvalidEntry,
    /// Supplied [`ArenaEntry`] was already resolved earlier.
    AlreadyResolved,
    /// Recognizer was already added to the same pointer's arena.
    DuplicateMember,
    /// Supplied [`RecognizerId`] is not registered or was unregistered.
    InvalidRecognizer,
    /// Supplied [`RouteId`] is not registered, was destroyed, or is not attached to the pointer.
    InvalidRoute,
    /// Attempted to attach a [`RouteId`] that is already registered for the same pointer.
    DuplicateRoute,
    /// Sample timestamp moved backward relative to the previous sample.
    InvalidTimestamp,
    /// Sample position contains non-finite (`NaN` or `±Inf`) coordinates.
    InvalidPosition,
    /// Recognizer or tracker configuration contains invalid parameter values.
    InvalidConfig(&'static str),
}

impl fmt::Display for GestureError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::ArenaClosed(p) => write!(f, "gesture arena for pointer {} is closed", p.0),
            Self::ArenaNotFound(p) => write!(f, "gesture arena for pointer {} not found", p.0),
            Self::InvalidEntry => write!(f, "invalid or stale gesture arena entry"),
            Self::AlreadyResolved => write!(f, "gesture arena entry already resolved"),
            Self::DuplicateMember => write!(f, "recognizer already joined this pointer's arena"),
            Self::InvalidRecognizer => write!(f, "invalid or unregistered recognizer id"),
            Self::InvalidRoute => write!(f, "invalid, destroyed, or unattached route id"),
            Self::DuplicateRoute => write!(f, "route is already attached to this pointer"),
            Self::InvalidTimestamp => write!(f, "pointer timestamp must be non-decreasing"),
            Self::InvalidPosition => write!(f, "pointer position must be finite"),
            Self::InvalidConfig(msg) => write!(f, "invalid gesture config: {msg}"),
        }
    }
}

impl std::error::Error for GestureError {}
