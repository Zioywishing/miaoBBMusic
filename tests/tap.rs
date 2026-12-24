use lim_host::{
    HeadlessHost, HostDriver, PlatformSettings, ViewMetrics,
    lim_input::{PointerData, PointerKind, PointerPhase},
};
use lim_ui_core::ViewportId;
use starter::App;

#[test]
fn tap_updates_counter_and_releases_slots() {
    let vp = ViewportId(0);
    let metrics = ViewMetrics::new([400, 600], 1.);
    let mut host = HeadlessHost::new(vp, metrics, 2).unwrap();
    let mut driver = HostDriver::new(vp, App::default());
    driver
        .attach_view(
            host.view_token(),
            metrics,
            &PlatformSettings {
                reduced_motion: Some(true),
                ..Default::default()
            },
        )
        .unwrap();
    let bg = driver.background();
    let mut render = |driver: &mut HostDriver<App>| {
        driver.step_frame(1. / 60.).unwrap();
        host.draw_frame(driver.engine_mut(), bg).unwrap();
        host.read_presented_rgba().unwrap()
    };
    let initial = render(&mut driver);
    assert_eq!(initial, render(&mut driver));
    assert!(!driver.wants_continuous_redraw());
    for (i, phase) in [PointerPhase::Down, PointerPhase::Up]
        .into_iter()
        .enumerate()
    {
        driver
            .push_pointer_data(PointerData::new(
                40_000_000 + i as u64 * 10_000_000,
                1,
                1,
                PointerKind::Touch,
                phase,
                [252., 389.],
                u64::from(i == 0),
            ))
            .unwrap();
    }
    let tapped = render(&mut driver);
    assert!(initial[350 * 1600..430 * 1600] != tapped[350 * 1600..430 * 1600]);
    assert_eq!(initial[..345 * 1600], tapped[..345 * 1600]);
    let slots = driver.engine().slot_count();
    for ratio in [2., 1.] {
        let m = ViewMetrics::new([400, 600], ratio);
        driver.on_metrics_changed(m).unwrap();
        render(&mut driver);
        assert_eq!(slots, driver.engine().slot_count());
    }
    driver
        .on_platform_settings_changed(PlatformSettings {
            reduced_motion: Some(false),
            ..Default::default()
        })
        .unwrap();
    let still = render(&mut driver);
    let moving = render(&mut driver);
    assert_eq!(driver.wants_continuous_redraw(), cfg!(feature = "motion"));
    assert_eq!(still != moving, cfg!(feature = "motion"));
    driver
        .on_event(lim_host::HostEvent::CloseRequested)
        .unwrap();
    assert_eq!(driver.engine().slot_count(), 0);
}

#[cfg(feature = "motion")]
#[test]
fn press_and_fast_tap_use_continuous_elastic_physics_without_teleport() {
    let vp = ViewportId(0);
    let mut driver = HostDriver::new(vp, App::default());
    let metrics = ViewMetrics::new([400, 600], 1.);
    let host = HeadlessHost::new(vp, metrics, 2).unwrap();
    driver
        .attach_view(host.view_token(), metrics, &PlatformSettings::default())
        .unwrap();
    driver.step_frame(1. / 60.).unwrap();
    let button = driver
        .engine_mut()
        .spatial_snapshot(vp)
        .unwrap()
        .hit_test_top((252., 389.).into())
        .unwrap()
        .node;
    let dims = |driver: &mut HostDriver<App>| {
        let snapshot = driver.engine_mut().spatial_snapshot(vp).unwrap();
        let pt = |x, y| {
            snapshot
                .map_point(Some(button), None, (x, y).into())
                .unwrap()
        };
        (
            pt(184., 38.).x - pt(0., 38.).x,
            pt(92., 76.).y - pt(92., 0.).y,
        )
    };
    let (rest_w, rest_h) = dims(&mut driver);
    let press = |driver: &mut HostDriver<App>, ns, phase| {
        driver
            .push_pointer_data(PointerData::new(
                ns,
                1,
                1,
                PointerKind::Touch,
                phase,
                [252., 389.],
                u64::from(phase == PointerPhase::Down),
            ))
            .unwrap();
    };

    // Fast tap (down + immediate up in the same frame): position must NOT teleport on release,
    // and velocity impulse must smoothly squash (wider X, shorter Y), rebound past rest, and settle.
    press(&mut driver, 20_000_000, PointerPhase::Down);
    press(&mut driver, 30_000_000, PointerPhase::Up);
    let (after_release_w, after_release_h) = dims(&mut driver);
    assert!(
        (after_release_h - rest_h).abs() < 0.01 && (after_release_w - rest_w).abs() < 0.01,
        "fast tap must inject velocity impulse without teleporting geometry"
    );

    let mut min_h = rest_h;
    let mut max_h = rest_h;
    let mut max_w = rest_w;
    for _ in 0..40 {
        driver.step_frame(1. / 60.).unwrap();
        let (w, h) = dims(&mut driver);
        min_h = min_h.min(h);
        max_h = max_h.max(h);
        max_w = max_w.max(w);
    }
    assert!(
        min_h < rest_h - 4.,
        "impulse must squash height smoothly (min_h={min_h})"
    );
    assert!(
        max_w > rest_w + 1.5,
        "volume-preserving squash must widen button (max_w={max_w})"
    );
    assert!(
        max_h > rest_h + 1.,
        "underdamped elastic rebound must overshoot rest height (max_h={max_h})"
    );

    for _ in 0..20 {
        driver.step_frame(0.1).unwrap();
    }
    let (settled_w, settled_h) = dims(&mut driver);
    assert!((settled_w - rest_w).abs() < 0.02 && (settled_h - rest_h).abs() < 0.02);
    driver.on_close_requested();
}
