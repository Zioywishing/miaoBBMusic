use lim_scroll::{
    OverscrollBehavior, ScrollAxes, ScrollConfig, ScrollDelta, ScrollError, ScrollPhysics,
    ScrollState,
};
use lim_ui_core::skia_safe::Size;
use lim_ui_core::taffy::prelude::*;
use lim_ui_core::*;

#[test]
fn test_scroll_clamp_nested_remainder_and_zero_layout_slot_sync() {
    let mut engine = UiEngine::new();
    let vp = ViewportId(1);
    let root = engine
        .create_viewport(
            vp,
            Size::new(200.0, 200.0),
            1.0,
            Style {
                size: lim_ui_core::taffy::Size {
                    width: length(200.0),
                    height: length(200.0),
                },
                ..Default::default()
            },
        )
        .unwrap();
    let scroll_slot = engine.create_slot([0.0_f32, 0.0]);
    let scroller_node = engine
        .create_node(
            vp,
            Style {
                size: lim_ui_core::taffy::Size {
                    width: length(200.0),
                    height: length(200.0),
                },
                ..Default::default()
            },
            VisualSpec {
                clip: ClipScope::Children,
                scroll: Some(scroll_slot),
                ..Default::default()
            },
        )
        .unwrap();
    engine.append_child(root, scroller_node).unwrap();
    engine.prepare_frame(vp).unwrap().commit_frame();
    let stats_before = engine.viewport_stats(vp).unwrap();

    let mut scroll = ScrollState::new(ScrollConfig::default()).unwrap();
    assert!(scroll.is_idle());
    assert!(!scroll.is_dragging());
    assert!(!scroll.is_animating());

    assert!(matches!(
        scroll.set_bounds([-1.0, 100.0], [100.0, 500.0]),
        Err(ScrollError::InvalidBounds(_))
    ));
    assert!(matches!(
        scroll.drag_by([0.0, 10.0], 0.016),
        Err(ScrollError::NotDragging)
    ));
    assert!(matches!(scroll.end_drag(), Err(ScrollError::NotDragging)));

    scroll.set_bounds([200.0, 200.0], [200.0, 500.0]).unwrap();
    assert_eq!(scroll.max_offset(), [0.0, 300.0]);

    // Wheel past max returns exact unconsumed remainder for outer nested container.
    let (consumed, rem) = scroll.apply_wheel_with_remainder([15.0, 350.0]).unwrap();
    assert_eq!(consumed, [0.0, 300.0]);
    assert_eq!(rem, [15.0, 50.0]);
    assert!(scroll.is_idle());
    assert!(scroll.sync_slot(&mut engine, scroll_slot).unwrap());

    // Zero layout passes, zero plan recompiles.
    engine.prepare_frame(vp).unwrap().commit_frame();
    let stats_after = engine.viewport_stats(vp).unwrap();
    assert_eq!(
        stats_after.total_layout_passes,
        stats_before.total_layout_passes
    );
    assert_eq!(
        stats_after.total_plan_compiles,
        stats_before.total_plan_compiles
    );
    assert_eq!(*engine.get_slot(scroll_slot).unwrap(), [0.0, 300.0]);
}

#[test]
fn test_scroll_config_validation_rejects_invalid_params() {
    assert!(matches!(
        ScrollState::new(ScrollConfig {
            axes: ScrollAxes::Vertical,
            overscroll: OverscrollBehavior::Damped {
                resistance: 0.0,
                stiffness: 200.0,
                damping: 20.0,
            },
            physics: ScrollPhysics::None,
        }),
        Err(ScrollError::InvalidConfig(_))
    ));
    assert!(matches!(
        ScrollState::new(ScrollConfig {
            axes: ScrollAxes::Vertical,
            overscroll: OverscrollBehavior::Damped {
                resistance: 1.5,
                stiffness: 200.0,
                damping: 20.0,
            },
            physics: ScrollPhysics::None,
        }),
        Err(ScrollError::InvalidConfig(_))
    ));
    assert!(matches!(
        ScrollState::new(ScrollConfig {
            axes: ScrollAxes::Vertical,
            overscroll: OverscrollBehavior::Clamp,
            physics: ScrollPhysics::Inertia {
                deceleration: -1.0,
                min_velocity: 5.0,
            },
        }),
        Err(ScrollError::InvalidConfig(_))
    ));
    assert!(matches!(
        ScrollState::new(ScrollConfig {
            axes: ScrollAxes::Vertical,
            overscroll: OverscrollBehavior::Clamp,
            physics: ScrollPhysics::PageSnap {
                page_size: [0.0, 600.0],
                stiffness: 280.0,
                damping: 32.0,
                projection_secs: -0.1,
            },
        }),
        Err(ScrollError::InvalidConfig(_))
    ));
    assert!(matches!(
        ScrollState::new(ScrollConfig {
            axes: ScrollAxes::Vertical,
            overscroll: OverscrollBehavior::Clamp,
            physics: ScrollPhysics::PageSnap {
                page_size: [0.0, 600.0],
                stiffness: 280.0,
                damping: 32.0,
                projection_secs: f32::NAN,
            },
        }),
        Err(ScrollError::InvalidConfig(_))
    ));
}

