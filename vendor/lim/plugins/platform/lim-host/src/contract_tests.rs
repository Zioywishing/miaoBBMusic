//! Shared observable behavior contract tests for `lim-host` (Blueprint §24).

#![forbid(unsafe_code)]

use lim_ui_core::{
    Background, BoundsPolicy, Damage, DrawOp, Prop, Reactive, RepaintRegion, ReplayRequest, Slot,
    UiEngine, ViewportId, VisualSpec, skia_safe as sk, taffy,
};

use crate::damage::{DamageHistory, RepaintRegionOwned};
use crate::headless::HeadlessHost;
use crate::types::{HostError, ViewMetrics};

/// Verifies the multi-buffer [`DamageHistory`] contract (Blueprint §15.3 & §24):
/// - `buffer_age == 0` -> `Full`
/// - `buffer_age == 1` -> current `D_n`
/// - `buffer_age == 2` -> `D_n ∪ D_{n-1}`
/// - `buffer_age == 3` -> `D_n ∪ D_{n-1} ∪ D_{n-2}`
/// - `buffer_age > entries.len()` / overflow -> `Full`
/// - `Damage::Full` in current or required history -> `Full`
/// - `Damage::Empty` non-advancement when skipped
/// - `on_abort()` does NOT advance history or `present_serial`
/// - `on_surface_reset()` increments `surface_generation` and clears history
/// - Repair region `R_n` is NEVER written back into committed content history `D_n`.
pub fn verify_damage_history_contract() {
    let vp_size = sk::Size::new(200.0, 100.0);
    let dpr = 2.0;

    let d1 = Damage::Rect(sk::Rect::from_xywh(10.0, 10.0, 20.0, 20.0));
    let d2 = Damage::Rect(sk::Rect::from_xywh(50.0, 10.0, 20.0, 20.0));
    let d3 = Damage::Rect(sk::Rect::from_xywh(90.0, 10.0, 20.0, 20.0));
    let d4 = Damage::Rect(sk::Rect::from_xywh(130.0, 10.0, 20.0, 20.0));

    let r1 = d1.to_device_irect(vp_size, dpr).expect("r1");
    let r2 = d2.to_device_irect(vp_size, dpr).expect("r2");
    let r3 = d3.to_device_irect(vp_size, dpr).expect("r3");
    let r4 = d4.to_device_irect(vp_size, dpr).expect("r4");

    let mut hist = DamageHistory::with_capacity(3).expect("capacity 3");
    assert_eq!(hist.surface_generation(), 0);
    assert_eq!(hist.present_serial(), 0);
    assert!(hist.is_empty());

    // Age 0 always forces Full
    assert_eq!(hist.repair_region(d1, 0, vp_size, dpr), RepaintRegionOwned::Full);
    assert_eq!(
        hist.repair_region(Damage::Empty, 0, vp_size, dpr),
        RepaintRegionOwned::Full
    );

    // Age 1 on empty history needs 0 historical entries -> just D_1
    assert_eq!(
        hist.repair_region(d1, 1, vp_size, dpr),
        RepaintRegionOwned::Rects(vec![r1])
    );

    // Age 2 on empty history lacks D_{n-1} -> Full
    assert_eq!(hist.repair_region(d1, 2, vp_size, dpr), RepaintRegionOwned::Full);

    // Commit D1
    hist.record_present(d1);
    assert_eq!(hist.present_serial(), 1);
    assert_eq!(hist.len(), 1);

    // Age 2 now unions D2 ∪ D1; Age 3 still lacks D_{n-2} -> Full
    assert_eq!(
        hist.repair_region(d2, 2, vp_size, dpr),
        RepaintRegionOwned::Rects(vec![r2, r1])
    );
    assert_eq!(hist.repair_region(d2, 3, vp_size, dpr), RepaintRegionOwned::Full);

    // Abort MUST NOT advance history or present_serial
    hist.on_abort();
    assert_eq!(hist.present_serial(), 1);
    assert_eq!(hist.len(), 1);

    // Commit D2, then D3
    hist.record_present(d2);
    hist.record_present(d3);
    assert_eq!(hist.present_serial(), 3);
    assert_eq!(hist.len(), 3);

    // Age 3 on D4 -> D4 ∪ D3 ∪ D2 (does NOT pull in D1!)
    assert_eq!(
        hist.repair_region(d4, 3, vp_size, dpr),
        RepaintRegionOwned::Rects(vec![r4, r3, r2])
    );

    // Age 4 on D4 -> D4 ∪ D3 ∪ D2 ∪ D1 (exact capacity = 3 history entries)
    assert_eq!(
        hist.repair_region(d4, 4, vp_size, dpr),
        RepaintRegionOwned::Rects(vec![r4, r3, r2, r1])
    );

    // Age 5 overflows capacity (needs 4 history entries > max_entries 3) -> Full
    assert_eq!(hist.repair_region(d4, 5, vp_size, dpr), RepaintRegionOwned::Full);

    // Commit D4 (logical D_n ONLY, NEVER repair R_n!) -> evicts D1, keeps [D2, D3, D4]
    hist.record_present(d4);
    assert_eq!(hist.present_serial(), 4);
    assert_eq!(hist.len(), 3);

    // Next frame with Damage::Empty and age 2 only needs D4
    assert_eq!(
        hist.repair_region(Damage::Empty, 2, vp_size, dpr),
        RepaintRegionOwned::Rects(vec![r4])
    );

    // Current Damage::Full always forces Full
    assert_eq!(
        hist.repair_region(Damage::Full, 1, vp_size, dpr),
        RepaintRegionOwned::Full
    );

    // Empty history with Empty current damage at age 1 -> empty Rects (skippable)
    let mut empty_hist = DamageHistory::new();
    empty_hist.record_present(Damage::Empty);
    assert_eq!(
        empty_hist.repair_region(Damage::Empty, 2, vp_size, dpr),
        RepaintRegionOwned::Rects(Vec::new())
    );

    // Historical Damage::Full inside age window forces Full
    hist.record_present(Damage::Full);
    assert_eq!(hist.repair_region(d1, 2, vp_size, dpr), RepaintRegionOwned::Full);

    // Surface reset increments surface_generation and clears entries without touching present_serial
    let prev_serial = hist.present_serial();
    hist.on_surface_reset();
    assert_eq!(hist.surface_generation(), 1);
    assert_eq!(hist.present_serial(), prev_serial);
    assert!(hist.is_empty());
    assert_eq!(hist.repair_region(d1, 2, vp_size, dpr), RepaintRegionOwned::Full);
}

