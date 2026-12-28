use lim_motion::{
    MotionError, MotionState, MotionState2D, Spring, advance, advance_2d, is_settled, is_settled_2d,
};

fn assert_step_invariance(spring: Spring, initial: MotionState, target: f32, total_dt: f32) {
    let single = advance(spring, initial, target, total_dt).expect("single-step advance");

    let steps = 30;
    let sub_dt = total_dt / (steps as f32);
    let mut stepped = initial;
    for _ in 0..steps {
        stepped = advance(spring, stepped, target, sub_dt).expect("sub-step advance");
    }

    let pos_diff = (single.position - stepped.position).abs();
    let vel_diff = (single.velocity - stepped.velocity).abs();
    assert!(
        pos_diff < 1e-4,
        "position mismatch for ζ={}: single={}, stepped={}, diff={}",
        spring.damping_ratio(),
        single.position,
        stepped.position,
        pos_diff
    );
    assert!(
        vel_diff < 1e-4,
        "velocity mismatch for ζ={}: single={}, stepped={}, diff={}",
        spring.damping_ratio(),
        single.velocity,
        stepped.velocity,
        vel_diff
    );
}

#[test]
fn step_size_invariance_underdamped() {
    // ζ = 0.5
    let spring = Spring::from_damping_ratio(225.0, 0.5, 1.0).unwrap();
    assert!((spring.damping_ratio() - 0.5).abs() < 1e-6);

    let initial = MotionState::new(0.0, 120.0);
    assert_step_invariance(spring, initial, 100.0, 0.25);
}

#[test]
fn step_size_invariance_critically_damped() {
    // ζ = 1.0
    let spring = Spring::from_damping_ratio(225.0, 1.0, 1.0).unwrap();
    assert!((spring.damping_ratio() - 1.0).abs() < 1e-6);

    let initial = MotionState::new(-40.0, 85.0);
    assert_step_invariance(spring, initial, 100.0, 0.25);
}

#[test]
fn step_size_invariance_overdamped() {
    // ζ = 1.8
    let spring = Spring::from_damping_ratio(225.0, 1.8, 1.0).unwrap();
    assert!((spring.damping_ratio() - 1.8).abs() < 1e-6);

    let initial = MotionState::new(15.0, -90.0);
    assert_step_invariance(spring, initial, 100.0, 0.25);
}

#[test]
fn step_size_invariance_heavy_overdamping_no_cancellation() {
    let spring = Spring::from_damping_ratio(100.0, 50.0, 1.0).unwrap();
    let initial = MotionState::new(0.0, 50.0);
    assert_step_invariance(spring, initial, 100.0, 0.25);

    // Large dt should decay smoothly to target without NaN/Inf.
    let settled = advance(spring, initial, 100.0, 1000.0).unwrap();
    assert!(is_settled(settled, 100.0, 1e-3, 1e-3));
}

#[test]
fn underdamped_overshoots_while_critical_and_overdamped_do_not_from_rest() {
    let initial = MotionState::new(0.0, 0.0);
    let target = 100.0;

    let under = Spring::from_damping_ratio(100.0, 0.3, 1.0).unwrap();
    let critical = Spring::from_damping_ratio(100.0, 1.0, 1.0).unwrap();
    let over = Spring::from_damping_ratio(100.0, 1.8, 1.0).unwrap();

    let mut under_overshot = false;
    for i in 1..=200 {
        let t = i as f32 * 0.01;
        let u = advance(under, initial, target, t).unwrap();
        let c = advance(critical, initial, target, t).unwrap();
        let o = advance(over, initial, target, t).unwrap();

        if u.position > target {
            under_overshot = true;
        }
        assert!(c.position <= target + 1e-5, "critical overshot: {}", c.position);
        assert!(o.position <= target + 1e-5, "overdamped overshot: {}", o.position);
    }
    assert!(under_overshot, "underdamped spring should overshoot target");
}

