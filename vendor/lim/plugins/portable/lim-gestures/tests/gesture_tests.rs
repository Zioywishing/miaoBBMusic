use std::collections::HashMap;
use std::f32::consts::FRAC_PI_2;

use lim_gestures::{
    ArenaOutcome, DoubleTapConfig, DoubleTapEvent, DoubleTapRecognizer, DragConfig, DragEvent,
    DragRecognizer, GestureArenaManager, GestureDisposition, GestureError, LongPressConfig,
    LongPressEvent, LongPressRecognizer, PointerEventKind, PointerId, PointerRouter,
    PointerSample, PointerSignalEvent, PointerSignalResolver, RecognizerId, ScaleConfig,
    ScaleEvent, ScaleRecognizer, TapAndDragConfig, TapAndDragEvent, TapAndDragRecognizer,
    TapConfig, TapEvent, TapRecognizer, VelocityTracker, VelocityTrackerConfig,
};

fn sample(pointer: u32, kind: PointerEventKind, position: [f32; 2], timestamp_ns: u64) -> PointerSample {
    PointerSample {
        pointer: PointerId(pointer),
        kind,
        position,
        timestamp_ns,
    }
}

// ===========================================================================
// 1. PointerRouter tests
// ===========================================================================

#[test]
fn pointer_router_dispatch_mutation_semantics() {
    let mut router = PointerRouter::new();
    let p = PointerId(1);
    let r1 = router.create_route();
    let r2 = router.create_route();
    let r3 = router.create_route();
    let r4 = router.create_route();

    router.add_route(p, r1).unwrap();
    router.add_route(p, r2).unwrap();
    router.add_route(p, r3).unwrap();
    assert_eq!(router.add_route(p, r2), Err(GestureError::DuplicateRoute));

    // During dispatch 1:
    // - r1 removes r2 (must take effect immediately -> r2 NOT visited)
    // - r1 adds r4 (must take effect on NEXT dispatch -> r4 NOT visited now)
    // - r3 removes and immediately re-adds r3 (no re-entry, takes effect next dispatch)
    let mut visited_1 = Vec::new();
    router.dispatch(p, |rt, route| {
        visited_1.push(route);
        if route == r1 {
            rt.remove_route(p, r2).unwrap();
            rt.add_route(p, r4).unwrap();
        }
    });
    assert_eq!(visited_1, vec![r1, r3]);

    // Dispatch 2: r2 is gone, r4 is now active!
    // Also test remove + immediate re-add of r3 during r1: r3 must be skipped in dispatch 2
    // because its original registration was removed, and re-added registration is for dispatch 3.
    let mut visited_2 = Vec::new();
    router.dispatch(p, |rt, route| {
        visited_2.push(route);
        if route == r1 {
            rt.remove_route(p, r3).unwrap();
            rt.add_route(p, r3).unwrap();
        }
    });
    assert_eq!(visited_2, vec![r1, r4]);

    // Dispatch 3: r3 is active again (at the end, after r4).
    let mut visited_3 = Vec::new();
    router.dispatch(p, |_rt, route| visited_3.push(route));
    assert_eq!(visited_3, vec![r1, r4, r3]);

    // clear_pointer during dispatch immediately skips remaining routes.
    let mut visited_4 = Vec::new();
    router.dispatch(p, |rt, route| {
        visited_4.push(route);
        if route == r1 {
            rt.clear_pointer(p);
        }
    });
    assert_eq!(visited_4, vec![r1]);
    assert!(router.routes_for(p).is_empty());

    // Generational RouteId rejection after destroy_route.
    router.destroy_route(r1).unwrap();
    assert_eq!(router.destroy_route(r1), Err(GestureError::InvalidRoute));
    assert_eq!(router.add_route(p, r1), Err(GestureError::InvalidRoute));
}

// ===========================================================================
// 2. GestureArenaManager — ALL 9 Flutter Arena Rules
// ===========================================================================

#[test]
fn arena_rule_1_2_and_9_open_close_single_win_and_errors() {
    let mut arena = GestureArenaManager::new();
    let r1 = arena.register_recognizer();
    let r2 = arena.register_recognizer();
    let p = PointerId(10);

    // Rule 1: add allowed while open; duplicate rejected.
    let e1 = arena.add(p, r1).unwrap();
    assert_eq!(arena.add(p, r1), Err(GestureError::DuplicateMember));

    // Rule 2: close with single unheld member -> wins immediately!
    arena.close(p);
    assert_eq!(
        arena.take_outcomes(),
        vec![ArenaOutcome::Won {
            pointer: p,
            recognizer: r1
        }]
    );
    assert!(!arena.has_arena(p));

    // Rule 9: stale entry rejected after arena resolved.
    assert_eq!(
        arena.resolve(e1, GestureDisposition::Accepted),
        Err(GestureError::InvalidEntry)
    );

    // Rule 9: adding to a closed arena returns Err(ArenaClosed).
    let p2 = PointerId(11);
    let _ea = arena.add(p2, r1).unwrap();
    let _eb = arena.add(p2, r2).unwrap();
    arena.close(p2);
    let r3 = arena.register_recognizer();
    assert_eq!(arena.add(p2, r3), Err(GestureError::ArenaClosed(p2)));

    // Unregistered recognizer rejected.
    arena.unregister_recognizer(r3).unwrap();
    assert_eq!(
        arena.add(PointerId(99), r3),
        Err(GestureError::InvalidRecognizer)
    );
}

