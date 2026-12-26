//! Coalesced cross-thread host wakeup handles and 4-concept scheduling hints (`Pending` / `Ready`
//! / `NextDeadline` / `RedrawRequired`) for idle-safe asynchronous plugins.
//!
//! Zero `unsafe` code, zero background threads, and strict `ViewToken` generation scoping so
//! stale workers from closed or recreated views can never wake a destroyed host.

#![forbid(unsafe_code)]

use std::fmt;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use crate::types::ViewToken;

/// Explicit scheduling hint returned by [`crate::HostApp::schedule_hint`].
///
/// Separates continuous GPU animation (`continuous_redraw`), immediately ready non-visual
/// completion work (`has_ready_work`), and the earliest future monotonic deadline
/// (`next_deadline_ns`) so idle applications never burn GPU power merely because an async network,
/// storage, filesystem, image, or timer operation is in flight.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct HostScheduleHint {
    /// Application has active animations, scroll physics, or continuous media frames requiring
    /// vsync-paced rendering.
    pub continuous_redraw: bool,
    /// Non-rendering async completions or queued events are ready to process immediately on the
    /// UI owner thread (even if the window is currently idle or occluded).
    pub has_ready_work: bool,
    /// Earliest absolute monotonic timestamp (nanoseconds, in the same clock domain as
    /// [`crate::FrameTiming::frame_time_ns`]) when a scheduled timer or future task becomes due.
    pub next_deadline_ns: Option<u64>,
}

impl HostScheduleHint {
    /// Completely idle: no redraws, no ready work, no future deadlines.
    pub const IDLE: Self = Self {
        continuous_redraw: false,
        has_ready_work: false,
        next_deadline_ns: None,
    };

    /// Continuous vsync rendering requested.
    pub const CONTINUOUS: Self = Self {
        continuous_redraw: true,
        has_ready_work: false,
        next_deadline_ns: None,
    };

    /// Merges two hints by OR-ing activity flags and keeping the earliest future deadline.
    #[inline]
    #[must_use]
    pub const fn merge(self, other: Self) -> Self {
        let next_deadline_ns = match (self.next_deadline_ns, other.next_deadline_ns) {
            (Some(a), Some(b)) => Some(if a <= b { a } else { b }),
            (Some(a), None) => Some(a),
            (None, Some(b)) => Some(b),
            (None, None) => None,
        };
        Self {
            continuous_redraw: self.continuous_redraw || other.continuous_redraw,
            has_ready_work: self.has_ready_work || other.has_ready_work,
            next_deadline_ns,
        }
    }

    /// Returns `true` if async work should run immediately at monotonic timestamp `now_ns`.
    #[inline]
    #[must_use]
    pub const fn has_due_async_work(self, now_ns: u64) -> bool {
        if self.has_ready_work {
            return true;
        }
        match self.next_deadline_ns {
            Some(deadline) => deadline <= now_ns,
            None => false,
        }
    }

    /// Returns the delay in nanoseconds until the next wakeup relative to `now_ns`.
    ///
    /// - Returns `Some(0)` if `continuous_redraw`, `has_ready_work`, or a deadline is already due.
    /// - Returns `Some(delta)` if a future deadline is scheduled.
    /// - Returns `None` when completely idle.
    #[inline]
    #[must_use]
    pub const fn delay_until_wakeup_ns(self, now_ns: u64) -> Option<u64> {
        if self.continuous_redraw || self.has_ready_work {
            return Some(0);
        }
        match self.next_deadline_ns {
            Some(deadline) => Some(deadline.saturating_sub(now_ns)),
            None => None,
        }
    }

    /// Returns the delay in milliseconds (rounded up to at least `1` ms for non-zero future
    /// delays, `0` when immediately due, `None` when completely idle) suitable for OS timers.
    #[inline]
    #[must_use]
    pub const fn delay_until_wakeup_ms(self, now_ns: u64) -> Option<u64> {
        match self.delay_until_wakeup_ns(now_ns) {
            None => None,
            Some(0) => Some(0),
            Some(ns) => Some(ns.saturating_add(999_999) / 1_000_000),
        }
    }
}

type SignalHook = Arc<dyn Fn() + Send + Sync>;

struct WakeupInner {
    /// Active view generation (`0` means invalidated / destroyed).
    active_generation: AtomicU64,
    /// Coalesced pending wakeup bit (cleared BEFORE draining queues per clear-and-recheck).
    signalled: AtomicBool,
    /// Optional platform signal hook invoked on `false -> true` transitions outside any lock.
    on_signal: Mutex<Option<SignalHook>>,
}

