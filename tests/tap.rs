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

#[cfg(feature = "motion")]
fn region_diff_energy(
    a: &[u8],
    b: &[u8],
    width_px: usize,
    x0: usize,
    y0: usize,
    x1: usize,
    y1: usize,
) -> u64 {
    let mut sum = 0u64;
    for y in y0..y1 {
        let row = y * width_px * 4;
        for x in x0..x1 {
            let idx = row + x * 4;
            for c in 0..3 {
                sum += u64::from(a[idx + c].abs_diff(b[idx + c]));
            }
        }
    }
    sum
}

#[cfg(feature = "motion")]
#[test]
fn clean_tap_wave_origin_tracks_exact_pointer_across_dprs_and_after_remote_drag() {
    for dpr in [1.0f32, 2.0, 3.0] {
        let vp = ViewportId(0);
        let w_px = (400.0 * dpr) as u32;
        let h_px = (600.0 * dpr) as u32;
        let metrics = ViewMetrics::new([w_px, h_px], dpr);

        let mut base_host = HeadlessHost::new(vp, metrics, 2).unwrap();
        let mut base_driver = HostDriver::new(vp, App::default());
        base_driver
            .attach_view(
                base_host.view_token(),
                metrics,
                &PlatformSettings::default(),
            )
            .unwrap();

        let mut tap_host = HeadlessHost::new(vp, metrics, 2).unwrap();
        let mut tap_driver = HostDriver::new(vp, App::default());
        tap_driver
            .attach_view(tap_host.view_token(), metrics, &PlatformSettings::default())
            .unwrap();

        let bg = tap_driver.background();
        let step_both = |b_drv: &mut HostDriver<App>, t_drv: &mut HostDriver<App>, n: usize| {
            for _ in 0..n {
                b_drv.step_frame(1.0 / 60.0).unwrap();
                t_drv.step_frame(1.0 / 60.0).unwrap();
            }
        };

        step_both(&mut base_driver, &mut tap_driver, 2);

        // 1. Remote background drag on top-left (60, 110) followed by release + settle:
        //    proves stale drag coordinates NEVER hijack the subsequent clean tap AND touchGlow
        //    settles cleanly on release.
        let s = f64::from(dpr);
        for (i, (phase, lx, ly)) in [
            (PointerPhase::Down, 40.0, 80.0),
            (PointerPhase::Move, 60.0, 110.0),
            (PointerPhase::Up, 60.0, 110.0),
        ]
        .into_iter()
        .enumerate()
        {
            tap_driver
                .push_pointer_data(PointerData::new(
                    100_000_000 + i as u64 * 16_000_000,
                    1,
                    1,
                    PointerKind::Touch,
                    phase,
                    [lx * s, ly * s],
                    u64::from(matches!(phase, PointerPhase::Down | PointerPhase::Move)),
                ))
                .unwrap();
        }
        step_both(&mut base_driver, &mut tap_driver, 45);

        // Verify touchGlow settled back to 0 near remote drag spot (60, 110).
        base_host.draw_frame(base_driver.engine_mut(), bg).unwrap();
        tap_host.draw_frame(tap_driver.engine_mut(), bg).unwrap();
        let base_settled = base_host.read_presented_rgba().unwrap();
        let tap_settled = tap_host.read_presented_rgba().unwrap();
        let remote_residual = region_diff_energy(
            &base_settled,
            &tap_settled,
            w_px as usize,
            (20.0 * dpr) as usize,
            (70.0 * dpr) as usize,
            (110.0 * dpr) as usize,
            (150.0 * dpr) as usize,
        );
        assert!(
            remote_residual < (1000.0 * dpr * dpr) as u64,
            "touchGlow must settle cleanly after remote drag release at dpr={dpr} (residual={remote_residual})"
        );

        // 2. Clean tap with ZERO Move samples on right side of button (+ lens at logical 268, 389).
        tap_driver
            .push_pointer_data(PointerData::new(
                900_000_000,
                1,
                2,
                PointerKind::Touch,
                PointerPhase::Down,
                [268.0 * s, 389.0 * s],
                1,
            ))
            .unwrap();
        tap_driver
            .push_pointer_data(PointerData::new(
                920_000_000,
                1,
                2,
                PointerKind::Touch,
                PointerPhase::Up,
                [268.0 * s, 389.0 * s],
                0,
            ))
            .unwrap();

        // Advance 24 frames (~0.40s -> wave radius ~70dp around 268,389 -> crosses outer-right background x=320..385).
        step_both(&mut base_driver, &mut tap_driver, 24);
        base_host.draw_frame(base_driver.engine_mut(), bg).unwrap();
        tap_host.draw_frame(tap_driver.engine_mut(), bg).unwrap();
        let base_rgba = base_host.read_presented_rgba().unwrap();
        let tap_rgba = tap_host.read_presented_rgba().unwrap();

        // Compare wave disturbance in symmetric outer background bands outside the button (btn x=108..292):
        // right band x=318..388 vs left band x=12..82 vs old remote drag band (20..100, 70..150).
        let right_wave = region_diff_energy(
            &base_rgba,
            &tap_rgba,
            w_px as usize,
            (318.0 * dpr) as usize,
            (340.0 * dpr) as usize,
            (388.0 * dpr) as usize,
            (440.0 * dpr) as usize,
        );
        let left_wave = region_diff_energy(
            &base_rgba,
            &tap_rgba,
            w_px as usize,
            (12.0 * dpr) as usize,
            (340.0 * dpr) as usize,
            (82.0 * dpr) as usize,
            (440.0 * dpr) as usize,
        );
        let remote_wave = region_diff_energy(
            &base_rgba,
            &tap_rgba,
            w_px as usize,
            (20.0 * dpr) as usize,
            (70.0 * dpr) as usize,
            (100.0 * dpr) as usize,
            (150.0 * dpr) as usize,
        );
        assert!(
            right_wave > left_wave * 2 && right_wave > remote_wave * 4,
            "dpr={dpr}: clean tap on right (+) must erupt wave on right side, not center or stale drag \
             (right={right_wave}, left={left_wave}, remote={remote_wave})"
        );

        base_driver.on_close_requested();
        tap_driver.on_close_requested();
    }
}