#[test]
fn arena_rule_3_first_explicit_accepted_wins_immediately() {
    let mut arena = GestureArenaManager::new();
    let r1 = arena.register_recognizer();
    let r2 = arena.register_recognizer();
    let r3 = arena.register_recognizer();
    let p = PointerId(20);

    let e1 = arena.add(p, r1).unwrap();
    let e2 = arena.add(p, r2).unwrap();
    let e3 = arena.add(p, r3).unwrap();
    arena.close(p);
    assert!(arena.pending_outcomes().is_empty());

    // r2 explicitly accepts -> r2 wins immediately, r1 & r3 lose.
    arena.resolve(e2, GestureDisposition::Accepted).unwrap();
    let outcomes = arena.take_outcomes();
    assert_eq!(outcomes.len(), 3);
    assert!(outcomes.contains(&ArenaOutcome::Won {
        pointer: p,
        recognizer: r2
    }));
    assert!(outcomes.contains(&ArenaOutcome::Lost {
        pointer: p,
        recognizer: r1
    }));
    assert!(outcomes.contains(&ArenaOutcome::Lost {
        pointer: p,
        recognizer: r3
    }));

    // Subsequent resolve attempts return explicit Err (Rule 8 & 9).
    assert_eq!(
        arena.resolve(e1, GestureDisposition::Accepted),
        Err(GestureError::InvalidEntry)
    );
    assert_eq!(
        arena.resolve(e3, GestureDisposition::Rejected),
        Err(GestureError::InvalidEntry)
    );

    // Also test eager Accepted while arena is still open: FIRST accepted wins on close!
    let p2 = PointerId(21);
    let f1 = arena.add(p2, r1).unwrap();
    let f2 = arena.add(p2, r2).unwrap();
    arena.resolve(f2, GestureDisposition::Accepted).unwrap();
    arena.resolve(f1, GestureDisposition::Accepted).unwrap();
    assert!(arena.pending_outcomes().is_empty());
    arena.close(p2);
    let outcomes2 = arena.take_outcomes();
    assert_eq!(
        outcomes2,
        vec![
            ArenaOutcome::Lost {
                pointer: p2,
                recognizer: r1
            },
            ArenaOutcome::Won {
                pointer: p2,
                recognizer: r2
            },
        ]
    );
}

#[test]
fn arena_rule_4_and_8_last_remaining_wins_and_at_most_once() {
    let mut arena = GestureArenaManager::new();
    let r1 = arena.register_recognizer();
    let r2 = arena.register_recognizer();
    let r3 = arena.register_recognizer();
    let p = PointerId(30);

    let e1 = arena.add(p, r1).unwrap();
    let e2 = arena.add(p, r2).unwrap();
    let e3 = arena.add(p, r3).unwrap();
    arena.close(p);

    // r1 rejects -> gets Lost; 2 remain, no winner yet.
    arena.resolve(e1, GestureDisposition::Rejected).unwrap();
    assert_eq!(
        arena.take_outcomes(),
        vec![ArenaOutcome::Lost {
            pointer: p,
            recognizer: r1
        }]
    );
    // Double resolve on r1 while arena still active -> AlreadyResolved!
    assert_eq!(
        arena.resolve(e1, GestureDisposition::Rejected),
        Err(GestureError::AlreadyResolved)
    );

    // r3 rejects -> only r2 remains in closed unheld arena -> r2 wins immediately!
    arena.resolve(e3, GestureDisposition::Rejected).unwrap();
    assert_eq!(
        arena.take_outcomes(),
        vec![
            ArenaOutcome::Lost {
                pointer: p,
                recognizer: r3
            },
            ArenaOutcome::Won {
                pointer: p,
                recognizer: r2
            },
        ]
    );
    assert_eq!(
        arena.resolve(e2, GestureDisposition::Accepted),
        Err(GestureError::InvalidEntry)
    );
}

#[test]
fn arena_rule_5_6_and_7_sweep_hold_release_and_cancel() {
    let mut arena = GestureArenaManager::new();
    let r1 = arena.register_recognizer();
    let r2 = arena.register_recognizer();

    // Rule 5: sweep awards first-added member and rejects others.
    let p1 = PointerId(40);
    let _e1 = arena.add(p1, r1).unwrap();
    let _e2 = arena.add(p1, r2).unwrap();
    arena.close(p1);
    arena.sweep(p1);
    assert_eq!(
        arena.take_outcomes(),
        vec![
            ArenaOutcome::Won {
                pointer: p1,
                recognizer: r1
            },
            ArenaOutcome::Lost {
                pointer: p1,
                recognizer: r2
            },
        ]
    );

    // Rule 6: hold defers sweep until release!
    let p2 = PointerId(41);
    let _f1 = arena.add(p2, r1).unwrap();
    let f2 = arena.add(p2, r2).unwrap();
    arena.close(p2);
    arena.hold(p2);
    assert!(arena.is_held(p2));
    arena.sweep(p2);
    assert!(
        arena.pending_outcomes().is_empty(),
        "held arena must not resolve on sweep"
    );

    // r2 rejects while held -> r1 is sole member, STILL held so does not win yet.
    arena.resolve(f2, GestureDisposition::Rejected).unwrap();
    assert_eq!(
        arena.take_outcomes(),
        vec![ArenaOutcome::Lost {
            pointer: p2,
            recognizer: r2
        }]
    );
    assert!(arena.has_arena(p2));

    // release executes pending sweep -> r1 wins immediately!
    arena.release(p2);
    assert_eq!(
        arena.take_outcomes(),
        vec![ArenaOutcome::Won {
            pointer: p2,
            recognizer: r1
        }]
    );

    // Rule 7: cancel rejects all remaining members even if held, and each receives at most 1 event.
    let p3 = PointerId(42);
    let g1 = arena.add(p3, r1).unwrap();
    let _g2 = arena.add(p3, r2).unwrap();
    arena.close(p3);
    arena.hold(p3);
    arena.resolve(g1, GestureDisposition::Rejected).unwrap();
    arena.cancel(p3);

    let outcomes = arena.take_outcomes();
    let mut counts: HashMap<RecognizerId, usize> = HashMap::new();
    for o in &outcomes {
        match *o {
            ArenaOutcome::Won { recognizer, .. } | ArenaOutcome::Lost { recognizer, .. } => {
                *counts.entry(recognizer).or_default() += 1;
            }
        }
    }
    assert_eq!(counts.get(&r1), Some(&1));
    assert_eq!(counts.get(&r2), Some(&1));
    assert_eq!(
        outcomes,
        vec![
            ArenaOutcome::Lost {
                pointer: p3,
                recognizer: r1
            },
            ArenaOutcome::Lost {
                pointer: p3,
                recognizer: r2
            },
        ]
    );
    assert!(!arena.has_arena(p3));
}

// ===========================================================================
// 3. VelocityTracker accuracy & validation
// ===========================================================================

