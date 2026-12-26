use lim_input_router::{
    HitTestResult, MAX_BUTTON_INDEX, PointerDeviceKind, PointerEvent, RouterError, TopologyEvent,
    TopologyRouter,
};
use lim_ui_core::skia_safe::{Matrix, Point, RRect, Rect, Size};
use lim_ui_core::taffy::prelude::*;
use lim_ui_core::NodeId;
use lim_ui_core::*;

fn fixed_box(w: f32, h: f32) -> Style {
    Style {
        size: lim_ui_core::taffy::Size {
            width: length(w),
            height: length(h),
        },
        ..Default::default()
    }
}

fn abs_box(x: f32, y: f32, w: f32, h: f32) -> Style {
    Style {
        position: Position::Absolute,
        inset: lim_ui_core::taffy::Rect {
            left: length(x),
            top: length(y),
            right: auto(),
            bottom: auto(),
        },
        size: lim_ui_core::taffy::Size {
            width: length(w),
            height: length(h),
        },
        ..Default::default()
    }
}

fn assert_point_approx(actual: Point, expected: Point) {
    assert!(
        (actual.x - expected.x).abs() < 1e-4 && (actual.y - expected.y).abs() < 1e-4,
        "expected point ({}, {}), got ({}, {})",
        expected.x,
        expected.y,
        actual.x,
        actual.y
    );
}

#[test]
fn test_viewport_identity_isolation_and_multi_pointer_revalidation() {
    let mut engine = UiEngine::new();
    let vp1 = ViewportId(1);
    let vp2 = ViewportId(2);
    let root1 = engine
        .create_viewport(vp1, Size::new(200.0, 200.0), 1.0, fixed_box(200.0, 200.0))
        .unwrap();
    let root2 = engine
        .create_viewport(vp2, Size::new(200.0, 200.0), 1.0, fixed_box(200.0, 200.0))
        .unwrap();

    let btn_a = engine
        .create_node(vp1, abs_box(0.0, 0.0, 80.0, 80.0), VisualSpec::default())
        .unwrap();
    let radius_slot = engine.create_slot(40.0f32);
    let btn_b = engine
        .create_node(
            vp1,
            abs_box(100.0, 0.0, 80.0, 80.0),
            VisualSpec {
                shape: Reactive::dynamic(
                    [Dependency::from(radius_slot), Dependency::SelfSize],
                    move |ctx| {
                        let r = *ctx.read(radius_slot)?;
                        let sz = ctx.self_size();
                        Ok(NodeShape::RRect(RRect::new_rect_xy(
                            Rect::from_wh(sz.width, sz.height),
                            r,
                            r,
                        )))
                    },
                ),
                ..Default::default()
            },
        )
        .unwrap();
    engine.append_child(root1, btn_a).unwrap();
    engine.append_child(root1, btn_b).unwrap();

    let mut router = TopologyRouter::new();

    // Snapshot carries its own ViewportId (impossible to mismatch viewport and snapshot).
    {
        let snap2 = engine.spatial_snapshot(vp2).unwrap();
        assert_eq!(snap2.viewport(), vp2);
        let r_vp2 = router
            .route_pointer(PointerEvent::mouse_move(1, Point::new(10.0, 10.0)), &snap2)
            .unwrap();
        assert_eq!(r_vp2.target, Some(root2));
    }

    // Focus btn_a; attempting to focus vp2's root2 against snap1 fails WITHOUT clearing focus!
    {
        let snap1 = engine.spatial_snapshot(vp1).unwrap();
        router.set_focus(Some(btn_a), &snap1).unwrap();
        assert_eq!(
            router.set_focus(Some(root2), &snap1),
            Err(RouterError::Spatial(SpatialError::NotInVisualPlan(root2)))
        );
        assert_eq!(router.focused_node(vp1), Some(btn_a));

        // Park pointer 1 and pointer 2 on corner (102, 2) of btn_b (currently outside r=40).
        for pid in [1, 2] {
            let r = router
                .route_pointer(PointerEvent::mouse_move(pid, Point::new(102.0, 2.0)), &snap1)
                .unwrap();
            assert_eq!(r.target, Some(root1));
        }
    }

    // Shrink radius 40 -> 0; move ONLY pointer 1; pointer 2 MUST still need revalidation!
    engine.set_slot(radius_slot, 0.0).unwrap();
    {
        let snap1 = engine.spatial_snapshot(vp1).unwrap();
        let r1 = router
            .route_pointer(PointerEvent::mouse_move(1, Point::new(102.0, 2.0)), &snap1)
            .unwrap();
        assert_eq!(r1.target, Some(btn_b));
        assert!(router.needs_revalidation(&snap1));
        let rev = router.reconcile(&snap1).unwrap();
        assert!(rev.contains(&TopologyEvent::PointerEnter {
            viewport: vp1,
            pointer_id: 2,
            target: btn_b
        }));
        assert!(!router.needs_revalidation(&snap1));
    }
}

#[test]
fn test_explicit_capture_release_resyncs_hover_and_multibutton_capture_contract() {
    let mut engine = UiEngine::new();
    let vp = ViewportId(1);
    let root = engine
        .create_viewport(vp, Size::new(200.0, 100.0), 1.0, fixed_box(200.0, 100.0))
        .unwrap();
    let btn_a = engine
        .create_node(vp, abs_box(0.0, 0.0, 80.0, 80.0), VisualSpec::default())
        .unwrap();
    let btn_b = engine
        .create_node(vp, abs_box(100.0, 0.0, 80.0, 80.0), VisualSpec::default())
        .unwrap();
    engine.append_child(root, btn_a).unwrap();
    engine.append_child(root, btn_b).unwrap();

    let mut router = TopologyRouter::new();
    let snap = engine.spatial_snapshot(vp).unwrap();

    // Hover A -> Capture A -> Move over B -> Explicit Release -> MUST emit Leave(A) + Enter(B)!
    router
        .route_pointer(PointerEvent::mouse_move(1, Point::new(20.0, 20.0)), &snap)
        .unwrap();
    router.set_pointer_capture(1, Some(btn_a), &snap).unwrap();
    let drag = router
        .route_pointer(PointerEvent::mouse_move(1, Point::new(120.0, 20.0)), &snap)
        .unwrap();
    assert_eq!(drag.target, Some(btn_a));
    assert!(drag.lifecycle_events.is_empty());

    let release_evs = router.set_pointer_capture(1, None, &snap).unwrap();
    assert!(release_evs.contains(&TopologyEvent::PointerLeave {
        viewport: vp,
        pointer_id: 1,
        target: btn_a
    }));
    assert!(release_evs.contains(&TopologyEvent::PointerEnter {
        viewport: vp,
        pointer_id: 1,
        target: btn_b
    }));
    assert!(!router.needs_revalidation(&snap));

    // Multi-button press (button 0 + button 1): releasing button 0 MUST keep capture until button 1 releases!
    router
        .route_pointer(
            PointerEvent::mouse_down(1, Point::new(20.0, 20.0), 0),
            &snap,
        )
        .unwrap();
    router.set_pointer_capture(1, Some(btn_a), &snap).unwrap();
    router
        .route_pointer(
            PointerEvent::mouse_down(1, Point::new(120.0, 20.0), 1),
            &snap,
        )
        .unwrap();
    let up0 = router
        .route_pointer(
            PointerEvent::mouse_up(1, Point::new(120.0, 20.0), 0),
            &snap,
        )
        .unwrap();
    assert_eq!(router.pointer_capture(vp, 1), Some(btn_a));
    assert!(up0.lifecycle_events.is_empty());

    let up1 = router
        .route_pointer(
            PointerEvent::mouse_up(1, Point::new(120.0, 20.0), 1),
            &snap,
        )
        .unwrap();
    assert_eq!(router.pointer_capture(vp, 1), None);
    assert!(up1.lifecycle_events.contains(&TopologyEvent::PointerLeave {
        viewport: vp,
        pointer_id: 1,
        target: btn_a
    }));
    assert!(up1.lifecycle_events.contains(&TopologyEvent::PointerEnter {
        viewport: vp,
        pointer_id: 1,
        target: btn_b
    }));
}

