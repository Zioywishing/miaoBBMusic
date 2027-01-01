use lim_ui_core::node::resolve_self_rrect;
use lim_ui_core::*;
use skia_safe::{
    AlphaType, BlendMode, ClipOp, Color, Color4f, ColorType, ImageInfo, Paint, PaintStyle, RRect,
    Rect, Size, Surface, TileMode, Vector, image_filters, rrect::Corner, surfaces,
};
use taffy::prelude::*;

fn solid_paint(r: f32, g: f32, b: f32, a: f32) -> Paint {
    let mut p = Paint::new(Color4f::new(r, g, b, a), None);
    p.set_anti_alias(true);
    p
}

fn solid_shape(r: f32, g: f32, b: f32, a: f32) -> DrawOp {
    DrawOp::Shape {
        geometry: None,
        paint: Reactive::Static(solid_paint(r, g, b, a)),
        bounds: BoundsPolicy::Auto,
    }
}

fn new_surface(w: i32, h: i32) -> Surface {
    let mut s = surfaces::raster_n32_premul((w, h)).expect("raster surface");
    s.canvas().clear(Color::TRANSPARENT);
    s
}

fn read_pixel(surface: &mut Surface, x: i32, y: i32) -> [u8; 4] {
    let info = ImageInfo::new((1, 1), ColorType::RGBA8888, AlphaType::Unpremul, None);
    let mut px = [0u8; 4];
    assert!(surface.read_pixels(&info, &mut px, 4, (x, y)));
    px
}

fn read_all_pixels(surface: &mut Surface) -> Vec<u8> {
    let w = surface.width();
    let h = surface.height();
    let info = ImageInfo::new((w, h), ColorType::RGBA8888, AlphaType::Premul, None);
    let mut buf = vec![0u8; (w * h * 4) as usize];
    assert!(surface.read_pixels(&info, &mut buf, (w * 4) as usize, (0, 0)));
    buf
}

fn abs_box(x: f32, y: f32, w: f32, h: f32) -> Style {
    Style {
        position: Position::Absolute,
        inset: taffy::Rect {
            left: length(x),
            top: length(y),
            right: auto(),
            bottom: auto(),
        },
        size: taffy::Size {
            width: length(w),
            height: length(h),
        },
        ..Default::default()
    }
}

#[test]
fn test_resolve_self_rrect_clamping_inset_and_degenerate_sizes() {
    // Oversized radius clamps to min(w, h) / 2 (capsule, not ellipse).
    let pill = resolve_self_rrect(Size::new(120.0, 40.0), [Vector::new(9999.0, 9999.0); 4], 0.0)
        .expect("valid pill");
    assert_eq!(*pill.rect(), Rect::from_xywh(0.0, 0.0, 120.0, 40.0));
    for corner in [
        Corner::UpperLeft,
        Corner::UpperRight,
        Corner::LowerRight,
        Corner::LowerLeft,
    ] {
        assert_eq!(pill.radii(corner), Vector::new(20.0, 20.0));
    }

    // Inward inset shrinks bounds and radii concentrically (including oversized pill radii).
    let inset_pill =
        resolve_self_rrect(Size::new(120.0, 40.0), [Vector::new(9999.0, 9999.0); 4], 4.0)
            .expect("valid inset pill");
    assert_eq!(*inset_pill.rect(), Rect::from_xywh(4.0, 4.0, 112.0, 32.0));
    assert_eq!(inset_pill.radii(Corner::UpperLeft), Vector::new(16.0, 16.0));

    let inset_regular =
        resolve_self_rrect(Size::new(80.0, 40.0), [Vector::new(12.0, 12.0); 4], 0.5)
            .expect("valid crisp stroke inset");
    assert_eq!(*inset_regular.rect(), Rect::from_xywh(0.5, 0.5, 79.0, 39.0));
    assert_eq!(
        inset_regular.radii(Corner::UpperLeft),
        Vector::new(11.5, 11.5)
    );

    // Zero radius resolves to a pure rect (`is_rect() == true`).
    let sharp = resolve_self_rrect(Size::new(50.0, 30.0), [Vector::new(0.0, 0.0); 4], 0.0)
        .expect("sharp rect");
    assert!(sharp.is_rect());

    // Non-finite individual corner radii are treated as 0.0.
    let nan_corner = resolve_self_rrect(
        Size::new(60.0, 40.0),
        [
            Vector::new(f32::NAN, 10.0),
            Vector::new(f32::INFINITY, 0.0),
            Vector::new(8.0, 8.0),
            Vector::new(-5.0, 8.0),
        ],
        0.0,
    )
    .expect("sanitized corners");
    assert_eq!(nan_corner.radii(Corner::UpperLeft), Vector::new(0.0, 0.0));
    assert_eq!(nan_corner.radii(Corner::UpperRight), Vector::new(0.0, 0.0));
    assert_eq!(nan_corner.radii(Corner::LowerRight), Vector::new(8.0, 8.0));
    assert_eq!(nan_corner.radii(Corner::LowerLeft), Vector::new(0.0, 0.0));

    // Degenerate / zero / negative / non-finite sizes and collapsing insets return None.
    assert!(resolve_self_rrect(Size::new(0.0, 40.0), [Vector::new(8.0, 8.0); 4], 0.0).is_none());
    assert!(resolve_self_rrect(Size::new(40.0, 0.0), [Vector::new(8.0, 8.0); 4], 0.0).is_none());
    assert!(resolve_self_rrect(Size::new(-10.0, 40.0), [Vector::new(8.0, 8.0); 4], 0.0).is_none());
    assert!(
        resolve_self_rrect(Size::new(f32::NAN, 40.0), [Vector::new(8.0, 8.0); 4], 0.0).is_none()
    );
    assert!(
        resolve_self_rrect(Size::new(20.0, 20.0), [Vector::new(8.0, 8.0); 4], f32::NAN).is_none()
    );
    assert!(resolve_self_rrect(Size::new(10.0, 20.0), [Vector::new(8.0, 8.0); 4], 5.0).is_none());
    assert!(resolve_self_rrect(Size::new(10.0, 20.0), [Vector::new(8.0, 8.0); 4], 6.0).is_none());
}