#[cfg(feature = "motion")]
#[test]
fn os_cancel_on_button_never_clicks_or_spawns_wave_and_clears_touch_glow() {
    let vp = ViewportId(0);
    let metrics = ViewMetrics::new([400, 600], 1.0);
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
    driver.step_frame(1.0 / 60.0).unwrap();
    host.draw_frame(driver.engine_mut(), bg).unwrap();
    let before = host.read_presented_rgba().unwrap();

    // Down on button (+), then OS Cancel carrying bogus (0, 0) coordinates!
    driver
        .push_pointer_data(PointerData::new(
            20_000_000,
            1,
            1,
            PointerKind::Touch,
            PointerPhase::Down,
            [252.0, 389.0],
            1,
        ))
        .unwrap();
    driver
        .push_pointer_data(PointerData::new(
            40_000_000,
            1,
            1,
            PointerKind::Touch,
            PointerPhase::Cancel,
            [0.0, 0.0],
            0,
        ))
        .unwrap();

    driver.step_frame(1.0 / 60.0).unwrap();
    host.draw_frame(driver.engine_mut(), bg).unwrap();
    let after = host.read_presented_rgba().unwrap();

    // Digit area (x=108..220, y=365..415) must remain completely unchanged ('0', NOT '1')!
    let digit_diff = region_diff_energy(&before, &after, 400, 125, 365, 210, 415);
    assert_eq!(
        digit_diff, 0,
        "OS Cancel on button must NEVER increment counter"
    );
    driver.on_close_requested();
}