#[test]
fn test_captured_singular_matrix_propagates_error_atomically() {
    // Non-invertible transform on captured node MUST return Err(RouterError::Spatial(NonInvertibleMatrix))
    // WITHOUT half-mutating router capture/button state!
    let mut engine = UiEngine::new();
    let vp = ViewportId(1);
    let root = engine
        .create_viewport(vp, Size::new(100.0, 100.0), 1.0, fixed_box(100.0, 100.0))
        .unwrap();
    let xform_slot = engine.create_slot(Matrix::new_identity());
    let target = engine
        .create_node(
            vp,
            abs_box(10.0, 10.0, 50.0, 50.0),
            VisualSpec {
                transform: Prop::Slot(xform_slot),
                ..Default::default()
            },
        )
        .unwrap();
    engine.append_child(root, target).unwrap();

    let mut router = TopologyRouter::new();
    {
        let snap = engine.spatial_snapshot(vp).unwrap();
        router
            .route_pointer(
                PointerEvent::mouse_down(1, Point::new(20.0, 20.0), 0),
                &snap,
            )
            .unwrap();
        router.set_pointer_capture(1, Some(target), &snap).unwrap();
    }

    // Collapse matrix to singular scale(0, 0)!
    engine
        .set_slot(xform_slot, Matrix::scale((0.0, 0.0)))
        .unwrap();
    {
        let snap = engine.spatial_snapshot(vp).unwrap();
        let err = router
            .route_pointer(
                PointerEvent::mouse_up(1, Point::new(20.0, 20.0), 0),
                &snap,
            )
            .unwrap_err();
        assert_eq!(err, RouterError::Spatial(SpatialError::NonInvertibleMatrix));
        // State remained untouched (capture and pressed buttons still held until caller recovers/cancels).
        assert_eq!(router.pointer_capture(vp, 1), Some(target));
        assert_eq!(router.pressed_buttons(vp, 1), 1u64);
    }
}

#[test]
fn test_viewport_destroy_reuse_and_reconcile_hidden_detached_nodes() {
    // Destroying viewport clears stale positions before ID reuse; hiding/detaching
    // captured & focused nodes reconciles cleanly without requiring `remove_node`.
    let mut engine = UiEngine::new();
    let vp = ViewportId(7);
    let root = engine
        .create_viewport(vp, Size::new(100.0, 100.0), 1.0, fixed_box(100.0, 100.0))
        .unwrap();
    let child = engine
        .create_node(vp, abs_box(10.0, 10.0, 40.0, 40.0), VisualSpec::default())
        .unwrap();
    engine.append_child(root, child).unwrap();

    let mut router = TopologyRouter::new();
    {
        let snap = engine.spatial_snapshot(vp).unwrap();
        router
            .route_pointer(PointerEvent::mouse_move(1, Point::new(20.0, 20.0)), &snap)
            .unwrap();
        router.set_pointer_capture(1, Some(child), &snap).unwrap();
        router.set_focus(Some(child), &snap).unwrap();
    }

    // Hide `child` via Display::None (NOT removed!) -> reconcile MUST emit Blur + PointerCancel + hover resync!
    let mut hidden = abs_box(10.0, 10.0, 40.0, 40.0);
    hidden.display = Display::None;
    engine.set_style(child, hidden).unwrap();
    {
        let snap = engine.spatial_snapshot(vp).unwrap();
        assert!(router.needs_revalidation(&snap));
        let evs = router.reconcile(&snap).unwrap();
        assert!(evs.contains(&TopologyEvent::Blur {
            viewport: vp,
            target: child
        }));
        assert!(evs.contains(&TopologyEvent::PointerCancel {
            viewport: vp,
            pointer_id: 1,
            target: child
        }));
        assert!(evs.contains(&TopologyEvent::PointerLeave {
            viewport: vp,
            pointer_id: 1,
            target: child
        }));
        assert_eq!(router.focused_node(vp), None);
        assert_eq!(router.pointer_capture(vp, 1), None);
    }

    // Destroy viewport and recreate with SAME ViewportId -> zero stale pointer hover leakage!
    let destroy_evs = router.on_viewport_destroyed(vp);
    assert!(destroy_evs.contains(&TopologyEvent::PointerLeave {
        viewport: vp,
        pointer_id: 1,
        target: root
    }));
    engine.destroy_viewport(vp).unwrap();
    let _new_root = engine
        .create_viewport(vp, Size::new(100.0, 100.0), 1.0, fixed_box(100.0, 100.0))
        .unwrap();
    {
        let snap = engine.spatial_snapshot(vp).unwrap();
        assert!(!router.needs_revalidation(&snap));
        assert!(router.reconcile(&snap).unwrap().is_empty());
    }
}