/// Thread-safe, cloneable, generation-scoped coalesced wakeup handle handed to asynchronous
/// plugin workers (image decoder, fetch transport, storage, filesystem, media decoders).
///
/// Calling [`Self::wake`] from any background thread coalesces multiple completions into a single
/// OS wakeup signal and safely becomes a no-op once the owning view/session is superseded or closed.
#[derive(Clone)]
pub struct HostWakeup {
    inner: Arc<WakeupInner>,
    token: ViewToken,
}

impl fmt::Debug for HostWakeup {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("HostWakeup")
            .field("token", &self.token)
            .field("alive", &self.is_alive())
            .field("signalled", &self.inner.signalled.load(Ordering::Relaxed))
            .finish()
    }
}

impl HostWakeup {
    /// Returns the [`ViewToken`] generation this wakeup handle is bound to.
    #[inline]
    #[must_use]
    pub const fn view_token(&self) -> ViewToken {
        self.token
    }

    /// Returns `true` if this handle's view generation is still the active host generation.
    #[inline]
    #[must_use]
    pub fn is_alive(&self) -> bool {
        let active = self.inner.active_generation.load(Ordering::Acquire);
        active != 0 && active == self.token.generation
    }

    /// Signals the host UI owner thread that asynchronous work is ready to be processed.
    ///
    /// Returns `true` if the wakeup was accepted for the active view generation, or `false` if
    /// this handle is stale/invalidated. Concurrent calls coalesce into a single platform signal
    /// until the host clears the flag before draining queues.
    pub fn wake(&self) -> bool {
        if !self.is_alive() {
            return false;
        }
        // Coalesce: only invoke the OS wakeup hook on the `false -> true` transition.
        if !self.inner.signalled.swap(true, Ordering::AcqRel) {
            // Re-verify liveness after setting `signalled` so a concurrent teardown cannot race.
            if !self.is_alive() {
                self.inner.signalled.store(false, Ordering::Release);
                return false;
            }
            let hook = self
                .inner
                .on_signal
                .lock()
                .unwrap_or_else(|p| p.into_inner())
                .clone();
            if let Some(f) = hook {
                f();
            }
        }
        true
    }
}

/// Host-side owner of a [`HostWakeup`] channel implementing the clear-and-recheck protocol and
/// deterministic view-generation invalidation.
pub struct HostWakeupController {
    inner: Arc<WakeupInner>,
    token: ViewToken,
}

impl fmt::Debug for HostWakeupController {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("HostWakeupController")
            .field("token", &self.token)
            .field("signalled", &self.is_signalled())
            .finish()
    }
}

impl HostWakeupController {
    /// Creates a controller bound to `token` (requires `token.generation > 0`) with an optional
    /// platform wakeup callback `on_signal`.
    #[must_use]
    pub fn new(token: ViewToken, on_signal: Option<SignalHook>) -> Self {
        let generation = token.generation.max(1);
        let bound_token = ViewToken::new(token.viewport, generation);
        Self {
            inner: Arc::new(WakeupInner {
                active_generation: AtomicU64::new(generation),
                signalled: AtomicBool::new(false),
                on_signal: Mutex::new(on_signal),
            }),
            token: bound_token,
        }
    }

    /// Creates a [`HostWakeup`] handle bound to the controller's current view generation.
    #[must_use]
    pub fn handle(&self) -> HostWakeup {
        HostWakeup {
            inner: Arc::clone(&self.inner),
            token: self.token,
        }
    }

    /// Replaces the platform signal hook (for shells that install their wakeup hook after
    /// constructing the driver).
    pub fn set_signal_hook(&self, on_signal: Option<SignalHook>) {
        *self
            .inner
            .on_signal
            .lock()
            .unwrap_or_else(|p| p.into_inner()) = on_signal;
    }

    /// Returns `true` if a wakeup signal is currently pending.
    #[inline]
    #[must_use]
    pub fn is_signalled(&self) -> bool {
        self.inner.signalled.load(Ordering::Acquire)
    }

    /// Clears the pending wakeup bit **before** draining completion queues (clear-and-recheck).
    ///
    /// Any worker calling [`HostWakeup::wake`] concurrently after this call will flip `signalled`
    /// back to `true`, guaranteeing zero lost wakeups.
    #[inline]
    pub fn clear_signal(&self) {
        self.inner.signalled.store(false, Ordering::Release);
    }

    /// Executes `f` under the clear-and-recheck protocol, returning `(output, re_signalled)`.
    ///
    /// If `re_signalled` is `true`, another worker completed while `f` ran and the caller should
    /// schedule an immediate follow-up pass.
    pub fn run_drain_cycle<R>(&self, f: impl FnOnce() -> R) -> (R, bool) {
        self.clear_signal();
        let result = f();
        let re_signalled = self.is_signalled();
        (result, re_signalled)
    }