#[test]
fn test_scroll_damped_overscroll_inertia_and_page_snap_settle_cleanly() {
    let mut scroll = ScrollState::new(ScrollConfig {
        axes: ScrollAxes::Vertical,
        overscroll: OverscrollBehavior::Damped {
            resistance: 0.4,
            stiffness: 260.0,
            damping: 30.0,
        },
        physics: ScrollPhysics::Inertia {
            deceleration: 4.0,
            min_velocity: 5.0,
        },
    })
    .unwrap();
    scroll.set_bounds([300.0, 400.0], [300.0, 1200.0]).unwrap();
    scroll.begin_drag();
    let off = scroll.drag_by([0.0, -100.0], 0.016).unwrap();
    assert!(
        off[1] < 0.0 && off[1] > -50.0,
        "expected resisted overscroll, got {off:?}"
    );
    scroll.end_drag().unwrap();
    assert!(scroll.is_animating());

    let mut steps = 0;
    while scroll.step(1.0 / 120.0).unwrap() {
        steps += 1;
        assert!(steps < 600, "overscroll spring failed to settle");
    }
    assert_eq!(scroll.offset(), [0.0, 0.0]);
    assert_eq!(scroll.velocity(), [0.0, 0.0]);
    assert!(scroll.is_idle());

    let mut snap = ScrollState::new(ScrollConfig {
        axes: ScrollAxes::Vertical,
        overscroll: OverscrollBehavior::Clamp,
        physics: ScrollPhysics::PageSnap {
            page_size: [0.0, 600.0],
            stiffness: 280.0,
            damping: 32.0,
            projection_secs: 0.18,
        },
    })
    .unwrap();
    snap.set_bounds([400.0, 600.0], [400.0, 2400.0]).unwrap();
    snap.begin_drag();
    // Slow deliberate drag ~360dp over 0.36s -> projects past 0.5 page -> snaps cleanly to page 1 (600.0).
    snap.drag_by([0.0, 180.0], 0.18).unwrap();
    snap.drag_by([0.0, 180.0], 0.18).unwrap();
    snap.end_drag().unwrap();
    let mut snap_steps = 0;
    while snap.step(1.0 / 120.0).unwrap() {
        snap_steps += 1;
        assert!(snap_steps < 600, "page snap failed to settle");
    }
    assert!(
        (snap.offset()[1] - 600.0).abs() < 1e-2,
        "got {:?}",
        snap.offset()
    );
    assert!(snap.is_idle());

    // Explicit spring animate_to settles cleanly.
    snap.animate_to([0.0, 1800.0], 260.0, 32.0).unwrap();
    let mut anim_steps = 0;
    while snap.step(1.0 / 60.0).unwrap() {
        anim_steps += 1;
        assert!(anim_steps < 400, "animate_to failed to settle");
    }
    assert_eq!(snap.offset(), [0.0, 1800.0]);
    assert!(snap.is_idle());
}