#[test]
fn test_cancel_leave_viewport_order_and_wheel_does_not_create_phantom_hover() {
    let mut engine = UiEngine::new();
    let vp = ViewportId(9);
    let root = engine
        .create_viewport(vp, Size::new(100.0, 100.0), 1.0, fixed_box(100.0, 100.0))
        .unwrap();
    let card = engine
        .create_node(vp, abs_box(10.0, 10.0, 50.0, 50.0), VisualSpec::default())
        .unwrap();
    engine.append_child(root, card).unwrap();

    let mut router = TopologyRouter::new();
    let snap = engine.spatial_snapshot(vp).unwrap();

    // Wheel without prior Move routes to hit node without mutating hover or registering stationary pointer.
    let w = router
        .route_pointer(
            PointerEvent::Wheel {
                pointer_id: 5,
                pos: Point::new(20.0, 20.0),
                delta: (0.0, -10.0).into(),
            },
            &snap,
        )
        .unwrap();
    assert_eq!(w.target, Some(card));
    assert!(w.lifecycle_events.is_empty());
    assert!(!router.needs_revalidation(&snap));
    assert!(!router.has_pointer_state(vp, 5));

    // Move -> Capture -> LeaveViewport (keeps capture!) -> Cancel (PointerCancel then Leave(card) then Leave(root)).
    router
        .route_pointer(PointerEvent::mouse_move(1, Point::new(20.0, 20.0)), &snap)
        .unwrap();
    router.set_pointer_capture(1, Some(card), &snap).unwrap();
    let lv = router
        .route_pointer(PointerEvent::LeaveViewport { pointer_id: 1 }, &snap)
        .unwrap();
    assert!(lv.lifecycle_events.is_empty());
    assert_eq!(router.pointer_capture(vp, 1), Some(card));

    let cancel = router
        .route_pointer(PointerEvent::Cancel { pointer_id: 1 }, &snap)
        .unwrap();
    assert_eq!(cancel.target, Some(card));
    assert_eq!(
        cancel.lifecycle_events.as_slice(),
        &[
            TopologyEvent::PointerCancel {
                viewport: vp,
                pointer_id: 1,
                target: card
            },
            TopologyEvent::PointerLeave {
                viewport: vp,
                pointer_id: 1,
                target: card
            },
            TopologyEvent::PointerLeave {
                viewport: vp,
                pointer_id: 1,
                target: root
            },
        ]
    );
}

// ============================================================================
// P0-A: Flutter Down-Captured HitTestResult Path & Orthogonal 4 States
// ============================================================================

#[test]
fn test_p0a_down_captures_hit_test_result_and_dispatches_across_move_up() {
    let mut engine = UiEngine::new();
    let vp = ViewportId(10);
    let root = engine
        .create_viewport(vp, Size::new(300.0, 200.0), 1.0, fixed_box(300.0, 200.0))
        .unwrap();

    let panel_xform = engine.create_slot(Matrix::translate((10.0, 20.0)));
    let panel = engine
        .create_node(
            vp,
            abs_box(0.0, 0.0, 100.0, 100.0),
            VisualSpec {
                transform: Prop::Slot(panel_xform),
                ..Default::default()
            },
        )
        .unwrap();
    let btn_a = engine
        .create_node(vp, abs_box(5.0, 10.0, 60.0, 60.0), VisualSpec::default())
        .unwrap();
    let btn_b = engine
        .create_node(vp, abs_box(180.0, 0.0, 80.0, 80.0), VisualSpec::default())
        .unwrap();

    engine.append_child(root, panel).unwrap();
    engine.append_child(panel, btn_a).unwrap();
    engine.append_child(root, btn_b).unwrap();

    let mut router = TopologyRouter::new();

    // Down inside btn_a at viewport (35, 50) -> panel local (25, 30) -> btn_a local (20, 20).
    let captured_hit = {
        let snap = engine.spatial_snapshot(vp).unwrap();
        let down = router
            .route_pointer(
                PointerEvent::mouse_down(1, Point::new(35.0, 50.0), 0),
                &snap,
            )
            .unwrap();
        assert_eq!(down.target, Some(btn_a));
        assert_eq!(down.hit_path.as_slice(), &[root, panel, btn_a]);
        assert_point_approx(down.local_pos.unwrap(), Point::new(20.0, 20.0));

        let hit = down.initial_hit.expect("Down must capture HitTestResult");
        // Flutter order: deepest hit target -> visual root (reverse of visual_path).
        let targets: Vec<NodeId> = hit.entries.iter().map(|e| e.target).collect();
        assert_eq!(targets, vec![btn_a, panel, root]);
        assert_point_approx(
            hit.entries[0].map_point(Point::new(35.0, 50.0)).unwrap(),
            Point::new(20.0, 20.0),
        );
        assert_point_approx(
            hit.entries[1].map_point(Point::new(35.0, 50.0)).unwrap(),
            Point::new(25.0, 30.0),
        );
        assert_point_approx(
            hit.entries[2].map_point(Point::new(35.0, 50.0)).unwrap(),
            Point::new(35.0, 50.0),
        );
        assert_eq!(router.active_hit_test(vp, 1), Some(&hit));
        hit
    };

    // Translate panel mid-drag (simulating drag feedback) AND move pointer over btn_b (200, 30).
    engine
        .set_slot(panel_xform, Matrix::translate((90.0, 70.0)))
        .unwrap();
    {
        let snap = engine.spatial_snapshot(vp).unwrap();
        let mv = router
            .route_pointer(PointerEvent::mouse_move(1, Point::new(200.0, 30.0)), &snap)
            .unwrap();
        // Dispatch target MUST still be btn_a with Down-captured HitTestResult & transform!
        assert_eq!(mv.target, Some(btn_a));
        assert_eq!(mv.hit_path.as_slice(), &[root, panel, btn_a]);
        assert_eq!(mv.initial_hit.as_ref(), Some(&captured_hit));
        // Down-time btn_a origin was (15, 30), so viewport (200, 30) -> local (185, 0),
        // unaffected by panel's live translation to (90, 70)!
        assert_point_approx(mv.local_pos.unwrap(), Point::new(185.0, 0.0));

        // Orthogonal Hover Path for non-captured Mouse moved cleanly to btn_b!
        assert_eq!(router.hovered_path(vp, 1), &[root, btn_b]);
        assert!(mv.lifecycle_events.contains(&TopologyEvent::PointerLeave {
            viewport: vp,
            pointer_id: 1,
            target: btn_a
        }));
        assert!(mv.lifecycle_events.contains(&TopologyEvent::PointerEnter {
            viewport: vp,
            pointer_id: 1,
            target: btn_b
        }));

        // Up over btn_b MUST still dispatch to btn_a (never orphaned Up on btn_b) and terminate sequence!
        let up = router
            .route_pointer(
                PointerEvent::mouse_up(1, Point::new(200.0, 30.0), 0),
                &snap,
            )
            .unwrap();
        assert_eq!(up.target, Some(btn_a));
        assert_eq!(up.initial_hit.as_ref(), Some(&captured_hit));
        assert_point_approx(up.local_pos.unwrap(), Point::new(185.0, 0.0));
        assert_eq!(router.active_hit_test(vp, 1), None);
        assert_eq!(router.hovered_path(vp, 1), &[root, btn_b]);
    }
}

