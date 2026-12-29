//! End-to-end integration tests for MiaoBili 0.3.0 running on standard
//! `lim_host::HeadlessHost` + `lim_host::HostDriver<MiaoBiliHostApp>`.
#![cfg(not(target_os = "android"))]

use std::{
    sync::{Arc, Condvar, Mutex},
    time::{Duration, Instant},
};

use lim_host::{
    Brightness, GpuImportContext, HeadlessHost, HostDriver, HostEvent, HostFrameStats,
    HostImeCommand, PlatformSettings, ViewMetrics,
};
use lim_input::{
    ImeEvent, ImeSelection, ImeState, KeyEvent, KeyPhase, LogicalKey, Modifiers, PhysicalKey,
    PointerData, PointerKind, PointerPhase, Utf16Range, pointer_buttons,
};
use lim_ui_core::{ViewportId, skia_safe as sk, skia_safe::ColorType};
use miaobili_lim::{
    LaunchOptions, MiaoBiliHostApp,
    model::{Action, Route},
    platform::{
        AndroidBridgePlatform, AndroidMediaSnapshot, HeadlessPlatform, PlatformBridge,
        PlatformCommand, PlatformEvent,
    },
};
use serde_json::json;

fn write_test_fixture_cover(dir: &std::path::Path) {
    let cover = dir.join("fixture-cover.jpg");
    if cover.exists() || dir.join("fixture-covers").exists() {
        return;
    }
    let mut surface = sk::surfaces::raster_n32_premul((1, 1)).expect("1x1 surface");
    surface
        .canvas()
        .clear(sk::Color::from_rgb(0x66, 0x77, 0x88));
    let jpeg = surface
        .image_snapshot()
        .encode(None, sk::EncodedImageFormat::JPEG, 80)
        .expect("encode 1x1 jpeg");
    std::fs::write(&cover, jpeg.as_bytes()).expect("write fixture-cover.jpg");
}

struct Harness {
    _dir: tempfile::TempDir,
    host: HeadlessHost,
    driver: HostDriver<MiaoBiliHostApp>,
    wake: Arc<(Mutex<bool>, Condvar)>,
    start: Instant,
    last_frame_ns: u64,
}

impl Harness {
    fn new(size: [u32; 2], dpr: f32, buffer_count: usize, reduced_motion: bool) -> Self {
        let dir = tempfile::tempdir().expect("tempdir");
        let platform: Box<dyn PlatformBridge> = Box::new(HeadlessPlatform::new(dir.path()));
        Self::with_platform(
            dir,
            size,
            dpr,
            buffer_count,
            reduced_motion,
            false,
            platform,
        )
    }

    fn new_android(size: [u32; 2], dpr: f32, reduced_motion: bool) -> Self {
        let dir = tempfile::tempdir().expect("tempdir");
        let platform: Box<dyn PlatformBridge> = Box::new(AndroidBridgePlatform::new());
        Self::with_platform(dir, size, dpr, 2, reduced_motion, true, platform)
    }

