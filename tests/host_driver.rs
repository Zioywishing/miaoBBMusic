//! End-to-end integration tests for MiaoBili 0.3.0 running on standard
//! `lim_host::HeadlessHost` + `lim_host::HostDriver<MiaoBiliHostApp>`.
#![cfg(not(target_os = "android"))]

use std::{
    sync::{Arc, Condvar, Mutex},
    time::{Duration, Instant},
};

use lim_host::{
    Brightness, GpuImportContext, HeadlessHost, HostDriver, HostFrameStats, HostImeCommand,
    PlatformSettings, ViewMetrics,
};
use lim_input::{
    KeyEvent, KeyPhase, LogicalKey, Modifiers, PhysicalKey, PointerData, PointerKind, PointerPhase,
    pointer_buttons,
};
use lim_ui_core::{ViewportId, skia_safe::ColorType};
use miaobili_lim::{LaunchOptions, MiaoBiliHostApp, platform::HeadlessPlatform};

struct Harness {
    _dir: tempfile::TempDir,
    host: HeadlessHost,
    driver: HostDriver<MiaoBiliHostApp>,
    wake: Arc<(Mutex<bool>, Condvar)>,
    start: Instant,
}

impl Harness {
    fn new(size: [u32; 2], dpr: f32, buffer_count: usize, reduced_motion: bool) -> Self {
        let dir = tempfile::tempdir().expect("tempdir");
        let vp = ViewportId(0);
        let metrics = ViewMetrics::new(size, dpr);
        let opts = LaunchOptions {
            data_dir: dir.path().to_path_buf(),
            fixture: true,
            coarse: false,
            reduced_motion,
            force_dark: false,
            initial_route: None,
            import_mbx: None,
            raster_color_type: Some(ColorType::RGBA8888),
            renderer_is_gpu: false,
        };
        let platform = Box::new(HeadlessPlatform::new(dir.path()));
        let host = HeadlessHost::new(vp, metrics, buffer_count).expect("HeadlessHost");
        let mut driver = HostDriver::new(vp, MiaoBiliHostApp::new(opts, platform));

        let wake = Arc::new((Mutex::new(false), Condvar::new()));
        let wake_clone = Arc::clone(&wake);
        let on_wake: Arc<dyn Fn() + Send + Sync> = Arc::new(move || {
            let (lock, cvar) = &*wake_clone;
            if let Ok(mut guard) = lock.lock() {
                *guard = true;
                cvar.notify_one();
            }
        });
        driver
            .attach_view_with_wakeup(
                host.view_token(),
                metrics,
                &PlatformSettings::default(),
                Some(on_wake),
            )
            .expect("attach_view_with_wakeup");

        Self {
            _dir: dir,
            host,
            driver,
            wake,
            start: Instant::now(),
        }
    }

    fn now_ns(&self) -> u64 {
        self.start.elapsed().as_nanos().min(u64::MAX as u128) as u64
    }

    fn draw_once(&mut self) -> HostFrameStats {
        let now_ns = self.now_ns();
        self.driver.step_frame_at(now_ns).expect("step_frame_at");
        let mut gpu = GpuImportContext::raster(self.host.pump().gpu_generation());
        self.driver.run_gpu_import(&mut gpu).expect("run_gpu_import");
        let bg = self.driver.background();
        self.host
            .draw_frame(self.driver.engine_mut(), bg)
            .expect("draw_frame")
    }

    fn settle(&mut self) {
        let deadline = Instant::now() + Duration::from_secs(10);
        self.draw_once();
        loop {
            let now_ns = self.now_ns();
            let mut hint = self.driver.schedule_hint();
            if hint.has_due_async_work(now_ns) {
                let _ = self.driver.step_async_at(now_ns).expect("step_async_at");
                hint = self.driver.schedule_hint();
            }
            if hint.continuous_redraw || hint.has_ready_work {
                self.draw_once();
                continue;
            }
            if self.driver.app().is_settled()
                && !hint.continuous_redraw
                && !hint.has_ready_work
                && !hint.has_due_async_work(now_ns)
            {
                break;
            }
            assert!(
                Instant::now() < deadline,
                "timed out settling: hint={hint:?}, snapshot={:?}",
                self.driver.app().fixture_snapshot_json()
            );
            let wait = hint
                .delay_until_wakeup_ns(self.now_ns())
                .map_or(Duration::from_millis(20), |ns| {
                    Duration::from_nanos(ns).min(Duration::from_millis(20))
                });
            let (lock, cvar) = &*self.wake;
            if let Ok(mut woken) = lock.lock() {
                if !*woken {
                    let (mut guard, _) = cvar
                        .wait_timeout(woken, wait)
                        .unwrap_or_else(|e| e.into_inner());
                    *guard = false;
                } else {
                    *woken = false;
                }
            }
        }
    }