#[test]
fn velocity_tracker_constant_velocity_and_acceleration_accuracy() {
    // Constant velocity: vx = 500 dp/s, vy = -250 dp/s at 120 Hz (~8.33 ms intervals).
    let mut tracker = VelocityTracker::new();
    let dt_ns = 8_000_000_u64; // 8 ms
    for i in 0..10_u64 {
        let t_s = (i * dt_ns) as f32 * 1e-9;
        let x = 100.0 + 500.0 * t_s;
        let y = 300.0 - 250.0 * t_s;
        tracker.add_position(i * dt_ns, [x, y]).unwrap();
    }
    let vel = tracker.velocity();
    assert!((vel[0] - 500.0).abs() < 0.5, "expected ~500, got {}", vel[0]);
    assert!(
        (vel[1] - (-250.0)).abs() < 0.5,
        "expected ~-250, got {}",
        vel[1]
    );

    // Constant acceleration: x(t) = 0.5 * a * t^2 with a = 2000 dp/s^2.
    // At t = 0.08s (10 samples * 8ms = 0.072s), instantaneous velocity = a * t_final = 144 dp/s!
    tracker.reset();
    let a = 2000.0_f32;
    let mut last_t = 0.0_f32;
    for i in 0..10_u64 {
        let t_ns = i * dt_ns;
        let t_s = t_ns as f32 * 1e-9;
        last_t = t_s;
        let x = 0.5 * a * t_s * t_s;
        tracker.add_position(t_ns, [x, 0.0]).unwrap();
    }
    let expected_v = a * last_t;
    let vel_acc = tracker.velocity();
    assert!(
        (vel_acc[0] - expected_v).abs() < 1.0,
        "expected instantaneous velocity ~{expected_v}, got {}",
        vel_acc[0]
    );

    // Pause > 40ms before lift reports stopped velocity [0, 0].
    tracker
        .add_position(10 * dt_ns + 60_000_000, [10.0, 0.0])
        .unwrap();
    assert_eq!(tracker.velocity(), [0.0, 0.0]);
}

#[test]
fn velocity_tracker_rejects_bad_inputs_and_bounds_history() {
    let cfg = VelocityTrackerConfig {
        horizon_ns: 100_000_000,
        max_samples: 5,
        stopping_gap_ns: None,
    };
    let mut tracker = VelocityTracker::with_config(cfg).unwrap();

    assert_eq!(
        tracker.add_position(10, [f32::NAN, 0.0]),
        Err(GestureError::InvalidPosition)
    );
    assert_eq!(
        tracker.add_position(10, [0.0, f32::INFINITY]),
        Err(GestureError::InvalidPosition)
    );

    tracker.add_position(100, [0.0, 0.0]).unwrap();
    assert_eq!(
        tracker.add_position(99, [1.0, 0.0]),
        Err(GestureError::InvalidTimestamp)
    );

    for i in 1..=20_u64 {
        tracker
            .add_position(100 + i * 10_000_000, [i as f32 * 10.0, 0.0])
            .unwrap();
    }
    assert_eq!(tracker.sample_count(), 5);
    let v = tracker.velocity();
    assert!((v[0] - 1000.0).abs() < 1.0, "expected ~1000, got {}", v[0]);
}

// ===========================================================================
// 4. PointerSignalResolver
// ===========================================================================

#[test]
fn pointer_signal_resolver_deepest_handler_claims_first() {
    let mut resolver = PointerSignalResolver::new();
    let event = PointerSignalEvent {
        pointer: PointerId(1),
        position: [200.0, 150.0],
        scroll_delta: [0.0, -48.0],
        timestamp_ns: 1_000,
    };

    assert!(!resolver.has_registered());
    assert!(resolver.register(event, "inner_scroller"));
    assert!(resolver.has_registered());
    // Outer scroller registers after inner scroller -> rejected because already claimed!
    assert!(!resolver.register(event, "outer_scroller"));

    let mut winner_name = None;
    let resolved = resolver.resolve_with(|ev, handler| {
        assert_eq!(ev, event);
        winner_name = Some(handler);
    });
    assert!(resolved);
    assert_eq!(winner_name, Some("inner_scroller"));
    assert!(!resolver.has_registered());
    assert!(resolver.resolve().is_none());
}

// ===========================================================================
// 5. Recognizer Integration: DoubleTap vs Tap (Arena hold/release)
// ===========================================================================

#[test]
fn double_tap_vs_tap_timeout_awards_tap() {
    let mut arena = GestureArenaManager::new();
    let tap_id = arena.register_recognizer();
    let dt_id = arena.register_recognizer();

    let mut tap = TapRecognizer::new(tap_id, TapConfig { max_slop: 18.0 }).unwrap();
    let mut dt = DoubleTapRecognizer::new(
        dt_id,
        DoubleTapConfig {
            double_tap_timeout_ns: 300_000_000,
            max_slop: 18.0,
            max_double_tap_slop: 80.0,
        },
    )
    .unwrap();

    let mut tap_events = Vec::new();
    let mut dt_events = Vec::new();

    // First tap Down -> both join arena -> close
    let down = sample(1, PointerEventKind::Down, [50.0, 50.0], 0);
    tap_events.extend(tap.handle_pointer(down, &mut arena).unwrap());
    dt_events.extend(dt.handle_pointer(down, &mut arena).unwrap());
    arena.close(PointerId(1));
    for o in arena.take_outcomes() {
        tap_events.extend(tap.on_arena_outcome(o));
        dt_events.extend(dt.on_arena_outcome(o));
    }

    // First tap Up -> DoubleTap holds arena, sweep deferred!
    let up = sample(1, PointerEventKind::Up, [51.0, 50.0], 50_000_000);
    tap_events.extend(tap.handle_pointer(up, &mut arena).unwrap());
    dt_events.extend(dt.handle_pointer(up, &mut arena).unwrap());
    arena.sweep(PointerId(1));
    for o in arena.take_outcomes() {
        tap_events.extend(tap.on_arena_outcome(o));
        dt_events.extend(dt.on_arena_outcome(o));
    }
    assert!(tap_events.is_empty(), "Tap must wait while DoubleTap holds arena");
    assert!(arena.is_held(PointerId(1)));

    // Before timeout: still waiting
    dt.tick(200_000_000, &mut arena);
    assert!(arena.pending_outcomes().is_empty());

    // At timeout (50ms + 300ms = 350ms): DoubleTap rejects & releases -> Tap wins!
    dt.tick(350_000_000, &mut arena);
    for o in arena.take_outcomes() {
        tap_events.extend(tap.on_arena_outcome(o));
        dt_events.extend(dt.on_arena_outcome(o));
    }

    assert!(dt_events.is_empty());
    assert_eq!(
        tap_events,
        vec![
            TapEvent::Down {
                pointer: PointerId(1),
                position: [50.0, 50.0]
            },
            TapEvent::Up {
                pointer: PointerId(1),
                position: [51.0, 50.0]
            },
            TapEvent::Tap {
                pointer: PointerId(1),
                position: [51.0, 50.0]
            },
        ]
    );
}