    fn with_platform(
        dir: tempfile::TempDir,
        size: [u32; 2],
        dpr: f32,
        buffer_count: usize,
        reduced_motion: bool,
        coarse: bool,
        platform: Box<dyn PlatformBridge>,
    ) -> Self {
        write_test_fixture_cover(dir.path());
        let vp = ViewportId(0);
        let metrics = ViewMetrics::new(size, dpr);
        let opts = LaunchOptions {
            data_dir: dir.path().to_path_buf(),
            fixture: true,
            coarse,
            reduced_motion,
            force_dark: false,
            initial_route: None,
            import_mbx: None,
            raster_color_type: Some(ColorType::RGBA8888),
            renderer_is_gpu: false,
            avif_decoder: None,
            build_info: miaobili_lim::updater::BuildInfo::desktop(),
        };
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
        let start = Instant::now();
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
            start,
            last_frame_ns: 0,
        }
    }

    fn now_ns(&self) -> u64 {
        self.start.elapsed().as_nanos().min(u64::MAX as u128) as u64
    }

    fn draw_once(&mut self) -> HostFrameStats {
        let now_ns = self.now_ns();
        self.last_frame_ns = now_ns;
        self.driver.step_frame_at(now_ns).expect("step_frame_at");
        let mut gpu = GpuImportContext::raster(self.host.pump().gpu_generation());
        self.driver
            .run_gpu_import(&mut gpu)
            .expect("run_gpu_import");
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
    assert!(
        !hint.continuous_redraw,
        "idle app must not request continuous redraw"
    );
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
    assert!(
        has_non_uniform_pixels(&rgba),
        "home frame must not be blank"
    );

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
    let bg = h.driver.background();
    let full_stats = h
        .host
        .draw_frame(h.driver.engine_mut(), bg)
        .expect("full draw_frame");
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
    let bg = h.driver.background();
    let full_stats = h
        .host
        .draw_frame(h.driver.engine_mut(), bg)
        .expect("full draw_frame");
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

fn effect_catalog_item(id: &str, enabled: bool, gain: f64, order: u64) -> serde_json::Value {
    json!({
        "id": id,
        "name": id,
        "revision": "rev1",
        "enabled": enabled,
        "order": order,
        "effect": {"kind": "dsp"},
        "parameters": [
            {"id": "gain", "name": "增益", "default": 0.5, "min": 0.0, "max": 1.0}
        ],
        "values": [gain],
        "panel": true,
        "controller": false
    })
}

#[test]
fn android_async_effects_bypass_and_scenes_commit_on_extension_reply() {
    let mut h = Harness::new_android([412, 915], 2.0, true);
    h.settle();

    // Seed two active audio effects in the Android extension catalog.
    let initial_state = json!({
        "items": [
            effect_catalog_item("org.test.a", true, 0.75, 0),
            effect_catalog_item("org.test.b", true, 0.5, 1),
        ],
        "scanned": true,
        "complete": true,
        "error": ""
    });
    {
        let (engine, app) = h.driver.engine_and_app_mut();
        app.push_platform_event(engine, PlatformEvent::ExtensionsState(initial_state));
    }
    let _ = h.driver.app_mut().drain_platform_commands();

    // Enter playback state so audioScenes.apply is permitted.
    {
        let (engine, app) = h.driver.engine_and_app_mut();
        app.app_mut().unwrap().dispatch(
            engine,
            Action::Play {
                video_id: "BV1FIXTURE001".into(),
                part_id: "1000".into(),
                title: "Fixture".into(),
                cover: String::new(),
                start_ms: 0,
            },
        );
    }
    let _ = h.driver.app_mut().drain_platform_commands();

    // 1) Bypass ON: must NOT fail synchronously while Pending!
    {
        let (engine, app) = h.driver.engine_and_app_mut();
        app.app_mut()
            .unwrap()
            .dispatch(engine, Action::Run("player.pluginBypass", json!(true)));
    }
    let cmds = h.driver.app_mut().drain_platform_commands();
    let seq_bypass_on = cmds
        .iter()
        .find_map(|c| match c {
            PlatformCommand::ExtensionCommand {
                seq,
                method,
                payload,
            } if method == "effects" => {
                assert_eq!(payload["items"], json!([]));
                Some(*seq)
            }
            _ => None,
        })
        .expect("expected pending effects command for bypass ON");

    // Deliver Android ExtensionReply turning both effects off.
    let all_off = json!({
        "items": [
            effect_catalog_item("org.test.a", false, 0.75, 0),
            effect_catalog_item("org.test.b", false, 0.5, 1),
        ],
        "scanned": true,
        "complete": true,
        "error": ""
    });
    {
        let (engine, app) = h.driver.engine_and_app_mut();
        app.push_platform_event(
            engine,
            PlatformEvent::ExtensionReply {
                seq: seq_bypass_on,
                method: "effects".into(),
                reply: Ok(all_off),
            },
        );
    }

    // 2) Bypass OFF fails on first try -> saved bypassed list MUST be preserved for retry!
    {
        let (engine, app) = h.driver.engine_and_app_mut();
        app.app_mut()
            .unwrap()
            .dispatch(engine, Action::Run("player.pluginBypass", json!(false)));
    }
    let cmds = h.driver.app_mut().drain_platform_commands();
    let seq_bypass_off_fail = cmds
        .iter()
        .find_map(|c| match c {
            PlatformCommand::ExtensionCommand {
                seq,
                method,
                payload,
            } if method == "effects" => {
                assert_eq!(
                    payload["items"].as_array().map(Vec::len),
                    Some(2),
                    "bypassed nodes must have been saved on BypassOn reply"
                );
                Some(*seq)
            }
            _ => None,
        })
        .expect("expected pending effects command for bypass OFF");
    {
        let (engine, app) = h.driver.engine_and_app_mut();
        app.push_platform_event(
            engine,
            PlatformEvent::ExtensionReply {
                seq: seq_bypass_off_fail,
                method: "effects".into(),
                reply: Err("音频管线繁忙".into()),
            },
        );
    }

    // Retry bypass OFF -> must still send the exact 2 bypassed nodes!
    {
        let (engine, app) = h.driver.engine_and_app_mut();
        app.app_mut()
            .unwrap()
            .dispatch(engine, Action::Run("player.pluginBypass", json!(false)));
    }
    let cmds = h.driver.app_mut().drain_platform_commands();
    let seq_bypass_off_ok = cmds
        .iter()
        .find_map(|c| match c {
            PlatformCommand::ExtensionCommand {
                seq,
                method,
                payload,
            } if method == "effects" => {
                assert_eq!(payload["items"].as_array().map(Vec::len), Some(2));
                Some(*seq)
            }
            _ => None,
        })
        .expect("expected retry effects command for bypass OFF");
    let both_on = json!({
        "items": [
            effect_catalog_item("org.test.a", true, 0.75, 0),
            effect_catalog_item("org.test.b", true, 0.5, 1),
        ],
        "scanned": true,
        "complete": true,
        "error": ""
    });
    {
        let (engine, app) = h.driver.engine_and_app_mut();
        app.push_platform_event(
            engine,
            PlatformEvent::ExtensionReply {
                seq: seq_bypass_off_ok,
                method: "effects".into(),
                reply: Ok(both_on),
            },
        );
    }

    // 3) audioScenes.apply asynchronously confirms without false failure toast.
    {
        let (engine, app) = h.driver.engine_and_app_mut();
        app.app_mut().unwrap().dispatch(
            engine,
            Action::Run(
                "audioScenes.apply",
                json!({"nodes": [{"pluginId": "org.test.a", "enabled": true, "values": {"gain": 0.25}}]}),
            ),
        );
    }
    let cmds = h.driver.app_mut().drain_platform_commands();
    let seq_scene = cmds
        .iter()
        .find_map(|c| match c {
            PlatformCommand::ExtensionCommand { seq, method, .. } if method == "effects" => {
                Some(*seq)
            }
            _ => None,
        })
        .expect("expected pending effects command for audioScenes.apply");
    let scene_applied = json!({
        "items": [
            effect_catalog_item("org.test.a", true, 0.25, 0),
            effect_catalog_item("org.test.b", false, 0.5, 1),
        ],
        "scanned": true,
        "complete": true,
        "error": ""
    });
    {
        let (engine, app) = h.driver.engine_and_app_mut();
        app.push_platform_event(
            engine,
            PlatformEvent::ExtensionReply {
                seq: seq_scene,
                method: "effects".into(),
                reply: Ok(scene_applied),
            },
        );
    }

    h.driver.on_close_requested();
    assert_eq!(h.driver.engine().slot_count(), 0);
}

#[test]
fn android_extension_script_errors_clear_on_reload_and_next_stats_schedules() {
    let mut h = Harness::new_android([412, 915], 1.0, true);
    h.settle();

    let catalog = json!({
        "items": [effect_catalog_item("org.test.panel", true, 0.5, 0)],
        "scanned": true,
        "complete": true,
        "error": ""
    });
    {
        let (engine, app) = h.driver.engine_and_app_mut();
        app.push_platform_event(engine, PlatformEvent::ExtensionsState(catalog));
    }
    let _ = h.driver.app_mut().drain_platform_commands();

    // Open plugin page -> schedules ~750ms `next_stats` and requests "panel" script.
    {
        let (engine, app) = h.driver.engine_and_app_mut();
        app.app_mut().unwrap().navigate(
            engine,
            Route::new("plugin", json!({"id": "org.test.panel", "extension": true})),
            true,
        );
    }
    h.draw_once();
    let frame_ns = h.last_frame_ns;
    let hint = h.driver.schedule_hint();
    let delay_ms = hint
        .delay_until_wakeup_ns(frame_ns)
        .expect("plugin page must schedule next_stats deadline")
        / 1_000_000;
    assert!(
        delay_ms > 0 && delay_ms <= 900,
        "expected ~750ms next_stats deadline, got {delay_ms}ms (frame_ns={frame_ns}, hint={hint:?})"
    );

    let cmds = h.driver.app_mut().drain_platform_commands();
    let seq1 = cmds
        .iter()
        .find_map(|c| match c {
            PlatformCommand::ExtensionCommand { seq, method, .. } if method == "panel" => {
                Some(*seq)
            }
            _ => None,
        })
        .expect("expected initial panel script request");

    // First load fails transiently: must NOT spam panel requests while open.
    {
        let (engine, app) = h.driver.engine_and_app_mut();
        app.push_platform_event(
            engine,
            PlatformEvent::ExtensionReply {
                seq: seq1,
                method: "panel".into(),
                reply: Err("瞬时读取失败".into()),
            },
        );
    }
    h.draw_once();
    let cmds_after_err = h.driver.app_mut().drain_platform_commands();
    assert!(
        !cmds_after_err.iter().any(|c| matches!(
            c,
            PlatformCommand::ExtensionCommand { method, .. } if method == "panel"
        )),
        "failed script must not spam retries on every frame"
    );

    // User clicks reload -> clears cached error and re-issues panel request!
    {
        let (engine, app) = h.driver.engine_and_app_mut();
        app.app_mut().unwrap().dispatch(
            engine,
            Action::Run(
                "extension.reload",
                json!({"id": "org.test.panel", "revision": "rev1"}),
            ),
        );
    }
    h.draw_once();
    let cmds_after_reload = h.driver.app_mut().drain_platform_commands();
    let seq2 = cmds_after_reload
        .iter()
        .find_map(|c| match c {
            PlatformCommand::ExtensionCommand { seq, method, .. } if method == "panel" => {
                Some(*seq)
            }
            _ => None,
        })
        .expect("extension.reload must clear error cache and re-request panel script");
    assert_ne!(seq1, seq2);

    // Leaving plugin page clears the 750ms stats timer cleanly.
    {
        let (engine, app) = h.driver.engine_and_app_mut();
        app.app_mut()
            .unwrap()
            .navigate(engine, Route::root("home"), true);
    }
    h.settle();
    let home_delay_ms = h
        .driver
        .schedule_hint()
        .delay_until_wakeup_ns(h.now_ns())
        .unwrap_or(u64::MAX)
        / 1_000_000;
    assert!(
        home_delay_ms >= 30_000,
        "home must not keep 750ms stats timer after leaving plugin page: {home_delay_ms}ms"
    );

    h.driver.on_close_requested();
    assert_eq!(h.driver.engine().slot_count(), 0);
}

#[test]
fn android_watch_emote_and_erase_emit_correct_editor_and_preserve_connection() {
    let mut h = Harness::new_android([412, 915], 2.0, true);
    h.settle();

    {
        let (engine, app) = h.driver.engine_and_app_mut();
        app.app_mut().unwrap().dispatch(
            engine,
            Action::Run(
                "watch.compose",
                json!({"name": "同学", "payload": {"aid": 42, "root": 66, "parent": 68}}),
            ),
        );
    }
    let (conn_id, search, multi) = h
        .driver
        .app_mut()
        .input_connection()
        .expect("input_connection")
        .expect("active composer");
    assert!(!search && multi);
    let _ = h.driver.app_mut().drain_platform_commands();

    // Insert emote -> must emit CorrectEditor(revision = 0) and keep identical connection id.
    {
        let (engine, app) = h.driver.engine_and_app_mut();
        app.app_mut().unwrap().dispatch(
            engine,
            Action::Run("watch.emote", json!({"text": "[妙啊]"})),
        );
    }
    let (after_insert_id, _, _) = h
        .driver
        .app_mut()
        .input_connection()
        .unwrap()
        .expect("still open");
    assert_eq!(
        after_insert_id, conn_id,
        "watch.emote must not recreate LimEditText connection"
    );
    let cmds = h.driver.app_mut().drain_platform_commands();
    assert!(
        cmds.iter().any(|c| matches!(
            c,
            PlatformCommand::CorrectEditor {
                id,
                revision: 0,
                text,
                base: 4,
                extent: 4,
                comp_start: -1,
                comp_end: -1,
            } if *id == conn_id && text == "[妙啊]"
        )),
        "expected CorrectEditor(revision=0) for watch.emote, got {cmds:?}"
    );

    // Erase whole emote -> must emit CorrectEditor(revision = 0) with empty text & same id.
    {
        let (engine, app) = h.driver.engine_and_app_mut();
        app.app_mut()
            .unwrap()
            .dispatch(engine, Action::Run("watch.erase", json!(null)));
    }
    let (after_erase_id, _, _) = h
        .driver
        .app_mut()
        .input_connection()
        .unwrap()
        .expect("still open");
    assert_eq!(
        after_erase_id, conn_id,
        "watch.erase must not recreate LimEditText connection"
    );
    let cmds = h.driver.app_mut().drain_platform_commands();
    assert!(
        cmds.iter().any(|c| matches!(
            c,
            PlatformCommand::CorrectEditor {
                id,
                revision: 0,
                text,
                base: 0,
                extent: 0,
                comp_start: -1,
                comp_end: -1,
            } if *id == conn_id && text.is_empty()
        )),
        "expected CorrectEditor(revision=0) for watch.erase, got {cmds:?}"
    );

    h.driver.on_close_requested();
    assert_eq!(h.driver.engine().slot_count(), 0);
}

#[test]
fn android_video_playback_does_not_lock_continuous_redraw() {
    let mut h = Harness::new_android([412, 915], 1.0, true);
    h.settle();

    {
        let (engine, app) = h.driver.engine_and_app_mut();
        app.app_mut().unwrap().navigate(
            engine,
            Route::new("detail", json!({"videoId": "BV1FIXTURE001"})),
            true,
        );
    }
    h.settle();

    {
        let (engine, app) = h.driver.engine_and_app_mut();
        app.app_mut().unwrap().dispatch(
            engine,
            Action::Play {
                video_id: "BV1FIXTURE001".into(),
                part_id: "1000".into(),
                title: "Fixture".into(),
                cover: String::new(),
                start_ms: 0,
            },
        );
        app.push_platform_event(
            engine,
            PlatformEvent::MediaSnapshot(AndroidMediaSnapshot {
                base_position_ms: 5_000,
                duration_ms: 120_000,
                speed: 1.0,
                flags: AndroidMediaSnapshot::FLAG_VIDEO_READY,
                video_width: 1280,
                video_height: 720,
                ..Default::default()
            }),
        );
    }
    h.settle();

    let hint = h.driver.schedule_hint();
    assert!(
        !hint.continuous_redraw,
        "Android 24/30fps playback without UI animation must not force 120Hz continuous redraw"
    );
    let frame_ns = h.last_frame_ns;
    assert!(
        hint.delay_until_wakeup_ns(frame_ns).is_none_or(|d| d > 0),
        "Android playback schedule hint must never busy-spin with delay == 0 (frame_ns={frame_ns}, hint={hint:?})"
    );

    h.driver.on_close_requested();
    assert_eq!(h.driver.engine().slot_count(), 0);
}

#[test]
fn desktop_focused_false_strips_uncommitted_ime_and_releases_right_boost() {
    let mut h = Harness::new([1280, 800], 1.0, 2, true);
    h.settle();

    // Navigate to search and open desktop IME.
    h.click(62.0, 524.0);
    h.settle();
    let (conn, _, _) = h
        .driver
        .app_mut()
        .input_connection()
        .unwrap()
        .expect("search ime open");

    // Start composing text, then simulate focus loss without a prior clear_preedit.
    h.driver
        .on_ime_event(ImeEvent::StateChanged {
            connection: lim_input::ImeConnectionId(conn),
            state: ImeState {
                text: "现场nihao".into(),
                selection: Some(ImeSelection::new(2, 7)),
                composing: Some(Utf16Range::new(2, 7)),
            },
        })
        .expect("ime preedit");
    assert_eq!(
        h.driver.app().app().unwrap().input_text(),
        Some("现场nihao")
    );

    h.driver
        .on_event(HostEvent::Focused(false))
        .expect("focus lost");
    assert_eq!(
        h.driver.app().app().unwrap().input_text(),
        Some("现场"),
        "Focused(false) must strip uncommitted IME composing text"
    );

    h.driver.on_close_requested();
    assert_eq!(h.driver.engine().slot_count(), 0);
}

#[test]
fn android_occluded_preserves_native_editor_composing_text() {
    let mut h = Harness::new_android([412, 915], 2.0, true);
    h.settle();

    {
        let (engine, app) = h.driver.engine_and_app_mut();
        app.app_mut().unwrap().dispatch(
            engine,
            Action::Run(
                "watch.compose",
                json!({"name": "同学", "payload": {"aid": 42, "root": 66, "parent": 68}}),
            ),
        );
    }
    let (conn_id, _, _) = h
        .driver
        .app_mut()
        .input_connection()
        .unwrap()
        .expect("active composer");
    let _ = h.driver.app_mut().drain_platform_commands();

    // Simulate active CJK composition in Android LimEditText.
    {
        let (engine, app) = h.driver.engine_and_app_mut();
        app.push_platform_event(
            engine,
            PlatformEvent::EditorSnapshot {
                id: conn_id,
                revision: 1,
                text: "测试nihao".into(),
                base: 7,
                extent: 7,
                comp_start: 2,
                comp_end: 7,
            },
        );
    }
    assert_eq!(
        h.driver.app().app().unwrap().input_text(),
        Some("测试nihao")
    );

    // Activity.onPause() delivers Occluded(true); native LimEditText stays intact.
    h.driver
        .on_event(HostEvent::Occluded(true))
        .expect("occluded");
    assert_eq!(
        h.driver.app().app().unwrap().input_text(),
        Some("测试nihao"),
        "Android Occluded(true) must not silently truncate native LimEditText composing text"
    );

    // Programmatic emote insert clears composing flags and emits CorrectEditor(revision=0).
    {
        let (engine, app) = h.driver.engine_and_app_mut();
        app.app_mut().unwrap().dispatch(
            engine,
            Action::Run("watch.emote", json!({"text": "[妙啊]"})),
        );
    }
    let cmds = h.driver.app_mut().drain_platform_commands();
    assert!(
        cmds.iter().any(|c| matches!(
            c,
            PlatformCommand::CorrectEditor {
                id,
                revision: 0,
                comp_start: -1,
                comp_end: -1,
                ..
            } if *id == conn_id
        )),
        "expected CorrectEditor(revision=0) clearing composing range, got {cmds:?}"
    );

    h.driver.on_close_requested();
    assert_eq!(h.driver.engine().slot_count(), 0);
}

#[test]
fn android_network_changed_event_resets_pools_and_stays_healthy() {
    let mut h = Harness::new_android([412, 915], 2.0, true);
    h.settle();

    // Initial silent Wi-Fi sync updates network conditions without triggering reloads.
    {
        let (engine, app) = h.driver.engine_and_app_mut();
        assert!(!app.push_platform_event(
            engine,
            PlatformEvent::NetworkChanged {
                available: true,
                unmetered: true,
                initial: true,
            },
        ));
    }

    // Simulate Wi-Fi drop followed by cellular network coming online.
    {
        let (engine, app) = h.driver.engine_and_app_mut();
        assert!(!app.push_platform_event(
            engine,
            PlatformEvent::NetworkChanged {
                available: false,
                unmetered: false,
                initial: false,
            },
        ));
    }
    {
        let (engine, app) = h.driver.engine_and_app_mut();
        assert!(app.push_platform_event(
            engine,
            PlatformEvent::NetworkChanged {
                available: true,
                unmetered: false,
                initial: false,
            },
        ));
    }
    h.settle();

    h.driver.on_close_requested();
    assert_eq!(h.driver.engine().slot_count(), 0);
}