    fn click(&mut self, x: f64, y: f64) {
        let now = self.now_ns();
        self.driver
            .push_pointer_data(PointerData::new(
                now,
                1,
                0,
                PointerKind::Mouse,
                PointerPhase::Down,
                [x, y],
                pointer_buttons::PRIMARY,
            ))
            .expect("pointer down");
        self.driver
            .push_pointer_data(PointerData::new(
                self.now_ns(),
                1,
                0,
                PointerKind::Mouse,
                PointerPhase::Up,
                [x, y],
                0,
            ))
            .expect("pointer up");
    }

    fn press_key(&mut self, physical: PhysicalKey, logical: LogicalKey, text: Option<&str>) {
        let now = self.now_ns();
        self.driver
            .push_raw_key_event(KeyEvent::new(
                now,
                1,
                physical,
                logical,
                KeyPhase::Down,
                Modifiers::empty(),
                text.map(str::to_owned),
            ))
            .expect("key down");
        self.driver
            .push_raw_key_event(KeyEvent::new(
                self.now_ns(),
                1,
                physical,
                logical,
                KeyPhase::Up,
                Modifiers::empty(),
                None,
            ))
            .expect("key up");
    }
}

fn has_non_uniform_pixels(rgba: &[u8]) -> bool {
    let first = &rgba[..4];
    rgba.chunks_exact(4).any(|px| px != first)
}

#[test]
fn cold_start_settles_to_idle_with_zero_polling_and_tears_down_cleanly() {
    let mut h = Harness::new([1280, 800], 1.0, 2, true);
    h.settle();

    let hint = h.driver.schedule_hint();
    assert!(!hint.continuous_redraw, "idle app must not request continuous redraw");
    assert!(!hint.has_ready_work, "settled app must have no ready work");
    if let Some(deadline_ns) = hint.next_deadline_ns {
        let delay = Duration::from_nanos(deadline_ns.saturating_sub(h.now_ns()));
        assert!(
            delay >= Duration::from_secs(30),
            "only long-horizon background timers (60s unread check) may remain when idle, got {delay:?}"
        );
    }
    assert!(!h.driver.wants_continuous_redraw());

    // Subsequent draw with no changes must skip acquire/replay/present.
    let idle_stats = h.draw_once();
    assert!(
        idle_stats.skipped_empty,
        "expected skipped_empty, got {idle_stats:?}"
    );

    let rgba = h.host.read_presented_rgba().expect("read rgba");
    assert_eq!(rgba.len(), 1280 * 800 * 4);
    assert!(has_non_uniform_pixels(&rgba), "home frame must not be blank");

    h.driver.on_close_requested();
    assert!(!h.driver.is_initialized());
    assert_eq!(
        h.driver.engine().slot_count(),
        0,
        "CloseRequested must destroy all UiEngine slots without leaks"
    );
}

#[test]
fn pointer_click_navigation_ime_and_back_ownership() {
    let mut h = Harness::new([1280, 800], 1.0, 2, true);
    h.settle();
    assert!(!h.driver.owns_back_navigation());
    assert!(!h.driver.app().wants_text());

    // Click the desktop rail search button (matches app/tests.rs coordinates).
    h.click(62.0, 524.0);
    h.settle();

    let snap: serde_json::Value =
        serde_json::from_str(&h.driver.app().fixture_snapshot_json().unwrap()).unwrap();
    assert_eq!(snap["route"], "search");
    assert!(h.driver.app().wants_text());
    assert!(h.driver.owns_back_navigation());

    let ime_cmds = h.driver.take_ime_commands();
    assert!(
        ime_cmds
            .iter()
            .any(|cmd| matches!(cmd, HostImeCommand::Open { .. })),
        "focusing search must emit HostImeCommand::Open: {ime_cmds:?}"
    );

    // First back blurs the editor; second back pops back to home.
    assert!(h.driver.push_back_requested().unwrap().handled);
    h.settle();
    assert!(!h.driver.app().wants_text());
    assert!(h.driver.owns_back_navigation());

    assert!(h.driver.push_back_requested().unwrap().handled);
    h.settle();
    let snap: serde_json::Value =
        serde_json::from_str(&h.driver.app().fixture_snapshot_json().unwrap()).unwrap();
    assert_eq!(snap["route"], "home");
    assert!(!h.driver.owns_back_navigation());

    h.driver.on_close_requested();
    assert_eq!(h.driver.engine().slot_count(), 0);
}

