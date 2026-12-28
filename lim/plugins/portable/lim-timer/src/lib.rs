//! Pure monotonic-clock timer queue primitive for LIM (`#![forbid(unsafe_code)]`, zero threads,
//! zero external dependencies, zero pseudo-browser globals).
//!
//! Designed specifically for demand-driven 120Hz host loops:
//! - Driven by external **unclamped** absolute monotonic nanosecond timestamps (`now_ns: u64`),
//!   so a 30-second app suspension advances timer time faithfully without being truncated by a
//!   100ms animation delta clamp.
//! - Exposes [`TimerQueue::next_deadline_ns`] so hosts sleep cleanly when idle instead of spinning
//!   the GPU.
//! - Claims due timers one at a time via [`TimerQueue::pop_next_due`], allowing callback A to
//!   cancel timer B even if both became due in the same dispatch turn.
//! - Prevents background-resume firestorms: periodic timers fire at most once per turn while
//!   preserving their original phase.
//! - Automatically compacts lazy-cancellation tombstones to bound heap memory.

#![forbid(unsafe_code)]

use std::cmp::Reverse;
use std::collections::{BinaryHeap, HashMap};
use std::fmt;

/// Monotonic identifier uniquely naming one scheduled timer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct TimerId(pub u64);

/// Explicit errors returned by [`TimerQueue`] scheduling operations.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TimerError {
    /// Duration is non-finite, negative, or rounds to `0 ns` for a repeating interval.
    InvalidDuration(&'static str),
    /// Computed absolute deadline overflowed `u64` nanoseconds.
    DeadlineOverflow,
    /// Timer identifier space exhausted.
    IdExhausted,
}

impl fmt::Display for TimerError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidDuration(msg) => write!(f, "invalid timer duration: {msg}"),
            Self::DeadlineOverflow => f.write_str("timer deadline overflowed u64 nanoseconds"),
            Self::IdExhausted => f.write_str("timer identifier space exhausted"),
        }
    }
}

impl std::error::Error for TimerError {}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct ActiveTimer {
    deadline_ns: u64,
    interval_ns: Option<u64>,
    generation: u64,
    /// Earliest dispatch turn on which this timer may fire (`0`-delay timers fire on `turn + 1`).
    earliest_turn: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
struct HeapEntry {
    deadline_ns: u64,
    seq: u64,
    id: TimerId,
    generation: u64,
}

/// Deterministic, zero-thread monotonic timer queue with exact integer deadlines and bounded
/// tombstone compaction.
#[derive(Debug)]
pub struct TimerQueue {
    now_ns: u64,
    turn: u64,
    next_id: u64,
    next_seq: u64,
    active: HashMap<TimerId, ActiveTimer>,
    heap: BinaryHeap<Reverse<HeapEntry>>,
}

impl Default for TimerQueue {
    fn default() -> Self {
        Self::new(0)
    }
}

impl TimerQueue {
    /// Creates an empty [`TimerQueue`] anchored at monotonic timestamp `initial_now_ns`.
    #[must_use]
    pub fn new(initial_now_ns: u64) -> Self {
        Self {
            now_ns: initial_now_ns,
            turn: 0,
            next_id: 1,
            next_seq: 1,
            active: HashMap::new(),
            heap: BinaryHeap::new(),
        }
    }

    /// Current monotonic clock in nanoseconds.
    #[inline]
    #[must_use]
    pub const fn now_ns(&self) -> u64 {
        self.now_ns
    }

    /// Number of currently active (non-cancelled, non-expired) timers.
    #[inline]
    #[must_use]
    pub fn active_count(&self) -> usize {
        self.active.len()
    }

    /// Returns `true` when no timers are scheduled.
    #[inline]
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.active.is_empty()
    }

    /// Returns the raw backing heap entry count (exposed for compaction tests).
    #[inline]
    #[must_use]
    pub fn heap_len(&self) -> usize {
        self.heap.len()
    }

    /// Advances the monotonic clock to `now_ns` (ignoring backward values) and begins a new
    /// dispatch turn so timers scheduled with zero delay in the previous turn become eligible.
    pub fn advance_to(&mut self, now_ns: u64) {
        if now_ns > self.now_ns {
            self.now_ns = now_ns;
        }
        self.turn = self.turn.saturating_add(1);
    }

    /// Schedules a one-shot timer firing after `delay_ns` nanoseconds.
    ///
    /// A `delay_ns == 0` timer fires no earlier than the next [`Self::advance_to`] dispatch turn.
    pub fn schedule_after_ns(&mut self, delay_ns: u64) -> Result<TimerId, TimerError> {
        let deadline_ns = self
            .now_ns
            .checked_add(delay_ns)
            .ok_or(TimerError::DeadlineOverflow)?;
        self.insert_timer(deadline_ns, None)
    }