#[test]
fn double_tap_vs_tap_second_tap_wins_double_tap_and_suppresses_tap() {
    let mut arena = GestureArenaManager::new();
    let tap_id = arena.register_recognizer();
    let dt_id = arena.register_recognizer();

    let mut tap = TapRecognizer::new(tap_id, TapConfig::default()).unwrap();
    let mut dt = DoubleTapRecognizer::new(dt_id, DoubleTapConfig::default()).unwrap();

    let mut tap_events = Vec::new();
    let mut dt_events = Vec::new();

    // Tap 1 Down + Up
    let d1 = sample(1, PointerEventKind::Down, [100.0, 100.0], 0);
    tap_events.extend(tap.handle_pointer(d1, &mut arena).unwrap());
    dt_events.extend(dt.handle_pointer(d1, &mut arena).unwrap());
    arena.close(PointerId(1));
    for o in arena.take_outcomes() {
        tap_events.extend(tap.on_arena_outcome(o));
        dt_events.extend(dt.on_arena_outcome(o));
    }

    let u1 = sample(1, PointerEventKind::Up, [100.0, 100.0], 40_000_000);
    tap_events.extend(tap.handle_pointer(u1, &mut arena).unwrap());
    dt_events.extend(dt.handle_pointer(u1, &mut arena).unwrap());
    arena.sweep(PointerId(1));
    for o in arena.take_outcomes() {
        tap_events.extend(tap.on_arena_outcome(o));
        dt_events.extend(dt.on_arena_outcome(o));
    }

    // Tap 2 Down (at 140ms, within 300ms timeout and within slop)
    let d2 = sample(2, PointerEventKind::Down, [104.0, 99.0], 140_000_000);
    tap_events.extend(tap.handle_pointer(d2, &mut arena).unwrap());
    dt_events.extend(dt.handle_pointer(d2, &mut arena).unwrap());
    arena.close(PointerId(2));
    for o in arena.take_outcomes() {
        tap_events.extend(tap.on_arena_outcome(o));
        dt_events.extend(dt.on_arena_outcome(o));
    }

    // Tap 2 Up -> DoubleTap fires, Tap never fires!
    let u2 = sample(2, PointerEventKind::Up, [104.0, 99.0], 190_000_000);
    tap_events.extend(tap.handle_pointer(u2, &mut arena).unwrap());
    dt_events.extend(dt.handle_pointer(u2, &mut arena).unwrap());
    arena.sweep(PointerId(2));
    for o in arena.take_outcomes() {
        tap_events.extend(tap.on_arena_outcome(o));
        dt_events.extend(dt.on_arena_outcome(o));
    }

    assert!(tap_events.is_empty(), "Tap must NOT fire on double-tap");
    assert_eq!(
        dt_events,
        vec![DoubleTapEvent::DoubleTap {
            position: [104.0, 99.0]
        }]
    );
}

// ===========================================================================
// 6. LongPress vs Tap (explicit tick, zero threads/timers)
// ===========================================================================

#[test]
fn long_press_beats_tap_on_explicit_tick() {
    let mut arena = GestureArenaManager::new();
    let tap_id = arena.register_recognizer();
    let lp_id = arena.register_recognizer();

    let mut tap = TapRecognizer::new(tap_id, TapConfig::default()).unwrap();
    let mut lp = LongPressRecognizer::new(
        lp_id,
        LongPressConfig {
            hold_duration_ns: 400_000_000,
            max_slop: 15.0,
        },
    )
    .unwrap();

    let mut tap_events = Vec::new();
    let mut lp_events = Vec::new();

    let down = sample(1, PointerEventKind::Down, [20.0, 30.0], 10_000_000);
    tap_events.extend(tap.handle_pointer(down, &mut arena).unwrap());
    lp_events.extend(lp.handle_pointer(down, &mut arena).unwrap());
    arena.close(PointerId(1));

    assert_eq!(lp.next_deadline_ns(), Some(410_000_000));

    // Tick before deadline -> nothing yet
    lp_events.extend(lp.tick(300_000_000, &mut arena));
    assert!(lp_events.is_empty());

    // Tick at deadline -> LongPress claims arena, Tap loses!
    lp_events.extend(lp.tick(410_000_000, &mut arena));
    for o in arena.take_outcomes() {
        tap_events.extend(tap.on_arena_outcome(o));
        lp_events.extend(lp.on_arena_outcome(o));
    }
    assert_eq!(
        lp_events,
        vec![LongPressEvent::Start {
            pointer: PointerId(1),
            position: [20.0, 30.0]
        }]
    );

    // Drag while holding long press -> MoveUpdate, then Up -> End.
    let mv = sample(1, PointerEventKind::Move, [35.0, 40.0], 450_000_000);
    tap_events.extend(tap.handle_pointer(mv, &mut arena).unwrap());
    lp_events.extend(lp.handle_pointer(mv, &mut arena).unwrap());

    let up = sample(1, PointerEventKind::Up, [35.0, 40.0], 500_000_000);
    tap_events.extend(tap.handle_pointer(up, &mut arena).unwrap());
    lp_events.extend(lp.handle_pointer(up, &mut arena).unwrap());

    assert!(tap_events.is_empty());
    assert_eq!(
        lp_events,
        vec![
            LongPressEvent::Start {
                pointer: PointerId(1),
                position: [20.0, 30.0]
            },
            LongPressEvent::MoveUpdate {
                pointer: PointerId(1),
                position: [35.0, 40.0],
                offset_from_origin: [15.0, 10.0]
            },
            LongPressEvent::End {
                pointer: PointerId(1),
                position: [35.0, 40.0]
            },
        ]
    );
}

// ===========================================================================
// 7. HorizontalDrag vs VerticalDrag Arena Competition
// ===========================================================================