#[test]
fn test_p0_1_set_config_clears_stale_target_velocity_zeros_disabled_and_clamps() {
    // Regression: Horizontal -> animate_to([300, 0]) -> set_config(Vertical) -> step(dt)
    // X MUST stay 0.0 and stale target MUST NOT drive X.
    let mut scroll = ScrollState::new(ScrollConfig {
        axes: ScrollAxes::Horizontal,
        overscroll: OverscrollBehavior::Clamp,
        physics: ScrollPhysics::None,
    })
    .unwrap();
    scroll.set_bounds([200.0, 200.0], [1000.0, 1000.0]).unwrap();
    scroll.animate_to([300.0, 0.0], 260.0, 30.0).unwrap();
    assert!(scroll.is_animating());
    scroll.step(0.05).unwrap();
    assert!(scroll.offset()[0] > 0.0);

    scroll
        .set_config(ScrollConfig {
            axes: ScrollAxes::Vertical,
            overscroll: OverscrollBehavior::Clamp,
            physics: ScrollPhysics::None,
        })
        .unwrap();
    assert_eq!(scroll.offset(), [0.0, 0.0]);
    assert_eq!(scroll.velocity(), [0.0, 0.0]);
    assert!(scroll.is_idle());
    assert!(!scroll.step(0.05).unwrap());
    assert_eq!(scroll.offset(), [0.0, 0.0]);

    // Switching from Damped (currently overscrolled) to Clamp enforces Clamp immediately.
    let mut damped = ScrollState::new(ScrollConfig {
        axes: ScrollAxes::Vertical,
        overscroll: OverscrollBehavior::Damped {
            resistance: 0.5,
            stiffness: 200.0,
            damping: 25.0,
        },
        physics: ScrollPhysics::Inertia {
            deceleration: 3.0,
            min_velocity: 5.0,
        },
    })
    .unwrap();
    damped.set_bounds([200.0, 200.0], [200.0, 600.0]).unwrap();
    damped.begin_drag();
    damped.drag_by([0.0, -40.0], 0.016).unwrap();
    assert_eq!(damped.offset(), [0.0, -20.0]);
    damped.end_drag().unwrap();
    assert!(damped.is_animating());

    damped
        .set_config(ScrollConfig {
            axes: ScrollAxes::Vertical,
            overscroll: OverscrollBehavior::Clamp,
            physics: ScrollPhysics::None,
        })
        .unwrap();
    assert_eq!(damped.offset(), [0.0, 0.0]);
    assert_eq!(damped.velocity(), [0.0, 0.0]);
    assert!(damped.is_idle());
    assert!(!damped.step(0.016).unwrap());

    // Invalid set_config is failure-atomic.
    let before_cfg = damped.config();
    assert!(matches!(
        damped.set_config(ScrollConfig {
            axes: ScrollAxes::Horizontal,
            overscroll: OverscrollBehavior::Clamp,
            physics: ScrollPhysics::Inertia {
                deceleration: 0.0,
                min_velocity: 1.0,
            },
        }),
        Err(ScrollError::InvalidConfig(_))
    ));
    assert_eq!(damped.config(), before_cfg);
}

#[test]
fn test_p0_2_driven_underdamped_spring_never_overshoots_in_clamp_mode() {
    let mut scroll = ScrollState::new(ScrollConfig {
        axes: ScrollAxes::Vertical,
        overscroll: OverscrollBehavior::Clamp,
        physics: ScrollPhysics::None,
    })
    .unwrap();
    scroll.set_bounds([200.0, 200.0], [200.0, 500.0]).unwrap();
    assert_eq!(scroll.max_offset(), [0.0, 300.0]);

    // Heavily underdamped spring: omega0 = 20, gamma = 2, zeta = 0.1.
    // Unconstrained would overshoot to ~518dp.
    scroll.animate_to([999.0, 300.0], 400.0, 4.0).unwrap();
    for _ in 0..300 {
        let active = scroll.step(1.0 / 120.0).unwrap();
        let off = scroll.offset();
        assert_eq!(off[0], 0.0, "disabled X axis must remain 0.0");
        assert!(
            (0.0..=300.0).contains(&off[1]),
            "Clamp mode overshot max_offset: {}",
            off[1]
        );
        if !active {
            break;
        }
    }
    assert_eq!(scroll.offset(), [0.0, 300.0]);
    assert!(scroll.is_idle());

    // Also test underdamped spring targeting 0.0 from 300.0 never drops below 0.0.
    scroll.animate_to([0.0, 0.0], 400.0, 4.0).unwrap();
    for _ in 0..300 {
        let active = scroll.step(1.0 / 120.0).unwrap();
        let off = scroll.offset();
        assert_eq!(off[0], 0.0);
        assert!(
            (0.0..=300.0).contains(&off[1]),
            "Clamp mode undershot 0.0: {}",
            off[1]
        );
        if !active {
            break;
        }
    }
    assert_eq!(scroll.offset(), [0.0, 0.0]);
    assert!(scroll.is_idle());

    // Interior target close to boundary (280.0 with max 300.0) also never exceeds 300.0.
    scroll.animate_to([0.0, 280.0], 400.0, 4.0).unwrap();
    for _ in 0..600 {
        let active = scroll.step(1.0 / 120.0).unwrap();
        let off = scroll.offset();
        assert!(
            (0.0..=300.0).contains(&off[1]),
            "Clamp mode overshot near boundary: {}",
            off[1]
        );
        if !active {
            break;
        }
    }
    assert!((scroll.offset()[1] - 280.0).abs() < 0.05);
}