#[test]
fn test_p0a_down_on_empty_space_never_redirects_to_node_on_move_or_up() {
    let mut engine = UiEngine::new();
    let vp = ViewportId(11);
    let root = engine
        .create_viewport(vp, Size::new(200.0, 200.0), 1.0, fixed_box(200.0, 200.0))
        .unwrap();
    engine
        .set_visual(
            root,
            VisualSpec {
                hit: HitMode::PassThroughSelf,
                ..Default::default()
            },
        )
        .unwrap();
    let btn = engine
        .create_node(vp, abs_box(100.0, 0.0, 80.0, 80.0), VisualSpec::default())
        .unwrap();
    engine.append_child(root, btn).unwrap();

    let mut router = TopologyRouter::new();
    let snap = engine.spatial_snapshot(vp).unwrap();

    // Down on empty area (10, 10): captures empty HitTestResult.
    let down = router
        .route_pointer(
            PointerEvent::mouse_down(1, Point::new(10.0, 10.0), 0),
            &snap,
        )
        .unwrap();
    assert_eq!(down.target, None);
    assert!(down.initial_hit.as_ref().is_some_and(HitTestResult::is_empty));

    // Move and Up over btn MUST NOT redirect to btn!
    let mv = router
        .route_pointer(PointerEvent::mouse_move(1, Point::new(120.0, 20.0)), &snap)
        .unwrap();
    assert_eq!(mv.target, None);
    assert!(mv.initial_hit.as_ref().is_some_and(HitTestResult::is_empty));

    let up = router
        .route_pointer(
            PointerEvent::mouse_up(1, Point::new(120.0, 20.0), 0),
            &snap,
        )
        .unwrap();
    assert_eq!(up.target, None);
    assert!(up.initial_hit.as_ref().is_some_and(HitTestResult::is_empty));
    assert_eq!(router.active_hit_test(vp, 1), None);
}

#[test]
fn test_p0a_portal_hit_test_result_follows_visual_path() {
    let mut engine = UiEngine::new();
    let vp = ViewportId(12);
    let root = engine
        .create_viewport(vp, Size::new(300.0, 300.0), 1.0, fixed_box(300.0, 300.0))
        .unwrap();

    let container = engine
        .create_node(vp, abs_box(0.0, 0.0, 100.0, 100.0), VisualSpec::default())
        .unwrap();
    let overlay_host = engine
        .create_node(vp, abs_box(100.0, 50.0, 150.0, 150.0), VisualSpec::default())
        .unwrap();
    // Structurally under `container`, visually portaled into `overlay_host`!
    let popup = engine
        .create_node(
            vp,
            abs_box(20.0, 30.0, 60.0, 60.0),
            VisualSpec {
                portal: Some(Portal {
                    target: overlay_host,
                    anchor: None,
                }),
                ..Default::default()
            },
        )
        .unwrap();

    engine.append_child(root, container).unwrap();
    engine.append_child(container, popup).unwrap();
    engine.append_child(root, overlay_host).unwrap();

    let mut router = TopologyRouter::new();
    let snap = engine.spatial_snapshot(vp).unwrap();

    // `popup` visual origin is overlay_host (100, 50) + popup offset (20, 30) = (120, 80).
    let down = router
        .route_pointer(
            PointerEvent::mouse_down(1, Point::new(135.0, 100.0), 0),
            &snap,
        )
        .unwrap();
    assert_eq!(down.target, Some(popup));
    assert_eq!(down.hit_path.as_slice(), &[root, overlay_host, popup]);
    assert_point_approx(down.local_pos.unwrap(), Point::new(15.0, 20.0));

    let hit = down.initial_hit.unwrap();
    let targets: Vec<NodeId> = hit.entries.iter().map(|e| e.target).collect();
    // MUST follow visual Portal parent `overlay_host`, NEVER structural parent `container`!
    assert_eq!(targets, vec![popup, overlay_host, root]);
    assert!(!hit.contains(container));
    assert_point_approx(
        hit.entries[0].map_point(Point::new(135.0, 100.0)).unwrap(),
        Point::new(15.0, 20.0),
    );
    assert_point_approx(
        hit.entries[1].map_point(Point::new(135.0, 100.0)).unwrap(),
        Point::new(35.0, 50.0),
    );
}