#[cfg(feature = "motion")]
#[test]
fn rapid_taps_never_evict_live_waves_and_waves_fade_naturally() {
    let vp = ViewportId(0);
    let metrics = ViewMetrics::new([400, 600], 1.0);

    let mut host_a = HeadlessHost::new(vp, metrics, 2).unwrap();
    let mut drv_a = HostDriver::new(vp, App::default());
    drv_a
        .attach_view(host_a.view_token(), metrics, &PlatformSettings::default())
        .unwrap();

    let mut host_b = HeadlessHost::new(vp, metrics, 2).unwrap();
    let mut drv_b = HostDriver::new(vp, App::default());
    drv_b
        .attach_view(host_b.view_token(), metrics, &PlatformSettings::default())
        .unwrap();

    let bg = drv_a.background();
    let step_both = |a: &mut HostDriver<App>, b: &mut HostDriver<App>, n: usize, dt: f32| {
        for _ in 0..n {
            a.step_frame(dt).unwrap();
            b.step_frame(dt).unwrap();
        }
    };
    let tap = |drv: &mut HostDriver<App>, ns: u64, id: u64, x: f64, y: f64| {
        drv.push_pointer_data(PointerData::new(
            ns,
            1,
            id,
            PointerKind::Touch,
            PointerPhase::Down,
            [x, y],
            1,
        ))
        .unwrap();
        drv.push_pointer_data(PointerData::new(
            ns + 15_000_000,
            1,
            id,
            PointerKind::Touch,
            PointerPhase::Up,
            [x, y],
            0,
        ))
        .unwrap();
    };

    step_both(&mut drv_a, &mut drv_b, 2, 1.0 / 60.0);

    // Tap 1 differs in origin (left vs right edge of button); Taps 2..6 are identical rapid taps
    // spaced by 200ms (total 6 taps > legacy 4-slot cap).
    tap(&mut drv_a, 40_000_000, 1, 128.0, 389.0);
    tap(&mut drv_b, 40_000_000, 1, 268.0, 389.0);
    for i in 1..6u64 {
        step_both(&mut drv_a, &mut drv_b, 12, 1.0 / 60.0); // 0.20s
        let ns = 40_000_000 + i * 200_000_000;
        tap(&mut drv_a, ns, i + 1, 268.0, 389.0);
        tap(&mut drv_b, ns, i + 1, 268.0, 389.0);
    }

    // 0.10s after Tap 6 -> Tap 1 is ~1.10s old and must STILL be alive (never evicted by Taps 5/6).
    step_both(&mut drv_a, &mut drv_b, 6, 1.0 / 60.0);
    host_a.draw_frame(drv_a.engine_mut(), bg).unwrap();
    host_b.draw_frame(drv_b.engine_mut(), bg).unwrap();
    let mid_a = host_a.read_presented_rgba().unwrap();
    let mid_b = host_b.read_presented_rgba().unwrap();
    let live_diff = region_diff_energy(&mid_a, &mid_b, 400, 10, 160, 120, 320);
    assert!(
        live_diff > 1500,
        "Tap 1 wave must stay alive after 6 rapid taps without being evicted (live_diff={live_diff})"
    );

    // Advance 3.8s (> 3.2s WAVE_LIFE) so every wave packet naturally dissipates to exact 0.0.
    step_both(&mut drv_a, &mut drv_b, 38, 0.1);
    host_a.draw_frame(drv_a.engine_mut(), bg).unwrap();
    host_b.draw_frame(drv_b.engine_mut(), bg).unwrap();
    let end_a = host_a.read_presented_rgba().unwrap();
    let end_b = host_b.read_presented_rgba().unwrap();
    let faded_diff = region_diff_energy(&end_a, &end_b, 400, 10, 160, 120, 320);
    assert_eq!(
        faded_diff, 0,
        "All waves must naturally dissipate to zero after WAVE_LIFE (faded_diff={faded_diff})"
    );

    drv_a.on_close_requested();
    drv_b.on_close_requested();
}