#[test]
fn test_p0_3_drag_by_exact_overscroll_pullback_and_cross_boundary() {
    let mut scroll = ScrollState::new(ScrollConfig {
        axes: ScrollAxes::Vertical,
        overscroll: OverscrollBehavior::Damped {
            resistance: 0.5,
            stiffness: 200.0,
            damping: 25.0,
        },
        physics: ScrollPhysics::None,
    })
    .unwrap();
    scroll.set_bounds([200.0, 200.0], [200.0, 500.0]).unwrap(); // max = [0, 300]

    // Exact Astra regression:
    // cur = 0 -> drag -40 with resistance 0.5 -> cur = -20.0.
    // Drag back +5.0 -> MUST be -15.0 (1:1 recovery, NOT -7.5!).
    scroll.begin_drag();
    let off = scroll.drag_by([0.0, -40.0], 0.016).unwrap();
    assert!((off[1] - (-20.0)).abs() < 1e-5, "expected -20.0, got {off:?}");

    let off = scroll.drag_by([0.0, 5.0], 0.016).unwrap();
    assert!((off[1] - (-15.0)).abs() < 1e-5, "expected -15.0, got {off:?}");

    // Cross-boundary recovery from low overscroll into [0, max]:
    // cur = -15.0, delta = +20.0 -> first +15.0 reaches 0.0, remaining +5.0 moves inside 1:1 -> +5.0.
    let off = scroll.drag_by([0.0, 20.0], 0.016).unwrap();
    assert!((off[1] - 5.0).abs() < 1e-5, "expected 5.0, got {off:?}");

    // Cross-boundary push from inside [0, max] past 0.0:
    // cur = 5.0, delta = -15.0 -> first -5.0 reaches 0.0, remaining -10.0 * 0.5 = -5.0 -> -5.0.
    let off = scroll.drag_by([0.0, -15.0], 0.016).unwrap();
    assert!((off[1] - (-5.0)).abs() < 1e-5, "expected -5.0, got {off:?}");

    // High boundary cross & 1:1 pullback:
    scroll.scroll_to([0.0, 295.0]).unwrap();
    scroll.begin_drag();
    // cur = 295.0, delta = +15.0 -> first +5.0 reaches 300.0, remaining +10.0 * 0.5 = +5.0 -> 305.0.
    let off = scroll.drag_by([0.0, 15.0], 0.016).unwrap();
    assert!((off[1] - 305.0).abs() < 1e-5, "expected 305.0, got {off:?}");
    // Further past high: cur = 305.0, delta = +30.0 -> 305.0 + 30.0 * 0.5 = 320.0.
    let off = scroll.drag_by([0.0, 30.0], 0.016).unwrap();
    assert!((off[1] - 320.0).abs() < 1e-5, "expected 320.0, got {off:?}");
    // Pull back toward high bound: cur = 320.0, delta = -5.0 -> 315.0 (1:1 recovery!).
    let off = scroll.drag_by([0.0, -5.0], 0.016).unwrap();
    assert!((off[1] - 315.0).abs() < 1e-5, "expected 315.0, got {off:?}");
    // Cross back into [0, 300]: cur = 315.0, delta = -20.0 -> 295.0.
    let off = scroll.drag_by([0.0, -20.0], 0.016).unwrap();
    assert!((off[1] - 295.0).abs() < 1e-5, "expected 295.0, got {off:?}");

    // Edge case: max_offset == 0.0 (content smaller than viewport) crossing from low to high in one delta.
    let mut zero_max = ScrollState::new(scroll.config()).unwrap();
    zero_max.set_bounds([200.0, 400.0], [200.0, 200.0]).unwrap();
    assert_eq!(zero_max.max_offset(), [0.0, 0.0]);
    zero_max.begin_drag();
    let off = zero_max.drag_by([0.0, -40.0], 0.016).unwrap();
    assert!((off[1] - (-20.0)).abs() < 1e-5);
    // cur = -20.0, delta = +30.0 -> first 20.0 returns to 0.0, remaining +10.0 * 0.5 = +5.0.
    let off = zero_max.drag_by([0.0, 30.0], 0.016).unwrap();
    assert!((off[1] - 5.0).abs() < 1e-5, "expected +5.0, got {off:?}");
    // cur = +5.0, delta = -15.0 -> first -5.0 returns to 0.0, remaining -10.0 * 0.5 = -5.0.
    let off = zero_max.drag_by([0.0, -15.0], 0.016).unwrap();
    assert!((off[1] - (-5.0)).abs() < 1e-5, "expected -5.0, got {off:?}");
}