    /// Schedules a one-shot timer firing after `delay_ms` milliseconds (`>= 0.0`, finite).
    pub fn schedule_after_ms(&mut self, delay_ms: f64) -> Result<TimerId, TimerError> {
        let ns = ms_to_ns(delay_ms, false)?;
        self.schedule_after_ns(ns)
    }

    /// Schedules a repeating timer with exact positive `interval_ns > 0`.
    pub fn schedule_every_ns(&mut self, interval_ns: u64) -> Result<TimerId, TimerError> {
        if interval_ns == 0 {
            return Err(TimerError::InvalidDuration(
                "repeating timer interval must be > 0 ns",
            ));
        }
        let deadline_ns = self
            .now_ns
            .checked_add(interval_ns)
            .ok_or(TimerError::DeadlineOverflow)?;
        self.insert_timer(deadline_ns, Some(interval_ns))
    }

    /// Schedules a repeating timer with positive finite `interval_ms` (rejects values that round
    /// to `0 ns`).
    pub fn schedule_every_ms(&mut self, interval_ms: f64) -> Result<TimerId, TimerError> {
        let ns = ms_to_ns(interval_ms, true)?;
        self.schedule_every_ns(ns)
    }

    /// Cancels `id`, returning `true` if the timer was active and removed.
    pub fn cancel(&mut self, id: TimerId) -> bool {
        let removed = self.active.remove(&id).is_some();
        if removed {
            self.maybe_compact_heap();
        }
        removed
    }

    /// Cancels all active timers and frees heap storage.
    pub fn clear(&mut self) {
        self.active.clear();
        self.heap.clear();
    }

    /// Returns the earliest absolute monotonic deadline (in nanoseconds) among all active timers,
    /// skipping any stale tombstones at the top of the heap.
    pub fn next_deadline_ns(&mut self) -> Option<u64> {
        self.prune_dead_head();
        self.heap.peek().map(|Reverse(e)| e.deadline_ns)
    }

    /// Claims the next due timer (if `deadline_ns <= self.now_ns` and `earliest_turn <= self.turn`).
    ///
    /// - One-shot timers are removed atomically on claim.
    /// - Repeating timers are immediately rescheduled to the next future phase-aligned deadline
    ///   (`> self.now_ns`), firing at most once even after arbitrarily long suspension jumps.
    /// - Callers invoking script callbacks between `pop_next_due` calls automatically allow
    ///   earlier callbacks to cancel later due timers before they are claimed.
    pub fn pop_next_due(&mut self) -> Option<TimerId> {
        loop {
            let Reverse(top) = *self.heap.peek()?;
            if top.deadline_ns > self.now_ns {
                return None;
            }
            let Some(&meta) = self.active.get(&top.id) else {
                // Dead tombstone: discard and continue.
                let _ = self.heap.pop();
                continue;
            };
            if meta.generation != top.generation || meta.deadline_ns != top.deadline_ns {
                let _ = self.heap.pop();
                continue;
            }
            if meta.earliest_turn > self.turn {
                // Zero-delay timer scheduled during the current turn must wait for the next turn.
                return None;
            }

            let _ = self.heap.pop();
            if let Some(interval_ns) = meta.interval_ns {
                // Preserve original phase while skipping any intervals missed during suspension.
                let elapsed = self.now_ns.saturating_sub(meta.deadline_ns);
                let steps = elapsed / interval_ns + 1;
                if let Some(advance) = steps.checked_mul(interval_ns)
                    && let Some(next_deadline) = meta.deadline_ns.checked_add(advance)
                {
                    let next_gen = meta.generation.wrapping_add(1).max(1);
                    let seq = self.alloc_seq();
                    self.active.insert(
                        top.id,
                        ActiveTimer {
                            deadline_ns: next_deadline,
                            interval_ns: Some(interval_ns),
                            generation: next_gen,
                            earliest_turn: self.turn.saturating_add(1),
                        },
                    );
                    self.heap.push(Reverse(HeapEntry {
                        deadline_ns: next_deadline,
                        seq,
                        id: top.id,
                        generation: next_gen,
                    }));
                } else {
                    // Next deadline would overflow u64: retire cleanly after this firing.
                    self.active.remove(&top.id);
                }
            } else {
                self.active.remove(&top.id);
            }

            self.maybe_compact_heap();
            return Some(top.id);
        }
    }