#[test]
fn test_p0a_pan_zoom_sequence_path_and_cancellation() {
    let mut engine = UiEngine::new();
    let vp = ViewportId(13);
    let root = engine
        .create_viewport(vp, Size::new(200.0, 200.0), 1.0, fixed_box(200.0, 200.0))
        .unwrap();
    let canvas_a = engine
        .create_node(vp, abs_box(10.0, 10.0, 80.0, 80.0), VisualSpec::default())
        .unwrap();
    let canvas_b = engine
        .create_node(vp, abs_box(110.0, 10.0, 80.0, 80.0), VisualSpec::default())
        .unwrap();
    engine.append_child(root, canvas_a).unwrap();
    engine.append_child(root, canvas_b).unwrap();

    let mut router = TopologyRouter::new();
    {
        let snap = engine.spatial_snapshot(vp).unwrap();

        // PanZoomUpdate / PanZoomEnd without prior PanZoomStart MUST fail explicitly!
        assert_eq!(
            router
                .route_pointer(
                    PointerEvent::pan_zoom_update(20, Point::new(20.0, 20.0)),
                    &snap
                )
                .unwrap_err(),
            RouterError::UnknownPointer(20)
        );
        assert_eq!(
            router
                .route_pointer(
                    PointerEvent::pan_zoom_end(20, Point::new(20.0, 20.0)),
                    &snap
                )
                .unwrap_err(),
            RouterError::UnknownPointer(20)
        );

        let start = router
            .route_pointer(
                PointerEvent::pan_zoom_start(20, Point::new(30.0, 40.0)),
                &snap,
            )
            .unwrap();
        assert_eq!(start.target, Some(canvas_a));
        let hit = start.initial_hit.unwrap();
        let targets: Vec<NodeId> = hit.entries.iter().map(|e| e.target).collect();
        assert_eq!(targets, vec![canvas_a, root]);

        // Sliding over canvas_b during PanZoomUpdate still routes to canvas_a!
        let update = router
            .route_pointer(
                PointerEvent::pan_zoom_update(20, Point::new(130.0, 40.0)),
                &snap,
            )
            .unwrap();
        assert_eq!(update.target, Some(canvas_a));
        assert_eq!(update.initial_hit.as_ref(), Some(&hit));
        assert_point_approx(update.local_pos.unwrap(), Point::new(120.0, 30.0));

        // Overlapping Down during active PanZoom fails with InvalidSequence!
        assert!(matches!(
            router.route_pointer(
                PointerEvent::mouse_down(20, Point::new(130.0, 40.0), 0),
                &snap
            ),
            Err(RouterError::InvalidSequence(_))
        ));

        let end = router
            .route_pointer(
                PointerEvent::pan_zoom_end(20, Point::new(130.0, 40.0)),
                &snap,
            )
            .unwrap();
        assert_eq!(end.target, Some(canvas_a));
        assert_eq!(router.active_hit_test(vp, 20), None);
        // Dedicated trackpad PanZoom pointer is cleanly pruned after PanZoomEnd.
        assert!(!router.has_pointer_state(vp, 20));
    }

    // Now start PanZoom on canvas_a, then remove canvas_a -> PointerCancel, never redirects!
    {
        let snap = engine.spatial_snapshot(vp).unwrap();
        router
            .route_pointer(
                PointerEvent::pan_zoom_start(21, Point::new(30.0, 40.0)),
                &snap,
            )
            .unwrap();
    }
    let removed = engine.remove_node(canvas_a).unwrap();
    let rm_evs = router.on_nodes_removed(&removed);
    assert!(rm_evs.contains(&TopologyEvent::PointerCancel {
        viewport: vp,
        pointer_id: 21,
        target: canvas_a
    }));
    {
        let snap = engine.spatial_snapshot(vp).unwrap();
        let update = router
            .route_pointer(
                PointerEvent::pan_zoom_update(21, Point::new(130.0, 40.0)),
                &snap,
            )
            .unwrap();
        assert_eq!(update.target, None);
        assert_eq!(update.initial_hit, None);

        let end = router
            .route_pointer(
                PointerEvent::pan_zoom_end(21, Point::new(130.0, 40.0)),
                &snap,
            )
            .unwrap();
        assert_eq!(end.target, None);
        assert!(!router.has_pointer_state(vp, 21));
    }
}

#[test]
fn test_p0a_node_removed_or_viewport_destroyed_during_active_down_never_redirects() {
    let mut engine = UiEngine::new();
    let vp = ViewportId(14);
    let root = engine
        .create_viewport(vp, Size::new(200.0, 200.0), 1.0, fixed_box(200.0, 200.0))
        .unwrap();
    let btn_a = engine
        .create_node(vp, abs_box(0.0, 0.0, 80.0, 80.0), VisualSpec::default())
        .unwrap();
    let btn_b = engine
        .create_node(vp, abs_box(100.0, 0.0, 80.0, 80.0), VisualSpec::default())
        .unwrap();
    engine.append_child(root, btn_a).unwrap();
    engine.append_child(root, btn_b).unwrap();

    let mut router = TopologyRouter::new();

    // 1. Active Down on btn_a (NO explicit capture) -> remove_node(btn_a) -> PointerCancel,
    //    subsequent Move & Up over btn_b MUST NEVER redirect to btn_b!
    {
        let snap = engine.spatial_snapshot(vp).unwrap();
        let down = router
            .route_pointer(PointerEvent::touch_down(1, Point::new(20.0, 20.0)), &snap)
            .unwrap();
        assert_eq!(down.target, Some(btn_a));
    }
    let removed = engine.remove_node(btn_a).unwrap();
    let rm_evs = router.on_nodes_removed(&removed);
    assert_eq!(
        rm_evs.as_slice(),
        &[TopologyEvent::PointerCancel {
            viewport: vp,
            pointer_id: 1,
            target: btn_a
        }]
    );
    assert_eq!(router.active_hit_test(vp, 1), None);

    {
        let snap = engine.spatial_snapshot(vp).unwrap();
        let mv = router
            .route_pointer(PointerEvent::touch_move(1, Point::new(120.0, 20.0)), &snap)
            .unwrap();
        assert_eq!(mv.target, None);
        assert_eq!(mv.initial_hit, None);

        let up = router
            .route_pointer(PointerEvent::touch_up(1, Point::new(120.0, 20.0)), &snap)
            .unwrap();
        assert_eq!(up.target, None);
        assert_eq!(up.initial_hit, None);
        // Touch state completely cleaned up after cancelled sequence finishes!
        assert!(!router.has_pointer_state(vp, 1));

        // Subsequent fresh Down on btn_b works cleanly.
        let down_b = router
            .route_pointer(PointerEvent::touch_down(1, Point::new(120.0, 20.0)), &snap)
            .unwrap();
        assert_eq!(down_b.target, Some(btn_b));
    }

    // 2. Viewport destroyed during active Down (NO explicit capture) -> emits PointerCancel(btn_b)!
    let destroy_evs = router.on_viewport_destroyed(vp);
    assert!(destroy_evs.contains(&TopologyEvent::PointerCancel {
        viewport: vp,
        pointer_id: 1,
        target: btn_b
    }));
    assert!(!router.has_pointer_state(vp, 1));
}

#[test]
fn test_p0a_orthogonal_four_states_hover_down_capture_focus() {
    let mut engine = UiEngine::new();
    let vp = ViewportId(15);
    let root = engine
        .create_viewport(vp, Size::new(300.0, 100.0), 1.0, fixed_box(300.0, 100.0))
        .unwrap();
    let node_focus = engine
        .create_node(vp, abs_box(0.0, 0.0, 80.0, 80.0), VisualSpec::default())
        .unwrap();
    let node_down = engine
        .create_node(vp, abs_box(100.0, 0.0, 80.0, 80.0), VisualSpec::default())
        .unwrap();
    let node_cap = engine
        .create_node(vp, abs_box(200.0, 0.0, 80.0, 80.0), VisualSpec::default())
        .unwrap();
    engine.append_child(root, node_focus).unwrap();
    engine.append_child(root, node_down).unwrap();
    engine.append_child(root, node_cap).unwrap();

    let mut router = TopologyRouter::new();
    let snap = engine.spatial_snapshot(vp).unwrap();

    // Focus = node_focus
    router.set_focus(Some(node_focus), &snap).unwrap();
    // Down = node_down (hover is also [root, node_down])
    router
        .route_pointer(
            PointerEvent::mouse_down(1, Point::new(120.0, 20.0), 0),
            &snap,
        )
        .unwrap();
    // Explicit Capture = node_cap
    router
        .set_pointer_capture(1, Some(node_cap), &snap)
        .unwrap();

    assert_eq!(router.focused_node(vp), Some(node_focus));
    assert_eq!(
        router.active_hit_test(vp, 1).and_then(HitTestResult::target),
        Some(node_down)
    );
    assert_eq!(router.pointer_capture(vp, 1), Some(node_cap));
    assert_eq!(router.hovered_path(vp, 1), &[root, node_down]);

    // Move while captured routes primary target to node_cap while preserving Down HitTestResult & Focus!
    let mv = router
        .route_pointer(PointerEvent::mouse_move(1, Point::new(20.0, 20.0)), &snap)
        .unwrap();
    assert_eq!(mv.target, Some(node_cap));
    assert_eq!(
        mv.initial_hit.as_ref().and_then(HitTestResult::target),
        Some(node_down)
    );
    assert_eq!(router.focused_node(vp), Some(node_focus));
}