#[test]
fn test_self_rrect_layout_resize_draw_clip_and_hit_consistency() {
    let vp = ViewportId(1);
    let mut engine = UiEngine::new();
    let root = engine
        .create_viewport(
            vp,
            Size::new(200.0, 120.0),
            1.0,
            Style {
                size: taffy::Size {
                    width: length(200.0),
                    height: length(120.0),
                },
                ..Default::default()
            },
        )
        .unwrap();

    // Node uses SelfRRect(radius = 20) for fill, clipping, and hit testing.
    let card = engine
        .create_node(
            vp,
            abs_box(0.0, 0.0, 100.0, 60.0),
            VisualSpec {
                shape: Reactive::Static(NodeShape::self_rrect_uniform(20.0)),
                clip: ClipScope::ContentAndChildren,
                content: vec![solid_shape(0.0, 0.6, 1.0, 1.0)],
                ..Default::default()
            },
        )
        .unwrap();

    // Child covers the full 200x120 region to verify SelfRRect clips children to the same rounded box.
    let child = engine
        .create_node(
            vp,
            abs_box(0.0, 0.0, 200.0, 120.0),
            VisualSpec {
                hit: HitMode::PassThroughSelf,
                content: vec![solid_shape(1.0, 0.2, 0.2, 1.0)],
                ..Default::default()
            },
        )
        .unwrap();

    engine.append_child(card, child).unwrap();
    engine.append_child(root, card).unwrap();

    // Frame 0: size = 100x60
    let mut surface = new_surface(200, 120);
    {
        let frame = engine.prepare_frame(vp).unwrap();
        frame
            .replay_frame(
                surface.canvas(),
                ReplayRequest {
                    repaint: RepaintRegion::Full,
                    background: Background::Clear(Color4f::new(0.0, 0.0, 0.0, 0.0)),
                },
            )
            .unwrap();
        let snap = frame.spatial();
        assert_eq!(snap.hit_test_top((50.0, 30.0).into()).map(|h| h.node), Some(card));
        assert_ne!(snap.hit_test_top((2.0, 2.0).into()).map(|h| h.node), Some(card));
        assert_ne!(snap.hit_test_top((140.0, 30.0).into()).map(|h| h.node), Some(card));
        frame.commit_frame();
    }

    assert_eq!(read_pixel(&mut surface, 50, 30)[0], 255);
    assert_eq!(read_pixel(&mut surface, 2, 2)[3], 0);
    assert_eq!(read_pixel(&mut surface, 140, 30)[3], 0);

    // Resize via Taffy style ONLY (no set_visual call!) -> 160x80.
    engine.set_style(card, abs_box(0.0, 0.0, 160.0, 80.0)).unwrap();

    let mut surface_resized = new_surface(200, 120);
    {
        let frame = engine.prepare_frame(vp).unwrap();
        frame
            .replay_frame(
                surface_resized.canvas(),
                ReplayRequest {
                    repaint: RepaintRegion::Full,
                    background: Background::Clear(Color4f::new(0.0, 0.0, 0.0, 0.0)),
                },
            )
            .unwrap();
        let snap = frame.spatial();
        assert_eq!(snap.hit_test_top((140.0, 40.0).into()).map(|h| h.node), Some(card));
        assert_ne!(snap.hit_test_top((158.0, 2.0).into()).map(|h| h.node), Some(card));
        assert_ne!(snap.hit_test_top((158.0, 78.0).into()).map(|h| h.node), Some(card));
        frame.commit_frame();
    }

    assert_eq!(read_pixel(&mut surface_resized, 140, 40)[0], 255);
    assert_eq!(read_pixel(&mut surface_resized, 158, 2)[3], 0);
    assert_eq!(read_pixel(&mut surface_resized, 158, 78)[3], 0);
}