    fn insert_timer(
        &mut self,
        deadline_ns: u64,
        interval_ns: Option<u64>,
    ) -> Result<TimerId, TimerError> {
        let id = TimerId(self.next_id);
        let next_id = self.next_id.checked_add(1).ok_or(TimerError::IdExhausted)?;
        let seq = self.alloc_seq();
        let earliest_turn = if deadline_ns <= self.now_ns {
            self.turn.saturating_add(1)
        } else {
            self.turn
        };
        let generation = 1;
        self.active.insert(
            id,
            ActiveTimer {
                deadline_ns,
                interval_ns,
                generation,
                earliest_turn,
            },
        );
        self.heap.push(Reverse(HeapEntry {
            deadline_ns,
            seq,
            id,
            generation,
        }));
        self.next_id = next_id;
        Ok(id)
    }

    fn alloc_seq(&mut self) -> u64 {
        let s = self.next_seq;
        self.next_seq = self.next_seq.wrapping_add(1).max(1);
        s
    }

    fn prune_dead_head(&mut self) {
        while let Some(Reverse(top)) = self.heap.peek().copied() {
            let live = self
                .active
                .get(&top.id)
                .is_some_and(|m| m.generation == top.generation && m.deadline_ns == top.deadline_ns);
            if live {
                break;
            }
            let _ = self.heap.pop();
        }
    }

    fn maybe_compact_heap(&mut self) {
        let threshold = self.active.len().saturating_mul(2).saturating_add(64);
        if self.heap.len() <= threshold {
            return;
        }
        let mut rebuilt = BinaryHeap::with_capacity(self.active.len());
        let old = std::mem::take(&mut self.heap);
        for Reverse(entry) in old {
            if self.active.get(&entry.id).is_some_and(|m| {
                m.generation == entry.generation && m.deadline_ns == entry.deadline_ns
            }) {
                rebuilt.push(Reverse(entry));
            }
        }
        self.heap = rebuilt;
    }
}

fn ms_to_ns(ms: f64, require_positive: bool) -> Result<u64, TimerError> {
    if !ms.is_finite() || ms < 0.0 {
        return Err(TimerError::InvalidDuration(
            "duration must be finite and >= 0",
        ));
    }
    let ns_f = (ms * 1_000_000.0).round();
    if !ns_f.is_finite() || ns_f > (u64::MAX as f64) {
        return Err(TimerError::DeadlineOverflow);
    }
    let ns = ns_f as u64;
    if require_positive && ns == 0 {
        return Err(TimerError::InvalidDuration(
            "repeating interval must be >= 1 ns",
        ));
    }
    Ok(ns)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stable_ordering_cancel_during_dispatch_and_zero_delay_next_turn() {
        let mut q = TimerQueue::new(1_000_000);
        let a = q.schedule_after_ms(10.0).unwrap();
        let b = q.schedule_after_ms(10.0).unwrap();
        let c = q.schedule_after_ms(10.0).unwrap();

        q.advance_to(11_000_000);
        // Stable FIFO order for identical deadlines.
        assert_eq!(q.pop_next_due(), Some(a));
        // Callback A cancels B before B is claimed!
        assert!(q.cancel(b));
        // Callback A schedules a 0-delay timer D: must NOT fire in this turn!
        let d = q.schedule_after_ms(0.0).unwrap();
        assert_eq!(q.pop_next_due(), Some(c));
        assert_eq!(q.pop_next_due(), None);

        // Next turn claims D immediately at the same timestamp.
        q.advance_to(11_000_000);
        assert_eq!(q.pop_next_due(), Some(d));
        assert_eq!(q.pop_next_due(), None);
        assert!(q.is_empty());
    }

    #[test]
    fn periodic_timer_fires_once_after_30s_jump_and_preserves_phase() {
        let mut q = TimerQueue::new(0);
        let id = q.schedule_every_ms(1000.0).unwrap();
        assert_eq!(q.next_deadline_ns(), Some(1_000_000_000));

        // Simulate 30.3s suspension jump.
        q.advance_to(30_300_000_000);
        assert_eq!(q.pop_next_due(), Some(id));
        // Must NOT fire again in the same turn (no catch-up storm!).
        assert_eq!(q.pop_next_due(), None);
        // Original 1.0s phase preserved -> next firing at exactly 31.0s, NOT 31.3s!
        assert_eq!(q.next_deadline_ns(), Some(31_000_000_000));
    }

    #[test]
    fn rejects_invalid_intervals_and_compacts_cancelled_tombstones() {
        let mut q = TimerQueue::new(0);
        assert!(q.schedule_every_ms(0.0).is_err());
        assert!(q.schedule_every_ms(1e-12).is_err());
        assert!(q.schedule_after_ms(-1.0).is_err());
        assert!(q.schedule_after_ms(f64::NAN).is_err());

        for i in 0..500 {
            let id = q.schedule_after_ms(10_000.0 + f64::from(i)).unwrap();
            assert!(q.cancel(id));
        }
        assert!(q.is_empty());
        assert!(
            q.heap_len() <= 64,
            "tombstones must be compacted (heap_len={})",
            q.heap_len()
        );
    }
}