// ============================================================================
// P0-B: Zero Silent Invalid Button Swallowing
// ============================================================================

#[test]
fn test_p0b_invalid_button_returns_explicit_error_atomically() {
    let mut engine = UiEngine::new();
    let vp = ViewportId(20);
    let root = engine
        .create_viewport(vp, Size::new(100.0, 100.0), 1.0, fixed_box(100.0, 100.0))
        .unwrap();
    let btn = engine
        .create_node(vp, abs_box(10.0, 10.0, 60.0, 60.0), VisualSpec::default())
        .unwrap();
    engine.append_child(root, btn).unwrap();

    let mut router = TopologyRouter::new();
    let snap = engine.spatial_snapshot(vp).unwrap();

    // Out-of-range button (>= 64) MUST fail explicitly without mutating state!
    for bad in [64u8, 128u8, 255u8] {
        let err = router
            .route_pointer(
                PointerEvent::mouse_down(1, Point::new(20.0, 20.0), bad),
                &snap,
            )
            .unwrap_err();
        assert_eq!(err, RouterError::InvalidButton(bad));
        assert!(!router.has_pointer_state(vp, 1));
    }

    // Valid high button index (63 = MAX_BUTTON_INDEX) works cleanly with u64 bitmask!
    router
        .route_pointer(
            PointerEvent::mouse_down(1, Point::new(20.0, 20.0), MAX_BUTTON_INDEX),
            &snap,
        )
        .unwrap();
    assert_eq!(router.pressed_buttons(vp, 1), 1u64 << 63);
    router.set_pointer_capture(1, Some(btn), &snap).unwrap();

    // Invalid button on Up MUST NOT release capture or corrupt pressed_buttons!
    let err = router
        .route_pointer(
            PointerEvent::mouse_up(1, Point::new(20.0, 20.0), 64),
            &snap,
        )
        .unwrap_err();
    assert_eq!(err, RouterError::InvalidButton(64));
    assert_eq!(router.pointer_capture(vp, 1), Some(btn));
    assert_eq!(router.pressed_buttons(vp, 1), 1u64 << 63);

    // Duplicate Down on already-pressed button or Up on unpressed button returns InvalidSequence!
    assert!(matches!(
        router.route_pointer(
            PointerEvent::mouse_down(1, Point::new(20.0, 20.0), MAX_BUTTON_INDEX),
            &snap
        ),
        Err(RouterError::InvalidSequence(_))
    ));
    assert!(matches!(
        router.route_pointer(PointerEvent::mouse_up(1, Point::new(20.0, 20.0), 0), &snap),
        Err(RouterError::InvalidSequence(_))
    ));
    assert_eq!(router.pointer_capture(vp, 1), Some(btn));

    // Releasing button 63 cleanly ends capture & Down sequence.
    router
        .route_pointer(
            PointerEvent::mouse_up(1, Point::new(20.0, 20.0), MAX_BUTTON_INDEX),
            &snap,
        )
        .unwrap();
    assert_eq!(router.pointer_capture(vp, 1), None);
    assert_eq!(router.pressed_buttons(vp, 1), 0);
}

// ============================================================================
// P0-C: Atomic reconcile() Returning Result<..., RouterError>
// ============================================================================

#[test]
fn test_p0c_reconcile_returns_result_and_cancels_hidden_active_sequence() {
    let mut engine = UiEngine::new();
    let vp = ViewportId(30);
    let root = engine
        .create_viewport(vp, Size::new(200.0, 100.0), 1.0, fixed_box(200.0, 100.0))
        .unwrap();
    let btn_a = engine
        .create_node(vp, abs_box(0.0, 0.0, 80.0, 80.0), VisualSpec::default())
        .unwrap();
    let btn_b = engine
        .create_node(vp, abs_box(100.0, 0.0, 80.0, 80.0), VisualSpec::default())
        .unwrap();
    engine.append_child(root, btn_a).unwrap();
    engine.append_child(root, btn_b).unwrap();

    let mut router = TopologyRouter::new();
    {
        let snap = engine.spatial_snapshot(vp).unwrap();
        router
            .route_pointer(
                PointerEvent::mouse_down(1, Point::new(20.0, 20.0), 0),
                &snap,
            )
            .unwrap();
    }

    // Hide btn_a via Display::None (without remove_node) -> needs_revalidation MUST be true,
    // reconcile MUST return Ok([...PointerCancel(btn_a)..., PointerLeave(btn_a)]).
    let mut hidden = abs_box(0.0, 0.0, 80.0, 80.0);
    hidden.display = Display::None;
    engine.set_style(btn_a, hidden).unwrap();
    {
        let snap = engine.spatial_snapshot(vp).unwrap();
        assert!(router.needs_revalidation(&snap));
        let evs = router.reconcile(&snap).unwrap();
        assert!(evs.contains(&TopologyEvent::PointerCancel {
            viewport: vp,
            pointer_id: 1,
            target: btn_a
        }));
        assert!(evs.contains(&TopologyEvent::PointerLeave {
            viewport: vp,
            pointer_id: 1,
            target: btn_a
        }));
        assert!(!router.needs_revalidation(&snap));

        // Cancelled Down sequence MUST NOT redirect to btn_b on subsequent Move/Up!
        let mv = router
            .route_pointer(PointerEvent::mouse_move(1, Point::new(120.0, 20.0)), &snap)
            .unwrap();
        assert_eq!(mv.target, None);
        assert_eq!(mv.initial_hit, None);
        let up = router
            .route_pointer(
                PointerEvent::mouse_up(1, Point::new(120.0, 20.0), 0),
                &snap,
            )
            .unwrap();
        assert_eq!(up.target, None);
        assert_eq!(router.hovered_path(vp, 1), &[root, btn_b]);
    }
}

