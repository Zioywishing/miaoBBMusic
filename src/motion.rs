//! One presentation time for the entire retained frame, unified motion tokens,
//! and reusable retargetable transitions. Business timers use wall-clock
//! Instants and cannot change the time sampled by a sibling widget.
use std::{
    cell::Cell,
    time::{Duration, Instant},
};

/// Unified duration tiers (seconds) per `docs/motion-guidelines.md`.
pub(crate) const MICRO: f32 = 0.120;
pub(crate) const STANDARD: f32 = 0.160;
#[allow(dead_code)]
pub(crate) const NAV: f32 = 0.240;
pub(crate) const SEARCH: f32 = 0.280;
pub(crate) const SPATIAL: f32 = 0.320;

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

/// Named easing curves shared by all native UI surfaces.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[allow(dead_code)]
pub(crate) enum Curve {
    Ease,
    Smooth,
    Cover,
    Spring,
    Back,
}

impl Curve {
    pub(crate) fn eval(self, t: f32) -> f32 {
        match self {
            Curve::Ease => ease_unit(t),
            Curve::Smooth => smooth(t),
            Curve::Cover => cover(t),
            Curve::Spring => spring(t),
            Curve::Back => back(t),
        }
    }
}

pub(crate) fn smooth(t: f32) -> f32 {
    let t = t.clamp(0., 1.);
    t * t * (3. - 2. * t)
}

/// Standard deceleration `cubic-bezier(0.2, 0.8, 0.2, 1)` on normalized `t ∈ [0, 1]`.
pub(crate) fn ease_unit(t: f32) -> f32 {
    if t <= 0.0 {
        return 0.0;
    }
    if t >= 1.0 {
        return 1.0;
    }
    let (mut low, mut high) = (0.0, 1.0);
    for _ in 0..16 {
        let u = (low + high) * 0.5;
        let x = 0.6 * u * (1.0 - u) + u * u * u;
        if x < t {
            low = u;
        } else {
            high = u;
        }
    }
    let u = (low + high) * 0.5;
    3.0 * u * (1.0 - u) * (0.8 + 0.2 * u) + u * u * u
}

/// Convenience helper for `160 ms` standard timing curve (takes milliseconds).
pub(crate) fn ease(ms: f32) -> f32 {
    ease_unit(ms / 160.0)
}

/// Spatial trajectory `cubic-bezier(0.22, 1, 0.36, 1)` on normalized `t ∈ [0, 1]`.
pub(crate) fn cover(t: f32) -> f32 {
    if t <= 0.0 {
        return 0.0;
    }
    if t >= 1.0 {
        return 1.0;
    }
    let cubic = |u: f32, a: f32, b: f32| {
        let v = 1.0 - u;
        3.0 * u * v * (v * a + u * b) + u * u * u
    };
    let (mut low, mut high) = (0.0, 1.0);
    for _ in 0..18 {
        let u = (low + high) * 0.5;
        if cubic(u, 0.22, 0.36) < t {
            low = u;
        } else {
            high = u;
        }
    }
    cubic((low + high) * 0.5, 1.0, 1.0)
}

/// Gentle overshoot spring settling at zero velocity.
pub(crate) fn spring(t: f32) -> f32 {
    let t = t.clamp(0., 1.);
    let u = 1. - t;
    1. - u * u * (1.78 * u - 0.78)
}

/// Ease-out back curve for emphasized center status badges.
pub(crate) fn back(t: f32) -> f32 {
    let t = t.clamp(0., 1.);
    let u = t - 1.;
    1. + 0.74 * (2.65 * u * u * u + 1.65 * u * u)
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
    pub(crate) fn running(&self) -> bool {
        self.last.is_some()
    }
    pub(crate) fn finished(&self) -> bool {
        self.progress >= 1.
    }
}

/// Reusable retargetable scalar transition anchored at the first presented
/// frame. Reversals always resume smoothly from the currently visible value.
#[derive(Default, Clone, Copy)]
pub(crate) struct ScalarMotion {
    pub value: f32,
    from: f32,
    pub target: f32,
    clock: FrameClock,
}