#[test]
fn test_p0_4_wheel_cancels_inertia_and_conserves_delta_even_when_overscrolled() {
    let mut scroll = ScrollState::new(ScrollConfig {
        axes: ScrollAxes::Vertical,
        overscroll: OverscrollBehavior::Damped {
            resistance: 0.5,
            stiffness: 200.0,
            damping: 25.0,
        },
        physics: ScrollPhysics::Inertia {
            deceleration: 3.0,
            min_velocity: 5.0,
        },
    })
    .unwrap();
    scroll.set_bounds([200.0, 200.0], [200.0, 600.0]).unwrap(); // max = [0, 400]

    // Start fast inertia fling.
    scroll.begin_drag();
    scroll.drag_by([0.0, 50.0], 0.016).unwrap();
    scroll.end_drag().unwrap();
    assert!(scroll.is_animating());
    assert!(scroll.velocity()[1] > 100.0);

    // Wheel MUST cancel inertia immediately.
    let ScrollDelta {
        consumed,
        remainder,
    } = scroll.apply_delta([12.0, 25.0]).unwrap();
    assert_eq!(consumed, [0.0, 25.0]);
    assert_eq!(remainder, [12.0, 0.0]);
    assert!(scroll.is_idle());
    assert_eq!(scroll.velocity(), [0.0, 0.0]);
    let offset_after_wheel = scroll.offset();
    assert!(!scroll.step(0.1).unwrap());
    assert_eq!(scroll.offset(), offset_after_wheel);

    // Test wheel conservation when ALREADY overscrolled below 0.0:
    let inputs = [
        [10.0_f32, 5.0_f32],
        [-10.0, -5.0],
        [0.0, 0.0],
        [7.5, 500.0],
        [-3.0, -500.0],
    ];
    for input in inputs {
        // Put scroll into low overscroll (-20.0).
        scroll.scroll_to([0.0, 0.0]).unwrap();
        scroll.begin_drag();
        scroll.drag_by([0.0, -40.0], 0.016).unwrap();
        assert!((scroll.offset()[1] - (-20.0)).abs() < 1e-5);

        let (consumed, remainder) = scroll.apply_wheel_with_remainder(input).unwrap();
        assert!(scroll.is_idle());
        assert_eq!(scroll.velocity(), [0.0, 0.0]);
        for axis in 0..2 {
            assert!(
                ((consumed[axis] + remainder[axis]) - input[axis]).abs() < 1e-4,
                "conservation broken for low overscroll input={input:?}, axis={axis}: c={consumed:?}, r={remainder:?}"
            );
            assert!(
                consumed[axis].abs() <= input[axis].abs() + 1e-5,
                "consumed exceeded input for low overscroll input={input:?}, axis={axis}: c={consumed:?}"
            );
            if input[axis] != 0.0 {
                assert!(
                    consumed[axis] * input[axis] >= -1e-6,
                    "consumed opposite sign to input: input={input:?}, c={consumed:?}"
                );
                assert!(
                    remainder[axis] * input[axis] >= -1e-6,
                    "remainder opposite sign to input: input={input:?}, r={remainder:?}"
                );
            }
        }
        assert!(scroll.offset()[1] >= 0.0 && scroll.offset()[1] <= 400.0);
        assert_eq!(scroll.offset()[0], 0.0);
    }

    // Test wheel conservation when ALREADY overscrolled above max (420.0):
    for input in inputs {
        scroll.scroll_to([0.0, 400.0]).unwrap();
        scroll.begin_drag();
        scroll.drag_by([0.0, 40.0], 0.016).unwrap();
        assert!((scroll.offset()[1] - 420.0).abs() < 1e-5);

        let delta = scroll.apply_delta(input).unwrap();
        assert!(scroll.is_idle());
        for axis in 0..2 {
            assert!(
                ((delta.consumed[axis] + delta.remainder[axis]) - input[axis]).abs() < 1e-4,
                "conservation broken for high overscroll input={input:?}, axis={axis}: {delta:?}"
            );
            assert!(
                delta.consumed[axis].abs() <= input[axis].abs() + 1e-5,
                "consumed exceeded input for high overscroll input={input:?}, axis={axis}: {delta:?}"
            );
        }
        assert!(scroll.offset()[1] >= 0.0 && scroll.offset()[1] <= 400.0);
    }
}