#[test]
fn test_self_rrect_non_uniform_corners_pill_inset_and_zero_size_safety() {
    let vp = ViewportId(1);
    let mut engine = UiEngine::new();
    let root = engine
        .create_viewport(
            vp,
            Size::new(240.0, 160.0),
            1.0,
            Style {
                size: taffy::Size {
                    width: length(240.0),
                    height: length(160.0),
                },
                ..Default::default()
            },
        )
        .unwrap();

    // 1. Non-uniform 4-corner radii: TL=24, TR=0, BR=16, BL=0 at (0, 0, 100, 80).
    let asym = engine
        .create_node(
            vp,
            abs_box(0.0, 0.0, 100.0, 80.0),
            VisualSpec {
                shape: Reactive::Static(NodeShape::self_rrect_radii([
                    Vector::new(24.0, 24.0),
                    Vector::new(0.0, 0.0),
                    Vector::new(16.0, 16.0),
                    Vector::new(0.0, 0.0),
                ])),
                content: vec![solid_shape(0.1, 0.8, 0.2, 1.0)],
                ..Default::default()
            },
        )
        .unwrap();
    engine.append_child(root, asym).unwrap();

    // 2. Oversized pill radius 9999.0 at (110, 0, 120, 40) -> clamped to radius 20.
    let pill = engine
        .create_node(
            vp,
            abs_box(110.0, 0.0, 120.0, 40.0),
            VisualSpec {
                shape: Reactive::Static(NodeShape::self_rrect_uniform(9999.0)),
                content: vec![solid_shape(0.2, 0.3, 1.0, 1.0)],
                ..Default::default()
            },
        )
        .unwrap();
    engine.append_child(root, pill).unwrap();

    // 3. Inset SelfRRect (inset = 10 on 80x60 box at (0, 90)) + inner stroked border.
    let mut border_paint = Paint::new(Color4f::new(1.0, 1.0, 0.0, 1.0), None);
    border_paint.set_style(PaintStyle::Stroke);
    border_paint.set_stroke_width(2.0);
    let inset_node = engine
        .create_node(
            vp,
            abs_box(0.0, 90.0, 80.0, 60.0),
            VisualSpec {
                shape: Reactive::Static(NodeShape::self_rrect_inset([Vector::new(14.0, 14.0); 4], 10.0)),
                content: vec![solid_shape(0.8, 0.1, 0.8, 1.0)],
                overlay: vec![DrawOp::Shape {
                    geometry: Some(Reactive::Static(NodeShape::self_rrect_inset(
                        [Vector::new(14.0, 14.0); 4],
                        10.0,
                    ))),
                    paint: Reactive::Static(border_paint.clone()),
                    bounds: BoundsPolicy::Auto,
                }],
                ..Default::default()
            },
        )
        .unwrap();
    engine.append_child(root, inset_node).unwrap();

    // 4. Degenerate / collapsed inset node (size 8x8 with inset 5.0 -> None) clips child away!
    let collapsed = engine
        .create_node(
            vp,
            abs_box(120.0, 90.0, 8.0, 8.0),
            VisualSpec {
                shape: Reactive::Static(NodeShape::self_rrect_inset([Vector::new(4.0, 4.0); 4], 5.0)),
                clip: ClipScope::ContentAndChildren,
                content: vec![DrawOp::Shape {
                    geometry: None,
                    paint: Reactive::Static(border_paint),
                    bounds: BoundsPolicy::Auto,
                }],
                ..Default::default()
            },
        )
        .unwrap();
    let collapsed_child = engine
        .create_node(
            vp,
            abs_box(0.0, 0.0, 40.0, 40.0),
            VisualSpec {
                content: vec![solid_shape(1.0, 0.0, 0.0, 1.0)],
                ..Default::default()
            },
        )
        .unwrap();
    engine.append_child(collapsed, collapsed_child).unwrap();
    engine.append_child(root, collapsed).unwrap();

    // 5. Zero-size node with SelfRRect must render safely and never hit.
    let zero_node = engine
        .create_node(
            vp,
            abs_box(180.0, 90.0, 0.0, 0.0),
            VisualSpec {
                shape: Reactive::Static(NodeShape::self_rrect_uniform(12.0)),
                clip: ClipScope::ContentAndChildren,
                content: vec![solid_shape(1.0, 1.0, 1.0, 1.0)],
                ..Default::default()
            },
        )
        .unwrap();
    engine.append_child(root, zero_node).unwrap();

    let mut surface = new_surface(240, 160);
    {
        let frame = engine.prepare_frame(vp).unwrap();
        frame
            .replay_frame(
                surface.canvas(),
                ReplayRequest {
                    repaint: RepaintRegion::Full,
                    background: Background::Clear(Color4f::new(0.0, 0.0, 0.0, 0.0)),
                },
            )
            .unwrap();
        let snap = frame.spatial();

        // Non-uniform corners: TL & BR rounded off, TR & BL sharp.
        assert_ne!(snap.hit_test_top((2.0, 2.0).into()).map(|h| h.node), Some(asym));
        assert_eq!(snap.hit_test_top((98.0, 2.0).into()).map(|h| h.node), Some(asym));
        assert_ne!(snap.hit_test_top((98.0, 78.0).into()).map(|h| h.node), Some(asym));
        assert_eq!(snap.hit_test_top((2.0, 78.0).into()).map(|h| h.node), Some(asym));

        // Oversized pill at (110, 0, 120, 40) has semicircular radius 20.
        assert_ne!(snap.hit_test_top((112.0, 2.0).into()).map(|h| h.node), Some(pill));
        assert_eq!(snap.hit_test_top((130.0, 2.0).into()).map(|h| h.node), Some(pill));

        // Inset node at (0, 90, 80, 60) with inset=10 -> effective box [10, 100, 70, 140].
        assert_ne!(
            snap.hit_test_top((5.0, 120.0).into()).map(|h| h.node),
            Some(inset_node)
        );
        assert_eq!(
            snap.hit_test_top((15.0, 120.0).into()).map(|h| h.node),
            Some(inset_node)
        );

        // Collapsed & zero-size nodes never hit (nor does collapsed's clipped child).
        assert_ne!(
            snap.hit_test_top((124.0, 94.0).into()).map(|h| h.node),
            Some(collapsed)
        );
        assert_ne!(
            snap.hit_test_top((124.0, 94.0).into()).map(|h| h.node),
            Some(collapsed_child)
        );
        assert_ne!(
            snap.hit_test_top((180.0, 90.0).into()).map(|h| h.node),
            Some(zero_node)
        );

        frame.commit_frame();
    }

    // Verify draw/clip pixels match hit geometry.
    assert_eq!(read_pixel(&mut surface, 2, 2)[3], 0);
    assert!(read_pixel(&mut surface, 98, 2)[1] > 180);
    assert_eq!(read_pixel(&mut surface, 98, 78)[3], 0);
    assert!(read_pixel(&mut surface, 2, 78)[1] > 180);

    assert_eq!(read_pixel(&mut surface, 112, 2)[3], 0);
    assert!(read_pixel(&mut surface, 130, 2)[2] > 200);

    assert_eq!(read_pixel(&mut surface, 5, 120)[3], 0);
    assert!(read_pixel(&mut surface, 20, 120)[0] > 150);

    // Collapsed inset node clips its child completely.
    assert_eq!(read_pixel(&mut surface, 124, 94)[3], 0);
    assert_eq!(read_pixel(&mut surface, 140, 110)[3], 0);

    // Differential check: optimized vs unoptimized compiler options produce identical pixels.
    engine.set_compiler_options(CompilerOptions {
        enable_opacity_peephole: false,
        enable_zero_alpha_skip: false,
        enable_clip_downgrade: false,
        enable_viewport_culling: false,
    });
    let mut unopt = new_surface(240, 160);
    {
        let frame = engine.prepare_frame(vp).unwrap();
        frame
            .replay_frame(
                unopt.canvas(),
                ReplayRequest {
                    repaint: RepaintRegion::Full,
                    background: Background::Clear(Color4f::new(0.0, 0.0, 0.0, 0.0)),
                },
            )
            .unwrap();
        frame.commit_frame();
    }
    assert_eq!(read_all_pixels(&mut surface), read_all_pixels(&mut unopt));
}

