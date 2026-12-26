use crate::PointerId;

/// Pointer signal event (e.g. mouse wheel or trackpad scroll impulse) resolved by
/// [`PointerSignalResolver`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PointerSignalEvent {
    /// Pointer source identifier.
    pub pointer: PointerId,
    /// Pointer position `[x, y]` in logical coordinates.
    pub position: [f32; 2],
    /// Scroll or signal delta `[dx, dy]`.
    pub scroll_delta: [f32; 2],
    /// Monotonic timestamp in nanoseconds.
    pub timestamp_ns: u64,
}

/// Flutter-style single-winner pointer signal resolver.
///
/// During hit-test traversal (deepest target to shallowest), eligible targets call
/// [`Self::register`]. Only the **first** registered handler claims the signal; subsequent
/// registrations for the same signal are ignored. Calling [`Self::resolve`] delivers the
/// winning registration and resets the resolver for the next signal.
#[derive(Debug)]
pub struct PointerSignalResolver<H> {
    winner: Option<(PointerSignalEvent, H)>,
}

impl<H> Default for PointerSignalResolver<H> {
    fn default() -> Self {
        Self::new()
    }
}

impl<H> PointerSignalResolver<H> {
    /// Creates an empty [`PointerSignalResolver`].
    #[must_use]
    pub const fn new() -> Self {
        Self { winner: None }
    }

    /// Registers `handler` as a candidate for `event`.
    ///
    /// Returns `true` if `handler` was the first candidate and claimed the signal; returns
    /// `false` if a deeper/earlier handler already claimed the current signal.
    pub fn register(&mut self, event: PointerSignalEvent, handler: H) -> bool {
        if self.winner.is_none() {
            self.winner = Some((event, handler));
            true
        } else {
            false
        }
    }

    /// Returns `true` if a handler has already been registered for the current signal.
    #[must_use]
    pub const fn has_registered(&self) -> bool {
        self.winner.is_some()
    }

    /// Resolves the current signal, returning the winning `(event, handler)` and resetting
    /// the resolver for the next signal.
    pub fn resolve(&mut self) -> Option<(PointerSignalEvent, H)> {
        self.winner.take()
    }

    /// Resolves the current signal and invokes `f` if a handler claimed it.
    ///
    /// Returns `true` if `f` was invoked.
    pub fn resolve_with<F>(&mut self, f: F) -> bool
    where
        F: FnOnce(PointerSignalEvent, H),
    {
        if let Some((event, handler)) = self.winner.take() {
            f(event, handler);
            true
        } else {
            false
        }
    }

    /// Discards any pending registration without resolving it.
    pub fn clear(&mut self) {
        self.winner = None;
    }
}