#[test]
fn horizontal_drag_vs_vertical_drag_competition_and_velocity() {
    let mut arena = GestureArenaManager::new();
    let h_id = arena.register_recognizer();
    let v_id = arena.register_recognizer();

    let mut h_drag = DragRecognizer::new(h_id, DragConfig::horizontal(18.0)).unwrap();
    let mut v_drag = DragRecognizer::new(v_id, DragConfig::vertical(18.0)).unwrap();

    let mut h_events = Vec::new();
    let mut v_events = Vec::new();

    // Pointer moves horizontally at 1000 dp/s (10 dp per 10 ms) with slight vertical jitter.
    let dt_ns = 10_000_000_u64;
    let down = sample(1, PointerEventKind::Down, [100.0, 100.0], 0);
    h_events.extend(h_drag.handle_pointer(down, &mut arena).unwrap());
    v_events.extend(v_drag.handle_pointer(down, &mut arena).unwrap());
    arena.close(PointerId(1));

    for step in 1..=6_u64 {
        let mv = sample(
            1,
            PointerEventKind::Move,
            [100.0 + step as f32 * 10.0, 100.0 + (step % 2) as f32],
            step * dt_ns,
        );
        h_events.extend(h_drag.handle_pointer(mv, &mut arena).unwrap());
        v_events.extend(v_drag.handle_pointer(mv, &mut arena).unwrap());
        for o in arena.take_outcomes() {
            h_events.extend(h_drag.on_arena_outcome(o));
            v_events.extend(v_drag.on_arena_outcome(o));
        }
    }

    let up = sample(1, PointerEventKind::Up, [170.0, 100.0], 7 * dt_ns);
    h_events.extend(h_drag.handle_pointer(up, &mut arena).unwrap());
    v_events.extend(v_drag.handle_pointer(up, &mut arena).unwrap());
    arena.sweep(PointerId(1));

    assert!(v_events.is_empty(), "VerticalDrag must lose to HorizontalDrag");
    assert!(matches!(h_events.first(), Some(DragEvent::Start { .. })));

    match h_events.last().expect("DragEvent::End") {
        DragEvent::End { velocity, .. } => {
            assert!(
                (velocity[0] - 1000.0).abs() < 2.0,
                "expected vx ~1000 dp/s, got {}",
                velocity[0]
            );
            assert_eq!(velocity[1], 0.0, "horizontal drag velocity y must be masked to 0");
        }
        other => panic!("expected DragEvent::End, got {other:?}"),
    }
}

// ===========================================================================
// 8. ScaleRecognizer 2-Finger Pinch, Rotate, and Focal Translation
// ===========================================================================

#[test]
fn scale_recognizer_two_finger_pinch_rotate_and_focal_delta() {
    let mut arena = GestureArenaManager::new();
    let scale_id = arena.register_recognizer();
    let mut scale = ScaleRecognizer::new(
        scale_id,
        ScaleConfig {
            touch_slop: 10.0,
            rotation_slop: 0.05,
            min_pointers: 2,
        },
    )
    .unwrap();

    let mut events = Vec::new();
    let send = |scale: &mut ScaleRecognizer,
                arena: &mut GestureArenaManager,
                events: &mut Vec<ScaleEvent>,
                s: PointerSample,
                close: bool,
                sweep: bool| {
        events.extend(scale.handle_pointer(s, arena).unwrap());
        if close {
            arena.close(s.pointer);
        }
        if sweep {
            arena.sweep(s.pointer);
        }
        for o in arena.take_outcomes() {
            events.extend(scale.on_arena_outcome(o));
        }
    };

    // Two fingers down at [100, 100] and [200, 100]: focal = [150, 100], span = 50, angle = 0.
    send(&mut scale, &mut arena, &mut events, sample(1, PointerEventKind::Down, [100.0, 100.0], 0), true, false);
    send(&mut scale, &mut arena, &mut events, sample(2, PointerEventKind::Down, [200.0, 100.0], 1_000), true, false);

    // Pinch out to 2x span: [50, 100] and [250, 100] -> focal = [150, 100], span = 100, scale = 2.0.
    send(&mut scale, &mut arena, &mut events, sample(1, PointerEventKind::Move, [50.0, 100.0], 16_000_000), false, false);
    send(&mut scale, &mut arena, &mut events, sample(2, PointerEventKind::Move, [250.0, 100.0], 16_000_000), false, false);

    let last = *events.last().expect("scale update after pinch");
    match last {
        ScaleEvent::Update {
            focal_point,
            scale: s,
            rotation,
            pointer_count,
            ..
        } => {
            assert_eq!(pointer_count, 2);
            assert!((focal_point[0] - 150.0).abs() < 1e-4);
            assert!((focal_point[1] - 100.0).abs() < 1e-4);
            assert!((s - 2.0).abs() < 1e-4, "expected 2.0x scale, got {s}");
            assert!(rotation.abs() < 1e-4, "expected 0 rotation, got {rotation}");
        }
        other => panic!("expected ScaleEvent::Update, got {other:?}"),
    }

    // Rotate 90 degrees CCW around focal [150, 100]: [150, 0] and [150, 200] (span stays 100 -> scale 2.0).
    send(&mut scale, &mut arena, &mut events, sample(1, PointerEventKind::Move, [150.0, 0.0], 32_000_000), false, false);
    send(&mut scale, &mut arena, &mut events, sample(2, PointerEventKind::Move, [150.0, 200.0], 32_000_000), false, false);

    match *events.last().expect("scale update after rotate") {
        ScaleEvent::Update {
            focal_point,
            scale: s,
            rotation,
            ..
        } => {
            assert!((focal_point[0] - 150.0).abs() < 1e-4);
            assert!((focal_point[1] - 100.0).abs() < 1e-4);
            assert!((s - 2.0).abs() < 1e-4);
            assert!(
                (rotation - FRAC_PI_2).abs() < 1e-4,
                "expected +PI/2 rotation, got {rotation}"
            );
        }
        other => panic!("expected ScaleEvent::Update, got {other:?}"),
    }

    // Translate both fingers by [+20, -10]: focal moves to [170, 90].
    let before_count = events.len();
    send(&mut scale, &mut arena, &mut events, sample(1, PointerEventKind::Move, [170.0, -10.0], 48_000_000), false, false);
    send(&mut scale, &mut arena, &mut events, sample(2, PointerEventKind::Move, [170.0, 190.0], 48_000_000), false, false);

    let total_focal_delta = events[before_count..].iter().fold([0.0_f32, 0.0_f32], |acc, ev| {
        if let ScaleEvent::Update { focal_delta, .. } = ev {
            [acc[0] + focal_delta[0], acc[1] + focal_delta[1]]
        } else {
            acc
        }
    });
    assert!((total_focal_delta[0] - 20.0).abs() < 1e-4);
    assert!((total_focal_delta[1] - (-10.0)).abs() < 1e-4);

    // Lift one finger -> ScaleEvent::End.
    send(&mut scale, &mut arena, &mut events, sample(2, PointerEventKind::Up, [170.0, 190.0], 64_000_000), false, true);
    assert!(matches!(
        events.last(),
        Some(ScaleEvent::End {
            pointer_count: 1,
            ..
        })
    ));
}