#[test]
fn test_push_group_layer_skips_redundant_save_layer_at_full_opacity() {
    let vp = ViewportId(1);
    let mut engine = UiEngine::new();
    let root = engine
        .create_viewport(
            vp,
            Size::new(120.0, 120.0),
            1.0,
            Style {
                size: taffy::Size {
                    width: length(120.0),
                    height: length(120.0),
                },
                ..Default::default()
            },
        )
        .unwrap();

    // 1. Static opacity == 1.0 alpha-only group with 2 children (forces PushGroupLayer emission).
    let static_group = engine
        .create_node(
            vp,
            abs_box(0.0, 0.0, 50.0, 50.0),
            VisualSpec {
                layer: Some(SaveLayerSpec::alpha_only(Prop::Static(1.0))),
                ..Default::default()
            },
        )
        .unwrap();
    let sg_a = engine
        .create_node(
            vp,
            abs_box(0.0, 0.0, 40.0, 40.0),
            VisualSpec {
                content: vec![solid_shape(1.0, 0.0, 0.0, 1.0)],
                ..Default::default()
            },
        )
        .unwrap();
    let sg_b = engine
        .create_node(
            vp,
            abs_box(10.0, 10.0, 40.0, 40.0),
            VisualSpec {
                content: vec![solid_shape(0.0, 1.0, 0.0, 1.0)],
                ..Default::default()
            },
        )
        .unwrap();
    engine.append_child(static_group, sg_a).unwrap();
    engine.append_child(static_group, sg_b).unwrap();
    engine.append_child(root, static_group).unwrap();

    // 2. Slot-driven opacity alpha-only group with 2 overlapping children.
    let alpha_slot = engine.create_slot(1.0_f32);
    let slot_group = engine
        .create_node(
            vp,
            abs_box(60.0, 0.0, 50.0, 50.0),
            VisualSpec {
                layer: Some(SaveLayerSpec::alpha_only(Prop::Slot(alpha_slot))),
                ..Default::default()
            },
        )
        .unwrap();
    let sl_a = engine
        .create_node(
            vp,
            abs_box(0.0, 0.0, 40.0, 40.0),
            VisualSpec {
                content: vec![solid_shape(0.0, 0.0, 1.0, 1.0)],
                ..Default::default()
            },
        )
        .unwrap();
    let sl_b = engine
        .create_node(
            vp,
            abs_box(10.0, 10.0, 40.0, 40.0),
            VisualSpec {
                content: vec![solid_shape(1.0, 1.0, 0.0, 1.0)],
                ..Default::default()
            },
        )
        .unwrap();
    engine.append_child(slot_group, sl_a).unwrap();
    engine.append_child(slot_group, sl_b).unwrap();
    engine.append_child(root, slot_group).unwrap();

    // Frame 0: both groups at opacity = 1.0 -> PushGroupLayer emitted, zero save_layer_calls!
    let mut surface = new_surface(120, 120);
    let saves_before = surface.canvas().save_count();
    let stats_full = {
        let frame = engine.prepare_frame(vp).unwrap();
        let st = frame
            .replay_frame(
                surface.canvas(),
                ReplayRequest {
                    repaint: RepaintRegion::Full,
                    background: Background::Clear(Color4f::new(0.0, 0.0, 0.0, 0.0)),
                },
            )
            .unwrap();
        frame.commit_frame();
        st
    };
    assert_eq!(surface.canvas().save_count(), saves_before);
    assert!(engine.viewport_stats(vp).unwrap().compile_stats.emitted_save_layers >= 2);
    assert_eq!(
        stats_full.save_layer_calls, 0,
        "alpha-only PushGroupLayer with opacity == 1.0 must skip canvas.save_layer"
    );
    // Both static and slot groups still painted properly.
    assert_eq!(read_pixel(&mut surface, 20, 20), [0, 255, 0, 255]);
    assert_eq!(read_pixel(&mut surface, 80, 20), [255, 255, 0, 255]);

    // Frame 1: set slot opacity to 0.5 -> exactly 1 save_layer_call & balanced save count!
    engine.set_slot(alpha_slot, 0.5).unwrap();
    let mut surface_half = new_surface(120, 120);
    let saves_before_half = surface_half.canvas().save_count();
    let stats_half = {
        let frame = engine.prepare_frame(vp).unwrap();
        let st = frame
            .replay_frame(
                surface_half.canvas(),
                ReplayRequest {
                    repaint: RepaintRegion::Full,
                    background: Background::Clear(Color4f::new(0.0, 0.0, 0.0, 0.0)),
                },
            )
            .unwrap();
        frame.commit_frame();
        st
    };
    assert_eq!(surface_half.canvas().save_count(), saves_before_half);
    assert_eq!(stats_half.save_layer_calls, 1);
    // Overlapping children inside slot_group composite as one 50%-alpha group (alpha ~128).
    let px_half = read_pixel(&mut surface_half, 80, 20);
    assert!(
        px_half[3].abs_diff(128) <= 2,
        "expected group alpha ~128, got {px_half:?}"
    );

    // Frame 2: return slot opacity to 1.0 -> back to 0 save_layer_calls!
    engine.set_slot(alpha_slot, 1.0).unwrap();
    let mut surface_restored = new_surface(120, 120);
    let stats_restored = {
        let frame = engine.prepare_frame(vp).unwrap();
        let st = frame
            .replay_frame(
                surface_restored.canvas(),
                ReplayRequest {
                    repaint: RepaintRegion::Full,
                    background: Background::Clear(Color4f::new(0.0, 0.0, 0.0, 0.0)),
                },
            )
            .unwrap();
        frame.commit_frame();
        st
    };
    assert_eq!(stats_restored.save_layer_calls, 0);
    assert_eq!(read_pixel(&mut surface_restored, 80, 20), [255, 255, 0, 255]);

    // 3. Nested layers (outer opacity = 1.0 skipped, inner opacity = 0.5 pushed) stay balanced.
    let nested_outer = engine
        .create_node(
            vp,
            abs_box(60.0, 60.0, 50.0, 50.0),
            VisualSpec {
                layer: Some(SaveLayerSpec::alpha_only(Prop::Static(1.0))),
                ..Default::default()
            },
        )
        .unwrap();
    let nested_inner = engine
        .create_node(
            vp,
            abs_box(0.0, 0.0, 50.0, 50.0),
            VisualSpec {
                layer: Some(SaveLayerSpec::alpha_only(Prop::Static(0.5))),
                ..Default::default()
            },
        )
        .unwrap();
    let nested_leaf_a = engine
        .create_node(
            vp,
            abs_box(0.0, 0.0, 30.0, 30.0),
            VisualSpec {
                content: vec![solid_shape(1.0, 0.0, 0.0, 1.0)],
                ..Default::default()
            },
        )
        .unwrap();
    let nested_leaf_b = engine
        .create_node(
            vp,
            abs_box(5.0, 5.0, 30.0, 30.0),
            VisualSpec {
                content: vec![solid_shape(0.0, 0.0, 1.0, 1.0)],
                ..Default::default()
            },
        )
        .unwrap();
    engine.append_child(nested_inner, nested_leaf_a).unwrap();
    engine.append_child(nested_inner, nested_leaf_b).unwrap();
    engine.append_child(nested_outer, nested_inner).unwrap();
    engine.append_child(root, nested_outer).unwrap();

    // 4. Non-alpha-only layer (custom paint BlendMode::Multiply) at opacity = 1.0 MUST NOT skip!
    let mut mul_paint = Paint::default();
    mul_paint.set_blend_mode(BlendMode::Multiply);
    let non_alpha_group = engine
        .create_node(
            vp,
            abs_box(0.0, 60.0, 50.0, 50.0),
            VisualSpec {
                layer: Some(SaveLayerSpec {
                    opacity: Prop::Static(1.0),
                    paint: Some(Reactive::Static(mul_paint)),
                    ..Default::default()
                }),
                content: vec![solid_shape(0.5, 0.5, 0.5, 1.0)],
                ..Default::default()
            },
        )
        .unwrap();
    engine.append_child(root, non_alpha_group).unwrap();

    let mut surface_mul = new_surface(120, 120);
    let saves_before_mul = surface_mul.canvas().save_count();
    let stats_mul = {
        let frame = engine.prepare_frame(vp).unwrap();
        let st = frame
            .replay_frame(
                surface_mul.canvas(),
                ReplayRequest {
                    repaint: RepaintRegion::Full,
                    background: Background::Clear(Color4f::new(0.0, 0.0, 0.0, 0.0)),
                },
            )
            .unwrap();
        frame.commit_frame();
        st
    };
    assert_eq!(surface_mul.canvas().save_count(), saves_before_mul);
    // 1 for `nested_inner` (0.5) + 1 for `non_alpha_group` (BlendMode::Multiply);
    // `static_group`, `slot_group`, and `nested_outer` (all alpha-only 1.0) are skipped.
    assert_eq!(stats_mul.save_layer_calls, 2);
}