// ============================================================================
// P0-D: Wheel / Signal Position Isolation
// ============================================================================

#[test]
fn test_p0d_wheel_never_corrupts_hover_position_or_reconcile() {
    let mut engine = UiEngine::new();
    let vp = ViewportId(40);
    let root = engine
        .create_viewport(vp, Size::new(200.0, 100.0), 1.0, fixed_box(200.0, 100.0))
        .unwrap();
    let slot_noop = engine.create_slot(Matrix::new_identity());
    let btn_a = engine
        .create_node(
            vp,
            abs_box(0.0, 0.0, 80.0, 80.0),
            VisualSpec {
                transform: Prop::Slot(slot_noop),
                ..Default::default()
            },
        )
        .unwrap();
    let btn_b = engine
        .create_node(vp, abs_box(100.0, 0.0, 80.0, 80.0), VisualSpec::default())
        .unwrap();
    engine.append_child(root, btn_a).unwrap();
    engine.append_child(root, btn_b).unwrap();

    let mut router = TopologyRouter::new();
    {
        let snap = engine.spatial_snapshot(vp).unwrap();
        // Hover pointer 1 over btn_a at (20, 20).
        let mv = router
            .route_pointer(PointerEvent::mouse_move(1, Point::new(20.0, 20.0)), &snap)
            .unwrap();
        assert_eq!(mv.target, Some(btn_a));
        assert_eq!(router.hovered_path(vp, 1), &[root, btn_a]);

        // Wheel at (120, 20) (over btn_b) with SAME pointer_id 1!
        let wheel = router
            .route_pointer(
                PointerEvent::Wheel {
                    pointer_id: 1,
                    pos: Point::new(120.0, 20.0),
                    delta: (0.0, -24.0).into(),
                },
                &snap,
            )
            .unwrap();
        assert_eq!(wheel.target, Some(btn_b));
        assert!(wheel.lifecycle_events.is_empty());
        assert_eq!(router.hovered_path(vp, 1), &[root, btn_a]);
    }

    // Bump spatial_version (tiny translation on btn_a that still covers (20, 20)).
    engine
        .set_slot(slot_noop, Matrix::translate((1.0, 0.0)))
        .unwrap();
    {
        let snap = engine.spatial_snapshot(vp).unwrap();
        assert!(router.needs_revalidation(&snap));
        let rev = router.reconcile(&snap).unwrap();
        // MUST emit ZERO hover transitions because true hover_position is still (20, 20) on btn_a!
        assert!(rev.is_empty(), "false hover transitions from wheel: {rev:?}");
        assert_eq!(router.hovered_path(vp, 1), &[root, btn_a]);
    }

    // Also verify Wheel during explicit capture does not corrupt hover_position on release!
    {
        let snap = engine.spatial_snapshot(vp).unwrap();
        router.set_pointer_capture(1, Some(btn_a), &snap).unwrap();
        let w = router
            .route_pointer(
                PointerEvent::Wheel {
                    pointer_id: 1,
                    pos: Point::new(120.0, 20.0),
                    delta: (0.0, -10.0).into(),
                },
                &snap,
            )
            .unwrap();
        assert_eq!(w.target, Some(btn_a));
        let rel = router.set_pointer_capture(1, None, &snap).unwrap();
        assert!(rel.is_empty());
        assert_eq!(router.hovered_path(vp, 1), &[root, btn_a]);
    }
}

// ============================================================================
// P0-E: Deterministic Captured -> LeaveViewport -> ReleaseCapture
// ============================================================================

#[test]
fn test_p0e_captured_leave_viewport_then_release_capture_emits_leave_and_prunes() {
    let mut engine = UiEngine::new();
    let vp = ViewportId(50);
    let root = engine
        .create_viewport(vp, Size::new(200.0, 100.0), 1.0, fixed_box(200.0, 100.0))
        .unwrap();
    let card = engine
        .create_node(vp, abs_box(10.0, 10.0, 80.0, 80.0), VisualSpec::default())
        .unwrap();
    engine.append_child(root, card).unwrap();

    let mut router = TopologyRouter::new();
    let snap = engine.spatial_snapshot(vp).unwrap();

    // Case 1: No active Down sequence -> ReleaseCapture emits Leave(card), Leave(root) and prunes PointerState!
    router
        .route_pointer(PointerEvent::mouse_move(1, Point::new(20.0, 20.0)), &snap)
        .unwrap();
    router.set_pointer_capture(1, Some(card), &snap).unwrap();
    let lv = router
        .route_pointer(PointerEvent::LeaveViewport { pointer_id: 1 }, &snap)
        .unwrap();
    assert!(lv.lifecycle_events.is_empty());
    assert_eq!(router.pointer_capture(vp, 1), Some(card));
    assert_eq!(router.hovered_path(vp, 1), &[root, card]);

    let rel = router.set_pointer_capture(1, None, &snap).unwrap();
    assert_eq!(
        rel.as_slice(),
        &[
            TopologyEvent::PointerLeave {
                viewport: vp,
                pointer_id: 1,
                target: card
            },
            TopologyEvent::PointerLeave {
                viewport: vp,
                pointer_id: 1,
                target: root
            },
        ]
    );
    assert!(router.hovered_path(vp, 1).is_empty());
    assert!(!router.has_pointer_state(vp, 1));
    assert!(!router.needs_revalidation(&snap));

    // Case 2: Active Down sequence remains open -> emits Leave(card), Leave(root), clears hover,
    //         AND keeps PointerState alive until Cancel / Up!
    router
        .route_pointer(
            PointerEvent::mouse_down(2, Point::new(20.0, 20.0), 0),
            &snap,
        )
        .unwrap();
    router.set_pointer_capture(2, Some(card), &snap).unwrap();
    router
        .route_pointer(PointerEvent::LeaveViewport { pointer_id: 2 }, &snap)
        .unwrap();
    let rel2 = router.set_pointer_capture(2, None, &snap).unwrap();
    assert_eq!(
        rel2.as_slice(),
        &[
            TopologyEvent::PointerLeave {
                viewport: vp,
                pointer_id: 2,
                target: card
            },
            TopologyEvent::PointerLeave {
                viewport: vp,
                pointer_id: 2,
                target: root
            },
        ]
    );
    assert!(router.hovered_path(vp, 2).is_empty());
    assert!(router.has_pointer_state(vp, 2));
    assert_eq!(
        router.active_hit_test(vp, 2).and_then(HitTestResult::target),
        Some(card)
    );
}