impl ScalarMotion {
    pub(crate) fn at(value: f32) -> Self {
        Self {
            value,
            from: value,
            target: value,
            clock: FrameClock::default(),
        }
    }
    pub(crate) fn snap(&mut self, value: f32) {
        self.value = value;
        self.from = value;
        self.target = value;
        self.clock = FrameClock::default();
    }
    pub(crate) fn to(&mut self, target: f32, reduced: bool) {
        if reduced {
            self.snap(target);
        } else if (self.target - target).abs() > 1e-4 {
            self.from = self.value;
            self.target = target;
            self.clock = FrameClock::default();
        }
    }
    pub(crate) fn active(&self) -> bool {
        self.clock.running() || (self.value - self.target).abs() > 1e-4
    }
    pub(crate) fn step(&mut self, now: Instant, duration: f32, curve: Curve, reduced: bool) -> f32 {
        if self.active() {
            let t = self.clock.advance(now, duration);
            if reduced || t >= 1. {
                self.snap(self.target);
            } else {
                let p = curve.eval(t);
                self.value = self.from + (self.target - self.from) * p;
            }
        }
        self.value
    }
    pub(crate) fn finish(&mut self) -> bool {
        if self.clock.finished() {
            self.snap(self.target);
            return true;
        }
        false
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

/// Follow the search field's lower edge without scaling the list or its hit targets.
pub(crate) fn body_transform(from: Rect, current: Rect, to: Rect, t: f32) -> skia_safe::Matrix {
    let distance = (from.bottom - to.bottom).abs();
    let trailing = (distance * 0.25).min(48.) * t;
    skia_safe::Matrix::translate((0., (current.bottom - to.bottom) + trailing * (1. - t)))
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
    #[cfg(any(test, target_os = "android"))]
    max_text_alpha: f32,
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
            #[cfg(any(test, target_os = "android"))]
            max_text_alpha: 0.,
        }
    }
    // Android draws the editable in a separate view. Its layout can lead
    // the GL surface by a frame. Keep the IME active throughout the flight,
    // and reveal the text smoothly once the field approaches its destination.
    // Monotonic so an IME inset rebase mid-flight never blinks text back out.
    #[cfg(any(test, target_os = "android"))]
    pub(crate) fn text_alpha(&self) -> f32 {
        self.max_text_alpha
    }

    pub(crate) fn finished(&self) -> bool {
        self.clock.finished()
    }
    pub(crate) fn progress(&self) -> f32 {
        self.last_progress
    }
    pub(crate) fn time_progress(&self) -> f32 {
        self.clock.progress
    }
    pub(crate) fn sample(&mut self, target: Rect, now: Instant) -> (Rect, f32) {
        if self.target.replace(target).is_some_and(|old| old != target) {
            self.from = self.current;
            self.start_progress = self.last_progress;
        }
        let t = self.clock.advance(now, SEARCH);
        self.last_progress = cover(t);
        let p = if self.clock.finished() {
            1.
        } else {
            ((self.last_progress - self.start_progress)
                / (1. - self.start_progress).max(f32::EPSILON))
            .clamp(0., 1.)
        };
        self.current = transform(self.from, target, p).map_rect(target).0;
        #[cfg(any(test, target_os = "android"))]
        {
            let remaining = (self.current.center_y() - target.center_y())
                .abs()
                .max((self.current.left - target.left).abs());
            let geom = smooth((1. - remaining / 24.).clamp(0., 1.));
            let timed = smooth(((t - 0.65) / 0.35).clamp(0., 1.));
            self.max_text_alpha = self.max_text_alpha.max(geom.max(timed));
        }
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
            self.last = self.last.max(self.height);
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
        // Continuous WindowInsetsAnimation open/close frames must never shrink
        // `last` to a small intermediate closing inset before reaching 0.
        for h in [40., 180., 390., 280., 120., 18., 0.] {
            ime.update(h, 1138., false);
        }
        assert_eq!(ime.height, 0.);
        assert_eq!(ime.last, 390.);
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
    #[test]
    fn scalar_motion_retargets_smoothly_and_honors_reduced_motion() {
        let start = Instant::now();
        let mut m = ScalarMotion::at(0.);
        m.to(1., false);
        assert_eq!(m.step(start, MICRO, Curve::Ease, false), 0.);
        let mid = m.step(start + Duration::from_millis(30), MICRO, Curve::Ease, false);
        assert!(mid > 0. && mid < 1.);
        m.to(0., false);
        assert_eq!(
            m.step(start + Duration::from_millis(40), MICRO, Curve::Ease, false),
            mid
        );
        let back_step = m.step(start + Duration::from_millis(60), MICRO, Curve::Ease, false);
        assert!(back_step < mid);
        assert_eq!(
            m.step(start + Duration::from_millis(70), MICRO, Curve::Ease, true),
            0.
        );
        assert!(!m.active());
    }
    #[test]
    fn rect_flight_text_alpha_stays_monotonic_across_ime_rebase() {
        let start = Instant::now();
        let mut f = RectFlight::new(Rect::from_xywh(24., 440., 60., 60.));
        let pre_ime = Rect::from_xywh(248., 170., 576., 52.);
        let post_ime = Rect::from_xywh(248., 32., 576., 52.);
        let mut prev_alpha = 0.;
        for step in 0..=8 {
            f.sample(pre_ime, start + Duration::from_millis(step * 24));
            let a = f.text_alpha();
            assert!(a >= prev_alpha);
            prev_alpha = a;
        }
        assert!(prev_alpha > 0.);
        // IME animation pushes the resting search bar up by 138 dp mid-flight;
        // text alpha must never dip back toward 0 and cause placeholder blink.
        for step in 9..=16 {
            f.sample(post_ime, start + Duration::from_millis(step * 24));
            let a = f.text_alpha();
            assert!(
                a >= prev_alpha,
                "text_alpha blinked down from {prev_alpha} to {a} at step {step}"
            );
            prev_alpha = a;
        }
        assert_eq!(f.text_alpha(), 1.);
    }
}