#[test]
fn test_dynamic_node_shape_backdrop_partial_repaint_restored() {
    let vp = ViewportId(1);
    let mut engine = UiEngine::new();
    let vp_size = Size::new(240.0, 140.0);
    let root = engine
        .create_viewport(
            vp,
            vp_size,
            1.0,
            Style {
                size: taffy::Size {
                    width: length(vp_size.width),
                    height: length(vp_size.height),
                },
                ..Default::default()
            },
        )
        .unwrap();

    // High-contrast multi-band background so any missed backdrop sample or ghost pixel is visible.
    let bg_left = engine
        .create_node(
            vp,
            abs_box(0.0, 0.0, 120.0, 140.0),
            VisualSpec {
                content: vec![solid_shape(0.9, 0.1, 0.1, 1.0)],
                ..Default::default()
            },
        )
        .unwrap();
    let bg_right = engine
        .create_node(
            vp,
            abs_box(120.0, 0.0, 120.0, 140.0),
            VisualSpec {
                content: vec![solid_shape(0.1, 0.2, 0.9, 1.0)],
                ..Default::default()
            },
        )
        .unwrap();
    let bg_band = engine
        .create_node(
            vp,
            abs_box(40.0, 20.0, 160.0, 100.0),
            VisualSpec {
                content: vec![solid_shape(0.1, 0.85, 0.2, 1.0)],
                ..Default::default()
            },
        )
        .unwrap();
    engine.append_child(root, bg_left).unwrap();
    engine.append_child(root, bg_right).unwrap();
    engine.append_child(root, bg_band).unwrap();

    let rect_slot_a = engine.create_slot([16.0_f32, 14.0, 56.0, 32.0]);
    let rect_slot_b = engine.create_slot([16.0_f32, 80.0, 56.0, 32.0]);
    let alpha_slot = engine.create_slot(0.8_f32);

    let make_rrect_shape = |slot: Slot<[f32; 4]>| {
        Reactive::dynamic([Dependency::from(slot)], move |ctx| {
            let [x, y, w, h] = *ctx.read(slot)?;
            if !x.is_finite()
                || !y.is_finite()
                || !w.is_finite()
                || !h.is_finite()
                || w <= 0.0
                || h <= 0.0
            {
                return Ok(NodeShape::RRect(RRect::new_empty()));
            }
            let r = w.min(h) * 0.5;
            Ok(NodeShape::RRect(RRect::new_rect_xy(
                Rect::from_xywh(x, y, w, h),
                r,
                r,
            )))
        })
    };

    let blur = image_filters::blur((4.0, 4.0), TileMode::Clamp, None, None).unwrap();

    // Top half: DrawOp::Backdrop clipped by a dynamic NodeShape.
    let backdrop_op_node = engine
        .create_node(
            vp,
            abs_box(0.0, 0.0, 240.0, 64.0),
            VisualSpec {
                shape: make_rrect_shape(rect_slot_a),
                clip: ClipScope::Content,
                underlay: vec![DrawOp::Backdrop {
                    filter: Reactive::Static(blur.clone()),
                    tile_mode: TileMode::Clamp,
                    bounds: BoundsPolicy::Auto,
                }],
                content: vec![solid_shape(1.0, 1.0, 1.0, 0.2)],
                ..Default::default()
            },
        )
        .unwrap();
    engine.append_child(root, backdrop_op_node).unwrap();

    // Bottom half: 2-node SaveLayerSpec::backdrop pattern clipped by a dynamic NodeShape.
    let layer_clip_node = engine
        .create_node(
            vp,
            abs_box(0.0, 0.0, 240.0, 140.0),
            VisualSpec {
                shape: make_rrect_shape(rect_slot_b),
                clip: ClipScope::Children,
                ..Default::default()
            },
        )
        .unwrap();
    let layer_backdrop_node = engine
        .create_node(
            vp,
            abs_box(0.0, 0.0, 240.0, 140.0),
            VisualSpec {
                shape: make_rrect_shape(rect_slot_b),
                clip: ClipScope::Content,
                layer: Some(SaveLayerSpec {
                    opacity: Prop::Slot(alpha_slot),
                    backdrop: Some(Reactive::Static(blur)),
                    backdrop_tile_mode: TileMode::Clamp,
                    bounds: BoundsPolicy::Auto,
                    ..Default::default()
                }),
                content: vec![solid_shape(1.0, 1.0, 1.0, 0.25)],
                ..Default::default()
            },
        )
        .unwrap();
    engine
        .append_child(layer_clip_node, layer_backdrop_node)
        .unwrap();
    engine.append_child(root, layer_clip_node).unwrap();

    let mut retained = new_surface(240, 140);
    let mut reference = new_surface(240, 140);

    // Frame 0: initial full repaint into both retained and reference surfaces.
    {
        let frame = engine.prepare_frame(vp).unwrap();
        frame
            .replay_frame(
                retained.canvas(),
                ReplayRequest {
                    repaint: RepaintRegion::Full,
                    background: Background::Clear(Color4f::new(0.0, 0.0, 0.0, 0.0)),
                },
            )
            .unwrap();
        frame
            .replay_frame(
                reference.canvas(),
                ReplayRequest {
                    repaint: RepaintRegion::Full,
                    background: Background::Clear(Color4f::new(0.0, 0.0, 0.0, 0.0)),
                },
            )
            .unwrap();
        frame.commit_frame();
    }
    assert_eq!(read_all_pixels(&mut retained), read_all_pixels(&mut reference));

    // Frame 1 & Frame 2: mutate dynamic shapes across 2 partial-repaint frames with
    // `Background::Restored`, verifying old+new clip + backdrop sample expansion and zero ghosts.
    let transitions: [([f32; 4], [f32; 4], Rect, bool); 2] = [
        (
            [96.0, 16.0, 64.0, 36.0],
            [100.0, 82.0, 60.0, 34.0],
            Rect::from_ltrb(16.0, 14.0, 160.0, 116.0),
            true,
        ),
        (
            [50.0, 20.0, 36.0, 24.0],
            [46.0, 86.0, 40.0, 24.0],
            Rect::from_ltrb(46.0, 16.0, 160.0, 116.0),
            false,
        ),
    ];

    for (idx, (next_a, next_b, min_union, expands_right)) in transitions.into_iter().enumerate() {
        engine.set_slot(rect_slot_a, next_a).unwrap();
        engine.set_slot(rect_slot_b, next_b).unwrap();

        let frame = engine.prepare_frame(vp).unwrap();
        let dmg = frame.logical_damage();
        match dmg {
            Damage::Rect(r) => {
                let sample_expanded = if expands_right {
                    r.right > min_union.right
                } else {
                    r.left < min_union.left
                };
                assert!(
                    r.left <= min_union.left
                        && r.top <= min_union.top
                        && r.right >= min_union.right
                        && r.bottom >= min_union.bottom
                        && sample_expanded,
                    "frame {} logical_damage {r:?} must cover old+new clip {min_union:?} plus backdrop sample input",
                    idx + 1,
                );
            }
            Damage::Full => {}
            Damage::Empty => panic!("frame {} expected non-empty logical_damage", idx + 1),
        }

        let dev_r = dmg
            .to_device_irect(vp_size, 1.0)
            .expect("non-empty device damage");
        {
            let c = retained.canvas();
            c.save();
            c.clip_irect(dev_r, ClipOp::Intersect);
            c.clear(Color::TRANSPARENT);
            c.restore();
        }
        frame
            .replay_frame(
                retained.canvas(),
                ReplayRequest {
                    repaint: RepaintRegion::Rect(dev_r),
                    background: Background::Restored,
                },
            )
            .unwrap();
        frame
            .replay_frame(
                reference.canvas(),
                ReplayRequest {
                    repaint: RepaintRegion::Full,
                    background: Background::Clear(Color4f::new(0.0, 0.0, 0.0, 0.0)),
                },
            )
            .unwrap();
        frame.commit_frame();

        assert_eq!(
            read_all_pixels(&mut retained),
            read_all_pixels(&mut reference),
            "frame {} partial repaint with Background::Restored must match full repaint",
            idx + 1,
        );
    }
}