#[test]
fn test_p0_5_scroll_to_preempts_drag_set_bounds_clamps_during_drag_and_end_drag_errors() {
    let mut scroll = ScrollState::new(ScrollConfig {
        axes: ScrollAxes::Vertical,
        overscroll: OverscrollBehavior::Clamp,
        physics: ScrollPhysics::Inertia {
            deceleration: 3.0,
            min_velocity: 5.0,
        },
    })
    .unwrap();
    scroll.set_bounds([200.0, 200.0], [200.0, 1000.0]).unwrap(); // max = 800

    // end_drag outside drag MUST return Err(NotDragging).
    assert_eq!(scroll.end_drag(), Err(ScrollError::NotDragging));
    assert_eq!(
        scroll.end_drag_with_velocity([0.0, 100.0]),
        Err(ScrollError::NotDragging)
    );

    // set_bounds during active drag in Clamp mode MUST immediately clamp offset.
    scroll.begin_drag();
    assert!(scroll.is_dragging());
    scroll.drag_by([0.0, 600.0], 0.016).unwrap();
    assert_eq!(scroll.offset(), [0.0, 600.0]);
    scroll.set_bounds([200.0, 200.0], [200.0, 450.0]).unwrap(); // new max = 250
    assert!(scroll.is_dragging());
    assert_eq!(scroll.offset(), [0.0, 250.0]);

    // scroll_to MUST preempt active drag cleanly and transition to Idle.
    let landed = scroll.scroll_to([100.0, 100.0]).unwrap();
    assert_eq!(landed, [0.0, 100.0]);
    assert!(!scroll.is_dragging());
    assert!(scroll.is_idle());
    assert_eq!(scroll.velocity(), [0.0, 0.0]);
    assert_eq!(scroll.end_drag(), Err(ScrollError::NotDragging));
    assert_eq!(scroll.drag_by([0.0, 10.0], 0.016), Err(ScrollError::NotDragging));

    // jump_to also preempts active Driven animation cleanly.
    scroll.animate_to([0.0, 250.0], 200.0, 20.0).unwrap();
    assert!(scroll.is_animating());
    scroll.jump_to([0.0, 50.0]).unwrap();
    assert!(scroll.is_idle());
    assert_eq!(scroll.offset(), [0.0, 50.0]);
    assert_eq!(scroll.velocity(), [0.0, 0.0]);

    // set_bounds clamps active Driven target when content shrinks.
    scroll.animate_to([0.0, 250.0], 200.0, 20.0).unwrap();
    scroll.set_bounds([200.0, 200.0], [200.0, 300.0]).unwrap(); // new max = 100
    assert!(!scroll.step(10.0).unwrap());
    assert_eq!(scroll.offset(), [0.0, 100.0]);
    assert!(scroll.is_idle());

    // cancel() stops Drag, Ballistic, Driven cleanly.
    scroll.begin_drag();
    scroll.drag_by([0.0, -50.0], 0.016).unwrap();
    scroll.end_drag_with_velocity([0.0, 500.0]).unwrap();
    assert!(scroll.is_animating());
    scroll.cancel();
    assert!(scroll.is_idle());
    assert!(!scroll.is_animating());
    assert_eq!(scroll.velocity(), [0.0, 0.0]);
}

#[test]
fn test_p1_analytical_spring_step_size_invariance_all_regimes_and_extreme_dt() {
    // Test all three damping regimes:
    // 1. Underdamped: k = 200, c = 12 (zeta = 12 / (2*sqrt(200)) ≈ 0.424 < 1)
    // 2. Critically damped: k = 225, c = 30 (zeta = 30 / (2*15) = 1.0)
    // 3. Overdamped: k = 100, c = 40 (zeta = 40 / (2*10) = 2.0 > 1)
    let regimes = [
        ("underdamped", 200.0_f32, 12.0_f32),
        ("critically_damped", 225.0_f32, 30.0_f32),
        ("overdamped", 100.0_f32, 40.0_f32),
    ];

    for (name, stiffness, damping) in regimes {
        let mut single = ScrollState::new(ScrollConfig {
            axes: ScrollAxes::Vertical,
            overscroll: OverscrollBehavior::Clamp,
            physics: ScrollPhysics::None,
        })
        .unwrap();
        single.set_bounds([200.0, 200.0], [200.0, 2000.0]).unwrap();
        single.animate_to([0.0, 500.0], stiffness, damping).unwrap();

        let mut multi = single.clone();

        // Advance single by 1 * 0.25s, multi by 30 * (0.25 / 30)s.
        single.step(0.25).unwrap();
        for _ in 0..30 {
            multi.step(0.25 / 30.0).unwrap();
        }

        let pos_diff = (single.offset()[1] - multi.offset()[1]).abs();
        let vel_diff = (single.velocity()[1] - multi.velocity()[1]).abs();
        assert!(
            pos_diff < 1e-3,
            "{name}: 1*step(0.25) pos={} != 30*step(0.25/30) pos={} (diff={pos_diff})",
            single.offset()[1],
            multi.offset()[1]
        );
        assert!(
            vel_diff < 5e-3,
            "{name}: 1*step(0.25) vel={} != 30*step(0.25/30) vel={} (diff={vel_diff})",
            single.velocity()[1],
            multi.velocity()[1]
        );

        // Extreme dt = 10.0 and dt = 1000.0: no 2-second cap truncation, no NaN, settles cleanly!
        let mut jump = ScrollState::new(single.config()).unwrap();
        jump.set_bounds([200.0, 200.0], [200.0, 2000.0]).unwrap();
        jump.animate_to([0.0, 500.0], stiffness, damping).unwrap();
        let still_active = jump.step(10.0).unwrap();
        assert!(jump.offset()[1].is_finite());
        assert!(jump.velocity()[1].is_finite());
        assert!(!still_active, "{name}: failed to settle in dt=10.0");
        assert_eq!(jump.offset(), [0.0, 500.0]);
        assert!(jump.is_idle());
    }

    // Extreme stiffness & extreme overdamping that would blow up Euler integration.
    for (stiffness, damping) in [(1e6_f32, 2e3_f32), (1.0_f32, 1e4_f32), (1e4_f32, 1.0_f32)] {
        let mut extreme = ScrollState::new(ScrollConfig::default()).unwrap();
        extreme
            .set_bounds([200.0, 200.0], [200.0, 2000.0])
            .unwrap();
        extreme
            .animate_to([0.0, 400.0], stiffness, damping)
            .unwrap();
        extreme.step(1.0 / 60.0).unwrap();
        assert!(extreme.offset()[1].is_finite());
        assert!(extreme.velocity()[1].is_finite());
        extreme.step(1000.0).unwrap();
        assert!(extreme.offset()[1].is_finite());
        assert!(extreme.velocity()[1].is_finite());
    }
}

