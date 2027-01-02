//! One presentation time for the entire retained frame, unified motion tokens,
//! and reusable retargetable transitions. Business timers use wall-clock
//! Instants and cannot change the time sampled by a sibling widget.
use std::{
    cell::Cell,
    time::{Duration, Instant},
};

thread_local! {
    static PRESENT: Cell<Option<Instant>> = const { Cell::new(None) };
}
pub(crate) struct Frame(Option<Instant>);
impl Frame {
    pub(crate) fn at(time: Instant) -> Self {
        Self(PRESENT.replace(Some(time)))
    }
}
impl Drop for Frame {
    fn drop(&mut self) {
        PRESENT.set(self.0);
    }
}
pub(crate) fn now() -> Instant {
    PRESENT.get().unwrap_or_else(Instant::now)
}
pub(crate) fn elapsed(start: &Instant) -> Duration {
    now().saturating_duration_since(*start)
}

// Anchor short UI transitions at their first rendered frame. A slow GPU
// upload or a keyboard relayout must not consume an entire animation.
#[derive(Default, Clone, Copy)]
pub(crate) struct FrameClock {
    last: Option<std::time::Instant>,
    progress: f32,
}
impl FrameClock {
    pub(crate) fn advance(&mut self, now: std::time::Instant, seconds: f32) -> f32 {
        if let Some(last) = self.last.replace(now) {
            let delta = now.saturating_duration_since(last).as_secs_f32().min(0.032);
            self.progress = (self.progress + delta / seconds.max(f32::EPSILON)).min(1.);
        }
        self.progress
    }
    pub(crate) fn finished(&self) -> bool {
        self.progress >= 1.
    }
}

/// The geometry changed by an IME belongs to the window, not to an individual
/// text session. Only the search page resizes. Dialogs and bottom editors
/// consume the obstruction locally so their backing pages never jump.
#[derive(Default, Clone, Copy)]
pub(crate) struct Keyboard {
    pub height: f32,
    pub last: f32,
}
impl Keyboard {
    #[cfg(any(target_os = "android", test))]
    pub fn update(&mut self, height: f32, window: f32, rotated: bool) -> bool {
        let prev = self.height;
        if rotated {
            self.last = 0.;
        }
        self.height = height.clamp(0., window.max(0.));
        if self.height > 0. {
            self.last = self.last.max(self.height);
        }
        self.height != prev
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn every_leaf_observes_the_same_frame_time() {
        let at = Instant::now();
        let _frame = Frame::at(at);
        let later = at + Duration::from_millis(9);
        {
            let _nested = Frame::at(later);
            assert_eq!(now(), later);
        }
        assert_eq!(now(), at);
    }
}