    /// Rebinds this controller to `new_token`, invalidating all previously issued [`HostWakeup`]
    /// handles whose generation differs.
    pub fn rebind(&mut self, new_token: ViewToken) -> HostWakeup {
        let generation = new_token.generation.max(1);
        self.token = ViewToken::new(new_token.viewport, generation);
        self.inner
            .active_generation
            .store(generation, Ordering::Release);
        self.inner.signalled.store(false, Ordering::Release);
        self.handle()
    }

    /// Permanently invalidates all issued handles and drops the platform signal hook so teardown
    /// never invokes callbacks into a destroyed view.
    pub fn invalidate(&self) {
        self.inner.active_generation.store(0, Ordering::Release);
        self.inner.signalled.store(false, Ordering::Release);
        *self
            .inner
            .on_signal
            .lock()
            .unwrap_or_else(|p| p.into_inner()) = None;
    }
}

impl Drop for HostWakeupController {
    fn drop(&mut self) {
        self.invalidate();
    }
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::AtomicUsize;

    use lim_ui_core::ViewportId;

    use super::*;

    #[test]
    fn wakeup_coalesces_signals_and_preserves_mid_drain_race() {
        let calls = Arc::new(AtomicUsize::new(0));
        let calls_clone = Arc::clone(&calls);
        let ctrl = HostWakeupController::new(
            ViewToken::new(ViewportId(0), 1),
            Some(Arc::new(move || {
                calls_clone.fetch_add(1, Ordering::Relaxed);
            })),
        );
        let handle = ctrl.handle();

        // Multiple concurrent wakes coalesce into a single platform hook invocation.
        assert!(handle.wake());
        assert!(handle.wake());
        assert!(handle.wake());
        assert_eq!(calls.load(Ordering::Relaxed), 1);
        assert!(ctrl.is_signalled());

        // Clear-and-recheck: a wake arriving while draining survives!
        let ((), re_signalled) = ctrl.run_drain_cycle(|| {
            assert!(!ctrl.is_signalled());
            assert!(handle.wake());
        });
        assert!(re_signalled);
        assert_eq!(calls.load(Ordering::Relaxed), 2);
        assert!(ctrl.is_signalled());

        // Clean drain with no new arrivals clears the flag.
        let ((), re_signalled_2) = ctrl.run_drain_cycle(|| {});
        assert!(!re_signalled_2);
        assert!(!ctrl.is_signalled());
    }

    #[test]
    fn wakeup_rejects_stale_generation_after_rebind_or_invalidate() {
        let calls = Arc::new(AtomicUsize::new(0));
        let calls_clone = Arc::clone(&calls);
        let mut ctrl = HostWakeupController::new(
            ViewToken::new(ViewportId(0), 1),
            Some(Arc::new(move || {
                calls_clone.fetch_add(1, Ordering::Relaxed);
            })),
        );
        let gen1 = ctrl.handle();
        assert!(gen1.is_alive());

        let gen2 = ctrl.rebind(ViewToken::new(ViewportId(0), 2));
        assert!(!gen1.is_alive());
        assert!(gen2.is_alive());
        assert!(!gen1.wake());
        assert_eq!(calls.load(Ordering::Relaxed), 0);

        assert!(gen2.wake());
        assert_eq!(calls.load(Ordering::Relaxed), 1);

        ctrl.invalidate();
        assert!(!gen2.is_alive());
        assert!(!gen2.wake());
        assert_eq!(calls.load(Ordering::Relaxed), 1);
    }

    #[test]
    fn schedule_hint_merge_and_deadline_math() {
        let a = HostScheduleHint {
            continuous_redraw: false,
            has_ready_work: false,
            next_deadline_ns: Some(5_000_000_000),
        };
        let b = HostScheduleHint {
            continuous_redraw: false,
            has_ready_work: false,
            next_deadline_ns: Some(2_500_000_000),
        };
        let merged = a.merge(b);
        assert_eq!(merged.next_deadline_ns, Some(2_500_000_000));
        assert!(!merged.has_due_async_work(1_000_000_000));
        assert_eq!(merged.delay_until_wakeup_ns(1_000_000_000), Some(1_500_000_000));
        assert_eq!(merged.delay_until_wakeup_ms(1_000_000_000), Some(1500));
        assert!(merged.has_due_async_work(2_500_000_000));
        assert_eq!(merged.delay_until_wakeup_ms(2_500_000_000), Some(0));
        assert_eq!(HostScheduleHint::IDLE.delay_until_wakeup_ms(0), None);
    }
}