#[test]
fn test_p1_analytical_inertia_step_invariance_and_page_snap_projection_secs() {
    // Analytical inertia: 1 * step(0.25) matches 30 * step(0.25 / 30.0).
    let mut single = ScrollState::new(ScrollConfig {
        axes: ScrollAxes::Vertical,
        overscroll: OverscrollBehavior::Clamp,
        physics: ScrollPhysics::Inertia {
            deceleration: 3.5,
            min_velocity: 5.0,
        },
    })
    .unwrap();
    single.set_bounds([200.0, 200.0], [200.0, 5000.0]).unwrap();
    single.begin_drag();
    single.end_drag_with_velocity([0.0, 1500.0]).unwrap();
    let mut multi = single.clone();

    single.step(0.25).unwrap();
    for _ in 0..30 {
        multi.step(0.25 / 30.0).unwrap();
    }
    assert!(
        (single.offset()[1] - multi.offset()[1]).abs() < 1e-3,
        "inertia pos mismatch: {} vs {}",
        single.offset()[1],
        multi.offset()[1]
    );
    assert!(
        (single.velocity()[1] - multi.velocity()[1]).abs() < 1e-2,
        "inertia vel mismatch: {} vs {}",
        single.velocity()[1],
        multi.velocity()[1]
    );

    // Large dt = 10.0 stops at exact analytical stopping distance (1500 - 5) / 3.5 = 427.14285.
    let mut big = ScrollState::new(single.config()).unwrap();
    big.set_bounds([200.0, 200.0], [200.0, 5000.0]).unwrap();
    big.begin_drag();
    big.end_drag_with_velocity([0.0, 1500.0]).unwrap();
    assert!(!big.step(10.0).unwrap());
    assert!(big.is_idle());
    let expected = (1500.0_f32 - 5.0_f32) / 3.5_f32;
    assert!(
        (big.offset()[1] - expected).abs() < 1e-2,
        "expected {expected}, got {}",
        big.offset()[1]
    );

    // PageSnap projection_secs = 0.0 ignores velocity projection (snaps strictly to nearest page).
    let mut zero_proj = ScrollState::new(ScrollConfig {
        axes: ScrollAxes::Vertical,
        overscroll: OverscrollBehavior::Clamp,
        physics: ScrollPhysics::PageSnap {
            page_size: [0.0, 600.0],
            stiffness: 280.0,
            damping: 32.0,
            projection_secs: 0.0,
        },
    })
    .unwrap();
    zero_proj
        .set_bounds([400.0, 600.0], [400.0, 2400.0])
        .unwrap();
    zero_proj.scroll_to([0.0, 200.0]).unwrap();
    zero_proj.begin_drag();
    zero_proj.end_drag_with_velocity([0.0, 2000.0]).unwrap();
    zero_proj.step(10.0).unwrap();
    assert_eq!(zero_proj.offset(), [0.0, 0.0]);

    // PageSnap projection_secs = 0.25 projects 200 + 2000*0.25 = 700 -> snaps to page 1 (600.0).
    let mut lookahead = ScrollState::new(ScrollConfig {
        axes: ScrollAxes::Vertical,
        overscroll: OverscrollBehavior::Clamp,
        physics: ScrollPhysics::PageSnap {
            page_size: [0.0, 600.0],
            stiffness: 280.0,
            damping: 32.0,
            projection_secs: 0.25,
        },
    })
    .unwrap();
    lookahead
        .set_bounds([400.0, 600.0], [400.0, 2400.0])
        .unwrap();
    lookahead.scroll_to([0.0, 200.0]).unwrap();
    lookahead.begin_drag();
    lookahead.end_drag_with_velocity([0.0, 2000.0]).unwrap();
    lookahead.step(10.0).unwrap();
    assert_eq!(lookahead.offset(), [0.0, 600.0]);
}

