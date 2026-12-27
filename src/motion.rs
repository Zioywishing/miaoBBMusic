//! One presentation time for the entire retained frame. Business timers use
//! wall-clock Instants and cannot change the time sampled by a sibling widget.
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
#[derive(Default)]
pub(crate) struct FrameClock {
    last: Option<std::time::Instant>,
    progress: f32,
}
impl FrameClock {
    pub(crate) fn advance(&mut self, now: std::time::Instant, seconds: f32) -> f32 {
        if let Some(last) = self.last.replace(now) {
            let delta = now.saturating_duration_since(last).as_secs_f32().min(0.032);
            self.progress = (self.progress + delta / seconds).min(1.);
        }
        self.progress
    }
    pub(crate) fn running(&self) -> bool {
        self.last.is_some()
    }
    pub(crate) fn finished(&self) -> bool {
        self.progress >= 1.
    }
}

use skia_safe::Rect;
pub(crate) fn transform(from: Rect, to: Rect, t: f32) -> skia_safe::Matrix {
    let sx = 1. + (from.width() / to.width().max(1.) - 1.) * (1. - t);
    let sy = 1. + (from.height() / to.height().max(1.) - 1.) * (1. - t);
    skia_safe::Matrix::new_all(
        sx,
        0.,
        from.left * (1. - t) + to.left * (t - sx),
        0.,
        sy,
        from.top * (1. - t) + to.top * (t - sy),
        0.,
        0.,
        1.,
    )
}

/// Rebase at the last displayed sample if an inset or layout changes the
/// destination. Keep the original time base even on consecutive IME frames.
pub(crate) struct RectFlight {
    pub(crate) initial: Rect,
    from: Rect,
    pub(crate) current: Rect,
    target: Option<Rect>,
    clock: FrameClock,
    start_progress: f32,
    last_progress: f32,
}
impl RectFlight {
    pub(crate) fn new(from: Rect) -> Self {
        Self {
            initial: from,
            from,
            current: from,
            target: None,
            clock: FrameClock::default(),
            start_progress: 0.,
            last_progress: 0.,
        }
    }
    // Android draws the editable in a separate view. Its layout can lead
    // the GL surface by a frame. Keep the IME active throughout the flight,
    // and reveal the text once its baseline is inside the destination.
    #[cfg(any(test, target_os = "android"))]
    pub(crate) fn text_alpha(&self) -> f32 {
        let Some(dest) = self.target else { return 0. };
        let remaining = (self.current.center_y() - dest.center_y())
            .abs()
            .max((self.current.left - dest.left).abs());
        crate::chrome::smooth((1. - remaining / 16.).clamp(0., 1.))
    }

    pub(crate) fn finished(&self) -> bool {
        self.clock.finished()
    }
    pub(crate) fn progress(&self) -> f32 {
        self.last_progress
    }
    pub(crate) fn sample(&mut self, target: Rect, now: Instant) -> (Rect, f32) {
        if self.target.replace(target).is_some_and(|old| old != target) {
            self.from = self.current;
            self.start_progress = self.last_progress;
        }
        let t = self.clock.advance(now, 0.28);
        self.last_progress = t * (2. - t);
        let p = if self.clock.finished() {
            1.
        } else {
            ((self.last_progress - self.start_progress)
                / (1. - self.start_progress).max(f32::EPSILON))
            .clamp(0., 1.)
        };
        self.current = transform(self.from, target, p).map_rect(target).0;
        (self.from, p)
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
            self.last = self.height;
        }
        self.height != prev
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn continuous_insets_never_restart_the_clock_or_reverse_a_flight() {
        let start = Instant::now();
        let mut f = RectFlight::new(Rect::from_xywh(300., 756., 60., 60.));
        let mut prev = f.current;
        for i in 0..=35 {
            let target = Rect::from_xywh(16., 186. - i as f32 * 2., 300., 52.);
            f.sample(target, start + Duration::from_millis(8 * i));
            if i > 0 {
                assert!(f.current.top < prev.top && f.current.width() > prev.width());
            }
            prev = f.current;
        }
        assert!(f.finished());
        let mut ime = Keyboard::default();
        assert!(ime.update(320., 840., false));
        assert!(ime.update(0., 840., false));
        assert_eq!(ime.last, 320.);
        ime.update(0., 390., true);
        assert_eq!(ime.last, 0.);
    }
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