#[test]
fn dt_zero_is_identity() {
    let spring = Spring::new(300.0, 20.0, 1.0).unwrap();
    let state = MotionState::new(12.5, -33.25);
    let next = advance(spring, state, 100.0, 0.0).unwrap();
    assert_eq!(next, state);
}

#[test]
fn rejects_invalid_inputs() {
    let valid_spring = Spring::new(100.0, 10.0, 1.0).unwrap();
    let valid_state = MotionState::new(0.0, 0.0);

    // Invalid springs
    for bad in [
        Spring { stiffness: 0.0, damping: 10.0, mass: 1.0 },
        Spring { stiffness: -1.0, damping: 10.0, mass: 1.0 },
        Spring { stiffness: f32::NAN, damping: 10.0, mass: 1.0 },
        Spring { stiffness: f32::INFINITY, damping: 10.0, mass: 1.0 },
        Spring { stiffness: 100.0, damping: 0.0, mass: 1.0 },
        Spring { stiffness: 100.0, damping: -5.0, mass: 1.0 },
        Spring { stiffness: 100.0, damping: f32::NAN, mass: 1.0 },
        Spring { stiffness: 100.0, damping: 10.0, mass: 0.0 },
        Spring { stiffness: 100.0, damping: 10.0, mass: -1.0 },
        Spring { stiffness: 100.0, damping: 10.0, mass: f32::INFINITY },
    ] {
        assert!(matches!(bad.validate(), Err(MotionError::InvalidSpring(_))));
        assert!(matches!(
            advance(bad, valid_state, 10.0, 0.016),
            Err(MotionError::InvalidSpring(_))
        ));
    }

    assert!(matches!(
        Spring::from_damping_ratio(100.0, 0.0, 1.0),
        Err(MotionError::InvalidSpring(_))
    ));
    assert!(matches!(
        Spring::from_damping_ratio(100.0, f32::NAN, 1.0),
        Err(MotionError::InvalidSpring(_))
    ));

    // Invalid states & target
    assert!(matches!(
        advance(valid_spring, MotionState::new(f32::NAN, 0.0), 1.0, 0.016),
        Err(MotionError::InvalidState(_))
    ));
    assert!(matches!(
        advance(valid_spring, MotionState::new(0.0, f32::INFINITY), 1.0, 0.016),
        Err(MotionError::InvalidState(_))
    ));
    assert!(matches!(
        advance(valid_spring, valid_state, f32::NEG_INFINITY, 0.016),
        Err(MotionError::InvalidState(_))
    ));

    // Invalid dt
    assert!(matches!(
        advance(valid_spring, valid_state, 1.0, -0.001),
        Err(MotionError::InvalidDt(_))
    ));
    assert!(matches!(
        advance(valid_spring, valid_state, 1.0, f32::NAN),
        Err(MotionError::InvalidDt(_))
    ));
    assert!(matches!(
        advance(valid_spring, valid_state, 1.0, f32::INFINITY),
        Err(MotionError::InvalidDt(_))
    ));
}

#[test]
fn settled_checks_and_2d_helpers() {
    let spring = Spring::from_damping_ratio(400.0, 1.0, 1.0).unwrap();
    let state = MotionState2D::new([0.0, 50.0], [10.0, -20.0]);
    let target = [100.0, -50.0];

    assert!(!is_settled_2d(state, target, 0.01, 0.01));

    let after = advance_2d(spring, state, target, 2.0).unwrap();
    assert!(is_settled_2d(after, target, 1e-3, 1e-3));

    // Non-finite or negative epsilons never report settled
    assert!(!is_settled(MotionState::new(0.0, 0.0), 0.0, -0.1, 0.1));
    assert!(!is_settled(MotionState::new(0.0, 0.0), 0.0, 0.1, -0.1));
    assert!(!is_settled(MotionState::new(f32::NAN, 0.0), 0.0, 1.0, 1.0));
}