struct ParityScene {
    engine: UiEngine,
    viewport: ViewportId,
    mover_slot: Slot<sk::Matrix>,
    far_slot: Slot<sk::Matrix>,
}

impl ParityScene {
    fn build(metrics: ViewMetrics) -> Self {
        let mut engine = UiEngine::new();
        let viewport = ViewportId(0);
        let root_style = taffy::Style {
            size: taffy::Size {
                width: taffy::Dimension::percent(1.0),
                height: taffy::Dimension::percent(1.0),
            },
            ..Default::default()
        };
        let root = engine
            .create_viewport(
                viewport,
                metrics.logical_sk_size(),
                metrics.device_pixel_ratio,
                root_style,
            )
            .expect("create_viewport");

        // Static striped backdrop background so blur refraction has rich high-contrast edges.
        let mut stripe_paint = sk::Paint::default();
        stripe_paint.set_color4f(sk::Color4f::new(0.18, 0.24, 0.34, 1.0), None);
        let bg_node = engine
            .create_node(
                viewport,
                taffy::Style {
                    position: taffy::Position::Absolute,
                    inset: taffy::Rect {
                        left: taffy::LengthPercentageAuto::length(0.0),
                        top: taffy::LengthPercentageAuto::length(0.0),
                        right: taffy::LengthPercentageAuto::auto(),
                        bottom: taffy::LengthPercentageAuto::auto(),
                    },
                    size: taffy::Size {
                        width: taffy::Dimension::length(120.0),
                        height: taffy::Dimension::length(180.0),
                    },
                    ..Default::default()
                },
                VisualSpec {
                    content: vec![DrawOp::Shape {
                        geometry: None,
                        paint: Reactive::Static(stripe_paint),
                        bounds: BoundsPolicy::Auto,
                    }],
                    ..Default::default()
                },
            )
            .expect("bg_node");
        engine.append_child(root, bg_node).expect("append bg");

        // Moving bright card that slides across and underneath the Backdrop glass node.
        let mover_slot = engine.create_slot(sk::Matrix::translate((16.0, 20.0)));
        let mut mover_paint = sk::Paint::default();
        mover_paint.set_color4f(sk::Color4f::new(0.95, 0.42, 0.22, 1.0), None);
        let mover_node = engine
            .create_node(
                viewport,
                taffy::Style {
                    position: taffy::Position::Absolute,
                    inset: taffy::Rect {
                        left: taffy::LengthPercentageAuto::length(0.0),
                        top: taffy::LengthPercentageAuto::length(0.0),
                        right: taffy::LengthPercentageAuto::auto(),
                        bottom: taffy::LengthPercentageAuto::auto(),
                    },
                    size: taffy::Size {
                        width: taffy::Dimension::length(48.0),
                        height: taffy::Dimension::length(48.0),
                    },
                    ..Default::default()
                },
                VisualSpec {
                    transform: Prop::Slot(mover_slot),
                    content: vec![DrawOp::Shape {
                        geometry: None,
                        paint: Reactive::Static(mover_paint),
                        bounds: BoundsPolicy::Auto,
                    }],
                    ..Default::default()
                },
            )
            .expect("mover_node");
        engine.append_child(root, mover_node).expect("append mover");

        // Unrelated distant indicator outside the Backdrop blur radius.
        let far_slot = engine.create_slot(sk::Matrix::translate((188.0, 12.0)));
        let mut far_paint = sk::Paint::default();
        far_paint.set_color4f(sk::Color4f::new(0.20, 0.85, 0.55, 1.0), None);
        let far_node = engine
            .create_node(
                viewport,
                taffy::Style {
                    position: taffy::Position::Absolute,
                    inset: taffy::Rect {
                        left: taffy::LengthPercentageAuto::length(0.0),
                        top: taffy::LengthPercentageAuto::length(0.0),
                        right: taffy::LengthPercentageAuto::auto(),
                        bottom: taffy::LengthPercentageAuto::auto(),
                    },
                    size: taffy::Size {
                        width: taffy::Dimension::length(20.0),
                        height: taffy::Dimension::length(20.0),
                    },
                    ..Default::default()
                },
                VisualSpec {
                    transform: Prop::Slot(far_slot),
                    content: vec![DrawOp::Shape {
                        geometry: None,
                        paint: Reactive::Static(far_paint),
                        bounds: BoundsPolicy::Auto,
                    }],
                    ..Default::default()
                },
            )
            .expect("far_node");
        engine.append_child(root, far_node).expect("append far");

        // Backdrop blur glass overlay positioned in the lower-left quadrant.
        let blur = sk::image_filters::blur((6.0, 6.0), sk::TileMode::Clamp, None, None)
            .expect("blur filter");
        let mut tint_paint = sk::Paint::default();
        tint_paint.set_color4f(sk::Color4f::new(1.0, 1.0, 1.0, 0.14), None);
        let glass_node = engine
            .create_node(
                viewport,
                taffy::Style {
                    position: taffy::Position::Absolute,
                    inset: taffy::Rect {
                        left: taffy::LengthPercentageAuto::length(40.0),
                        top: taffy::LengthPercentageAuto::length(64.0),
                        right: taffy::LengthPercentageAuto::auto(),
                        bottom: taffy::LengthPercentageAuto::auto(),
                    },
                    size: taffy::Size {
                        width: taffy::Dimension::length(96.0),
                        height: taffy::Dimension::length(64.0),
                    },
                    ..Default::default()
                },
                VisualSpec {
                    z_index: 10,
                    content: vec![
                        DrawOp::Backdrop {
                            filter: Reactive::Static(blur),
                            tile_mode: sk::TileMode::Clamp,
                            bounds: BoundsPolicy::Auto,
                        },
                        DrawOp::Shape {
                            geometry: None,
                            paint: Reactive::Static(tint_paint),
                            bounds: BoundsPolicy::Auto,
                        },
                    ],
                    ..Default::default()
                },
            )
            .expect("glass_node");
        engine.append_child(root, glass_node).expect("append glass");

        Self {
            engine,
            viewport,
            mover_slot,
            far_slot,
        }
    }

