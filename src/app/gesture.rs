//! One LIM arena per primary contact. App owns hit testing, scroll physics and
//! playback actions; only recognizer events can start or complete a gesture.
use std::time::{Duration, Instant};

pub(super) use lim_gestures::DragAxis as Axis;
use lim_gestures::{
    DragConfig, DragEvent, DragRecognizer, GestureArenaManager, GestureError, LongPressConfig,
    LongPressEvent, LongPressRecognizer, PointerEventKind as Kind, PointerId, PointerSample,
    TapConfig, TapEvent, TapRecognizer,
};

const PRIMARY: PointerId = PointerId(0);
const SLOP: f32 = 6.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum End {
    Tap,
    Drag(Axis),
    Held,
    Cancel,
}

// Pointer is taken out of App and put back on every move. Keep the drag
// recognizers' inline velocity histories at a stable address.
pub(super) struct Gesture(Option<Box<Contact>>);

struct Contact {
    arena: GestureArenaManager,
    tap: TapRecognizer,
    hold: Option<LongPressRecognizer>,
    drags: [DragRecognizer; 3],
    axis: Option<Axis>,
    origin: [f32; 2],
    start: Instant,
    last: PointerSample,
}

impl Gesture {
    pub(super) fn down(x: f32, y: f32, now: Instant, allow_hold: bool) -> Self {
        let mut arena = GestureArenaManager::new();
        let tap = TapRecognizer::new(arena.register_recognizer(), TapConfig { max_slop: SLOP })
            .expect("valid tap slop");
        let hold = allow_hold.then(|| {
            LongPressRecognizer::new(
                arena.register_recognizer(),
                LongPressConfig {
                    max_slop: SLOP,
                    ..Default::default()
                },
            )
            .expect("valid hold configuration")
        });
        // LIM drag uses >= while tap allows the exact slop boundary.
        let slop = SLOP.next_up();
        let drags = [
            DragConfig::horizontal(slop),
            DragConfig::vertical(slop),
            // A diagonal move can leave the tap radius before crossing
            // either axis. Let LIM's pan recognizer catch that case last.
            DragConfig::pan(slop),
        ]
        .map(|config| {
            DragRecognizer::new(arena.register_recognizer(), config)
                .expect("valid drag configuration")
        });
        let down = PointerSample {
            pointer: PRIMARY,
            kind: Kind::Down,
            position: [x, y],
            timestamp_ns: 0,
        };
        let mut contact = Box::new(Contact {
            arena,
            tap,
            hold,
            drags,
            axis: None,
            origin: down.position,
            start: now,
            last: down,
        });
        if contact.send(down).is_err() {
            return Self(None);
        }
        Self(Some(contact))
    }

    pub(super) fn axis(&self) -> Option<Axis> {
        self.0.as_ref()?.axis
    }

    pub(super) fn moved(&mut self, x: f32, y: f32, now: Instant) -> Option<Axis> {
        let contact = self.0.as_mut()?;
        let sample = contact.sample(Kind::Move, x, y, now);
        if contact.send(sample).is_err() {
            self.cancel();
        }
        self.axis()
    }

    pub(super) fn hold_deadline(&self) -> Option<Instant> {
        let contact = self.0.as_ref()?;
        let ns = contact.hold.as_ref()?.next_deadline_ns()?;
        Some(contact.start + Duration::from_nanos(ns))
    }

    pub(super) fn tick(&mut self, now: Instant) -> bool {
        let Some(c) = &self.0 else { return false };
        self.tick_elapsed(elapsed_ns(c.start, now))
    }

    pub(super) fn tick_elapsed(&mut self, ns: u64) -> bool {
        let Some(c) = &mut self.0 else { return false };
        let Some(hold) = &mut c.hold else {
            return false;
        };
        if !hold.is_pending() {
            return false;
        }
        let mut events = hold.tick(ns, &mut c.arena);
        for outcome in c.arena.drain_outcomes() {
            // Only the hold recognizer can claim victory on a clock tick.
            c.tap.on_arena_outcome(outcome);
            for drag in &mut c.drags {
                drag.on_arena_outcome(outcome);
            }
            events.extend(hold.on_arena_outcome(outcome));
        }
        events
            .iter()
            .any(|event| matches!(event, LongPressEvent::Start { .. }))
    }

    pub(super) fn up(&mut self, x: f32, y: f32, now: Instant) -> End {
        let Some(mut c) = self.0.take() else {
            return End::Cancel;
        };
        let sample = c.sample(Kind::Up, x, y, now);
        c.send(sample).ok().flatten().unwrap_or(End::Cancel)
    }

    pub(super) fn cancel(&mut self) {
        if let Some(mut c) = self.0.take() {
            // Reject pending contenders together before forwarding Cancel to
            // the active winner. Nothing can win by default during teardown.
            c.arena.cancel(PRIMARY);
            let _ = c.send(PointerSample {
                kind: Kind::Cancel,
                ..c.last
            });
        }
    }
}

fn elapsed_ns(start: Instant, now: Instant) -> u64 {
    now.saturating_duration_since(start)
        .as_nanos()
        .min(u64::MAX as u128) as u64
}

impl Contact {
    fn sample(&self, kind: Kind, x: f32, y: f32, now: Instant) -> PointerSample {
        PointerSample {
            pointer: PRIMARY,
            kind,
            position: [x, y],
            timestamp_ns: elapsed_ns(self.start, now),
        }
    }