// ===========================================================================
// 9. TapAndDragRecognizer & Introspection Helpers
// ===========================================================================

#[test]
fn tap_and_drag_consecutive_taps_and_timeout_or_distance_reset() {
    let mut arena = GestureArenaManager::new();
    let id = arena.register_recognizer();
    let mut rec = TapAndDragRecognizer::new(
        id,
        TapAndDragConfig {
            drag_start_slop: 18.0,
            consecutive_tap_timeout_ns: 380_000_000,
            max_consecutive_tap_slop: 8.0,
            velocity_config: VelocityTrackerConfig::default(),
        },
    )
    .unwrap();

    assert!(!rec.is_tracking());
    assert_eq!(rec.consecutive_tap_count(), 0);

    let tap_once = |rec: &mut TapAndDragRecognizer,
                    arena: &mut GestureArenaManager,
                    pointer: u32,
                    pos: [f32; 2],
                    down_ns: u64,
                    up_ns: u64|
     -> Vec<TapAndDragEvent> {
        let mut evs = Vec::new();
        evs.extend(
            rec.handle_pointer(sample(pointer, PointerEventKind::Down, pos, down_ns), arena)
                .unwrap(),
        );
        assert!(rec.is_tracking());
        arena.close(PointerId(pointer));
        for o in arena.take_outcomes() {
            evs.extend(rec.on_arena_outcome(o));
        }
        evs.extend(
            rec.handle_pointer(sample(pointer, PointerEventKind::Up, pos, up_ns), arena)
                .unwrap(),
        );
        arena.sweep(PointerId(pointer));
        for o in arena.take_outcomes() {
            evs.extend(rec.on_arena_outcome(o));
        }
        assert!(!rec.is_tracking());
        evs
    };

    // Tap 1 -> consecutive_tap_count == 1 (exact TapDown + TapUp, no duplicates).
    let ev1 = tap_once(&mut rec, &mut arena, 1, [100.0, 100.0], 0, 40_000_000);
    assert_eq!(rec.consecutive_tap_count(), 1);
    assert_eq!(
        ev1,
        vec![
            TapAndDragEvent::TapDown {
                pointer: PointerId(1),
                position: [100.0, 100.0],
                consecutive_tap_count: 1,
            },
            TapAndDragEvent::TapUp {
                pointer: PointerId(1),
                position: [100.0, 100.0],
                consecutive_tap_count: 1,
            },
        ]
    );

    // Tap 2 within timeout (150ms after up) and within 8px slop -> count == 2.
    let ev2 = tap_once(&mut rec, &mut arena, 2, [103.0, 102.0], 190_000_000, 230_000_000);
    assert_eq!(rec.consecutive_tap_count(), 2);
    assert_eq!(
        ev2,
        vec![
            TapAndDragEvent::TapDown {
                pointer: PointerId(2),
                position: [103.0, 102.0],
                consecutive_tap_count: 2,
            },
            TapAndDragEvent::TapUp {
                pointer: PointerId(2),
                position: [103.0, 102.0],
                consecutive_tap_count: 2,
            },
        ]
    );

    // Tap 3 within timeout and within 8px slop -> count == 3.
    let ev3 = tap_once(&mut rec, &mut arena, 3, [101.0, 100.0], 350_000_000, 390_000_000);
    assert_eq!(rec.consecutive_tap_count(), 3);
    assert_eq!(
        ev3,
        vec![
            TapAndDragEvent::TapDown {
                pointer: PointerId(3),
                position: [101.0, 100.0],
                consecutive_tap_count: 3,
            },
            TapAndDragEvent::TapUp {
                pointer: PointerId(3),
                position: [101.0, 100.0],
                consecutive_tap_count: 3,
            },
        ]
    );

    // Tap 4 after timeout (> 380ms after up 390ms -> at 800ms) -> resets to 1.
    let ev4 = tap_once(&mut rec, &mut arena, 4, [101.0, 100.0], 800_000_000, 840_000_000);
    assert_eq!(rec.consecutive_tap_count(), 1);
    assert_eq!(
        ev4,
        vec![
            TapAndDragEvent::TapDown {
                pointer: PointerId(4),
                position: [101.0, 100.0],
                consecutive_tap_count: 1,
            },
            TapAndDragEvent::TapUp {
                pointer: PointerId(4),
                position: [101.0, 100.0],
                consecutive_tap_count: 1,
            },
        ]
    );

    // Tap 5 within timeout, but beyond max_consecutive_tap_slop (distance 20 > 8) -> resets to 1.
    let ev5 = tap_once(&mut rec, &mut arena, 5, [121.0, 100.0], 950_000_000, 990_000_000);
    assert_eq!(rec.consecutive_tap_count(), 1);
    assert_eq!(
        ev5,
        vec![
            TapAndDragEvent::TapDown {
                pointer: PointerId(5),
                position: [121.0, 100.0],
                consecutive_tap_count: 1,
            },
            TapAndDragEvent::TapUp {
                pointer: PointerId(5),
                position: [121.0, 100.0],
                consecutive_tap_count: 1,
            },
        ]
    );

    rec.reset();
    assert_eq!(rec.consecutive_tap_count(), 0);
    assert!(!rec.is_tracking());
}