#[test]
fn partial_repaint_matches_full_repaint_pixel_for_pixel() {
    let mut h = Harness::new([1280, 800], 1.0, 1, true);
    h.settle();

    // Move keyboard focus with Tab: only the retained focus ring overlay changes.
    h.press_key(PhysicalKey::TAB, LogicalKey::TAB, None);
    let partial_stats = h.draw_once();
    assert!(
        !partial_stats.skipped_empty,
        "focus ring change must trigger a repaint"
    );
    assert!(
        !partial_stats.repaint_full,
        "single-buffer age=1 localized focus ring must use partial repaint, got {partial_stats:?}"
    );
    let partial_rgba = h.host.read_presented_rgba().expect("partial rgba");

    // Force a full repaint on the exact same engine state and compare pixels 1:1.
    let metrics = h.host.metrics();
    let _ = h.host.recreate_view(metrics).expect("recreate_view");
    let full_stats = h.draw_once();
    assert!(
        full_stats.repaint_full,
        "expected full repaint, got {full_stats:?}"
    );
    let full_rgba = h.host.read_presented_rgba().expect("full rgba");

    assert_eq!(
        partial_rgba, full_rgba,
        "3-phase partial repaint must match full repaint pixel-for-pixel"
    );

    // Next unchanged frame must skip completely.
    let empty_stats = h.draw_once();
    assert!(empty_stats.skipped_empty);

    h.driver.on_close_requested();
    assert_eq!(h.driver.engine().slot_count(), 0);
}

#[test]
fn offscreen_capture_abort_frame_preserves_partial_repaint_parity() {
    // Reduced motion off so clicking search triggers `freeze_page()` ->
    // `Scene::capture_page_offscreen` (`prepare_frame -> replay_frame -> abort_frame()`).
    let mut h = Harness::new([1280, 800], 1.0, 1, false);
    h.settle();

    // Trigger page navigation that executes offscreen page capture via `abort_frame()`.
    h.click(62.0, 524.0);
    h.settle();

    // Now move focus ring inside settled search page and assert partial repaint == full repaint!
    h.press_key(PhysicalKey::ESCAPE, LogicalKey::ESCAPE, None); // blur editor
    h.settle();
    h.press_key(PhysicalKey::TAB, LogicalKey::TAB, None);
    let partial_stats = h.draw_once();
    assert!(!partial_stats.skipped_empty);
    assert!(
        !partial_stats.repaint_full,
        "after capture_page_offscreen(abort_frame), primary surface must still perform exact partial repaint"
    );
    let partial_rgba = h.host.read_presented_rgba().expect("partial rgba");

    let metrics = h.host.metrics();
    let _ = h.host.recreate_view(metrics).expect("recreate_view");
    let full_stats = h.draw_once();
    assert!(
        full_stats.repaint_full,
        "expected full repaint, got {full_stats:?}"
    );
    let full_rgba = h.host.read_presented_rgba().expect("full rgba");

    assert_eq!(
        partial_rgba, full_rgba,
        "capture_page_offscreen(abort_frame) must never corrupt primary FramePump baseline"
    );

    h.driver.on_close_requested();
    assert_eq!(h.driver.engine().slot_count(), 0);
}

#[test]
fn reduced_motion_dark_theme_and_gpu_context_loss_recover_cleanly() {
    let mut h = Harness::new([1280, 800], 1.0, 2, false);
    h.settle();

    // Switch user setting to follow OS theme, then deliver OS Dark brightness.
    {
        let (engine, host_app) = h.driver.engine_and_app_mut();
        host_app.app_mut().unwrap().dispatch(
            engine,
            miaobili_lim::model::Action::Run(
                "settings.update",
                serde_json::json!({"themeMode": "system"}),
            ),
        );
    }
    h.settle();

    h.driver
        .on_platform_settings_changed(PlatformSettings {
            brightness: Some(Brightness::Dark),
            reduced_motion: Some(true),
            ..Default::default()
        })
        .expect("settings changed");
    h.settle();

    let bg = h.driver.background();
    assert!(
        bg.r < 0.2 && bg.g < 0.2 && bg.b < 0.2,
        "dark brightness must apply dark palette background: {bg:?}"
    );

    // Simulate GPU context loss -> rebuild -> clean full repaint recovery.
    let gpu_gen = h.host.on_gpu_context_lost(h.driver.engine_mut());
    h.driver
        .on_gpu_context_lost(gpu_gen)
        .expect("on_gpu_context_lost");
    let stats = h.draw_once();
    assert!(stats.repaint_full);
    let rgba = h.host.read_presented_rgba().expect("rgba after loss");
    assert!(has_non_uniform_pixels(&rgba));

    h.driver.on_close_requested();
    assert_eq!(h.driver.engine().slot_count(), 0);
}