    fn send(&mut self, sample: PointerSample) -> Result<Option<End>, GestureError> {
        let mut taps = self.tap.handle_pointer(sample, &mut self.arena)?;
        let mut holds = match &mut self.hold {
            Some(hold) => hold.handle_pointer(sample, &mut self.arena)?,
            None => Default::default(),
        };
        // A coalesced move can cross both axes in one sample. Give the
        // dominant axis first refusal (vertical on ties). LIM decides when
        // slop is crossed and rejects the other axis for the whole contact.
        let [x, y] = sample.position;
        let [horizontal, vertical, pan] = &mut self.drags;
        let (first, second) = if (x - self.origin[0]).abs() > (y - self.origin[1]).abs() {
            (horizontal, vertical)
        } else {
            (vertical, horizontal)
        };
        let mut a = first.handle_pointer(sample, &mut self.arena)?;
        let mut b = second.handle_pointer(sample, &mut self.arena)?;
        let mut diagonal = pan.handle_pointer(sample, &mut self.arena)?;
        self.last = sample;
        match sample.kind {
            Kind::Down => self.arena.close(PRIMARY),
            Kind::Up => self.arena.sweep(PRIMARY),
            _ => {}
        }
        for outcome in self.arena.drain_outcomes() {
            taps.extend(self.tap.on_arena_outcome(outcome));
            if let Some(hold) = &mut self.hold {
                holds.extend(hold.on_arena_outcome(outcome));
            }
            a.extend(first.on_arena_outcome(outcome));
            b.extend(second.on_arena_outcome(outcome));
            diagonal.extend(pan.on_arena_outcome(outcome));
        }
        for (axis, events) in [
            (first.axis(), a),
            (second.axis(), b),
            (first.axis(), diagonal),
        ] {
            for event in events {
                match event {
                    DragEvent::Start { .. } => self.axis = Some(axis),
                    DragEvent::End { .. } => return Ok(self.axis.map(End::Drag)),
                    _ => {}
                }
            }
        }
        if holds
            .iter()
            .any(|e| matches!(e, LongPressEvent::End { .. }))
        {
            return Ok(Some(End::Held));
        }
        Ok(taps
            .iter()
            .any(|e| matches!(e, TapEvent::Tap { .. }))
            .then_some(End::Tap))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn tap_is_awarded_on_up_and_only_once() {
        let now = Instant::now();
        let mut g = Gesture::down(120., 50., now, true);
        assert_eq!(g.moved(126., 50., now), None);
        assert_eq!(g.up(126., 50., now), End::Tap);
        assert_eq!(g.up(126., 50., now), End::Cancel);
        assert!(!g.tick(now + Duration::from_secs(1)));

        let mut button = Gesture::down(120., 50., now, false);
        assert!(!button.tick(now + Duration::from_secs(1)));
        assert_eq!(button.up(120., 50., now + Duration::from_secs(1)), End::Tap);
    }

    #[test]
    fn dominant_axis_wins_coalesced_motion_and_stays_locked() {
        let now = Instant::now();
        for (x, y, expected) in [
            (112., 119., Axis::Vertical),
            (68., 113., Axis::Horizontal),
            (107., 93., Axis::Vertical),
        ] {
            let mut g = Gesture::down(100., 100., now, true);
            assert_eq!(g.moved(x, y, now), Some(expected));
            assert_eq!(g.moved(y, x, now), Some(expected));
            assert!(!g.tick(now + Duration::from_millis(501)));
            assert_eq!(
                g.up(100., 100., now + Duration::from_millis(510)),
                End::Drag(expected)
            );
            assert_eq!(g.axis(), None);
        }
    }

    #[test]
    fn diagonal_pan_preserves_the_radial_tap_boundary() {
        let now = Instant::now();
        let mut g = Gesture::down(0., 0., now, true);
        assert_eq!(g.moved(4., 4., now), None);
        assert_eq!(g.moved(5., 4., now), Some(Axis::Horizontal));
        assert_eq!(g.moved(5., 60., now), Some(Axis::Horizontal));
        assert_eq!(g.up(5., 60., now), End::Drag(Axis::Horizontal));
    }

    #[test]
    fn video_hold_captures_contact_once_and_release_does_not_tap() {
        let now = Instant::now();
        let mut g = Gesture::down(2., 4., now, true);
        assert_eq!(g.moved(4., 7., now + Duration::from_millis(300)), None);
        assert!(!g.tick(now + Duration::from_millis(499)));
        assert!(g.tick(now + Duration::from_millis(500)));
        assert!(!g.tick(now + Duration::from_millis(550)));
        assert_eq!(g.moved(4., 107., now + Duration::from_millis(600)), None);
        assert_eq!(g.up(4., 107., now + Duration::from_millis(700)), End::Held);
    }

    #[test]
    fn cancellation_ends_pending_drag_and_boost_sequences() {
        let now = Instant::now();
        let mut pending = Gesture::down(0., 0., now, true);
        let mut drag = Gesture::down(0., 0., now, false);
        let mut boost = Gesture::down(0., 0., now, true);
        assert_eq!(drag.moved(0., 9., now), Some(Axis::Vertical));
        assert!(boost.tick(now + Duration::from_millis(500)));
        for g in [&mut pending, &mut drag, &mut boost] {
            g.cancel();
            g.cancel();
            assert_eq!(g.axis(), None);
            assert!(!g.tick(now + Duration::from_secs(1)));
            assert_eq!(g.up(0., 0., now + Duration::from_secs(1)), End::Cancel);
        }
    }

    #[test]
    fn invalid_or_missing_samples_never_activate_the_original_target() {
        let now = Instant::now();
        let mut g = Gesture::down(10., 10., now, true);
        assert_eq!(g.moved(f32::NAN, 10., now), None);
        assert_eq!(g.up(10., 10., now), End::Cancel);
        let mut g = Gesture::down(10., 10., now, false);
        assert_eq!(g.up(60., 10., now), End::Cancel);
    }
}