    fn set_positions(&mut self, mover: (f32, f32), far: (f32, f32)) {
        self.engine
            .set_slot(self.mover_slot, sk::Matrix::translate(mover))
            .expect("set mover_slot");
        self.engine
            .set_slot(self.far_slot, sk::Matrix::translate(far))
            .expect("set far_slot");
    }

    fn render_full_reference(&mut self, physical_size: [u32; 2], background: sk::Color4f) -> Vec<u8> {
        let info = sk::ImageInfo::new(
            (physical_size[0] as i32, physical_size[1] as i32),
            sk::ColorType::RGBA8888,
            sk::AlphaType::Premul,
            None,
        );
        let mut surface = sk::surfaces::raster(&info, None, None).expect("ref raster");
        let frame = self.engine.prepare_frame(self.viewport).expect("ref prepare");
        frame
            .replay_frame(
                surface.canvas(),
                ReplayRequest {
                    repaint: RepaintRegion::Full,
                    background: Background::Clear(background),
                },
            )
            .expect("ref replay");
        frame.commit_frame();

        let row_bytes = physical_size[0] as usize * 4;
        let mut pixels = vec![0u8; row_bytes * physical_size[1] as usize];
        assert!(surface.read_pixels(&info, &mut pixels, row_bytes, (0, 0)));
        pixels
    }
}