// ============================================================================
// P0-F: Device Kind Distinction — Touch Leaves Zero Mouse Hover
// ============================================================================

#[test]
fn test_p0f_touch_leaves_zero_mouse_hover_and_prunes_on_up_and_cancel() {
    let mut engine = UiEngine::new();
    let vp = ViewportId(60);
    let root = engine
        .create_viewport(vp, Size::new(200.0, 100.0), 1.0, fixed_box(200.0, 100.0))
        .unwrap();
    let btn_a = engine
        .create_node(vp, abs_box(0.0, 0.0, 80.0, 80.0), VisualSpec::default())
        .unwrap();
    let btn_b = engine
        .create_node(vp, abs_box(100.0, 0.0, 80.0, 80.0), VisualSpec::default())
        .unwrap();
    engine.append_child(root, btn_a).unwrap();
    engine.append_child(root, btn_b).unwrap();

    let mut router = TopologyRouter::new();
    let snap = engine.spatial_snapshot(vp).unwrap();

    // 1. Touch Down -> Move -> Up: zero PointerEnter/Leave, zero residual hover or PointerState!
    let down = router
        .route_pointer(PointerEvent::touch_down(10, Point::new(20.0, 20.0)), &snap)
        .unwrap();
    assert_eq!(down.target, Some(btn_a));
    assert!(down.lifecycle_events.is_empty());
    assert!(router.hovered_path(vp, 10).is_empty());
    assert_eq!(
        down.initial_hit.as_ref().and_then(HitTestResult::target),
        Some(btn_a)
    );

    let mv = router
        .route_pointer(PointerEvent::touch_move(10, Point::new(120.0, 20.0)), &snap)
        .unwrap();
    assert_eq!(mv.target, Some(btn_a));
    assert!(mv.lifecycle_events.is_empty());
    assert!(router.hovered_path(vp, 10).is_empty());

    let up = router
        .route_pointer(PointerEvent::touch_up(10, Point::new(120.0, 20.0)), &snap)
        .unwrap();
    assert_eq!(up.target, Some(btn_a));
    assert!(up.lifecycle_events.is_empty());
    assert!(router.hovered_path(vp, 10).is_empty());
    assert!(!router.has_pointer_state(vp, 10));
    assert!(!router.needs_revalidation(&snap));
    assert!(router.reconcile(&snap).unwrap().is_empty());

    // 2. Touch Down -> explicit Capture -> Up: releases capture and prunes completely without hover!
    router
        .route_pointer(PointerEvent::touch_down(11, Point::new(20.0, 20.0)), &snap)
        .unwrap();
    router.set_pointer_capture(11, Some(btn_a), &snap).unwrap();
    let up2 = router
        .route_pointer(PointerEvent::touch_up(11, Point::new(120.0, 20.0)), &snap)
        .unwrap();
    assert_eq!(up2.target, Some(btn_a));
    assert!(up2.lifecycle_events.is_empty());
    assert!(!router.has_pointer_state(vp, 11));

    // 3. Touch Down -> Cancel: emits PointerCancel ONLY (no PointerLeave), prunes completely!
    router
        .route_pointer(PointerEvent::touch_down(12, Point::new(20.0, 20.0)), &snap)
        .unwrap();
    let cancel = router
        .route_pointer(PointerEvent::Cancel { pointer_id: 12 }, &snap)
        .unwrap();
    assert_eq!(cancel.target, Some(btn_a));
    assert_eq!(
        cancel.lifecycle_events.as_slice(),
        &[TopologyEvent::PointerCancel {
            viewport: vp,
            pointer_id: 12,
            target: btn_a
        }]
    );
    assert!(!router.has_pointer_state(vp, 12));

    // 4. Stylus supports hover (unlike Touch)!
    let stylus = router
        .route_pointer(
            PointerEvent::Hover {
                pointer_id: 13,
                pos: Point::new(20.0, 20.0),
                kind: PointerDeviceKind::Stylus,
            },
            &snap,
        )
        .unwrap();
    assert_eq!(stylus.target, Some(btn_a));
    assert_eq!(router.hovered_path(vp, 13), &[root, btn_a]);
}

#[test]
fn test_singular_matrix_rejection_on_hit_test_result_and_captured_wheel() {
    let mut engine = UiEngine::new();
    let vp = ViewportId(70);
    let root = engine
        .create_viewport(vp, Size::new(100.0, 100.0), 1.0, fixed_box(100.0, 100.0))
        .unwrap();
    let xform_slot = engine.create_slot(Matrix::new_identity());
    let target = engine
        .create_node(
            vp,
            abs_box(10.0, 10.0, 50.0, 50.0),
            VisualSpec {
                transform: Prop::Slot(xform_slot),
                ..Default::default()
            },
        )
        .unwrap();
    engine.append_child(root, target).unwrap();

    let mut router = TopologyRouter::new();
    {
        let snap = engine.spatial_snapshot(vp).unwrap();
        router
            .route_pointer(PointerEvent::mouse_move(1, Point::new(20.0, 20.0)), &snap)
            .unwrap();
        router.set_pointer_capture(1, Some(target), &snap).unwrap();
    }

    // Collapse transform to singular matrix.
    engine
        .set_slot(xform_slot, Matrix::scale((0.0, 0.0)))
        .unwrap();
    {
        let snap = engine.spatial_snapshot(vp).unwrap();

        // HitTestResult::from_node rejects singular matrices explicitly.
        assert_eq!(
            HitTestResult::from_node(&snap, target).unwrap_err(),
            RouterError::Spatial(SpatialError::NonInvertibleMatrix)
        );

        // Captured Wheel rejects singular matrix explicitly without losing capture.
        let err = router
            .route_pointer(
                PointerEvent::Wheel {
                    pointer_id: 1,
                    pos: Point::new(20.0, 20.0),
                    delta: (0.0, -5.0).into(),
                },
                &snap,
            )
            .unwrap_err();
        assert_eq!(err, RouterError::Spatial(SpatialError::NonInvertibleMatrix));
        assert_eq!(router.pointer_capture(vp, 1), Some(target));

        // Captured Hover rejects singular matrix explicitly without mutating state.
        let err = router
            .route_pointer(PointerEvent::hover(1, Point::new(20.0, 20.0)), &snap)
            .unwrap_err();
        assert_eq!(err, RouterError::Spatial(SpatialError::NonInvertibleMatrix));
        assert_eq!(router.pointer_capture(vp, 1), Some(target));
    }
}