#[test]
fn test_non_finite_inputs_rejected_atomically() {
    let mut scroll = ScrollState::new(ScrollConfig::default()).unwrap();
    scroll.set_bounds([200.0, 200.0], [200.0, 800.0]).unwrap();
    scroll.scroll_to([0.0, 120.0]).unwrap();

    assert!(matches!(
        scroll.set_bounds([f32::NAN, 200.0], [200.0, 800.0]),
        Err(ScrollError::InvalidBounds(_))
    ));
    assert!(matches!(
        scroll.set_bounds([200.0, 200.0], [200.0, f32::INFINITY]),
        Err(ScrollError::InvalidBounds(_))
    ));
    assert!(matches!(
        scroll.scroll_to([0.0, f32::NAN]),
        Err(ScrollError::InvalidDelta(_))
    ));
    assert!(matches!(
        scroll.jump_to([f32::NEG_INFINITY, 0.0]),
        Err(ScrollError::InvalidDelta(_))
    ));
    assert!(matches!(
        scroll.animate_to([0.0, f32::INFINITY], 200.0, 20.0),
        Err(ScrollError::InvalidDelta(_))
    ));
    assert!(matches!(
        scroll.apply_delta([0.0, f32::NAN]),
        Err(ScrollError::InvalidDelta(_))
    ));
    assert!(matches!(
        scroll.step(-0.01),
        Err(ScrollError::InvalidDelta(_))
    ));
    assert!(matches!(
        scroll.step(f32::NAN),
        Err(ScrollError::InvalidDelta(_))
    ));
    assert!(matches!(
        scroll.step(f32::INFINITY),
        Err(ScrollError::InvalidDelta(_))
    ));

    // State remained untouched by all rejected calls.
    assert_eq!(scroll.offset(), [0.0, 120.0]);
    assert!(scroll.is_idle());

    scroll.begin_drag();
    assert!(matches!(
        scroll.drag_by([0.0, f32::NAN], 0.016),
        Err(ScrollError::InvalidDelta(_))
    ));
    assert!(matches!(
        scroll.drag_by([0.0, 10.0], -0.01),
        Err(ScrollError::InvalidDelta(_))
    ));
    assert!(matches!(
        scroll.end_drag_with_velocity([0.0, f32::INFINITY]),
        Err(ScrollError::InvalidDelta(_))
    ));
    assert!(scroll.is_dragging());
    assert_eq!(scroll.offset(), [0.0, 120.0]);
}

#[test]
fn test_drag_path_independence_and_both_axes_ballistic_bounce() {
    // Path independence of damped drag: 1 big delta == 10 small deltas of same sign.
    let cfg = ScrollConfig {
        axes: ScrollAxes::Vertical,
        overscroll: OverscrollBehavior::Damped {
            resistance: 0.4,
            stiffness: 240.0,
            damping: 28.0,
        },
        physics: ScrollPhysics::Inertia {
            deceleration: 3.0,
            min_velocity: 5.0,
        },
    };
    let mut one_shot = ScrollState::new(cfg).unwrap();
    one_shot.set_bounds([200.0, 200.0], [200.0, 500.0]).unwrap();
    one_shot.scroll_to([0.0, 290.0]).unwrap();
    let mut chunked = one_shot.clone();

    one_shot.begin_drag();
    one_shot.drag_by([0.0, 50.0], 0.1).unwrap();
    chunked.begin_drag();
    for _ in 0..10 {
        chunked.drag_by([0.0, 5.0], 0.01).unwrap();
    }
    assert!(
        (one_shot.offset()[1] - chunked.offset()[1]).abs() < 1e-4,
        "drag path independence broken: {} vs {}",
        one_shot.offset()[1],
        chunked.offset()[1]
    );

    // Both axes: X coasting into Damped boundary bounce while Y coasts inside bounds.
    let mut both = ScrollState::new(ScrollConfig {
        axes: ScrollAxes::Both,
        overscroll: OverscrollBehavior::Damped {
            resistance: 0.5,
            stiffness: 260.0,
            damping: 32.0,
        },
        physics: ScrollPhysics::Inertia {
            deceleration: 3.0,
            min_velocity: 5.0,
        },
    })
    .unwrap();
    both.set_bounds([200.0, 200.0], [600.0, 1200.0]).unwrap(); // max = [400, 1000]
    both.scroll_to([380.0, 100.0]).unwrap();
    both.begin_drag();
    both.end_drag_with_velocity([800.0, 600.0]).unwrap();

    // Advance in small steps until settled: X bounces off 400 and settles at 400; Y stops inside [0, 1000].
    let mut steps = 0;
    let mut saw_x_overscroll = false;
    while both.step(1.0 / 120.0).unwrap() {
        if both.offset()[0] > 400.0 {
            saw_x_overscroll = true;
        }
        steps += 1;
        assert!(steps < 1200, "both-axes ballistic failed to settle");
    }
    assert!(saw_x_overscroll, "expected X inertia to bounce past max=400");
    assert_eq!(both.offset()[0], 400.0);
    assert!(both.offset()[1] > 250.0 && both.offset()[1] < 350.0);
    assert!(both.is_idle());
}