#[test]
fn tap_and_drag_desktop_immediate_mouse_drag_and_double_tap_drag() {
    let mut arena = GestureArenaManager::new();
    let id = arena.register_recognizer();
    let mut rec = TapAndDragRecognizer::new(
        id,
        TapAndDragConfig {
            drag_start_slop: 0.0,
            consecutive_tap_timeout_ns: 380_000_000,
            max_consecutive_tap_slop: 8.0,
            velocity_config: VelocityTrackerConfig::default(),
        },
    )
    .unwrap();

    // 1. Immediate desktop drag on 1st click (tiny 0.5px move triggers DragStart + DragUpdate).
    let mut ev1 = Vec::new();
    ev1.extend(
        rec.handle_pointer(sample(1, PointerEventKind::Down, [50.0, 50.0], 0), &mut arena)
            .unwrap(),
    );
    arena.close(PointerId(1));
    for o in arena.take_outcomes() {
        ev1.extend(rec.on_arena_outcome(o));
    }
    // Zero-distance move should NOT start drag.
    ev1.extend(
        rec.handle_pointer(
            sample(1, PointerEventKind::Move, [50.0, 50.0], 5_000_000),
            &mut arena,
        )
        .unwrap(),
    );
    assert_eq!(
        ev1,
        vec![TapAndDragEvent::TapDown {
            pointer: PointerId(1),
            position: [50.0, 50.0],
            consecutive_tap_count: 1,
        }]
    );

    // Tiny non-zero move immediately transitions to dragging.
    ev1.extend(
        rec.handle_pointer(
            sample(1, PointerEventKind::Move, [50.5, 50.0], 10_000_000),
            &mut arena,
        )
        .unwrap(),
    );
    ev1.extend(
        rec.handle_pointer(
            sample(1, PointerEventKind::Move, [60.5, 50.0], 20_000_000),
            &mut arena,
        )
        .unwrap(),
    );
    ev1.extend(
        rec.handle_pointer(
            sample(1, PointerEventKind::Up, [70.5, 50.0], 30_000_000),
            &mut arena,
        )
        .unwrap(),
    );
    arena.sweep(PointerId(1));
    assert!(!rec.is_tracking());

    assert_eq!(ev1.len(), 5);
    assert_eq!(
        ev1[1],
        TapAndDragEvent::DragStart {
            pointer: PointerId(1),
            position: [50.0, 50.0],
            consecutive_tap_count: 1,
        }
    );
    assert_eq!(
        ev1[2],
        TapAndDragEvent::DragUpdate {
            pointer: PointerId(1),
            position: [50.5, 50.0],
            delta: [0.5, 0.0],
            consecutive_tap_count: 1,
        }
    );
    assert_eq!(
        ev1[3],
        TapAndDragEvent::DragUpdate {
            pointer: PointerId(1),
            position: [60.5, 50.0],
            delta: [10.0, 0.0],
            consecutive_tap_count: 1,
        }
    );
    match ev1[4] {
        TapAndDragEvent::DragEnd {
            pointer,
            position,
            velocity,
            consecutive_tap_count,
        } => {
            assert_eq!(pointer, PointerId(1));
            assert_eq!(position, [70.5, 50.0]);
            assert_eq!(consecutive_tap_count, 1);
            assert!(velocity[0] > 500.0, "expected positive horizontal velocity, got {velocity:?}");
        }
        other => panic!("expected DragEnd, got {other:?}"),
    }

    // 2. Double-tap-drag (click 1 tap -> click 2 down + drag -> consecutive_tap_count == 2).
    let mut ev2 = Vec::new();
    // Click 1 (after prior drag, count resets to 1).
    ev2.extend(
        rec.handle_pointer(
            sample(2, PointerEventKind::Down, [100.0, 100.0], 100_000_000),
            &mut arena,
        )
        .unwrap(),
    );
    arena.close(PointerId(2));
    for o in arena.take_outcomes() {
        ev2.extend(rec.on_arena_outcome(o));
    }
    ev2.extend(
        rec.handle_pointer(
            sample(2, PointerEventKind::Up, [100.0, 100.0], 130_000_000),
            &mut arena,
        )
        .unwrap(),
    );
    arena.sweep(PointerId(2));
    assert_eq!(rec.consecutive_tap_count(), 1);

    // Click 2 within timeout & slop -> down + immediate drag with count == 2!
    let mut ev3 = Vec::new();
    ev3.extend(
        rec.handle_pointer(
            sample(3, PointerEventKind::Down, [101.0, 100.0], 220_000_000),
            &mut arena,
        )
        .unwrap(),
    );
    arena.close(PointerId(3));
    for o in arena.take_outcomes() {
        ev3.extend(rec.on_arena_outcome(o));
    }
    ev3.extend(
        rec.handle_pointer(
            sample(3, PointerEventKind::Move, [103.0, 100.0], 230_000_000),
            &mut arena,
        )
        .unwrap(),
    );
    ev3.extend(
        rec.handle_pointer(
            sample(3, PointerEventKind::Up, [120.0, 100.0], 250_000_000),
            &mut arena,
        )
        .unwrap(),
    );
    arena.sweep(PointerId(3));

    assert_eq!(ev3[0], TapAndDragEvent::TapDown {
        pointer: PointerId(3),
        position: [101.0, 100.0],
        consecutive_tap_count: 2,
    });
    assert_eq!(ev3[1], TapAndDragEvent::DragStart {
        pointer: PointerId(3),
        position: [101.0, 100.0],
        consecutive_tap_count: 2,
    });
    assert_eq!(ev3[2], TapAndDragEvent::DragUpdate {
        pointer: PointerId(3),
        position: [103.0, 100.0],
        delta: [2.0, 0.0],
        consecutive_tap_count: 2,
    });
    assert!(matches!(
        ev3[3],
        TapAndDragEvent::DragEnd {
            pointer: PointerId(3),
            position: [120.0, 100.0],
            consecutive_tap_count: 2,
            ..
        }
    ));
}