/// Verifies triple-buffered [`HeadlessHost`] (`buffer_age = 3`) produces **bit-for-bit identical
/// RGBA pixels** to full repaint across:
/// - Moving shapes & `DrawOp::Backdrop` blur layers
/// - Steady-state triple-buffered partial frames (`age = 3`)
/// - `Damage::Empty` skipped frames (no swapchain/history advance)
/// - Failed-present injection (`abort_frame` + per-buffer invalidation recovery)
/// - Resize + DPR change (`1.0 -> 2.0`)
/// - `on_gpu_context_lost` recovery.
pub fn verify_multibuffer_headless_parity() {
    let bg = sk::Color4f::new(0.06, 0.08, 0.12, 1.0);
    let metrics_1x = ViewMetrics::new([240, 180], 1.0);

    let mut host_scene = ParityScene::build(metrics_1x);
    let mut ref_scene = ParityScene::build(metrics_1x);

    let mut host = HeadlessHost::new(host_scene.viewport, metrics_1x, 3).expect("HeadlessHost(3)");
    let token = host.view_token();

    // Frames 1..=3: fill all 3 virgin buffers (`age = 0 -> Full`).
    let warmup_steps = [
        ((16.0, 20.0), (188.0, 12.0)),
        ((36.0, 48.0), (192.0, 14.0)),
        ((58.0, 72.0), (196.0, 18.0)),
    ];
    for (idx, &(mover, far)) in warmup_steps.iter().enumerate() {
        host_scene.set_positions(mover, far);
        ref_scene.set_positions(mover, far);

        let stats = host
            .draw_frame(&mut host_scene.engine, bg)
            .expect("warmup frame");
        assert_eq!(host.last_buffer_age(), Some(0));
        assert!(stats.repaint_full, "virgin buffer {idx} must repaint full");
        assert!(!stats.skipped_empty);
        assert_eq!(stats.present_serial, (idx + 1) as u64);

        let actual = host.read_presented_rgba().expect("read host");
        let expected = ref_scene.render_full_reference(metrics_1x.physical_size, bg);
        assert_eq!(actual, expected, "pixel mismatch on warmup frame {idx}");
    }

    // Frames 4..=6: steady-state triple-buffered partial repaint (`age = 3`, NOT full!).
    let steady_steps = [
        ((80.0, 84.0), (200.0, 22.0)),
        ((96.0, 76.0), (204.0, 26.0)),
        ((96.0, 76.0), (210.0, 30.0)), // far-only move outside backdrop blur radius!
    ];
    for (idx, &(mover, far)) in steady_steps.iter().enumerate() {
        host_scene.set_positions(mover, far);
        ref_scene.set_positions(mover, far);

        let stats = host
            .draw_frame(&mut host_scene.engine, bg)
            .expect("steady partial frame");
        assert_eq!(host.last_buffer_age(), Some(3));
        assert!(
            !stats.repaint_full,
            "steady triple-buffered frame {idx} should use partial repair"
        );
        assert!(!stats.skipped_empty);

        let actual = host.read_presented_rgba().expect("read host");
        let expected = ref_scene.render_full_reference(metrics_1x.physical_size, bg);
        assert_eq!(actual, expected, "pixel mismatch on steady frame {idx}");
    }

    // Frame 7: `Damage::Empty` — must skip replay/present without advancing present_serial!
    let serial_before_empty = host.present_serial();
    let empty_stats = host
        .draw_frame(&mut host_scene.engine, bg)
        .expect("empty damage frame");
    assert_eq!(empty_stats.logical_damage, Damage::Empty);
    assert!(empty_stats.skipped_empty);
    assert!(empty_stats.paint_stats.is_none());
    assert_eq!(empty_stats.repaint_area_px, 0);
    assert_eq!(host.present_serial(), serial_before_empty);

    let actual_empty = host.read_presented_rgba().expect("read after empty");
    let expected_empty = ref_scene.render_full_reference(metrics_1x.physical_size, bg);
    assert_eq!(actual_empty, expected_empty, "pixel mismatch on empty frame");

    // Frame 8: Inject present failure — must abort engine frame, keep present_serial unchanged,
    // invalidate the polluted buffer, and recover cleanly across subsequent frames!
    host_scene.set_positions((64.0, 92.0), (190.0, 34.0));
    ref_scene.set_positions((64.0, 92.0), (190.0, 34.0));
    host.fail_next_present();
    let err = host
        .draw_frame(&mut host_scene.engine, bg)
        .expect_err("injected present failure");
    assert!(matches!(err, HostError::PresentFailed(_)));
    assert_eq!(host.present_serial(), serial_before_empty);

    // Next 3 frames cycle through the 2 surviving buffers (age 3 -> partial) AND the invalidated
    // buffer (age 0 -> full), proving exact pixel parity on every single buffer!
    let recovery_steps = [
        ((64.0, 92.0), (190.0, 34.0)),
        ((48.0, 68.0), (184.0, 20.0)),
        ((30.0, 44.0), (180.0, 14.0)),
    ];
    let mut saw_invalidated_full_recovery = false;
    for (idx, &(mover, far)) in recovery_steps.iter().enumerate() {
        host_scene.set_positions(mover, far);
        ref_scene.set_positions(mover, far);

        let stats = host
            .draw_frame(&mut host_scene.engine, bg)
            .expect("post-abort recovery frame");
        if host.last_buffer_age() == Some(0) {
            assert!(stats.repaint_full);
            saw_invalidated_full_recovery = true;
        }
        let actual = host.read_presented_rgba().expect("read recovery");
        let expected = ref_scene.render_full_reference(metrics_1x.physical_size, bg);
        assert_eq!(
            actual, expected,
            "pixel mismatch on post-abort recovery frame {idx}"
        );
    }
    assert!(
        saw_invalidated_full_recovery,
        "polluted buffer must eventually report age=0 and trigger full recovery repaint"
    );

    // Resize + DPR change (1.0 -> 2.0, logical 240x180 -> 200x150, physical 400x300)
    let gen_before_resize = host.surface_generation();
    let metrics_2x = ViewMetrics::new([400, 300], 2.0);
    host.update_metrics(&mut host_scene.engine, token, metrics_2x)
        .expect("update_metrics resize+dpr");
    ref_scene
        .engine
        .set_viewport_size(
            ref_scene.viewport,
            metrics_2x.logical_sk_size(),
            metrics_2x.device_pixel_ratio,
        )
        .expect("ref resize");
    assert_eq!(host.surface_generation(), gen_before_resize + 1);

    let resize_stats = host
        .draw_frame(&mut host_scene.engine, bg)
        .expect("post-resize frame");
    assert!(resize_stats.repaint_full);
    assert_eq!(host.last_buffer_age(), Some(0));
    let actual_2x = host.read_presented_rgba().expect("read 2x");
    let expected_2x = ref_scene.render_full_reference(metrics_2x.physical_size, bg);
    assert_eq!(actual_2x, expected_2x, "pixel mismatch after resize + DPR=2");

    // GPU Context Lost recovery (Blueprint §16.4)
    let gen_before_ctx_lost = host.surface_generation();
    let gpu_gen = host.on_gpu_context_lost(&mut host_scene.engine);
    ref_scene.engine.on_gpu_context_lost();
    assert_eq!(gpu_gen, 1);
    assert_eq!(host.surface_generation(), gen_before_ctx_lost + 1);

    host_scene.set_positions((72.0, 56.0), (160.0, 16.0));
    ref_scene.set_positions((72.0, 56.0), (160.0, 16.0));
    let ctx_stats = host
        .draw_frame(&mut host_scene.engine, bg)
        .expect("post-context-lost frame");
    assert!(ctx_stats.repaint_full);
    assert_eq!(host.last_buffer_age(), Some(0));
    let actual_ctx = host.read_presented_rgba().expect("read post-context-lost");
    let expected_ctx = ref_scene.render_full_reference(metrics_2x.physical_size, bg);
    assert_eq!(
        actual_ctx, expected_ctx,
        "pixel mismatch after on_gpu_context_lost recovery"
    );
}