#[test]
fn tap_and_drag_vs_long_press_arena_competition_and_introspection() {
    let mut arena = GestureArenaManager::new();
    let td_id = arena.register_recognizer();
    let lp_id = arena.register_recognizer();

    let mut td = TapAndDragRecognizer::new(
        td_id,
        TapAndDragConfig {
            drag_start_slop: 12.0,
            consecutive_tap_timeout_ns: 380_000_000,
            max_consecutive_tap_slop: 20.0,
            velocity_config: VelocityTrackerConfig::default(),
        },
    )
    .unwrap();
    let mut lp = LongPressRecognizer::new(
        lp_id,
        LongPressConfig {
            hold_duration_ns: 400_000_000,
            max_slop: 15.0,
        },
    )
    .unwrap();

    // Case 1: Holding still -> LongPress wins, TapAndDrag loses (no Cancel emitted since TapDown not emitted).
    let mut td_events = Vec::new();
    let mut lp_events = Vec::new();

    let d1 = sample(1, PointerEventKind::Down, [40.0, 40.0], 0);
    td_events.extend(td.handle_pointer(d1, &mut arena).unwrap());
    lp_events.extend(lp.handle_pointer(d1, &mut arena).unwrap());
    arena.close(PointerId(1));
    for o in arena.take_outcomes() {
        td_events.extend(td.on_arena_outcome(o));
        lp_events.extend(lp.on_arena_outcome(o));
    }

    assert!(td.is_tracking());
    assert!(lp.is_pending());
    assert!(!lp.is_active());

    lp_events.extend(lp.tick(400_000_000, &mut arena));
    for o in arena.take_outcomes() {
        td_events.extend(td.on_arena_outcome(o));
        lp_events.extend(lp.on_arena_outcome(o));
    }

    assert!(!td.is_tracking());
    assert!(td_events.is_empty(), "TapAndDrag must not emit Cancel when losing before TapDown/DragStart");
    assert!(!lp.is_pending());
    assert!(lp.is_active());
    assert_eq!(
        lp_events,
        vec![LongPressEvent::Start {
            pointer: PointerId(1),
            position: [40.0, 40.0],
        }]
    );

    let u1 = sample(1, PointerEventKind::Up, [40.0, 40.0], 450_000_000);
    lp_events.extend(lp.handle_pointer(u1, &mut arena).unwrap());
    assert!(!lp.is_active());

    // Case 2: Dragging past slop before hold deadline -> TapAndDrag wins, LongPress loses!
    td_events.clear();
    lp_events.clear();

    let d2 = sample(2, PointerEventKind::Down, [100.0, 100.0], 500_000_000);
    td_events.extend(td.handle_pointer(d2, &mut arena).unwrap());
    lp_events.extend(lp.handle_pointer(d2, &mut arena).unwrap());
    arena.close(PointerId(2));
    for o in arena.take_outcomes() {
        td_events.extend(td.on_arena_outcome(o));
        lp_events.extend(lp.on_arena_outcome(o));
    }
    assert!(td.is_tracking());
    assert!(lp.is_pending());

    // Move 13px (> drag_start_slop 12px, <= lp max_slop 15px) -> TapAndDrag accepts arena!
    let m2 = sample(2, PointerEventKind::Move, [113.0, 100.0], 520_000_000);
    td_events.extend(td.handle_pointer(m2, &mut arena).unwrap());
    lp_events.extend(lp.handle_pointer(m2, &mut arena).unwrap());
    for o in arena.take_outcomes() {
        td_events.extend(td.on_arena_outcome(o));
        lp_events.extend(lp.on_arena_outcome(o));
    }

    assert!(!lp.is_pending() && !lp.is_active());
    assert!(lp_events.is_empty());
    assert_eq!(
        td_events,
        vec![
            TapAndDragEvent::DragStart {
                pointer: PointerId(2),
                position: [100.0, 100.0],
                consecutive_tap_count: 1,
            },
            TapAndDragEvent::DragUpdate {
                pointer: PointerId(2),
                position: [113.0, 100.0],
                delta: [13.0, 0.0],
                consecutive_tap_count: 1,
            },
        ]
    );

    let u2 = sample(2, PointerEventKind::Up, [120.0, 100.0], 540_000_000);
    td_events.extend(td.handle_pointer(u2, &mut arena).unwrap());
    assert!(matches!(
        td_events.last(),
        Some(TapAndDragEvent::DragEnd {
            pointer: PointerId(2),
            position: [120.0, 100.0],
            consecutive_tap_count: 1,
            ..
        })
    ));
    assert!(!td.is_tracking());

    // Case 3: Quick tap before hold deadline -> TapAndDrag resolves Accepted on Up and emits [TapDown, TapUp] once.
    td_events.clear();
    lp_events.clear();
    let d3 = sample(3, PointerEventKind::Down, [200.0, 200.0], 1_000_000_000);
    td_events.extend(td.handle_pointer(d3, &mut arena).unwrap());
    lp_events.extend(lp.handle_pointer(d3, &mut arena).unwrap());
    arena.close(PointerId(3));
    for o in arena.take_outcomes() {
        td_events.extend(td.on_arena_outcome(o));
        lp_events.extend(lp.on_arena_outcome(o));
    }

    let u3 = sample(3, PointerEventKind::Up, [200.0, 200.0], 1_050_000_000);
    td_events.extend(td.handle_pointer(u3, &mut arena).unwrap());
    lp_events.extend(lp.handle_pointer(u3, &mut arena).unwrap());
    arena.sweep(PointerId(3));
    for o in arena.take_outcomes() {
        td_events.extend(td.on_arena_outcome(o));
        lp_events.extend(lp.on_arena_outcome(o));
    }
    assert!(lp_events.is_empty());
    assert_eq!(
        td_events,
        vec![
            TapAndDragEvent::TapDown {
                pointer: PointerId(3),
                position: [200.0, 200.0],
                consecutive_tap_count: 1,
            },
            TapAndDragEvent::TapUp {
                pointer: PointerId(3),
                position: [200.0, 200.0],
                consecutive_tap_count: 1,
            },
        ]
    );

    // Case 4: DoubleTapRecognizer::is_waiting_second_tap & next_deadline_ns introspection.
    let dt_id = arena.register_recognizer();
    let mut dt = DoubleTapRecognizer::new(dt_id, DoubleTapConfig::default()).unwrap();
    assert!(!dt.is_waiting_second_tap());
    assert_eq!(dt.next_deadline_ns(), None);

    dt.handle_pointer(sample(4, PointerEventKind::Down, [10.0, 10.0], 2_000_000_000), &mut arena)
        .unwrap();
    arena.close(PointerId(4));
    for o in arena.take_outcomes() {
        dt.on_arena_outcome(o);
    }
    assert!(!dt.is_waiting_second_tap());

    dt.handle_pointer(sample(4, PointerEventKind::Up, [10.0, 10.0], 2_040_000_000), &mut arena)
        .unwrap();
    arena.sweep(PointerId(4));
    assert!(dt.is_waiting_second_tap());
    assert_eq!(dt.next_deadline_ns(), Some(2_340_000_000));

    dt.tick(2_340_000_000, &mut arena);
    assert!(!dt.is_waiting_second_tap());
    assert_eq!(dt.next_deadline_ns(), None);
}
